# New Nintendo 3DS/2DS hardware benchmark

This is the Linux-built hardware harness and deployment guide. The experimental
[playable frontend](3DS_FRONTEND.md) now shares its audio, display and emulation
paths with remote scripted testing.
It starts from merged `origin/main` (`a3445c2` for the first device build), including
the performance work and subsequent dependency updates. The initial probe left the core unchanged. The current LCD-off batching and
benchmark frame-notification fixes are described in PERFORMANCE.md. The separate
Cargo workspace lives in `platform/3ds/`.

## Current scope and acceptance

Current paced results, checks and rejected experiments are in
[the performance report](PERFORMANCE.md#paced-hardware-follow-up-2026-11-11) and
[device evidence](performance-results/new-2ds-paced-2026-11-11.json).

The CIA and 3DSX build on Linux, and the tester has installed and run the CIA on a
New Nintendo 2DS through FBI. LAN telemetry, remote workload control, repeated
measurements and framebuffer upload are verified on the device. All eight
first-session CIA runs matched desktop reference signatures, including exact audio.

The first-session CIA build measures 75.27–75.33 core FPS for intro and 67.37–67.41 indoors.
Including display, hashes and telemetry, the rates are 63.76–63.77 and
57.91–57.92 FPS respectively. Recurring long network pauses were fixed and the
tester confirmed they disappeared. The newer managed speaker prototype is
described below; these CIA measurements remain historical baselines. See [PERFORMANCE.md](PERFORMANCE.md#measured-new-nintendo-2ds-performance)
for complete results and [raw evidence](performance-results/new-2ds-2026-11-10.json).

The build embeds a locally supplied ROM for standalone use and supports
hash-verified external ROMs in managed releases. Standalone use opens the ROM
library; managed releases select live play or a deterministic workload. Reports
go to the development host without routine lower-screen diagnostics.
Its upper screen shows the native 160×144 framebuffer. It requests New 3DS
speed/cache mode and reports whether the device identifies as a New model.
`speedup_requested` records the request, not a measured CPU frequency.

Exact 48 kHz stereo audio is generated, drained and hashed. Managed `vblank`
mode also sends those exact samples to NDSP for speaker playback. Native/off
modes remain uncapped throughput diagnostics without speakers. There is no
frameskip or reduced-accuracy core setting. ROM
loading deliberately avoids `.sav`, `.rtc` and wall-clock RTC synchronization.
The benchmark does not save to the cartridge's files.

Three workloads use the pinned Polished Crystal 3.2.3 debug ROM:

| Workload | Warmup | Measured frames | Input |
| --- | ---: | ---: | --- |
| `intro` | 300 | 600 | None |
| `room` | 6600 | 600 | Exact menu/setup/movement sequence from `profile_polished_room` |
| `outdoor` | 9000 | 3600 recommended | Downstairs, Mom dialogue, exit, then walk around New Bark Town |

The tested ROM SHA-256 is
`a8dc269c102152be2bd5eb42cf0f5d13fd8d10dadf6fadd88df802caf26e9c42`.
The ROM is not checked in. The generated CIA contains it and must stay in the
private test environment. A different ROM needs new references and may need a
different gameplay input script.

## Broader gameplay route

`outdoor` replaces the room-only loop as the next gameplay acceptance workload.
The source recipe is `scripts/three_ds_workloads.py`: it starts from a fresh ROM,
goes downstairs, talks to Mom, exits the house and walks around New Bark Town.
The pinned debug ROM uses a short debug-radio reminder for Mom's introduction,
consistent with its [upstream script](https://github.com/Rangi42/polishedcrystal/blob/master/maps/PlayersHouse1F.asm).
No save files, memory edits or omitted setup are used. At frame 9000 the measured
outdoor window begins; request 3600 frames for about a minute of walking.

Host captures were inspected at frames 6240 (upstairs), 6458 (downstairs), 6872
(Mom dialogue), 8992 (outside), 9600 and 10200 (different town positions), and
12600 (still outdoors). [Route evidence](performance-results/polished-outdoor-route-2026-11-11.json)
pins the input hash and capture hashes. Screenshots and the ROM stay local.
Reproduce captures before changing the route:

```sh
python - <<'PYINPUT'
import sys
from pathlib import Path
sys.path.insert(0, 'scripts')
from three_ds_workloads import outdoor_input
Path('target/outdoor-input.bin').write_bytes(outdoor_input(12600))
PYINPUT
cargo run --release -p vibe-emu-core --example capture_input_script -- \
  polishedcrystal-debug-3.2.3.gbc target/outdoor-input.bin target/outdoor-captures \
  6240 6458 6872 8992 9600 10200 12600
python scripts/publish_3ds_release.py --workload outdoor --frames 3600 --presentation vblank
python scripts/deploy_3ds_release.py RELEASE_KEY_FROM_PUBLISH
```

Each capture prints core frame time, PC, LCDC and CPU speed/HALT/STOP state.
The payload's `phase_maxima_ms_frame` lists maximum duration/frame pairs for
services, emulation plus hash/drain, speaker writes, presentation, and telemetry
preparation, in that order. These maxima include warmup. They locate bursts;
wall-time samples alone do not identify an individual hot function.

## Paced speaker baseline (2026-11-11)

This section records the earlier speaker baseline. The current frontend uses
smaller queues; see [its latency follow-up](3DS_FRONTEND.md#verified-hardware-checkpoint--2026-11-11).

Build `a3445c2abf1c-496fee02a618` passed two full outdoor and two intro runs
with zero underruns, exact signatures and all frames/samples completed. Outdoor
presentation was 59.72–59.73 FPS; core throughput was 79.19–79.22 FPS.
Each run returned automatically to the unchanged stable launcher.

Publish with `--presentation vblank` for paced A/V. The existing configuration
name is retained so the pinned stable launcher can validate it without an
upgrade. Native/off modes retain their diagnostic meanings. NDSP initialization
errors are reported remotely (including a missing `sdmc:/3ds/dspfirm.cdc`), and
a managed payload returns to its launcher instead of continuing silently.

The core still generates every 48 kHz stereo sample. Twelve 1024-stereo-frame
NDSP packets retain exact channel order; playback starts after six packets
(128 ms). A native display worker owns 16 LINEAR BGR8 buffers (~4.4 MiB), starts
after eight queued frames (~134 ms), and schedules every frame at
70224/4194304-second intervals. It waits on VBlank while a swap is pending and
releases the previous front buffer only after the replacement latches. It never
skips a queued frame. Prefill is a startup threshold, not a measurement of
physical input latency: runtime queues can approach their capacities (~256 ms
audio and ~268 ms video). This is still a benchmark prototype, not a tuned
low-latency interactive frontend.

The top-screen copy preserves all RGB bits, packs four BGR pixels into three
word stores, and flushes only the game columns after initial border setup.
Telemetry uses one bounded in-flight exchange on a separate thread. Lower-screen
diagnostics are now suppressed; normal harness runs keep it blank. The playable
frontend uses it for actual menus and errors, with no periodic metrics redraw.
The bottom console owns its screen borrow, and its RGB565 cache flush uses bytes,
not pixels. Avoid newlines in periodic status output: libctru flushes both screens
on each newline.

Acceptance requires exact host signatures, all emulated frames latched, every
input PCM sample submitted and completed by NDSP, a matching measured speaker PCM
hash, zero underruns and an empty final audio queue. `presentation_fps` measures
actual latch intervals across the measured window; `pacing_late_frames` counts
submission more than 2 ms beyond its nominal deadline. Physical LCD refresh
quantizes latches even when submissions are on time. Pausing stops audio/display
progress and shifts display deadlines when resuming; it changes no emulated input.

A 64 ms audio prefill/eight-buffer display trial still had three setup
underruns after the CPU fixes and was rejected. A cooperative CPU-timeslice
display pump also reduced throughput and was removed. The earlier 341 ms
prefill passed the full route but added unnecessary buffering latency. The
producer again uses the existing bounded core runner without display callbacks.
The only new core scheduling change is guarded LCD-off deadline/step batching.
Benchmark callers also now consume `frame_ready` after every bounded runner
call, preserving fixed dot budgets. Leaving that flag set caused repeated
one-instruction returns and was the larger source of the transition stalls.
At old-room frame 4941 the LCD is off, the CPU is in double speed, and PC 094b
is inside the game's [graphics decompressor](https://github.com/Rangi42/polishedcrystal/blob/master/home/decompress.asm).
The former ~109 ms worst step fell to ~23 ms after both changes; measured
video/audio hashes, sample counts, dots and PCs remain identical. The
tester reports smooth audible playback; exact
software sample accounting is separate from that listening observation.

## Known visual observation (deferred)

On 2026-11-10 the tester reported intermittent flickering artifacts on the New
Nintendo 2DS top screen during Polished Crystal's New Game and initial-options
screens. The picture otherwise looks correct. The tester has not reproduced
this on desktop or Android and requested that we record it and continue other
work rather than prioritize a fix now.

Cause is unknown. The uncapped display copy/swap path makes presentation timing
or buffer ownership worth checking, but this is not a diagnosis. These setup
screens occur during the room workload's warmup; current video/audio signature
checks cover the measured window, not every warmup frame. Passing those checks
therefore does not exclude a transient core error at the reported screens.

When revisiting, add a repeatable setup-screen workload and capture consecutive
core framebuffers/hashes around the event. Compare against desktop, then test
VBlank synchronization and framebuffer ownership separately. Preserve this
observation until it is reproduced and explained or a verified fix is found.

## Verified development deployment loop

Three distinct benchmark executables have now been deployed from the stable SD
launcher, identified at startup, checked against desktop signatures, and returned
to the launcher without FBI reinstalls or further user input between iterations.
The first two ran intro; the third ran the complete indoor gameplay workload.
A configuration-only change on the same executable and a rollback to the
previous confirmed executable also passed. Six completed managed runs, their
startup/return receipts, signatures and timings are preserved in
[deployment evidence](performance-results/new-2ds-deployment-2026-11-10.json).
The retained launcher SHA-256 is
`1e1df20beea278f7a49d6fbf87e963c94faad009fff05471b23b44b9f605f1c5`.
A direct `3dslink` launch of the earlier baseline also completed both workloads
with matching signatures. Keep CIA and managed 3DSX measurements separate.

Bootstrap exposed three platform issues, now fixed and successfully exercised:

- A 0x1000-byte argument block caused an ARM11 Rosalina kernel panic. The
  receiver's limit is 0x400 bytes, matching hbmenu. The C bridge now sends that
  exact size, with a regression test of the actual IPC-packing implementation.
- Rust `fs::copy` returned ENOSYS (88). The launcher backup uses read/write/sync
  and verifies the copied bytes instead.
- Rename onto an existing SD launcher returned ENOENT. Replacement preserves and
  verifies a backup, removes the destination, then renames the staged file.
  State writes likewise keep a recovery copy. This is not a power-loss-atomic
  POSIX overwrite; a hard crash or interrupted launcher replacement can still
  require Homebrew Launcher/netloader recovery.

The upstream [Homebrew Launcher netloader](https://github.com/devkitPro/3ds-hbmenu/blob/master/README.md#netloader)
accepts `.3dsx` files after the user presses Y. Stock hbmenu returns to its menu;
it does not automatically wait for another network upload. Our small C bridge
implements the [Rosalina target/argument protocol](https://github.com/devkitPro/3ds-hbmenu/blob/master/source/loaders/rosalina.c)
used by devkitPro's hbmenu; credit to its authors for documenting that working
protocol in code.

The development launcher stores itself at
`sdmc:/3ds/vibe-emu-dev/launcher.3dsx`, leaving `boot.3dsx` and the installed CIA
alone. It refuses to overwrite an existing launcher with a different hash unless a
netloader bootstrap explicitly supplies `--replace-launcher=EXPECTED_OLD_SHA256`.
The replacement checks that exact installed hash, saves the old launcher under
its hash, stages/syncs the new file, and verifies the installed bytes.
Objects live under `objects/<sha256>` in that directory. Every executable, ROM,
configuration and input script has an exact size and SHA-256, checked on download
and again before use. Files are staged, synced and renamed before activation.
`state.json` tracks pending, confirmed and previous executable releases; a
matching executable/build startup handshake is required before confirmation.
A hard crash can still require physical recovery through Homebrew Launcher.

Host workflow after successful launcher bootstrap:

```sh
bash scripts/build_3ds_benchmark.sh
cargo build --release --locked --manifest-path platform/3ds/Cargo.toml
python scripts/publish_3ds_release.py --workload intro
python scripts/deploy_3ds_release.py RELEASE_KEY_FROM_PUBLISH
```

Publishing creates immutable objects and runs the desktop core using precisely
the published ROM, configuration and input bytes. Deployment waits for a fresh
launcher, queues the release, checks startup identity and completed emulation
signatures, saves the result/frame, then requests return to the launcher. The
server must remain running throughout. Preserve `target/3ds-run/launcher.3dsx`
and `launcher.json` from bootstrap; rebuilding the benchmark must not silently
replace the launcher identity already installed on SD. Builds archive matching
ELFs, 3DSX files, source hashes and the toolchain manifest beneath
`target/3ds-run/builds/<payload-sha256>/` for crash diagnosis.

`publish_3ds_release.py` supports `--frames`, `--warmup`, `--telemetry-ms`,
`--presentation native|vblank|off`, `--rom`, and `--input`. Input is one active-low
button byte per emulated frame, including warmup. These settings change data
objects and references without requiring a new executable. Presentation affects
only the frontend; emulation and exact audio hashing remain enabled.

The payload records separate measured-frame timers: `presentation_ms_total`
(copy/flush only), `presentation_wait_ms` (waiting for an owned buffer),
`audio_write_ms` (PCM verification/submission, including full-queue waits),
`services_ms` (input/application handling), `telemetry_main_ms` (report/UI work),
and `report.housekeeping_ms` (frame/PCM hashing and draining). These durations
include OS preemption; they are not CPU-cycle counters. `network_total_ms` and
`network_calls` cover completed exchanges including warmup and idle polls,
excluding the exchange carrying those counters. In paced mode that duration is
worker wall time, not time spent blocking the emulator.

To test recovery to the previous startup-confirmed executable:

```sh
python scripts/deploy_3ds_release.py --previous
```

This uses the launcher's recorded previous release, verifies the corresponding
host record, reruns its benchmark and returns ready. A successful startup is
recorded before the benchmark finishes; only a complete signature match is a
successful benchmark. Never promote a failed accuracy run as performance evidence.

For first bootstrap, build and start the server as described below, then prepare
the launcher identity (do not do this automatically for ordinary payload builds):

```sh
python - <<'PYBOOT'
from pathlib import Path
import hashlib, json, shutil
root = Path('target/3ds-run')
source = Path('platform/3ds/target/armv6k-nintendo-3ds/release/launcher.3dsx')
shutil.copyfile(source, root/'launcher.3dsx')
(root/'launcher.json').write_text(json.dumps({
    'sha256': hashlib.sha256(source.read_bytes()).hexdigest(),
    'bytes': source.stat().st_size,
}) + '\n')
PYBOOT
# User opens Homebrew Launcher and presses Y first.
target/3ds-tools/sdk/opt/devkitpro/tools/bin/3dslink \
  -a CONSOLE_LAN_IP -r 3 -0 sdmc:/3ds/launcher.3dsx -- \
  target/3ds-run/launcher.3dsx
```

When intentionally upgrading a different installed launcher, append
`--replace-launcher=EXACT_INSTALLED_SHA256` after the file argument. Preserve its
old identity and archive first. Ordinary payload iteration needs neither this
step nor FBI. After a power-off, open the installed development launcher from
Homebrew Launcher once; while it remains running the host controls subsequent
iterations. Keep the server address/token and saved launcher identity consistent.

The paced speaker prototype uses this loop for target measurements, including
full setup and outdoor gameplay. Broader game coverage and input latency remain
follow-up work. Flicker remains a
recorded, unresolved observation; matching sampled frame hashes do not prove
that the physical display is free of artifacts.

## Toolchain setup on Linux x86-64

Windows is not needed. The tested compiler is Rust nightly 1.100.0
(`feaadeeac`, 2026-09-19, LLVM 23.1.1), with devkitARM GCC 16.1.0.
`manifest.json` records the actual compiler and SDK manifest used for each build.
Keep that toolchain fixed when comparing performance variants.

Run from the repository root:

```bash
python3 scripts/setup_3ds_sdk.py
rustup toolchain install nightly --component rust-src
cargo install --locked cargo-3ds --version 0.1.5 --root target/3ds-tools/cargo
python3 -m venv target/3ds-tools/venv
target/3ds-tools/venv/bin/pip install 'qrcode==8.2'
```

The SDK installer extracts only `/opt/devkitpro` from the official
`devkitpro/devkitarm` Linux image into ignored `target/3ds-tools/sdk/`. It checks
the pinned OCI manifest and **every layer's SHA-256 before extraction**. No Docker
daemon, sudo, image commands or package install scripts are needed. Keep the
cached layers and `sdk-receipt.json`. Do not substitute an unverified mirror.

The bindgen build also needs libclang and its builtin C headers. This host has
`/usr/lib/llvm-18/lib/libclang.so.1`. Its missing headers were obtained without
sudo using `apt download libclang-common-18-dev`, then `dpkg-deb -x` into
`target/3ds-tools/clang`. The build wrapper detects
`target/3ds-tools/clang/usr/lib/llvm-18/lib/clang/18` and sets the resource path.
On another host use matching installed headers and `LIBCLANG_PATH` instead.

Install makerom 0.19.0 from the upstream Ubuntu x86-64 release:

```bash
mkdir -p target/3ds-tools/bin
curl -fL https://github.com/3DSGuy/Project_CTR/releases/download/makerom-v0.19.0/makerom-v0.19.0-ubuntu_x86_64.zip \
  -o target/3ds-tools/makerom.zip
printf '%s\n' '287b809dec064e0ad597e3d272c49ecb7eed41693d5ee6fef9d8a8aa24c2497e  target/3ds-tools/makerom.zip' | sha256sum -c -
unzip -o target/3ds-tools/makerom.zip -d target/3ds-tools/bin
chmod +x target/3ds-tools/bin/makerom
```

That archive hash was checked against the upstream release asset digest. The
CIA recipe is adapted from Steveice10/buildtools; its notice is retained in
`platform/3ds/licenses/`. The title ID is `000400000F1BE000`; use it only for this
local probe. The recipe requests SD access and the services used by the probe.

## Prepare references, build, and serve

1. Fetch origin and branch from its latest main, preserving local work. Do not
   resume the pre-merge performance branch. Review `PERFORMANCE_WORKFLOW.md`.
2. Determine the host's LAN IPv4 address. The console and laptop must be able to
   reach it; guest Wi-Fi client isolation can prevent this even on one router.
3. Generate the local config and QR (replace the example address):

   ```bash
   target/3ds-tools/venv/bin/python scripts/serve_3ds_benchmark.py \
     --bind 10.0.0.38 --port 8765 --prepare
   ```

   This creates ignored `target/3ds-run/config.json` with a random access token.
   It prints the dashboard URL. The config must exist before building: the
   endpoint and token are compiled into the console binary. Changing either
   requires a rebuild and reinstall. Keep this file private.
4. Build the shared host reference runner and generate both reference JSON files:

   ```bash
   cargo build --release --locked --manifest-path platform/3ds/Cargo.toml
   platform/3ds/target/release/vibe-emu-3ds polishedcrystal-debug-3.2.3.gbc intro 600 300 \
     > target/3ds-run/expected-intro.json
   platform/3ds/target/release/vibe-emu-3ds polishedcrystal-debug-3.2.3.gbc room 600 6600 \
     > target/3ds-run/expected-room.json
   ```

   When changing the runner, cross-check against the existing core examples:

   ```bash
   cargo run --locked --release -p vibe-emu-core --example profile_core -- \
     polishedcrystal-debug-3.2.3.gbc 600 300 audio
   cargo run --locked --release -p vibe-emu-core --example profile_polished_room -- \
     polishedcrystal-debug-3.2.3.gbc 600 6600 audio
   ```

   Initial reference signatures match both existing harnesses:

   | Workload | Dots | Video FNV64 | Audio FNV64 | Stereo samples | PC |
   | --- | ---: | --- | --- | ---: | --- |
   | intro | 42134398 | `186dc800c2a88b6a` | `463a5d5bbb8709b8` | 482190 | `4e65` |
   | room | 42134400 | `1989c092ba6737ac` | `23fac63cd81b444e` | 482190 | `0db0` |
5. Build the console artifacts:

   ```bash
   bash scripts/build_3ds_benchmark.sh polishedcrystal-debug-3.2.3.gbc
   ```

   `cargo +nightly 3ds` uses the nested **locked** dependency graph. The native
   `ctru-sys` dependency and its transitive users must share the same Git source;
   adding a separate direct `rev` source can create a Cargo `links` conflict.
   Preserve `platform/3ds/Cargo.lock`. The ELF has an **`.elf` suffix**. Artifacts:
   - `platform/3ds/target/armv6k-nintendo-3ds/release/vibe-emu-3ds.{elf,3dsx,smdh}`
   - `target/3ds-run/benchmark.cia`
   - `target/3ds-run/manifest.json` (ROM, CIA, ELF, lockfile hashes and SDK receipt)
6. Start the server in a persistent terminal/session:

   ```bash
   target/3ds-tools/venv/bin/python scripts/serve_3ds_benchmark.py \
     --bind 10.0.0.38 --port 8765
   ```

   Verify the dashboard, QR and CIA URLs and compare the **downloaded** CIA hash
   with `manifest.json`. Serve only on the intended LAN interface. The server
   exposes an explicit file allowlist, not the repository or config file.
   It uses plain HTTP for FBI on a trusted LAN; the URL token is access control,
   not encryption. Do not publish the endpoint or forward the port publicly.
7. Give the laptop user the printed dashboard link. In FBI use **Remote Install
   → Scan QR Code**, then launch **vibeEmu** from HOME. The QR points
   directly to the CIA, not the dashboard page. Keep the server and console on.

## Operation and interpretation

Standalone CIA/3DSX launches now open the playable ROM library. A selects a ROM,
X opens the pause menu, and Start/Select are game buttons. See
[frontend controls and saves](3DS_FRONTEND.md). Managed launches select the
workload from their hashed configuration. A full `frontend_test` run includes
9000 setup frames before its measured outdoor window.

Use `publish_3ds_release.py` followed by `deploy_3ds_release.py` for finite
scripted runs; use `check_3ds_frontend.py` with its isolated generated probe for
live menu/save acceptance. The old `run_3ds_benchmarks.py` collector is retained
only for reproducing the historical standalone CIA measurements and rejects
modern frontends/managed releases. Its old A/B restart controls no longer apply.

The dashboard exposes bounded application commands and automatically disables
controls incompatible with the active mode. Keep one controller in charge;
do not click dashboard controls while a scripted acceptance run is in progress.
Read the URL from local `config.json` rather than hardcoding its token. Commands
retry until acknowledged; returning to the launcher is confirmed by its fresh
heartbeat. Network failures appear on the lower screen while the independent
emulation/audio path continues. Captured frames retry after failed exchanges.

- `core_fps`: measured frames / time inside CPU+hardware execution. Exact APU
  generation is included; framebuffer/audio hashing, display, networking and
  input setup are outside that timer.
- `realtime`: emulated dot time / measured core time. Game Boy nominal refresh
  is about 59.7275 Hz, not exactly 60. At least 1.0 is necessary but not enough
  for a finished frontend with display, sound output and OS overhead.
- `p95_core_ms`, `worst_core_ms`, `missed_core_deadlines`: per-frame core latency
  against the 70224/4194304-second budget. Average FPS alone can hide misses.
- `instrumented_wall_fps`: includes diagnostic hashes, drawing and telemetry
  between frames. It also includes pauses/network timeouts during measurement.
  In paced mode it also includes draining the initial frame reservoir at the
  end, so it can be below 59.73 despite steady full-rate presentation. Use
  `presentation_fps` for measured frame-latch cadence; neither metric measures
  button-to-photon latency.
- `verification.status=match`: a completed run matches every expected workload
  parameter, dots, video/audio hash, sample count and PC. Missing references or
  partial runs never qualify. A matching screenshot alone is insufficient.

The server validates the binary build ID and ROM SHA-256 on each report. Results
are appended to `telemetry.jsonl`; the first completed report per run is saved
as `result-<hashed-run-id>.json`. The final framebuffer is uploaded as RGB and
saved as `frame.png` for remote visual inspection. These are local artifacts;
archive the manifest, references, raw results and relevant frame together before
rebuilding. Managed releases carry their own immutable identity/reference;
keep the same server running between managed builds. Restart it after changing
the standalone CIA configuration or server code.

The build ID combines Git HEAD with hashes of the platform files (excluding
its target directory), core source/Cargo.toml, and build script. The manifest
also records exact core and platform source hashes. Record `git diff` and all
benchmark/control scripts when comparing uncommitted variants; the ID alone
is not a complete source attestation.
Never compare changed binaries under one manifest or relabel old telemetry.

## Validation and next work

For Rust/build changes run the full repository gate plus the separate workspace:

```bash
cargo fmt --all
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
cargo fmt --manifest-path platform/3ds/Cargo.toml
cargo clippy --locked --manifest-path platform/3ds/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path platform/3ds/Cargo.toml
cargo test --locked --release --manifest-path platform/3ds/Cargo.toml
python3 -m unittest discover -s scripts/tests -v
git diff --check
```

The current gate passed: 1598 workspace tests with zero failures and 41 existing
ignored in each of debug/release, fourteen nested harness tests in each profile,
and sixteen Python/native tests. Formatting and strict Clippy passed. The build
script also runs actual Horizon release Clippy before linking artifacts; host
Clippy alone does not compile Horizon-specific code. Socket-based host tests
need loopback access in sandboxed environments.

The server tests cover complete signature checking, wrong-build rejection,
command acknowledgement, safe result filenames and bounded screenshot decoding.
Transport tests cover fragmented replies, stalled peer deadlines and oversized
response rejection; bridge tests cover exact PCM, underruns, display ownership,
ordered presentation and pause/resume. The hardware run is still required.

For future builds, verify `new_model`, matching ROM/build and complete hashes;
inspect the uploaded frame. Run intro and the full outdoor route repeatedly at requested high
speed. Record individual results and medians, deadline misses and any variation.
Only then evaluate target-specific optimization against the same workloads.
Keep the core accuracy checks and exact audio enabled. Use the separate drawing, hashing, services and telemetry timers before
attributing a wall/core gap to one cause. The managed prototype uses exact packed BGR8 copies, selective cache flushes,
owned scanout buffers and a separate telemetry worker. Further gates are lower
input latency and a broader DMG/CGB gameplay corpus. Do not turn a core-only result into a claim of a finished
full-speed emulator.

## Networking implementation notes

Do not replace the platform connect helper with `TcpStream::connect_timeout`
without retesting on hardware. For the pinned SDK, `poll.h` defines POLLOUT as
0x10 and POLLHUP as 0x04, while Rust libc's Horizon constants define them as
0x08 and 0x10. The standard connect-timeout path therefore misidentifies a
writable socket as a hang-up (`no error set after POLLHUP`).
`src/network_ctru.c` uses the actual SDK headers and bounded nonblocking connect
retries (success or EISCONN), and returns
an owned nonblocking socket to Rust. It preserves errno and closes on errors. SOC can return a raw/stale -26 from
SO_ERROR even after readiness; it must not be interpreted as a POSIX errno.
The connect/EISCONN workaround is also used by
[RetroArch's 3DS transport](https://github.com/libretro/RetroArch/blob/master/libretro-common/net/net_socket.c).

The first working poll-based transport still paused visibly: report intervals
were about 3.03 seconds despite only one second of emulation between exchanges.
The SDK poll call consumed approximately its two-second wait on this device.
The replacement retries the nonblocking connect after a 1 ms sleep, with a
monotonic system-tick deadline. It avoids both SDK and Rust poll flags.
`network_last_ms` and `network_max_ms` expose completed exchange times; counters
reset per workload and include warmup/idle exchanges, so they are diagnostics,
not a second core-performance metric. The last call is shown on the console.

The SOC API also lacks SO_RCVTIMEO/SO_SNDTIMEO. The Rust transfer loop uses a
wall-clock deadline, handles partial I/O and bounds JSON replies to 8 KiB.
Object downloads use a separate 60-second transfer deadline and a verified
size limit of 16 MiB plus bounded HTTP headers.
Connection and transfer limits are two and eight seconds respectively. These
exchanges occur between core frame measurements. Do not fix the issue by making
all socket operations unbounded or by suppressing errors.

## Recorded session and resume point

The first CIA hardware session is complete. Its final build is
`a3445c2abf1c-30e829d980ab`; SDK setup, transport issues and reproduction steps
above describe the implemented path. The earlier working poll transport and
final retry transport each have two verified runs of both workloads.

Local evidence directories are `target/3ds-run/hardware-2026-11-10/` and
`target/3ds-run/hardware-2026-11-10-network-fix/`. Each contains its manifest,
references, reports, screenshots, CIA and ELF. The sanitized JSON under
`docs/performance-results/` retains numeric results and provenance without the
private URL token, device IP, game ROM or executable. Core source is unchanged.

The LAN server is a foreground process and must remain running for downloads,
metrics and control. Restart it using the command above if the development host
or process has stopped. Reuse the private config if the console binary has not
changed; a new token/address requires rebuilding and updating the affected
launcher/payload or reinstalling the standalone CIA. A subsequent
agent should inspect current processes and status before starting another server
or issuing commands. Do not repeat successful runs merely because a tool poll
timed out. The standalone CIA stays at the completed result until a button or
remote command starts another workload. The managed deployment helper returns
to the stable launcher and leaves it ready for another release. Inspect the
fresh `launcher` field in the status endpoint; after a server restart `latest`
may be empty even though the launcher is ready. The last validated payload is
`a3445c2abf1c-2590a9ee019e`; the local deployment receipts numbered
1794363409831 through 1794363409836 record the successful acceptance sequence.
