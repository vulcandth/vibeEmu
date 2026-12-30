# Performance workflow and resume guide

Read [the current results](PERFORMANCE.md) first. Use this workflow to
check host regressions after timing changes. Validating the New 3DS budget
requires a separate run on a physical New Nintendo 3DS or 2DS.

## Start from a known state

1. Read `AGENTS.md`, `README.md`, the affected core modules and their tests.
   The core lives in `crates/vibe-emu-core/src/`; frontend code stays separate.
2. Inspect `git status`, fetch origin, and compare the working branch with
   `origin/main`. Preserve unrelated edits. Record the full baseline and
   candidate commit IDs and any uncommitted diff. Use a `codex/` branch for
   new work, or continue an explicitly assigned branch.
3. Run the existing accuracy tests before diagnosing a performance regression.
   ROM bundles download on the first integration test run; preserve them.
   Boot fixtures try the pinned mirror first, then the original host.
   The harness verifies the published SHA-256 hashes on both downloads
   and cache hits. If a download host fails,
   confirm the source and byte identity before changing URLs. Exercise the
   affected tests from a backed-up empty fixture cache; a warm local cache
   can conceal CI download failures. Never substitute different boot code.
   See [BUILD.md](../BUILD.md) for Linux dependencies and other host setup.
4. Pick one measured bottleneck. Make an isolated experiment, compare it with
   the same baseline, and retain it only after checking accuracy and the full
   workload mix. Keep rejected variants out of the final source.

Do not infer that a process stopped because a polling request timed out. Poll
its existing handle or inspect its authoritative status/log; restart only if
it actually ended. Keep builds/tests out of wall-clock benchmark sessions.

## Measure desktop playback

Use the same display, power mode and release compiler for both builds.
[Cloudrise](../examples/cloudrise/) is included in the checkout. Keep
the ROM, model and audio settings the same across runs.

```sh
cargo run --locked --release -p vibe-emu-core --example profile_core -- examples/cloudrise/Cloudrise.gb 3600 300 audio
cargo test --locked --release -p vibe-emu-ui --bin vibe-emu-ui visual_tests::render::playback_throughput -- --ignored --exact --nocapture --test-threads=1
cargo run --locked --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
```

1. The core run warms up for 300 frames, then processes 3,600 frames
   with audio. Compare the final PC, dots, video and audio hashes and
   sample count before interpreting throughput.
