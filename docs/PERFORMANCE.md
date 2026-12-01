# Core performance and New 3DS readiness

Updated 2026-11-12. The host optimization measurements below use core checkpoint
`1fab122`; that work was merged before the dependency update at `a3445c2`.
The first hardware probe starts from `a3445c2` without core changes. The
current hardware-driven follow-up adds guarded LCD-off PPU batching, corrects
frame notification consumption in benchmark callers, and implements paced
speaker/display output. Hardware runs use a Linux-built managed 3DSX with LAN
telemetry and exact reference checks; the CIA remains an installation option.
See [the console benchmark guide](3DS_BENCHMARK.md) for setup and operation.

To resume, use [the workflow guide](PERFORMANCE_WORKFLOW.md). It contains
baseline/build commands, the fixed corpus, gameplay inputs, profiling,
accuracy invariants, validation and handoff steps. Superseded pass-by-pass
logs and `NEW_3DS_RESEARCH.md` were consolidated here; historical evidence
remains in Git history rather than competing with current guidance.

## Playable frontend checkpoint

The 2026-11-11 follow-up now provides a ROM library, live controls, a pause menu,
battery saves and checked quick saves while retaining scripted remote testing.
Normal bottom-screen diagnostics have been removed. The full route through the
frontend ran at 80.98 core / 59.73 presented FPS with zero underruns, all exact
output checks matching, and zero routine bottom-screen redraws. A follow-up
reduced median sampled audio buffering from 246.9 ms to 158.0–159.4 ms across
the matched route; the tester confirmed improved controls and smooth audio. See
[frontend operation and acceptance](3DS_FRONTEND.md) and its
[hardware evidence](performance-results/new-2ds-frontend-2026-11-11.json).
This is an experimental playable port; buffering latency, sleep/wake, wider
coverage and the previously observed flicker remain follow-up work.

A subsequent scrolling-tear fix captures completed LCD images at `frame_ready`
instead of copying the partly redrawn framebuffer after a fixed-dot budget.
It preserves the historical accuracy signatures and separately verifies the
completed image stream. One full hardware route passed at 79.01 core / 59.72
presented FPS with zero underruns, retaining the smaller queue capacities.
The tester's exact state was restored; they confirmed the tear is gone and
audio remains smooth.
See the [capture-fix evidence](performance-results/new-2ds-completed-frames-2026-11-11.json).

## What changed

- CPU execution shares safe device deadlines across ordinary instructions.
  Observable bus accesses flush queued work; fresh PPU deadlines can be
  established after an access only when no dots remain queued. Timer, IRQ,
  serial, DMA, STOP/HALT and frame boundaries retain their original ordering.
- PPU work advances through proven intervals, with timed CGB background and
  window tile transactions. Stable OBJ-size captures avoid repeated work;
  DMG/CGB quirks, pending writes, fetch timestamps and raster effects retain
  independent original-path references in tests.
- Timer/RTC and audio updates share scheduling intervals. Exact sample timing,
  floating-point filter recurrence, stereo output and PCM rounding are
  preserved. Filters skip arithmetic only at an exact settled fixed point.
- Ordinary ROM/WRAM/HRAM reads use a smaller dispatcher; DMA, boot overlays,
  bus latches, watchpoints and side-effectful reads retain their behavior.
- CPU hot paths are inlined into the bounded runner while boundary handling
  stays separate. This helps desktop measurements but expands ARM code size.
- Filesystem slot storage and `tempfile` are behind the default-enabled
  `state-store` feature. The complete core and buffer save/load APIs remain
  available with `--no-default-features`, allowing the ARM core to compile.

No reduced-accuracy mode, frame skipping, lower sample rate or save-schema
change is introduced. Transient caches and queues are flushed/reconstructed
at observations and save boundaries. Platform-specific frontend work remains
outside the core.

## Paced hardware follow-up (2026-11-11)

The managed prototype now plays exact 48 kHz stereo PCM through NDSP, presents
every queued frame, and sends telemetry from a bounded worker. Top-screen
copy/flush cost is about 0.62 ms/frame; lower-screen status normally redraws only
every ten seconds. The full route starts fresh, goes downstairs, talks to Mom,
leaves the house, and measures 3600 outdoor frames after 9000 setup frames.

