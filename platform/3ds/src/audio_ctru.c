/* Exact stereo PCM queue for NDSP. The emulator remains the sample generator. */
#include <3ds.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#define BUFFERS 8
#define FRAMES 1024
static ndspWaveBuf waves[BUFFERS];
static bool accounted[BUFFERS];
static int16_t *pcm;
static unsigned current, filled;
static bool initialized, started, draining;
static uint64_t submitted, played, underruns;
static unsigned minimum_queued;

static unsigned service(void) {
    unsigned queued = 0;
    for (unsigned i = 0; i < BUFFERS; i++) {
        unsigned status = *(volatile uint8_t *)&waves[i].status;
        if (!accounted[i] && status == NDSP_WBUF_DONE) {
            played += waves[i].nsamples;
            accounted[i] = true;
        }
        if (status == NDSP_WBUF_PLAYING || status == NDSP_WBUF_QUEUED)
            queued += waves[i].nsamples;
    }
    if (started && !draining && played >= 48000 && queued < minimum_queued)
        minimum_queued = queued;
    if (started && !draining && queued == 0) {
        underruns++;
        started = false;
        ndspChnSetPaused(0, true);
    }
    return queued;
}

int vibe_audio_init(void) {
    if (initialized) return -1;
    Result rc = ndspInit();
    if (R_FAILED(rc)) return rc;
    pcm = linearAlloc(BUFFERS * FRAMES * 2 * sizeof(int16_t));
    if (!pcm) { ndspExit(); return -2; }
    memset(waves, 0, sizeof(waves));
    for (unsigned i = 0; i < BUFFERS; i++) {
        waves[i].data_pcm16 = pcm + i * FRAMES * 2;
        accounted[i] = true;
    }
    current = filled = 0;
    submitted = played = underruns = 0;
    minimum_queued = UINT32_MAX;
    started = draining = false;
    initialized = true;
    ndspSetOutputMode(NDSP_OUTPUT_STEREO);
    ndspChnReset(0);
    ndspChnSetPaused(0, true);
    ndspChnSetInterp(0, NDSP_INTERP_LINEAR);
    ndspChnSetRate(0, 48000.0f);
    ndspChnSetFormat(0, NDSP_FORMAT_STEREO_PCM16);
    float mix[12] = {1.0f, 1.0f};
    ndspChnSetMix(0, mix);
    return 0;
}

static void queue_current(void) {
    ndspWaveBuf *wave = &waves[current];
    wave->nsamples = filled;
    DSP_FlushDataCache(wave->data_pcm16, filled * 2 * sizeof(int16_t));
    accounted[current] = false;
    ndspChnWaveBufAdd(0, wave);
    submitted += filled;
    filled = 0;
    current = (current + 1) % BUFFERS;
    // Six packets (~128 ms) prefill the original low-latency audio reservoir.
    // Capacity stays at eight packets, preserving the smaller interactive queue.
    if (!started && (service() >= FRAMES * 6 || draining)) {
        started = true;
        ndspChnSetPaused(0, false);
    }
}

unsigned vibe_audio_write(const int16_t *input, unsigned frames) {
    if (!initialized || draining) return 0;
    service();
    unsigned accepted = 0;
    while (accepted < frames) {
        unsigned status = *(volatile uint8_t *)&waves[current].status;
        if (status == NDSP_WBUF_PLAYING || status == NDSP_WBUF_QUEUED) break;
        unsigned count = frames - accepted;
        if (count > FRAMES - filled) count = FRAMES - filled;
        memcpy(waves[current].data_pcm16 + filled * 2, input + accepted * 2,
               count * 2 * sizeof(int16_t));
        filled += count;
        accepted += count;
        if (filled == FRAMES) queue_current();
    }
    return accepted;
}

void vibe_audio_finish(void) {
    if (!initialized || draining) return;
    service();
    draining = true;
    if (filled) queue_current();
    ndspChnSetPaused(0, false);
}
uint64_t vibe_audio_played(void) { service(); return played; }
uint64_t vibe_audio_submitted(void) { return submitted; }
uint64_t vibe_audio_underruns(void) { service(); return underruns; }
unsigned vibe_audio_queued(void) { return service() + filled; }
unsigned vibe_audio_min_queued(void) { return minimum_queued == UINT32_MAX ? 0 : minimum_queued; }
void vibe_audio_pause(bool paused) {
    if (initialized) ndspChnSetPaused(0, paused || !started);
}
void vibe_audio_exit(void) {
    if (!initialized) return;
    ndspChnWaveBufClear(0);
    ndspChnReset(0);
    ndspExit();
    linearFree(pcm);
    pcm = NULL;
    initialized = false;
}

// Output controls are applied by NDSP, leaving generated PCM and its hash exact.
void vibe_audio_config(unsigned volume, bool muted, bool mono) {
    if (!initialized) return;
    if (volume > 100) volume = 100;
    float gain = muted ? 0.0f : (float)volume / 100.0f;
    float mix[12] = {gain, gain};
    ndspChnSetMix(0, mix);
    ndspSetOutputMode(mono ? NDSP_OUTPUT_MONO : NDSP_OUTPUT_STEREO);
}
