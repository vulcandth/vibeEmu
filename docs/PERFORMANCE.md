# Core performance and New 3DS readiness

The [benchmark workflow](PERFORMANCE_WORKFLOW.md) describes the ROMs,
gameplay inputs, build settings and signature checks. These measurements
cover the core on Linux x86-64. **Console speed is unverified.**
For the Windows player, frame counter and input measurements, see
[desktop playback](screenshots/#measure-desktop-playback).

## Disconnected serial waits on TAS replays

When a game starts an externally clocked transfer without a cable,
the byte can remain pending for thousands of frames. During standalone
playback, `GameBoy::run_unlinked` skips repeated stops for the waiting byte.
It supplies no clocks and rechecks the transfer on each SB or SC write.
Hosts that supply clocks retain the existing run APIs.

We compared `ecee9df` with `f101910` on Linux x86-64 (Core i7-4790,
rustc 1.100.1, optimization level 3, thin LTO, one codegen unit, 48 kHz stereo).
Stop counts cover full replays where both builds were instrumented.
Times cover **5,000 inputs per route** starting at the first external wait,
or at input 10,001 on the three comparison routes without serial stops.
Each pair loaded the same
baseline checkpoint. We alternated build order over three pairs on one
logical CPU and report median thread CPU seconds in the emulation loop.
The [raw results](benchmarks/2026-12-22-serial.json) include input hashes,
output signatures and individual timings.

| TAS | Serial stops before → after | Input range | Before | After | Speed ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| Yellow · short | 98,125,475 → 75 | 29,517–34,516 | 10.167 s | 1.968 s | 5.17× |
| Yellow · glitchless | 3,360,116,596 → 225 | 72,492–77,491 | 9.391 s | 1.801 s | 5.21× |
| Blue | 3,241,738,333 → 141 | 67,237–72,236 | 10.500 s | 2.161 s | 4.86× |
| Crystal | — | 10,001–15,000 | 2.453 s | 2.423 s | 1.01× |
| Wario Land 3 | — | 10,001–15,000 | 2.400 s | 2.401 s | 1.00× |
| Silver | — | 10,001–15,000 | 2.489 s | 2.504 s | 0.99× |

Across 12 routes and four control runs, all 2,953,377 input intervals
matched the baseline for elapsed dots, frame count, LCD checksum, PC
and stereo sample count. Final PCM checksums matched on all 16 runs.
The three affected routes also matched the pending external clock flag
and cumulative PCM checksum after every input. The other 13 replays
had no serial stops on the candidate. Median CPU time fell by 1.2% in
Crystal and rose by 0.6% in Silver and less than 0.1% in Wario Land 3.
These timings apply only to the measured sections on this host.

On the short Yellow route, 11 of 17 save-state pairs differed in deferred
APU timing fields. After loading both states into the baseline, outputs
agreed and the serialized states became byte-identical within 32 steps.
The scheduling flag is excluded from save states.

## December 2026 release preparation

We built both the merge of #478 (`2cc66c0`) and the dependency-free core
(`2188e0e`) with rustc 1.100.1 on an Intel Core i7-4790. Both used optimization
level 3, thin LTO and one codegen unit. The [raw results](benchmarks/2026-12-19-rust-1.100.1.json)
include compiler, ROM, binary and lockfile identities, frame counts and
output signatures. The candidate no longer links third-party crates.

Each time is the median of seven runs in seconds. We alternated which
build ran first. Ratios above 1 mean the candidate ran faster.

| Workload | #478 | Candidate | Speed ratio |
| --- | ---: | ---: | ---: |
| Polished Crystal intro | 3.210 | 0.770 | 4.170× |
| Polished Crystal intro, audio output off | 3.078 | 0.587 | 5.248× |
| dmg-acid2 | 0.304 | 0.313 | 0.974× |
| Blargg CPU instructions | 0.799 | 0.337 | 2.370× |
| cgb-acid2 | 0.151 | 0.145 | 1.041× |
| Blargg CGB sound 12-wave | 0.162 | 0.156 | 1.040× |
| cgb-acid-hell | 0.949 | 0.777 | 1.221× |
| Synthetic window writes | 0.898 | 0.708 | 1.269× |
| Polished Crystal indoor movement | 6.553 | 1.815 | 3.611× |

The geometric mean of the first seven ratios was **1.822×**. The last row
measures 3,600 frames of movement in one room after 6,600 frames of setup.
Other scenes can have a different mix of CPU, audio and graphics work.

### Longer runs

The 600-frame dmg-acid2 trial took 2.7% longer. We repeated it and two
other short workloads over 6,000 frames with 120 warmup frames and eleven
pairs each. The small dmg-acid2 difference changed direction.

| Workload | #478 (s) | Candidate (s) | Speed ratio | Candidate faster in |
| --- | ---: | ---: | ---: | ---: |
| dmg-acid2 | 3.149 | 3.094 | 1.018× | 8 of 11 |
| cgb-acid2 | 1.555 | 1.470 | 1.058× | 10 of 11 |
| Blargg CGB sound 12-wave | 1.728 | 1.612 | 1.072× | 10 of 11 |

All 192 timed runs across the two tables matched their corresponding
baseline in model, dot count, video hash, audio hash, stereo sample count
and final PC. The host denied access to performance counters. These ratios
use elapsed emulation time.

### What changed

- After a CGB speed switch, STOP leaves the audio clock one dot short.
  The first machine cycle still handles that adjustment. Once the clock
  settles, an even number of dots produces the same number of 2 MHz ticks
  at either phase. Batching can resume without changing the phase.
- During mid-scanline writes, the CGB renderer reuses the tile address
  sample of LCDC for window and sprite output. The monochrome fetcher
  samples the two enable bits together and retains a separate output gate.
  The renderer reads scroll history only where the fetcher uses it.

For the audio change we compared the scheduler with single machine cycles
through the speed switch, sample boundaries and divider wrap. For the
renderer change a local comparison replayed 61,440 scanlines on both
implementations across 15 hardware profiles. The tests compared pixels,
VRAM reads, LCD clocks, sprite data, priority, window state and latches.
The committed regression tests cover the speed-switch phase and the
pixel where a midline sprite-enable write takes effect.

The sprite scanner also reads each pair of OAM fields together and skips
sorting when the visible sprites already have the required priority order.

Earlier runs used rustc 1.98.1 on both sides. Against the same baseline
commit, the [first two changes](benchmarks/2026-12-19.json) averaged
1.794× and the [repeat at `ad60d92`](benchmarks/2026-12-19-coverage.json)
averaged 1.770× on the same seven workloads. Compare builds within a
single report to keep the compiler fixed.

## Earlier scheduling work

The remaining scheduling results and New 3DS estimates describe the
November 2026 checkpoint `1fab122`. The audio queue has its own baseline.

- CPU execution shares safe device deadlines across ordinary instructions.
  Observable bus accesses flush queued work. Fresh PPU deadlines can be
  established after an access only when no dots remain queued. Timer, IRQ,
  serial, DMA, STOP/HALT and frame boundaries retain their original ordering.
- PPU work advances through proven intervals, with timed CGB background and
  window tile transactions. Stable OBJ-size captures avoid repeated work.
  That revision compared DMG/CGB quirks, pending writes, fetch timestamps
  and raster effects against the original paths in tests.
- Timer/RTC and audio updates share scheduling intervals. Exact sample timing,
  floating-point filter recurrence, stereo output and PCM rounding are
  preserved. Filters skip arithmetic only at an exact settled fixed point.
- Ordinary ROM/WRAM/HRAM reads use a smaller dispatcher. DMA, boot overlays,
  bus latches, watchpoints and side-effectful reads retain their behavior.
- CPU hot paths are inlined into the bounded runner while boundary handling
  stays separate. This helps desktop measurements but expands ARM code size.
- Filesystem slot storage is behind the default-enabled
  `state-store` feature. The complete core and buffer save/load APIs remain
  available with `--no-default-features`, allowing the ARM core to compile.

No reduced-accuracy mode, frame skipping, lower sample rate or save-schema
change is introduced. Transient caches and queues are flushed/reconstructed
at observations and save boundaries. Platform-specific frontend work remains
outside the core.

## Audio queue throughput and callback latency

Issue #448 replaced the core's manually initialized ring with preallocated
32-bit atomic stereo frames. Each endpoint owns its cursor and refreshes its
cached peer cursor at the full or empty boundary. The shared cursors occupy
separate cache lines. Push and pop each take bounded work.

| Queue on Linux x86-64 | Transfer (million stereo frames/s) | 256-frame drain p50 | 256-frame drain p99 |
| --- | ---: | ---: | ---: |
| Baseline `a3445c2` | 67.36 | 3.452 µs | 6.985 µs |
| Safe queue | 187.05 | 0.686 µs | 1.435 µs |

The table gives the median of seven alternating baseline/candidate runs on an
i7-4790, with the process restricted to two physical cores (Linux CPUs 1,2).
Both binaries used the same queue benchmark, rustc 1.98.1, optimization level
3, thin LTO, and one codegen unit. One thread pushes 8,388,608 frames through
a 2,048-frame ring. A second thread waits for each 256-frame batch, then
times the drain into a preallocated output buffer. Throughput includes the
waits. The percentiles measure the queue portion of a ready callback on a
saturated producer. Device latency and underruns require frontend measurements.

To reproduce, use the same
[`profile_audio_queue.rs`](../crates/vibe-emu-core/examples/profile_audio_queue.rs)
in both checkouts (copy it into the baseline's core examples directory), then
build and run in each checkout.

```sh
cargo build --release -p vibe-emu-core --example profile_audio_queue
taskset -c 1,2 target/release/examples/profile_audio_queue
```

The queue uses 32-bit frame atomics and pointer-width index atomics on
`armv6k-nintendo-3ds`. The target build uses the no-default-features recipe
under [Hardware validation](#hardware-validation). A smoke executable that
pushes and pops frames also linked against devkitARM and libctru as an ARM
EABI5 ELF. Callback service time and underruns during playback still require
a physical console.

## November comparison against main

Direct measurement: fetched `origin/main` at `b7938e4` → core checkpoint
`1fab122`. Same host/compiler/build and workload policy as the final-pass
table below. Seven alternating pairs per case; all 112 timing signatures and
16 counter signatures match. The original seven-case geometric mean is
**1.757× throughput (75.7% faster)**. Synthetic window is excluded
from that mean. These are measured endpoints, not multiplied pass gains.

| Workload | Main baseline | Candidate | Speedup |
| --- | ---: | ---: | ---: |
| polished | 1.115590 s | 0.850798 s | 1.311× |
| silent | 0.876660 s | 0.661750 s | 1.325× |
| dmg | 0.562251 s | 0.295610 s | 1.902× |
| cpu | 0.577203 s | 0.304413 s | 1.896× |
| cgb | 0.190942 s | 0.119232 s | 1.601× |
| wave | 0.280939 s | 0.137335 s | 2.046× |
| hell | 0.775748 s | 0.307569 s | 2.522× |
| window | 0.907769 s | 0.314455 s | 2.887× |

No case in this whole-branch comparison regresses. The final-pass table below
keeps its smaller local regression visible. Timings are core-only Linux
measurements; hardware and frontend validation remain separate.

## Final scheduling pass

Direct comparison: `885cf94` → `1fab122`. Linux x86-64 Intel Core i7-4790,
Rust 1.98.1, opt-level 3, thin LTO, one codegen unit, same pinned dependencies,
no native-CPU flags or PGO. Seven alternating pairs per workload, no concurrent
builds/tests. Polished uses 1800 measured / 300 warmup frames; the remaining
cases use 600/120. Audio is 48 kHz except silent. Values are medians.

| Workload | Baseline | Candidate | Speedup | Fewer instructions | Remaining 3DS factor |
| --- | ---: | ---: | ---: | ---: | ---: |
| polished | 0.875429 s | 0.803402 s | 1.090× | 1.50% | 0.93× |
| silent | 0.668755 s | 0.640859 s | 1.044× | 1.93% | 0.72× |
| dmg | 0.302191 s | 0.300274 s | 1.006× | -1.51% | 0.97× |
| cpu | 0.343741 s | 0.297084 s | 1.157× | 11.28% | 0.97× |
| cgb | 0.110430 s | 0.113214 s | 0.975× | -2.96% | 0.44× |
| wave | 0.163904 s | 0.134016 s | 1.223× | 13.24% | 0.53× |
| hell | 0.348214 s | 0.308221 s | 1.130× | 11.88% | 1.05× |
| window | 0.361725 s | 0.315888 s | 1.145× | 15.25% | 1.07× |

Original seven-case geometric-mean throughput improves **8.63%**; synthetic
window is excluded. CGB acid2 takes 2.52% longer and executes 2.96% more
instructions. DMG acid2 executes 1.51% more instructions with almost unchanged
elapsed time. All 112 timing outputs and 16 counter outputs have exact matching
model, dots, video/audio hashes, sample counts and final PCs.

The November process instruction counts for 600 measured + 120 warmup frames,
in table order, are 3,217,118,667 / 2,495,014,712 / 3,357,366,511 /
3,358,328,530 / 1,518,226,364 / 1,842,526,360 / 3,609,467,049 /
3,685,434,508. These include startup, warmup, hashing and draining, unlike the
elapsed core-only timing region. Never multiply separate pass medians to
claim a cumulative speedup.

## Gameplay evidence

The Polished Crystal 3.2.3 indoor movement sequence is screenshot-verified and
now preserved as `examples/profile_polished_room.rs` in the core crate. The
[workflow](PERFORMANCE_WORKFLOW.md#repeatable-indoor-gameplay) records the ROM
hash, exact inputs and reproduction commands. Use 6600 setup frames and 3600
measured frames, with screenshots disabled during timing.

Seven alternating pairs, `885cf94` → `1fab122`: **2.039695 s → 1.979765 s
(1.030×)**, with all 14 signatures matching. Matched long-run minus prefix
counters cover 3599 frames: 18,464,861,676 → 17,633,204,397 instructions
(4.50% fewer), about 0.2926 billion instructions per emulated second.
Both long-run and prefix signatures match. This is one indoor scene, not
battle, outdoor, sprite-heavy or general gameplay coverage.

## Accuracy and validation

At core checkpoint `1fab122` and again after preserving the gameplay harness:

- `cargo fmt --all` and strict workspace/all-target Clippy pass.
- `cargo test` and `cargo test --release` each report **1593 passed, 0 failed,
  41 existing ignored**, including one nested tuning subprocess test.
- The all-features core check and minimal-feature library/buffer tests pass;
  the latter report 150 aggregate passes at the core checkpoint.
- The actual core builds to an ARMv6K library and assembly with filesystem
  storage disabled. No console executable has been linked or run.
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

Windows behavior is checked by PR CI; the recorded speed measurements are
Linux-only. Exact benchmark signatures strengthen regression evidence but do
not establish exhaustive hardware accuracy.

## Hardware validation

The planning model is:

```text
remaining speedup = host instructions per emulated second
                  * assumed ARM/x86 instruction ratio
                  * assumed ARM cycles per instruction
                  / (target clock * core CPU budget)
```

Using 1.5 instructions per x86 instruction, 1.5 CPI, and 80% of one 804 MHz
core, the provisional near-speed gate is **at most 1.1×**. All eight host
cases met it at `1fab122`. Raster stress was about **1.05×**, synthetic window **1.07×**,
and indoor gameplay **1.02×**. Below 1 means headroom only under these
assumptions. Instruction expansion and CPI are uncalibrated; these estimates
are neither confidence bounds nor measured console speeds. The original 3DS
is a different, substantially tighter target.

The ARM library build used Rust nightly 1.100.0 (`feaadeeac`, LLVM 23.1.1):

```bash
cargo +nightly rustc --offline --locked -p vibe-emu-core --lib --release \
  --no-default-features --target armv6k-nintendo-3ds \
  -Z build-std=std,panic_abort --target-dir target/arm-audit -- --emit=asm
```

Install matching nightly `rust-src` for `build-std`; omit `--offline` when
first obtaining dependencies. See the official [Rust target setup](https://doc.rust-lang.org/rustc/platform-support/armv6k-nintendo-3ds.html)
for devkitARM/linking requirements. This checks code generation, not SDK
installation, a linked homebrew application, or a device run.

Inlining expanded the bounded runner from 263 to 8221 static ARM instruction
sites and single-step from 5264 to 6937; the new boundary helper has 131.
These are static sites, not dynamic counts. The larger footprint can hurt
ARM11 instruction-cache behavior even when x86 gets faster. The target uses
VFPv2 rather than NEON; inspect software division, barriers, 64-bit arithmetic,
spills and cache footprint. The [ARM11 timing reference](https://documentation-service.arm.com/static/5e8e1cd9fd977155116a4a7a)
explains why equal instruction counts do not imply equal execution costs.

When hardware is available:

1. Build/link a minimal benchmark application using the portable core; request
   New 3DS speed/cache mode through [osSetSpeedupEnable](https://github.com/devkitPro/libctru/blob/master/libctru/source/os.c).
2. Verify deterministic outputs against the host before assessing performance.
3. Compare the current expanded CPU layout with the smaller pre-layout decoder
   on the same device, compiler and workload. Measure actual frame deadlines.
4. Include frontend presentation, audio backend and OS costs. Keep exact audio
   enabled and test sustained operation, rather than only average core speed.
5. Broaden deterministic gameplay to battles, scrolling, sprites/windows and
   active audio, and include DMG as well as CGB.
6. Update this report with measured console results before claiming readiness.

Do not add more host-only optimizations merely to strengthen an uncalibrated
prediction. PGO remains a possible later release experiment; older PGO numbers
are obsolete for this core and must be remeasured using the current Cargo
harness and target toolchain.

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