The reported **109.03 ms** burst occurred at old-room frame **4941**, during a
white-screen, LCD-off, double-speed graphics-decompression transition (PC 094b),
about 82.7 emulated seconds into the script.
The corresponding outdoor baseline peaked at 107.46 ms at frame 4942. Two causes
were addressed: LCD-off scheduling previously disabled batching, and benchmark
callers left the frame-ready flag set, forcing later bounded calls to return
after one instruction. Consuming that notification after every call restores
batching without changing emulated work. The largest full-route step then fell
to **23.29 ms**, at frame 136. These step maxima include hash/drain overhead;
core FPS excludes that overhead.

With the same large reservoirs, outdoor core throughput rose from **65.57 to
79.04 FPS** (~20.5%), presented output ran at **59.73 FPS**, and underruns fell
from three to zero. This is a hardware benchmark comparison, not a claim of a
similar desktop UI speedup. These are individual acceptance runs, not paired
statistical medians. All 12,600 frames were presented and all 10,125,988
stereo PCM frames were submitted and played. A later 64 ms prefill trial still
underran three times and was rejected.

The earlier checkpoint `a3445c2abf1c-496fee02a618` uses 128 ms audio / ~134 ms video
startup prefill. Two full outdoor repeats passed with **79.19–79.22 core FPS**,
**59.72–59.73 presented FPS**, **zero underruns**, no submissions more than 2 ms
late, and identical complete output. Worst all-frame steps were 22.90–22.91 ms
at frame 136. Copy/flush cost was 0.621 ms/frame. Both runs returned to the stable
launcher automatically. Prefill fell from 341 ms without requiring another FBI
install; queue capacity and physical input latency remain separate limits.
Two intro repeats also passed: 91.55–91.65 core FPS, 59.73 presented FPS,
zero underruns, all 900 frames and 723,284 stereo PCM frames completed per run.
Short-run instrumented wall FPS includes draining the initial reservoir and
should not be mistaken for the measured presentation cadence.

[Machine-readable evidence](performance-results/new-2ds-paced-2026-11-11.json)
retains successful and rejected trials, executable/source hashes, exact output,
phase maxima and validation. The [hardware guide](3DS_BENCHMARK.md) describes
current buffer sizes and acceptance requirements. Startup prefill and observed
queue depth are not physical input-to-display latency measurements.

Current validation: workspace debug/release each **1598 passed, 0 failed,
41 ignored**; nested harness debug/release each **8 passed**; **15 Python/native
bridge tests** passed. Root/nested formatting and strict Clippy, including actual
Horizon release Clippy, passed. Intro, room and outdoor signatures match the
preserved pre-change references. LCD-off differential tests compare scalar and
batched PPU state, register effects, frame delivery, restart and exact CPU/audio
observations across models. A separate hardware pause/resume check held emulation,
scanout and audio for three seconds and resumed without advancing the script.
Gambatte remains separate and was not run; recorded menu flicker is unresolved.

## Historical host measurements

Before the first hardware run, the merged core optimization work measured a
1.757× geometric-mean throughput improvement over `b7938e4`, using seven host
workloads at checkpoint `1fab122`. The final scheduling pass measured 8.63%
and included a 2.52% elapsed-time regression on CGB acid2. The complete tables,
compiler settings, signatures and instruction counts remain in the
[historical evidence](benchmarks/2026-11-09.json).

**These used the old profiling harness, which left `frame_ready` set.** Both
endpoints used that harness, so they document those experiments, but its repeated
one-instruction returns distorted batching and absolute throughput. Do not use
those instruction counts as current ARM readiness predictions or compare old
elapsed times directly with the corrected harness. Rebuild both endpoints with
the current shared harness for a new comparison. Desktop UI and Android already
consume frame notifications; the harness fix is not a corresponding speedup in
those frontends.

