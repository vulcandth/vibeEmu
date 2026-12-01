/* Timed FIFO presentation. Main writes only free buffers; the display worker
 * owns GSP presentation, and frees the previous front only after a new latch. */
#include <3ds.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>

// Bounded reservoir: eight frames (~134 ms) before timed presentation begins.
// Every queued frame is latched in order; neither front nor pending is writable.
#define VIDEO_BUFFERS 10
#define PREFILL_FRAMES 8
#define VIDEO_BYTES (400 * 240 * 3)
#define TICKS_PER_SECOND 268123480ULL
static uint8_t *memory;
static uint32_t states[VIDEO_BUFFERS], numbers[VIDEO_BUFFERS], fifo[VIDEO_BUFFERS];
static uint32_t head, tail, stopping, finishing, paused;
static unsigned warmup;
static Thread worker;
static LightLock stats_lock;
static uint64_t epoch, measured_start, measured_end, worst_late;
static uint32_t presented, measured, late_frames;

static uint32_t read32(uint32_t *p) { return __atomic_load_n(p, __ATOMIC_ACQUIRE); }
static void write32(uint32_t *p, uint32_t v) { __atomic_store_n(p, v, __ATOMIC_RELEASE); }
uint64_t vibe_present_deadline(unsigned frame) {
    // Live play is unbounded by RunConfig. Divide the dot count first so the
    // intermediate product cannot overflow after roughly 4.5 hours of play.
    uint64_t dots = (uint64_t)frame * 70224;
    return (dots / 4194304) * TICKS_PER_SECOND
        + (dots % 4194304) * TICKS_PER_SECOND / 4194304;
}
static void present_thread(void *unused) {
    (void)unused;
    int front = -1, pending = -1;
    unsigned pending_number = 0, hardware_id = 0;
    uint64_t pause_start = 0;
    while (!read32(&stopping)) {
        uint64_t now = svcGetSystemTick();
        if (pending >= 0 && !gspIsPresentPending(0)) {
            if (front >= 0) write32(&states[front], 0);
            front = pending; pending = -1;
            LightLock_Lock(&stats_lock);
            presented++;
            if (pending_number == warmup) measured_start = now;
            if (pending_number > warmup) { measured++; measured_end = now; }
            LightLock_Unlock(&stats_lock);
        }
        if (read32(&paused)) {
            if (!pause_start) pause_start = now;
            svcSleepThread(1000000); continue;
        }
        if (pause_start) {
            uint64_t elapsed = now - pause_start;
            if (epoch) epoch += elapsed;
            LightLock_Lock(&stats_lock);
            if (measured_start) measured_start += elapsed;
            if (measured_end) measured_end += elapsed;
            LightLock_Unlock(&stats_lock);
            pause_start = 0;
        }
        unsigned h = read32(&head), t = read32(&tail);
        if (epoch == 0 && (t >= PREFILL_FRAMES || read32(&finishing))) {
            epoch = now;
            if (warmup == 0) {
                LightLock_Lock(&stats_lock); measured_start = now; LightLock_Unlock(&stats_lock);
            }
        }
        uint64_t sleep_ns = 250000;
        if (epoch && h < t && pending < 0) {
            unsigned slot = fifo[h % VIDEO_BUFFERS];
            unsigned number = numbers[slot];
            uint64_t target = epoch + vibe_present_deadline(number);
            if (now >= target) {
                uint8_t *pixels = memory + slot * VIDEO_BYTES;
                hardware_id ^= 1;
                gspPresentBuffer(0, hardware_id, pixels, pixels, 240 * 3,
                    GSP_BGR8_OES | BIT(6) | BIT(8));
                pending = (int)slot; pending_number = number;
                write32(&head, h + 1);
                if (number > warmup) {
                    uint64_t late = now - target;
                    LightLock_Lock(&stats_lock);
                    if (late > TICKS_PER_SECOND / 500) late_frames++;
                    if (late > worst_late) worst_late = late;
                    LightLock_Unlock(&stats_lock);
                }
            } else {
                sleep_ns = (target - now) * 1000000000ULL / TICKS_PER_SECOND;
                if (sleep_ns > 10000000) sleep_ns = 10000000;
            }
        }
        // GSP wakes once at the scanout boundary; polling every 250 us
        // needlessly preempts the emulator thousands of times per second.
        if (pending >= 0) gspWaitForVBlank();
        else svcSleepThread((int64_t)sleep_ns);
    }
}

int vibe_present_init(unsigned warmup_frames) {
    if (worker) return -1;
    memory = linearAlloc(VIDEO_BUFFERS * VIDEO_BYTES);
    if (!memory) return -2;
    memset(memory, 0, VIDEO_BUFFERS * VIDEO_BYTES);
    GSPGPU_FlushDataCache(memory, VIDEO_BUFFERS * VIDEO_BYTES);
    memset(states, 0, sizeof(states));
    head = tail = stopping = finishing = paused = 0;
    epoch = measured_start = measured_end = worst_late = 0;
    presented = measured = late_frames = 0;
    warmup = warmup_frames;
    LightLock_Init(&stats_lock);
    // One priority above the emulation thread; wake briefly to submit/latch,
    // never run emulator work or copy pixels on this scheduling thread.
    worker = threadCreate(present_thread, NULL, 0x4000, 0x2f, -2, false);
    if (!worker) { linearFree(memory); memory = NULL; return -3; }
    return 0;
}
uint8_t *vibe_present_acquire(int *slot) {
    for (unsigned i = 0; i < VIDEO_BUFFERS; i++) {
        if (read32(&states[i]) == 0) {
            write32(&states[i], 1); *slot = (int)i;
            return memory + i * VIDEO_BYTES;
        }
    }
    return NULL;
}
void vibe_present_queue(unsigned slot, unsigned number, unsigned offset, unsigned bytes) {
    // The producer includes borders on this buffer's first use/scale change.
    if (bytes) GSPGPU_FlushDataCache(memory + slot * VIDEO_BYTES + offset, bytes);
    numbers[slot] = number;
    unsigned t = read32(&tail);
    fifo[t % VIDEO_BUFFERS] = slot;
    write32(&states[slot], 2);
    write32(&tail, t + 1);
}
void vibe_present_finish(void) { write32(&finishing, 1); }
void vibe_present_pause(bool value) { write32(&paused, value); }
unsigned vibe_present_count(void) {
    LightLock_Lock(&stats_lock); unsigned n = presented; LightLock_Unlock(&stats_lock); return n;
}
unsigned vibe_present_late_frames(void) {
    LightLock_Lock(&stats_lock); unsigned n = late_frames; LightLock_Unlock(&stats_lock); return n;
}
uint64_t vibe_present_worst_late(void) {
    LightLock_Lock(&stats_lock); uint64_t n = worst_late; LightLock_Unlock(&stats_lock); return n;
}
double vibe_present_fps(void) {
    LightLock_Lock(&stats_lock);
    double fps = measured_end > measured_start ? (double)measured * (double)TICKS_PER_SECOND / (double)(measured_end - measured_start) : 0.0;
    LightLock_Unlock(&stats_lock); return fps;
}
void vibe_present_exit(void) {
    if (!worker) return;
    write32(&stopping, 1);
    threadJoin(worker, UINT64_MAX); threadFree(worker); worker = NULL;
    // Restore an SDK-owned framebuffer before releasing memory being scanned.
    while (gspIsPresentPending(0)) gspWaitForVBlank();
    gfxScreenSwapBuffers(GFX_TOP, false);
    gspWaitForVBlank();
    while (gspIsPresentPending(0)) gspWaitForVBlank();
    linearFree(memory); memory = NULL;
}