2. The ignored test drives the desktop worker with the usual game keys
   and polls at 60 Hz. It warms up for 60 polls, then times 180. Compare
   completed frames per second, polls that received a fresh picture per
   second and the 95th percentile of CPU time for a UI pass. It exercises
   Play at normal speed, 10× and Unlimited. A second Unlimited case enables
   every exception before reset and repeats the same warmup, including
   tracking uninitialized RAM. The Develop cases use Unlimited with Memory,
   an idle Profiler or the live Event Viewer. The test excludes
   platform input, audio devices, GPU execution and display sync. For just
   texture preparation and layout, see the
   [rendering test](screenshots/#measure-play-frame-preparation).
3. In the window, set Fast-forward to 1,000% in **Settings → General**.
   Hold Space, check the FPS counter, release Space and check that sound
   returns. Repeat with **Unlimited**, then switch to **Develop**.
   Watch the game and CPU values change while the listing stays in
   place. Check the detached debugger and live Event Viewer separately.
   Drag each window during play. Record the GPU, backend, refresh rate,
   focus state and controller settings along with any visible hitches.

Allow the FPS counter to settle after a speed change. A 10× CGB game
processes about 597 frames per second even on a 60 Hz display. The UI
can present just the latest picture and still count all ten frames
between redraws. For comparisons, alternate which build goes first
and keep the machine free of other builds and tests.

To run only the two Unlimited Play cases with your own ROM, set
`VIBE_PERF_PLAYER_ROM` to the ROM path before running the ignored test.
The test uses the CGB model, a temporary profile and cartridge bytes with
no battery file. It supplies no game input. A ROM that triggers a break
cannot complete the all-exceptions case. Unset the variable for Cloudrise
and the full desktop comparison.

### Check playback when another window has focus

Run this separately from throughput tests. Use two visible, non-overlapping
windows. Leave **Settings → General → Pause when switching to another app**
off, enable audio and set normal speed to 100%. Use the same ROM, model,
scene and output device in both builds.

1. Play for 30 seconds with the game focused. Click the other window, wait
   30 seconds, then return to the game. Record FPS, visible stutter and
   sound dropouts separately for each interval.
2. Repeat with the workload that exposed the problem. Record CPU load and
   alternate the order of the builds. Keep the emulator at its default
   process priority. A headless core benchmark cannot measure these stalls.
3. Turn on **Pause when switching to another app** and repeat. The game
   should pause and resume. Pause manually and switch windows again. The
   game should stay paused.

On Windows, the following tests check the priority changes without
requiring a sound device or a particular frame rate.

```sh
cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui playback_priority
```

## Build comparable binaries

Use Python 3.12+ and the same Rust compiler for both builds. Commands below
run from the repository root. Replace `BASELINE_COMMIT` with the recorded
commit; omit `--revision` to snapshot the current working tree.

```bash
python3 scripts/build_profile_revision.py --revision BASELINE_COMMIT \
  --output target/perf/baseline
python3 scripts/build_profile_revision.py --output target/perf/candidate
```

Each command prints an absolute binary path in a unique `run-*` directory.
The builder uses a minimal Cargo workspace, optimization level 3, thin LTO
and one codegen unit. It uses the **current checkout's harness for both
revisions**, adapting old CPU APIs to
single stepping if necessary. `--offline` is available once dependencies are
cached. `--prepare-only` creates the snapshot without compiling it.

Preserve `revision.txt`, `source-files.sha256`, `compiler.txt`, `cargo.txt`,
`build-environment.json`, `build-command.json`, `cargo-metadata.json`, source
snapshots, resolved lockfiles, build logs and binaries. Verify source equality
with the revisions being claimed and hash the ROMs and binaries. Require
matching compiler and build settings. Compare resolved lockfiles and record
any intended dependency changes, such as removing the last library dependencies.
Unexpected dependency resolution is an error.
Native-CPU flags, PGO and other compiler overrides need separate comparisons.
If replacing snapshot files manually, update their timestamps so Cargo cannot
reuse stale objects. Prefer a new snapshot over hand-editing one.

## Fixed benchmark corpus

```bash
python3 scripts/benchmark_suite.py /absolute/baseline/profile_core \
  /absolute/candidate/profile_core \
  --polished-rom /path/to/polishedcrystal-debug-3.2.3.gbc \
  --output target/perf/comparison --runs 7 --counters
```

The output directory must be new. The script validates inputs, generates the
synthetic ROM, runs every case serially, and saves raw logs and SHA-256 hashes.
On Linux, `--counters` requires `perf` access. On Windows, it records
`process_cycles` on each run with
[`QueryProcessCycleTime`](https://learn.microsoft.com/en-us/windows/win32/api/realtimeapiset/nf-realtimeapiset-queryprocesscycletime).
For an individual ROM on Windows, pass `--process-cycles` to
`benchmark_core.py`. Compare these counts on the same machine. They
include startup, warmup, hashing and audio drain. Use the harness's
`seconds` field for throughput. Omit the counter option on other hosts.

| Case | ROM beneath `crates/vibe-emu-core/test_roms/` | Measured / warmup |
| --- | --- | ---: |
| polished | User-supplied Polished Crystal 3.2.3 | 1800 / 300 |
| silent | Same ROM, audio output disabled | 1800 / 300 |
| dmg | `dmg-acid2/dmg-acid2.gb` | 600 / 120 |
| cpu | `blargg/cpu_instrs/cpu_instrs.gb` | 600 / 120 |
| cgb | `cgb-acid2/cgb-acid2.gbc` | 600 / 120 |
| wave | `blargg/cgb_sound/rom_singles/12-wave.gb` | 600 / 120 |
| hell | `cgb-acid-hell/cgb-acid-hell.gbc` | 600 / 120 |
| window | Generated by `scripts/generate_window_benchmark.py` | 600 / 120 |

The Polished ROM used here has SHA-256
`a8dc269c102152be2bd5eb42cf0f5d13fd8d10dadf6fadd88df802caf26e9c42`.
Supply your own copy; it is not distributed with this benchmark tooling.

The shared harness loads bytes without battery saves or wall-clock RTC,
selects DMG/CGB from the header, advances fixed 70,224-dot budgets and carries
instruction overshoot forward. It generates/drains 48 kHz stereo unless
explicitly silent. Timed regions exclude hashing/draining and warmup.
Comparisons alternate AB/BA order and reject any difference in model, frame
budget, dot count, video hash, audio hash, sample count or final PC.

Report medians, not best runs. The original-corpus aggregate is the geometric
mean of seven baseline/candidate median ratios; **exclude synthetic window**.
Keep regressions visible. Measure a whole-branch comparison directly; never
multiply speedups from separately timed passes. Linux results do not prove
Windows performance, and an intro/test-ROM corpus is not general gameplay.

## Repeatable indoor gameplay

The previously temporary harness is now
[`profile_polished_room.rs`](../crates/vibe-emu-core/examples/profile_polished_room.rs).
Build both revisions with the same workload option:

```bash
python3 scripts/build_profile_revision.py --revision BASELINE_COMMIT \
  --workload polished-room --output target/perf/room-baseline
python3 scripts/build_profile_revision.py --workload polished-room \
  --output target/perf/room-candidate
python3 scripts/benchmark_core.py /absolute/room-baseline/profile_core \
  /absolute/room-candidate/profile_core /path/to/polishedcrystal-debug-3.2.3.gbc \
  --frames 3600 --warmup 6600 --runs 7
```

The printed binaries retain the name `profile_core` even for this workload.
The default input sequence uses Polished Crystal 3.2.3 and starts at frame 0.

- Before frame 3000: Start for two frames every 120 frames.
- Frames 3000–5999: Start for two frames every 600 frames; otherwise A for
  two frames every 30 frames.
- Frames 6000–6005: Start to close the menu; neutral until frame 6120.
- From frame 6120: right, down, left, up, each held for 90 frames, repeating.

For Polished Crystal 3.3.0, set `VIBE_PERF_ROOM_VERSION=3.3.0` when you
**run** the binaries. The dialogue inputs continue through frame 6299.
Start closes the menu on frames 6300–6305. Movement begins at frame 6420.
Use `--warmup 6900` to allow the same 480 movement frames before timing.

This sequence was screenshot-verified to move around one indoor room. It is
ROM-specific; after changing the ROM or setup, verify that it still reaches
movement rather than timing a menu. Set `VIBE_PERF_SCREENSHOTS` to an existing
directory to write PPM frames every 1200 frames during a verification run.
**Unset it for timing.** Screenshot I/O is not a performance workload.

For gameplay instruction estimates, count a 3600-frame run and a 1-frame run,
both with 6600 warmup frames, then subtract. This cancels most setup cost;
divide the difference by `3599 * 70224 / 4194304` emulated seconds. Compare
both long-run and prefix signatures across revisions. This still includes
hashing/draining and is not an exact core-only counter measurement.

## Debugger exceptions

Pass the same list of [exception names](../crates/vibe-emu-core/src/watchpoints/exceptions.rs)
to both builds. The harness installs the rules before the first instruction.
It fails on a hit or CPU fault, including during warmup. Inspect a hit before
comparing timings. Omit `--exceptions` for the control builds.

```bash
checks=(SourceBreakpoint HaltBug InvalidOpcode EchoRam UninitializedRam
        LockedRam BlockedOam OamDmaConflict BlockedVram LcdOffOutsideVBlank SgbPacket)
python3 scripts/build_profile_revision.py --revision BASELINE_COMMIT \
  --output target/perf/checked-before --exceptions "${checks[@]}"
python3 scripts/build_profile_revision.py --revision CANDIDATE_COMMIT \
  --output target/perf/checked-after --exceptions "${checks[@]}"
python3 scripts/benchmark_core.py /absolute/checked-before/profile_core \
  /absolute/checked-after/profile_core /path/to/polishedcrystal-3.3.0.gbc \
  --runs 7 --frames 1800 --warmup 300
```

For all 13 rules, append `MapperWrite OamIncDec` to both lists. For a
CPU-only comparison, use `--exceptions InvalidOpcode`. To measure movement,
build both binaries with `--workload polished-room` and follow the version
and warmup instructions above. Compare signatures across rule sets for the
same scene as well as across revisions. Tests in
[`exceptions.rs`](../crates/vibe-emu-core/tests/public_api/exceptions.rs)
and [`clock_batch.rs`](../crates/vibe-emu-core/tests/integration/clock_batch.rs)
cover the stops themselves.

## Profile, change, and prove equivalence

On Linux, a typical sample run is:

```bash
perf record -e cycles:u -F 999 -o target/perf/cycles.data -- \
  /absolute/candidate/profile_core /path/to/rom.gbc 12000 300 audio
perf report --stdio -i target/perf/cycles.data
perf stat -e instructions:u,cycles:u -x, -o target/perf/counters.csv -- \
  /absolute/candidate/profile_core /path/to/rom.gbc 600 120 audio
```

Inspect lost samples and separate exclusive from inclusive costs. Normal
counter runs cover the entire process, including startup/warmup/hash/drain;
720 fixed frames represent `720 * 70224 / 4194304` emulated seconds. Do not
compare them as if they covered only the timed region.

The successful approach has been to remove redundant work between observable
hardware events, while preserving the original path as an independent test
reference. Important locations and constraints:

- `gameboy/run.rs` and `cpu.rs` implement bounded runs, bus synchronization
  and clock boundaries. Flush
  before observable accesses; stop at interrupt, DMA, serial and frame limits.
  Keep multi-M-cycle APU call ordering, STOP/HALT, speed-switch and IE-stack
  interrupt quirks. The scalar `step` runner remains a scheduling reference.
- `mmu.rs` and `timer.rs` manage peripheral queues, logical DIV and deadlines.
  Never recompute a PPU deadline with queued dots. Do not skip timer reload,
  pending writes, RTC observations, bus latches, watchpoints or DMA ownership.
- In `ppu.rs`, compare batched timing with single dots. Check fetch timestamps,
  FIFO state, raster and window writes, OBJ size, and the resulting pixels
  across DMG and CGB revisions. The timing paths share the dynamic renderer.
  For changes to that renderer, compare output with the previous revision too.
- In `apu.rs`, compare every stereo sample and exact floating-point behavior.
  Test both phases of the 2 MHz clock and the first tick after a speed switch.
  Settled filters may skip arithmetic only at an exact fixed point. No sample
  dropping, approximate recurrence, lower sample rate or forced-zero shortcut.
- Transient scheduling and cache fields must be safely flushed or
  reconstructed. Compare save/restore continuation, including DMA and audio.

Useful focused tests include `clock_batch`, `peripheral_batch`, `halt_batch`
and `state_buffers`, plus the PPU/APU/timer unit references. Expand the nearest
reference test for new boundaries, rather than copying the optimized logic
into an expected-value implementation. Reject unexplained signature changes.

## Required final validation

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test
cargo test --release
cargo check -p vibe-emu-core --all-features
cargo test -p vibe-emu-core --no-default-features --lib --test integration --test public_api
git diff --check
```

Loopback-network tests need permission to bind local sockets. Investigate
third-party ROM failures and keep those tests enabled. Record the commands,
exit status, counts and ignored tests from the logs for this revision.
`TEST_STATUS.md` describes the last report run and can lag behind the code.

Then compare the final measured source against the final tested source, update
[PERFORMANCE.md](PERFORMANCE.md), and commit a focused change. A PR should name
baselines, gains/regressions, accuracy evidence and remaining hardware limits.
Check CI on the exact PR head before merging. For dependency advisory failures,
apply patched versions, rerun the full checks and regenerate notices with the
CI-pinned cargo-about version (see BUILD.md); keep advisory checking enabled.
If dependency pins or the core sources changed after measurement, record the
tested revisions explicitly and repeat the comparison before quoting release numbers.

## Resume on New Nintendo 3DS/2DS

Start with the hardware checklist in [PERFORMANCE.md](PERFORMANCE.md#hardware-validation).
The November host estimates describe an older revision. Rebuild and measure on the target.
Use buffer save-state APIs and `--no-default-features` if filesystem-backed
`state-store` prevents target compilation. A library build does not
prove that an executable links or runs. Revisit the expanded decoder's cache
cost before assuming desktop inlining gains transfer to ARM11.