The screenshot-verified indoor recipe remains available in
`examples/profile_polished_room.rs`. Current hardware acceptance uses the broader
[downstairs/Mom/outdoor route](3DS_BENCHMARK.md#broader-gameplay-route), including
all setup frames in underrun and phase-maximum accounting.

## Earlier merged-core validation

At core checkpoint `1fab122` and again after preserving the gameplay harness:

- `cargo fmt --all` and strict workspace/all-target Clippy pass.
- `cargo test` and `cargo test --release` each report **1593 passed, 0 failed,
  41 existing ignored**, including one nested tuning subprocess test.
- The all-features core check and minimal-feature library/buffer tests pass;
  the latter report 150 aggregate passes at the core checkpoint.
- The actual core builds to an ARMv6K library and assembly with filesystem
  storage disabled. At that checkpoint no console executable had been linked or run; subsequent
  device measurements are recorded below.
- Differential tests compare original dot/scalar paths, complete observable
  timing state, fetch/register boundaries, IRQ/DMA behavior, all audio samples
  and save/restore continuation. See the workflow for test entry points.

Pre-merge CI also exposed an outage of the original boot-fixture server.
Downloads retain the original host as primary, fall back to a pinned mirror,
and verify the original published SHA-256
hashes on both downloaded and cached bytes. All nine mirrored revisions were
verified, including byte equality with the seven existing local fixtures;
boot behavior and test expectations are unchanged. Three additional fixture
regressions check primary preference, verified fallback and corrupt-data
rejection. Empty-cache BullyGB and model-boot tests pass using the fallback.

Gambatte is separate and was not rerun in this pass. The existing
[Gambatte review](GAMBATTE_REVIEW.md) and failure inventory remain useful
accuracy work; passing default tests does not erase those known failures.
Windows behavior is checked by PR CI; the recorded speed measurements are
Linux-only. Exact benchmark signatures strengthen regression evidence but do
not establish exhaustive hardware accuracy.

## Measured New Nintendo 2DS performance

On 2026-11-10 the tester installed the Linux-built CIA through FBI on a New
Nintendo 2DS. New-model detection returned true, and the app requested the
804 MHz/L2 mode. This is a requested mode, not an independently measured clock.
The core comes from merged `a3445c2` with no core source modifications.

The final CIA build from the first session is `a3445c2abf1c-30e829d980ab`; its CIA SHA-256 is
`eda29c6918d7b084b5bf67abdfa804b95ace9fe8c1522707c0514dc3b6b7c38f`.
[Machine-readable evidence](performance-results/new-2ds-2026-11-10.json) includes
both build manifests, source/ROM hashes, individual runs, signatures and summaries.
[3DS_BENCHMARK.md](3DS_BENCHMARK.md) gives reproducible installation and collection
commands. Local binaries, raw telemetry and screenshots are archived under
`target/3ds-run/hardware-2026-11-10{,-network-fix}/`; the CIA embeds the tester's
ROM and is not a public release artifact.

Each workload was measured twice per build, 600 frames per run. Intro uses 300
warmup frames; indoor gameplay uses 6600 frames of deterministic menu/setup and
movement. Exact 48 kHz stereo generation is enabled. Speaker output was not implemented in that historical build. Presentation is uncapped, and wall timing includes display copies,
diagnostic hashes and synchronous telemetry. These are repeatability samples,
not confidence bounds or measurements of a finished paced frontend.

Final build, range across the two runs:

| Workload | Core FPS | Core real-time factor | Instrumented wall FPS | p95 core ms | Core frames over budget / 600 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Polished intro | 75.27–75.33 | 1.260–1.261× | 63.76–63.77 | 18.25–18.27 | 108 |
| Indoor gameplay | 67.37–67.41 | 1.128–1.129× | 57.91–57.92 | 15.77–15.84 | 14 |

The nominal frame budget is 16.743 ms (about 59.7275 FPS). Worst core frames were
25.45 ms for intro and 19.42 ms indoors. Average core throughput therefore does
not imply smooth frame pacing. The instrumented indoor loop reaches about 97.0%
of real time before speaker output; it still needs approximately 3.1% more wall
throughput merely to reach the nominal rate on this limited workload.

The tester observed recurring multi-second pauses in the first working telemetry
build (`a3445c2abf1c-809752da307f`). Reports arrived about 3.03 seconds apart despite
one second between exchanges. Replacing the SDK poll wait with bounded nonblocking
connection retries removed the long pauses, confirmed both by the tester and
network timing. Active report intervals fell to a median 1.028 seconds; completed
network calls had median 11.47 ms (6.64–132.49 ms across 219 active-run observations).
The subsequent paced prototype moves telemetry onto a bounded worker thread.

| Workload | Earlier wall FPS, median | Final wall FPS, median | Wall throughput gain |
| --- | ---: | ---: | ---: |
| Polished intro | 22.93 | 63.77 | 2.781× |
| Indoor gameplay | 20.86 | 57.91 | 2.777× |

This is a frontend/transport gain, not another emulator-core optimization. Core
FPS was about 1.5% lower in the final build; its cause has not been isolated.
Both builds use the same exact emulation workload and accuracy settings.

**Accuracy:** all eight completed device runs matched the host video hash,
audio hash, stereo sample count, executed dots and final PC, with identical final
screenshots per workload. References also match the original desktop profiling
harnesses. The screenshots were inspected to confirm the intro and intended room.
Full default workspace checks passed: formatting, Clippy with warnings denied,
and 1596 passed / 0 failed / 41 ignored in both debug and release. Separate
transport tests pass in debug/release (3 each), and server tests pass (6).
Gambatte remains a separate opt-in suite and was not run in this pass.

The tester also reported intermittent top-screen artifacts during New Game and
initial-options screens on the console, not reproduced on desktop or Android.
This remains a deferred, unclassified issue; measured-window hash matches do not
cover all setup/warmup frames. See the [recorded observation](3DS_BENCHMARK.md#known-visual-observation-deferred)
for the evidence limits and follow-up plan.

### Managed 3DSX iteration acceptance (2026-11-10)

The development launcher now completes verified executable updates without FBI
installation between iterations. Three successive distinct payloads, an external
data/configuration change using the same executable, rollback to the previous
payload, and restoration of the latest payload all passed. Each run matched the
host signatures and returned to the stable launcher. See the
[workflow](3DS_BENCHMARK.md#verified-development-deployment-loop) and
[six-run evidence](performance-results/new-2ds-deployment-2026-11-10.json).

That session’s latest payload (`a3445c2abf1c-2590a9ee019e`) measured 74.17 core / 62.76 wall
FPS for intro and 66.88 core / 57.28 wall FPS indoors with native presentation.
Measured presentation cost was approximately 1.57 ms/frame for both. A separate
intro experiment with drawing disabled and telemetry reduced to every 5 seconds
measured 77.33 core / 73.90 wall FPS with the same executable and exact signatures.
That experiment changes two frontend settings and is not a playable-frontend
performance claim or an isolated estimate of either setting's benefit.

These are deployment acceptance samples, not repeated performance comparisons.
They must not be pooled with CIA samples. Core code and accuracy settings are
unchanged in that session; speaker playback and sustained pacing were left
for the follow-up below. The reported flicker remains unclassified. Final checks passed: 1596 tests with 41 ignored in each workspace
profile, five nested-harness tests per profile, twelve Python/IPC tests, and both
workspace/nested Clippy gates. The subsequent paced prototype uses this remote loop for frontend and core measurements.

## Remaining hardware validation

The [graphical frontend checkpoint](3DS_FRONTEND.md#graphical-frontend-checkpoint--2026-11-11)
adds the branded static hint, graphical menus, player settings/saves/captures and
267×240 full-height output. Build `a3445c2abf1c-efba476ac4d0` completed the scaled
12,600-frame route at 77.42 core / 59.73 presented FPS with all exact signatures,
frames and PCM preserved. It still had one intro audio underrun; the strict
acceptance controller rejected that run. The bottom card drew once. Full-height
copy/flush cost fell from 2.47 to 1.43 ms per outdoor frame across exploratory
samples; this is frontend work, not a new core speedup claim. See the
[retained evidence](performance-results/new-2ds-graphical-frontend-2026-11-11.json).
The final original-size comparison also retained exact output and reached
59.73 presented FPS, but recorded the same intro underrun. Native drawing cost
is back to 0.62 ms; the regression's cause is not isolated and should not be
attributed solely to enlarged rendering.

Device measurements now replace the original uncalibrated ARM/x86 instruction
budget. The older ARM library-only build and planning-factor tables are no longer
readiness gates. Use the linked executable and pinned SDK workflow in
[3DS_BENCHMARK.md](3DS_BENCHMARK.md), preserving source hashes and symbols.
The requested New-model speed/cache setting is not an independently measured CPU
clock. Original 3DS hardware is a separate, tighter target.

- Reduce interactive input latency while retaining uninterrupted exact audio.
- Eliminate the current frontend intro underrun around replay frame 3900 while
  retaining the eight-packet audio capacity; larger startup prefills did not fix it.
- Broaden deterministic gameplay to battles, scrolling, sprites/windows and
  active audio, including DMG as well as CGB.
- Investigate the recorded menu flicker separately; current passing hashes do
  not prove the physical display is artifact-free throughout setup.
- If CPU footprint remains a measured bottleneck, compare smaller decoder/layout
  variants on the same device, compiler and corpus. ARM11 has VFPv2, not NEON;
  x86 inlining wins need not transfer to its instruction cache.

Do not add host-only optimizations merely to improve a planning estimate. PGO
remains a possible later experiment and needs current target measurements.

## Experiment lessons and evidence

Forced MMU-read inlining regressed Polished by about 4% in exploratory runs
and lost most raster gains. Splitting PPU event processing into another
non-inlined function reduced capture-only gains. General window transactions
hurt background workloads until background/window paths were specialized.
Extra run-limit checks in the per-dot loop were not a reliable gain. Retain
these lessons, but profile the actual future revision before repeating them.

The durable evidence bundle in `docs/benchmarks/2026-11-09.json` records the
whole-branch comparison and final-pass measurements, inputs, signatures and
hashes. Build snapshots and raw profiles are reproducible using the workflow;
local copies under `/tmp/vibe-perf-next/`, `/tmp/vibe-perf-november/` and
`/tmp/vibe-pr-*` are temporary and may disappear. Git history retains the
superseded reports if a historical investigation needs them.

## New 2DS filter and idle-link lag fix (2026-11-12)

The reported regressions were reproduced on the physical console. An idle BGB
connection disabled CPU/peripheral batching, while software interpolation spent
most of the remaining frame budget in presentation. The retained renderer uses
fixed-size filter kernels, precomputed sampling maps, exact interpolation,
a per-column horizontal intermediate and packed framebuffer stores. Idle cable
batching ends at the instruction starting SC; active serial polling is retained.
Interactive play also stops computing two rolling video hashes that had no live
reference, reducing measured housekeeping from about 1.15 to 0.09 ms/frame.
Finite scripted accuracy runs retain all hashes and exact PCM accounting.

Payload `a3445c2abf1c-29db41ef799f`, New 2DS, full-height 267×240 presentation:

| Case | Before draw ms | After draw ms | Before presented FPS | After presented FPS | Underruns before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Nearest | 1.39 | 1.39 | 59.70 | 59.66 | 0 → 0 |
| Horizontal blur | 6.57 | 2.90 | 58.31 | 59.71 | 1 → 0 |
| Bilinear | 13.83 | 4.28 | 41.05 | 59.67 | 29 → 0 |
| Scanlines | 3.49 | 2.25 | 59.70 | 59.69 | 0 → 0 |
| LCD grid | 3.73 | 3.37 | 59.70 | 59.64 | 0 → 0 |
| Nearest + idle cable | 1.44 | 1.40 | 46.36 | 59.66 | 20 → 0 |

Each case presents at least 600 frames from a restored checkpoint. These are
short hardware acceptance samples, not repeated medians or all-game guarantees.
Both batches use the same ROM, effective AGB model, dimensions and audio setup;
the before/after checkpoints differ because the console continued overnight.
Within each batch every case reloads the same checkpoint. Do not infer a pure
core speedup from the between-build core averages. The before build is
`a3445c2abf1c-cb0e9e6effd3`.

The frozen scalar renderer matches every output pixel at GB/SGB sizes, both
scales and all five filters. Additional tests compare idle-link batches with
instruction stepping, prevent retroactive external clocks, and prove removing
live video hashing leaves machine snapshots, pixels and PCM unchanged. Required
workspace debug/release suites pass 1602 tests each (41 existing ignored);
separate 3DS suites pass 28 each, plus 24 Python/native tests. Formatting, strict
Clippy for both workspaces, and the real Horizon Clippy/build pass. Gambatte was
not run separately.

A long-running saved game exposed an independent validator bug: an envelope
trigger can legitimately reload nine ticks. The validator previously capped it
at eight. The test now covers save/load and exact continuation on DMG/MGB/CGB/AGB;
the original console state was recovered unchanged and backed up by SHA-256.

Rejected renderer variants remain out of the source: an eight-row tiled
intermediate and a separate cached output surface both increased measured draw
cost. Specializing the original per-column kernel was better. Bilinear still
had one underrun in an intermediate build; removing unnecessary live video
hashing provided the remaining margin without dropping frames or changing pixels.
See [the workflow](PERFORMANCE_WORKFLOW.md#3ds-filter-and-connected-idle-profiling)
for the controller and private checkpoint precautions.

A separate 1200-frame minimum check combined Bilinear with the connected idle
cable and sustained 59.70 presented FPS with zero underruns. The
[machine-readable evidence](performance-results/new-2ds-filter-link-performance-2026-11-12.json)
records the exact executable, per-case counters and validation results.

All four physical desktop-peer ↔ New 2DS transfer cases passed on the final
payload (both TCP/serial roles; normal and fast/double clocks). The final
12,600-frame full-height replay matched video `ded384f5085475a5`, completed-image
`b04baa56a50d8c6f`, audio `7fbeb2496cc8ec45`, 2,893,139 measured stereo samples,
252,806,400 measured dots and PC `0db0`. It presented every frame at 59.7343 FPS
and submitted/played all 10,125,988 stereo samples. **Strict replay acceptance
still fails:** one previously known intro underrun first appeared between frames
3894 and 3951. That finite-run issue is separate from the now-clean live
filter/link samples and has not been hidden by changing the acceptance gate.

## Real-game link-trade diagnosis (2026-11-12)

**Real-game trading still fails on that payload.** The idle-link and four short
authored transfer passes above did not cover a game that keeps external serial
armed while waiting or exchanges a sustained stream under game timeouts.

The tester's checked save was copied from the New 2DS to a headless desktop peer
using the shared core/link `Driver`, with the identical SHA-256-verified Polished
Crystal development ROM `6530424b`. Both TCP directions reproduced the slowdown.
Both games reached the save prompt; continuing through it reproduced the game's
"Too much time has elapsed" error while the TCP connection remained open.
These were library-peer tests, not a desktop UI acceptance run. The desktop
negotiated internal serial clock and the 2DS external clock in both TCP directions.

| Device state | Mean core ms/frame | Core FPS | Wall FPS | New audio underruns |
| --- | ---: | ---: | ---: | ---: |
| Original checkpoint, no connection | 14.21 | 70.35 | 59.91 | 0 |
| External wait, 2DS TCP client | 66.37 | 15.07 | 14.52 | 38 |
| External wait, 2DS TCP host | 66.26 | 15.09 | 14.52 | 40 |
| External wait after removing network driver | 85.25 | 11.73 | 11.37 | 16 |

Connected windows cover about 25 seconds; disconnected controls cover about
13 seconds. These are diagnostic samples, not statistical medians. Core timings
use frame/time counter deltas; wall FPS uses the matching telemetry report times.
All use CGB Rev E, FullHeight and Scanlines. The ordinary-play control restores
the original scene; the network-removed control retains the failed dialogue and
armed `SC=0xfc`. Restoring the original checkpoint returns `SC=0x7c` and normal
speed. No build/test jobs ran during these measurements.

The main bottleneck is the armed serial scheduling path. `transfer_active()`
disables HALT batching, and the CPU runner exits at each instruction while a
transfer remains armed. The network driver also publishes/checks clock state on
each return. At double speed a halted step is only two dots, potentially 35,112
runner calls per nominal frame while no external edge has arrived. Without the
network driver, the runner still stops on the armed transfer and repeatedly
starts/ends peripheral batches; this explains why disconnecting does not recover
speed. The sampled PC `0db5` is in the matching ROM's `DelayFrameHalt` wait.
This is core scheduling work, not a display-filter or bottom-screen redraw cost.

There is a second link-timing problem to address. Successful traced byte replies
had 133–134 ms median latency (159–175 ms p95 across the two complete attempts).
Those intervals include LAN/SDK/worker scheduling and a local tracing proxy;
they are not pure wire RTT. An independent eight-packet ICMP check averaged
13.24 ms, but does not isolate the TCP delay. The faster desktop continues
advancing emulated time while replies are outstanding, and the game's timeout
expires. TCP_NODELAY is already requested. The precise source of the additional
TCP/worker latency has not yet been isolated; do not claim that scheduler
optimization alone fixes trading.

The next implementation pass should distinguish an externally armed wait from
clock edges that actually need instruction-level observation, preserve all
serial/IRQ deadlines, and coordinate peer virtual time while data is unavailable.
Add prolonged external-wait and sustained-stream regression workloads, then
repeat this real-game test through a completed trade in both TCP directions.
Do not clear SC, skip serial clocks, or relax game timeouts to mask the failure.

No production emulation changes were made during this diagnosis. The original
checkpoint/cycle count, model, settings and battery data were restored and the
game resumed. Raw states, screenshots and packet logs remain private under
`target/`. See the [aggregated evidence](performance-results/new-2ds-trade-diagnosis-2026-11-12.json)
and [reproduction workflow](PERFORMANCE_WORKFLOW.md#real-game-trade-reproduction).
The added desktop reproduction example passes formatting and strict workspace
Clippy; full workspace debug/release each pass 1602 tests (41 ignored), and all
24 Python/native tests pass. The deployed 3DS binary is unchanged; Gambatte was
not run separately. Passing these checks does not resolve the reproduced trade
failure.

### Serial scheduling fix under validation

The follow-up has implemented external-wait batching, nonblocking transport
waits that preserve guest time, and timestamp-paced external transfers. The
first batching-only hardware candidate recovered an external wait from roughly
15 core FPS to roughly 81 core FPS (about 60 wall FPS with no new audio underruns
in its sampled window). That candidate reached the trade animation but stalled;
this is **not a successful-trade result**. Raising the Horizon worker priority
reduced the sampled byte-response median from about 31 ms to about 5 ms, but a
later 532 ms reply still exposed a guest timeout/protocol phase mismatch.

Holding master guest time alone got the desktop into the room while the 3DS
remained at "Please wait" with TCP connected. The next correction therefore
uses the peer's BGB clock reports to preserve transfer spacing. Host tests cover
clock wraparound, delayed byte scheduling, divider phase, partial-frame audio
and input, and sustained bidirectional TCP exchanges. Real-console acceptance
of this timestamp candidate remains pending; short byte tests and room entry
cannot substitute for a completed trade in both directions. See the
[follow-up resume instructions](PERFORMANCE_WORKFLOW.md#serial-scheduling-follow-up-in-progress-2026-11-12).

The later Mew animation stall was also reproduced with two desktop peers. Its
matched source and decompressed guest script show a nonterminating repeat loop
in this dev ROM's Mew idle animation; see the
[script analysis](PERFORMANCE_WORKFLOW.md#dev-rom-mew-animation-trap). Earlier
Mew animation stalls must therefore be distinguished from the independently
reproduced cable lag and initial protocol timeouts. Acceptance testing now uses
Mewtwo and Typhlosion without altering the ROM.

Archived host validation for build `a3445c2abf1c-2b8abb1607db`: full workspace
debug/release each pass 1,609 tests
(41 ignored); strict workspace Clippy passes. The separate 3DS workspace passes
30 tests in both profiles and host/Horizon strict Clippy. All 24 Python/native
harness tests pass. Explicit Gambatte serial coverage, including ignored cases,
passes 45/46 with the same documented DMG interrupt-boundary failure. These
checks do not establish hardware trade acceptance.

Progress was paused before final hardware acceptance. One complete trade was
verified on the earlier timestamp candidate with the 2DS as TCP client; the
latest bit-deadline candidate still needs completed trades in both directions.
Its settled party-menu measurement remains about 44.5 wall FPS with audio
underruns. See the [paused checkpoint](PERFORMANCE_WORKFLOW.md#paused-progress-checkpoint-2026-12-01)
for exact build/evidence references and remaining work. This is a work-in-progress
checkpoint, not a claim that link performance or desktop GUI interoperability
is fully resolved.
