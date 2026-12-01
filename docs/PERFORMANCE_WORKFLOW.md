# Performance workflow and resume guide

Read [the current results](PERFORMANCE.md) first. New Nintendo 2DS hardware is
now available; [3DS_BENCHMARK.md](3DS_BENCHMARK.md) covers installation, live
metrics and automated device runs. This guide preserves the host profiling and
accuracy-validation process. Temporary artifact directories are evidence caches,
not prerequisites for resuming.

For the current 3DS system/boot/filter/link work, follow the feature controllers
and checkpoint restoration steps in [3DS_FRONTEND.md](3DS_FRONTEND.md#reproducing-hardware-feature-checks).
The BGB implementation now lives in `crates/vibe-emu-link`, shared with desktop;
include that crate in source provenance and rerun its real-TCP core tests after
serial changes. Hardware feature evidence is separate from gameplay-performance
acceptance: the current exact-hash replay still has the previously known single
intro speaker underrun. Do not weaken `deploy_3ds_release.py`'s zero-underrun gate
to label that run accepted.

## Start from a known state

1. Read `AGENTS.md`, `README.md`, the affected core modules and their tests.
   The core lives in `crates/vibe-emu-core/src/`; frontend code stays separate.
2. Inspect `git status`, fetch origin, and compare the working branch with
   `origin/main`. Preserve unrelated edits. Record the full baseline and
   candidate commit IDs and any uncommitted diff. Use a `codex/` branch for
   new work, or continue an explicitly assigned branch.
3. Run the existing accuracy tests before diagnosing a performance regression.
   ROM bundles download on the first integration test run; preserve them.
   Boot fixtures prefer the original host with an immutable mirror as backup,
   and verify the original published
   SHA-256 hashes; cached bytes are checked too. If a download host fails,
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
The builder uses a minimal Cargo workspace, source-pinned dependency versions,
optimization level 3, thin LTO and one codegen unit. It uses the **current
checkout's same harness for both revisions**, adapting old CPU APIs to
single stepping if necessary. `--offline` is available once dependencies are
cached. `--prepare-only` creates the snapshot without compiling it.

The fixed-dot harness must consume `frame_ready` after **each** bounded runner
call, including calls inside one nominal 70224-dot frame. A stale flag makes
`run_for_dots` return after one instruction and repeatedly flush its batches.
Clearing once per outer frame is insufficient when LCD phase changes during
setup. Keep the same total cycle target, input bytes and exact audio drain/hash
policy; compare against preserved pre-change signatures. The desktop UI and
Android already handle this notification. Old host benchmark counts/timings
predate this harness correction and need fresh paired baselines.

For presentation, copy the completed LCD image **at** `frame_ready`, before
clearing it and continuing the fixed-dot budget. LCD restarts and restored
states change the scanline phase relative to that budget. Reading the working
PPU framebuffer at the end of the budget can splice two frames even when the
physical display swaps correctly. The 3DS session retains a separate completed
image for presentation and screenshots. Its `display_video` hash checks that
image stream independently of the historical fixed-dot `video` hash; preserve
the latter and the audio/dot/PC signatures for before/after core comparisons.
The regression test uses a palette-changing ROM and independent instruction
stepping to distinguish complete images from deliberately mid-frame samples.
Hardware hash equality cannot itself prove tear-free physical scanout: restore
the tester's checked state and ask them to verify scrolling after deployment.

Preserve `revision.txt`, `source-files.sha256`, `compiler.txt`, `cargo.txt`,
`build-environment.json`, `build-command.json`, `cargo-metadata.json`, source
snapshots, resolved lockfiles, build logs and binaries. Verify source equality
with the revisions being claimed, compare compiler/environment/lockfile
identity, and hash ROMs/binaries. Unexpected dependency resolution is an error.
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
`--counters` requires Linux `perf` access; omit it on other hosts or when
hardware counters are unavailable. Do not silently replace unavailable
counters with zero. Use `benchmark_core.py` directly for an individual ROM.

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
The zero-based frame input sequence is:

- Before frame 3000: Start for two frames every 120 frames.
- Frames 3000–5999: Start for two frames every 600 frames; otherwise A for
  two frames every 30 frames.
- Frames 6000–6005: Start to close the menu; neutral until frame 6120.
- From frame 6120: right, down, left, up, each held for 90 frames, repeating.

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

- `cpu.rs`: `run_for_dots`, bus synchronization and clock boundaries. Flush
  before observable accesses; stop at interrupt, DMA, serial and frame limits.
  Keep multi-M-cycle APU call ordering, STOP/HALT, speed-switch and IE-stack
  interrupt quirks. The scalar `step` runner remains a scheduling reference.
- `mmu.rs` and `timer.rs`: peripheral queues, logical DIV and deadline renewal.
  Never recompute a PPU deadline with queued dots. Do not skip timer reload,
  pending writes, RTC observations, bus latches, watchpoints or DMA ownership.
- `ppu.rs`: independent original dot path, fetch timestamps, FIFO state,
  raster/window tile transactions and OBJ-size captures. Compare timing state,
  not just a final screenshot; retain DMG/CGB revision/tuning coverage.
- `apu.rs`: compare every stereo sample and exact floating-point behavior.
  Settled filters may skip arithmetic only at an exact fixed point. No sample
  dropping, approximate recurrence, lower sample rate or forced-zero shortcut.
- Save states: transient scheduling/cache fields must be safely flushed or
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
cargo test -p vibe-emu-core --no-default-features --lib --test state_buffers
git diff --check
```

Loopback-network tests need permission to bind local sockets. Investigate
third-party ROM failures; never remove or ignore them to retain an optimization.
`cargo gambatte_test` is separate and opt-in. Keep its known failures distinct
from default-suite regressions. `TEST_STATUS.md` is a generated compatibility
report, not proof that a new optimization passed. Record commands, exit status,
counts and ignored tests from actual logs; the nested tuning subprocess has
its own summary and must not be accidentally omitted or double-counted.

Then compare the final measured source against the final tested source, update
[PERFORMANCE.md](PERFORMANCE.md), and commit a focused change. A PR should name
baselines, gains/regressions, accuracy evidence and remaining hardware limits.
Check CI on the exact PR head before merging. For dependency advisory failures,
apply patched versions, rerun the full checks and regenerate notices with the
CI-pinned cargo-about version (see BUILD.md); keep advisory checking enabled.
Verify that benchmark dependency pins still describe the final core. Hardware is
now available: use the console workflow below for target evidence before adding
more host-only optimization.

## Resume on New Nintendo 3DS/2DS

Use [3DS_BENCHMARK.md](3DS_BENCHMARK.md) for the linked Linux console probe,
verified SDK setup, FBI QR installation, and the verified development launcher
loop. Once bootstrapped, use `publish_3ds_release.py` and
`deploy_3ds_release.py` to update hashed executable/data objects, check startup
identity and exact output signatures, and return ready without another FBI
install. Preserve the stable launcher identity and the per-executable symbol
archives; `--previous` selects the previous confirmed release for recovery.
Use the current [hardware validation list](PERFORMANCE.md#remaining-hardware-validation).
Device measurements supersede the old host instruction-budget gate. Preserve
the same workload and build settings when comparing target variants.
Use buffer save-state APIs and `--no-default-features` if filesystem-backed
`state-store`/`tempfile` prevents target compilation. A library build does not
prove that an executable links or runs. Revisit the expanded decoder's cache
cost before assuming desktop inlining gains transfer to ARM11.

## Resuming paced 3DS work

Use the managed launcher workflow in [3DS_BENCHMARK.md](3DS_BENCHMARK.md), not an
FBI reinstall for each build. Inspect fresh launcher/benchmark telemetry before
sending commands; only use `3dslink` if the user is actually in Homebrew Launcher's
Y netloader. Preserve the pinned launcher and private LAN configuration. Do not
confuse the stock netloader screen with the custom launcher's deployment wait.

The expanded `outdoor` input recipe now goes downstairs, talks to Mom, leaves the
house and walks around New Bark Town. Inspect its documented capture checkpoints
before changing it. Generate the host reference from the exact published input
bytes, and compare candidate signatures against the preserved pre-change
reference as well as its own host build. Measure intro and outdoor gameplay;
room remains a narrower historical comparison.

For a spike, use the all-frame phase maxima to identify its frame and subsystem,
then capture that frame on the host. Frames 265 and 4941 of the old room setup
show an LCD-off, double-speed graphics-decompression burst. The two fixes were
a guarded LCD-off PPU deadline/step path and consumption of the runner frame flag
after every call. Hardware worst step fell from roughly 109 ms to 23 ms; the
second fix was a benchmark caller bug, not an emulator accuracy compromise.
Avoid attributing a worker's network wall time to main-thread CPU cost. Isolate one change, retain
failed run receipts, and require exact audio/video/sample/dot/PC output. Lower
screen diagnostics are now suppressed while telemetry handles metrics; actual
frontend menus and errors still render. Use [the frontend harness](3DS_FRONTEND.md)
for live controls, save tests and the shared device replay path.

The build script now runs actual Horizon Clippy before producing artifacts and
includes core source in its build/source hashes. Host Clippy alone cannot check
Horizon-only code. Run root and nested debug/release tests, Python/native bridge
tests, and formatting. A save-state test formerly compared wall-clock timestamps;
it now compares all serialized machine fields to avoid second-boundary flakiness.
Record any remaining underruns and buffering latency honestly: an exact frame
hash or average FPS does not prove low-latency, uninterrupted playback.

### Handheld UI and scaling iterations

Keep the pinned launcher unchanged for ordinary UI work. It parses the run
configuration itself with a strict five-field schema before booting a payload.
New parameters therefore require version negotiation, not just a newer payload;
the full-height acceptance run uses the existing `frontend_scaled` workload
name. The publication test locks down this compatibility boundary.

Render `platform/3ds/examples/menu_preview.rs` on the host, then inspect an
actual `bottom.png` captured through the harness. Both use `menu.rs`; check the
physical touch coordinates and readability with the tester after restoring
their saved game. Include font assets/licenses in the build manifest. Keep
UI rendering off the emulation core and redraw the bottom only on changes.
Original and full-height output now have separate fixed-size specializations.
The full-height source-row table is computed at compile time. Inspect the ARM
assembly as well as source: the earlier generic scaler retained software divide
calls even after moving the row calculation outside its inner loop. Run the complete scaled gameplay route as well as the
private probe's `--features` persistence checks before retaining a build.

The latest UI request replaces black gameplay with a static branded card that
explains **X: Emulator menu / Pause**. Match the existing logo and Android
cyan/pink palette; do not reintroduce live diagnostics on that card. Cache its
view while playing so neither drawing nor menu-string allocation happens per
frame. Its one initial draw is expected in scripted acceptance runs.

Keep rendering cost and audio continuity as separate gates. Full-height
presentation can preserve every frame and every exact PCM sample while still
briefly emptying the speaker queue. Do not label such a run accepted just
because its average FPS and hashes match. Retain its failed deployment receipt.
The graphical-frontend experiments found a repeatable gap near replay frame
3900; larger startup prefills (seven/eight packets at the same eight-packet
capacity) did not fix it and were reverted. Preserve the smaller queue capacity
that the tester found responsive rather than hiding the issue with more latency.
The final specialized-renderer samples bracketed the first underrun between
frames 3894–3950 (full height) and 3894–3949 (original size). These are telemetry
observation intervals, not exact event timestamps. Both complete routes matched
all host signatures and completed every frame/sample. The core source hashes
are unchanged from the accepted tear-fix checkpoint; isolate the remaining
frontend/code-layout/timing cost before attributing the regression to core logic.

## 3DS filter and connected-idle profiling

Use `scripts/check_3ds_lag.py --output target/3ds-run/lag-after.json` after
preserving the player's selected state slot and writing its acknowledged telemetry
into `target/3ds-run/lag-user-checkpoint.json`. The controller restores that same
state for each of the five filters and a sixth Nearest-filter case connected to
the desktop BGB peer. It measures at least 600 emulated frames per case, records
raw before/after counters, disconnects its peer, and restores preferences and the
checkpoint before resuming. Leave physical controls idle during the run. Build
`cargo build -p vibe-emu-link --example hardware_peer --release` first.

Core FPS must use differences in `report.frame` and `report.core_seconds`:
loading a state preserves session lifetime totals. Drawing/audio presentation
counters restart on state load. A connected-idle benchmark does not validate
active serial transfers: run `check_3ds_link.py` separately in both TCP/serial
roles at normal and fast/double clocks. Preserve independent evidence directories.

Before replacing a long-running game, verify the saved state can actually load;
file readback/hash verification alone cannot prove machine validation succeeds.
Record both the **active model** and the saved preferences: a model selection
can be pending until reset. Restore the active model first, load the exact
checkpoint, then return pending preferences without resetting the machine.

The managed harness also supports a read-only backup of the selected save slot:

```sh
python scripts/backup_3ds_state.py target/3ds-run/player-checkpoint.vstate
```

This pauses the game and retrieves bounded chunks through the authenticated LAN
telemetry channel. It checks a stable full-file SHA-256 across all chunks and
refuses to overwrite an existing local backup. It never replaces console saves.
Keep personal state files and raw telemetry private under `target/`; do not add
them to repository evidence. The pinned launcher's five-field configuration is
unchanged. Restore the checkpoint and resume explicitly after a standalone backup.

Use `--cases Bilinear-linked --frames 1200` for the combined interpolation/cable
check; use a separate output file so the six-case evidence is retained. Ordinary
live play reports `not_measured_live` video hashes. That explicitly means no
rolling video comparison was performed, not an accuracy pass. The finite
`frontend_test` replay still computes both video hashes and all PCM signatures;
run it before accepting changes to core scheduling or the harness itself.

## Real-game trade reproduction

The 2026-11-12 failure is documented in
[the results](PERFORMANCE.md#real-game-link-trade-diagnosis-2026-11-12).
Keep personal ROMs, states, framebuffer captures, byte logs and raw telemetry
under `target/`; only publish aggregate measurements. No FBI reinstall is needed
for this investigation: use the existing frontend/harness and a desktop peer.

1. Pause and disconnect the console cable. Save and **load** a checkpoint to
   prove it validates, and explicitly save battery data. Record effective model,
   machine cycles, state/ROM hashes and all preferences. Back up the selected
   slot with `scripts/backup_3ds_state.py` to a new private path. Do not overwrite
   that slot with a later failed trade. The copied state includes cartridge RAM.
2. Use the exact same ROM bytes on desktop, verifying the supplied release
   asset's published SHA-256 as well as the console's active ROM hash. Build
   `cargo build -p vibe-emu-link --example trade_peer --release` **before** timing.
   This example loads the effective model from the state; it does not write the
   supplied ROM/state or battery files. It uses the shared core/link driver,
   generates/drains audio, and consumes completed frame notifications.
3. Start a fresh trace directory (existing output is rejected):

   ```sh
   python scripts/trace_3ds_trade.py --rom /path/to/exact.gbc \
     --state /path/to/checkpoint.vstate --output target/3ds-run/trade-client \
     --direction device-client
   ```

   Within 60 seconds connect the console to the host's LAN IPv4 address, port
   15022. The proxy forwards to the desktop peer on port 15023. For the reverse
   direction first make the console listen on 15022, then run the same command
   with a new output directory, `--direction device-host --device CONSOLE_IP`.
   Use the authenticated `Harness` in `scripts/check_3ds_system.py` for console
   commands; no ROM or personal state is sent to a public endpoint.
4. The desktop starts paused. Write commands to `OUTPUT/command.txt`, using a
   strictly increasing numeric ID: `1 input ef 2` queues two frames of A,
   `2 resume` resumes, `3 pause` pauses, and `4 quit` exits. Wait for the same ID
   in `status.json.command_ack` before sending another command. Desktop input is
   active-low. On console use `test_input` with buttons 239/frames 2 and explicit
   `resume`/`menu` commands. Remote pause status is **not** automatic emulation
   synchronization: pause both peers explicitly during setup.
5. For the preserved checkpoint facing the trade receptionist, four A presses
   (two frames each, neutral between them) reach the initial yes/no prompt; the
   fifth enters negotiation. Verify screenshots instead of assuming the same
   count applies to a different save. After negotiation, advance the save text
   and confirm Yes. The first save-text page is **not** a timeout. Leave both
   peers running uninterrupted during each measured exchange. Capture the
   actual failure text on both peers. This run reached "Too much time has
   elapsed"; no completed trade was accepted.
6. Record paired console telemetry and desktop `status.json`, plus
   `packets.jsonl` and `serial.jsonl`. The trace logs eight-byte BGB packets;
   SYNC1=104, successful SYNC2=105, retry SYNC3=106. Desktop `frame.bmp` is the
   latest completed image. Keep successful-byte latency separate from retry
   delays. The local proxy adds a forwarding hop, so its measurements cannot
   independently identify Wi-Fi, SDK or worker delay.
7. Compute core FPS from **deltas** in frame/core seconds. For wall FPS use the
   `received_at` timestamps of those same reports, not polling-loop timestamps:
   repeated/stale samples otherwise overstate or understate short windows.
   Distinguish a closed socket from a game timeout with TCP still connected.
   To isolate the scheduler, measure an armed external wait after disconnect,
   then reload the original checkpoint and measure ordinary play. Do not claim
   that these different scenes constitute a same-scene optimization comparison.
8. Quit the peer, disconnect the console, load the original slot, restore all
   preferences, **flush the restored battery RAM**, and resume. Verify the
   checkpoint hash and machine cycle count before resuming, then the battery
   hash after flushing: its telemetry field is cached from the last flush and
   does not refresh merely by loading a state. Retain restoration receipts.

The trace controller leaves the desktop peer alive for inspection after socket
closure; send its `quit` command when finished. Short authored transfer checks,
idle cable benchmarks and the full accuracy suite remain necessary, but none
alone validates a sustained real-game trade or virtual-time synchronization.

### Serial scheduling follow-up (in progress, 2026-11-12)

The active follow-up's private evidence directory is named by
`target/3ds-run/active-trade-fix.txt`. It contains the preserved `player.vstate`,
`initial.json` preferences, `checkpoint.json`, per-candidate release receipts,
and separate packet/screenshot directories for each attempt. **Keep slot 0 and
that original state intact.** Restore it and flush battery RAM after every
attempt that lets the guest save. Do not treat entering the room, reaching the
party list, or starting the trade animation as a completed trade.

The current candidate separates three costs/behaviors:

- `Cpu::run_for_dots_external_wait` batches an armed external-clock wait only
  when the host guarantees no cable edge is due before the batch ends. SB/SC
  writes end the batch. Active external transfers batch only to the next bit
  deadline; the regression compares full state, SB/SC/IRQ and every PCM sample
  with instruction stepping in normal/fast clocks, single/double speed and
  busy/HALT loops.
- `Serial::prepare_internal_transfer` lets the host yield without advancing
  CPU/PPU/APU/timer clocks while an asynchronous reply is unavailable. The
  divider's first stage still observes the final M-cycle of the SC write.
- The shared link driver uses BGB timestamps to limit the external-clock peer
  to published master progress and defer incoming transfers until their guest
  time. SYNC3 reports our own clock, rather than echoing the other machine's.
  The 3DS and headless desktop peer retain incomplete frames across yields;
  input is sampled once and generated PCM is drained once per partial step.

The Horizon link worker runs one priority level above the emulation thread,
with a bounded 1 ms polling interval. Keep wall-clock transport latency separate
from guest clock periods when evaluating it. The desktop GUI still has its own
emulation/pacing loop; the `trade_peer` example is the desktop endpoint for this
follow-up. Do not claim that a headless result validates the GUI loop.

Useful regression commands, in addition to the required full suites:

```sh
cargo test -p vibe-emu-core --test external_link_wait --test serial
cargo test -p vibe-emu-link
cargo test --manifest-path platform/3ds/Cargo.toml transport_yield
cargo test -p vibe-emu-core --test gambatte -- serial/ --include-ignored
```

The last command currently reports 45 passes and the already documented
`start_wait_trigger_int8_read_if_2` DMG interrupt-boundary failure. Do not remove
or silence it. The TCP test now covers 1,024 transfers across both TCP directions,
both serial roles and both fast-clock/double-speed settings. Divider phase tests
compare asynchronous replies against immediate replies at every tested start
phase; partial-frame tests compare state, input, exact PCM and accounting.

For read-only diagnosis the managed frontend accepts
`memory_probe` with integer `address` and `length` (1–256 bytes). Its one-shot
receipt contains guest PC/SP/clocks, bank information and bytes; like screenshot
receipts it may need recovery from the telemetry journal if a heartbeat replaces
it before polling. Reads neither pause nor advance the game. Use the matching
ROM's symbols to interpret addresses; never patch guest RAM to force a trade.

Remote `link_host` and `link_port` arguments use **strings**, for example
`{"value":"15022"}`. Older candidates open the software keyboard if passed an
integer, suspending telemetry until the tester cancels it. The current candidate
rejects a supplied value of the wrong type. Keep a controller process alive while
its desktop peer subprocesses are needed; a completed tool session may reap its
children. A transfer controller must stop on a failed command rather than send
later inputs into an unknown game screen.

#### Paused progress checkpoint (2026-12-01)

Work is paused; committing this checkpoint does not resume hardware testing.
The latest retained candidate is `a3445c2abf1c-2e1118b1a7e0`, recorded in
`bit-release.json` under the active private evidence directory. Earlier
`clock-phase-release.json` and `horizon-release.json` receipts are historical
iterations, not the next deployment target.

A complete Mewtwo/Typhlosion trade was verified with the 2DS as TCP client and
`trade_peer` as the desktop endpoint on build `a3445c2abf1c-2b8abb1607db`.
`clock-phase-client/trade-success.json` records the exchanged species, and its
`restored.json` confirms the original checkpoint cycles and battery hash after
restoration. A later test of the final bit-deadline candidate was interrupted
while the 2DS hosted a trade (`bit-host`). There is no completed-trade verification
receipt for that attempt. Do not infer completion or restoration from an
animation screenshot, or assume the console is still running or paused.

The final candidate's settled trade-menu sample was approximately 50.5 core FPS,
44.5 wall FPS, and 33 new speaker underruns over 20.3 seconds. Trading correctness
has improved, but this menu's performance remains unresolved. Next, complete and
verify trades in both TCP directions on the same final executable, compare the
same menu with the cable disconnected to isolate remaining costs, and repeat
authored link checks and exact finite replay. Verify current device state before
any command, then restore the preserved original checkpoint, preferences and
battery when testing ends. The desktop GUI's separate pacing loop remains
unvalidated; the successful test used the shared-library desktop harness.

Checkpoint-specific controllers are retained privately under `controllers/` in
the evidence directory. They assume this saved position and Pokémon pair;
inspect screenshots between phases instead of blindly replaying them on a
different save. Original ROMs, states, SDK files, tokens and raw telemetry stay
under ignored directories and are not part of the Git checkpoint.

#### Dev-ROM Mew animation trap

For ROM `polishedcrystal-debug-dev-6530424b.gbc`, do not use Mew as the
successful-trade acceptance pair. Two local desktop instances also stall with
Mew's stats visible while the other player waits. In the matching upstream
commit, `gfx/pokemon/mew/anim_idle.asm` contains one `setrepeat 2` and two
`dorepeat 1` commands. The second repeat runs with a zero counter, wraps it to
255, and branches back before the first repeat command. The script never reaches
`endanim` under the matching `PokeAnim_DoAnimScript` interpreter. A small control
flow replay repeats `(command 1, counter 2)` after 768 commands. This is a game
script loop, not evidence that a serial byte was lost at that animation point.

Private evidence: `mew-animation-cycle.json`, plus
`local-clock-pair2/client/pokeanim-samples.json`. The guest has
`wJumptableIndex=0x2c` (animate frontpic), bank-2 `wPokeAnimSceneIndex=1`
(Play2), and the decompressed bytes match the upstream Mew idle script. The
local pair uses copies of the original checkpoint and writes no battery files.
Select Mewtwo versus Typhlosion instead, verify the actual party members after
completion, and retain this caveat when interpreting earlier Mew trade traces.
Do not patch the ROM or emulator's counter semantics to make this test pass.

Matching source:
[script](https://github.com/Rangi42/polishedcrystal/blob/6530424be6959eee696bf57e866acf61fe73e9d9/gfx/pokemon/mew/anim_idle.asm),
[interpreter](https://github.com/Rangi42/polishedcrystal/blob/6530424be6959eee696bf57e866acf61fe73e9d9/engine/gfx/pic_animation.asm).
