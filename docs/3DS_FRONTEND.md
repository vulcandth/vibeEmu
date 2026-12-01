# New Nintendo 3DS/2DS frontend

The experimental frontend now supports live GB/GBC controls, a ROM library,
48 kHz stereo speakers, pause/resume, battery saves and ten save slots per
ROM. It uses the same accurate core and native display/audio queues as the
hardware harness. Model/revision, boot-ROM, display-filter and BGB network-link
settings are available. AGB means GB/GBC compatibility hardware, not GBA games.
Real-game link trading currently reproduces severe slowdown and game timeouts;
the earlier short transfer tests do not establish trade compatibility. See the
[diagnosis and next steps](PERFORMANCE.md#real-game-link-trade-diagnosis-2026-11-12).
The serial scheduling/timestamp candidate is under validation; full host suites
pass, but completed hardware trades in both directions are still required. This
dev ROM also has a separate Mew idle-animation loop; use Mewtwo/Typhlosion for
trade acceptance (see the [resume guide](PERFORMANCE_WORKFLOW.md#dev-rom-mew-animation-trap)).
It is not yet a release-ready port: sleep/resume,
wider game coverage and the reported menu flicker still need work.

## Current manual-testing ROM

At the tester's request, new manual hardware testing uses
[`polishedcrystal-debug-dev-6530424b.gbc`](https://github.com/Rangi42/polishedcrystal/releases/download/do-not-checkout/polishedcrystal-debug-dev-6530424b.gbc).
The downloaded 2,097,152 bytes match GitHub's published SHA-256:
`1d152c7f4a9e8f44494a1304b5959d3d5afcec00c1a73120339f711bdb153864`.
The local copy is `target/3ds-run/roms/polishedcrystal-debug-dev-6530424b.gbc`;
its adjacent receipt records the asset identity and checksum verification.
Publish it with `--rom` explicitly:

```sh
python scripts/publish_3ds_release.py \
  --rom target/3ds-run/roms/polishedcrystal-debug-dev-6530424b.gbc \
  --workload play --frames 1 --warmup 0
```

The previous ROM and its saves remain separate by ROM identity. Historical
performance/replay results still refer to the earlier 3.2.3 ROM; generate new
host references and recheck scripted inputs before benchmarking this development
version. Do not reuse the older ROM's state files or reference hashes.

## Playing

Put `.gb` or `.gbc` files in `sdmc:/roms/gb/`. The library lists that directory
without recursive traversal. A managed development launch also imports its
hash-verified ROM into this directory under a title/hash filename; it does not
replace a differently identified game. The standalone build opens the library
as well and can play without a telemetry connection.

- D-pad or Circle Pad: Game Boy directions.
- A/B, Start and Select: corresponding Game Boy buttons.
- X: open the emulator pause menu; B/X resumes from that menu.
- In menus: Up/Down selects and A confirms.

The pause menu offers Resume, Save states, Settings, Take screenshot, Game library,
Reset game, Save game data, and Save and exit. Routine diagnostics are available through telemetry.
During gameplay the bottom screen shows a static branded card with **X: Emulator
menu / Pause** and control hints. It redraws only on a screen/title/error change;
normal diagnostics remain in telemetry. Recovering a telemetry connection clears a network
error without stopping gameplay.

Battery RAM and supported RTC data use the core's ordinary `.sav` and `.rtc`
files beside the ROM. Opening the pause menu, changing games, resetting or
exiting flushes them. Use the pause menu after an in-game save before powering
off; periodic autosave is not implemented yet. Previous files are retained as
`.sav.previous` and `.rtc.previous`. Write failures remain visible rather than
silently exiting. RTC wall-clock synchronization is used only in live play;
scripted accuracy runs never load personal saves or synchronize the RTC.

Save states live in `sdmc:/3ds/vibe-emu/saves/<full-ROM-SHA256>/`. Two checked
files retain the newest valid generation and its predecessor, avoiding reliance
on FAT rename-overwrite semantics. Core state validation checks the ROM and
format before replacing the machine. Loading keeps the game paused and clears
queued audio/video from the abandoned timeline; resume when ready. Quick saves
include cartridge RAM, so a later battery flush persists the restored RAM.

## Graphical menus and player features

The bottom screen uses the existing vibeEmu logo and the Android app's cyan/pink
palette on dark burgundy surfaces in a graphical interface with anti-aliased text,
a consistent icon set, selected-row highlights and five-row pages. D-pad/Circle
Pad navigates, A selects, and touching a row selects it directly. B returns
from Settings or Save states to the pause menu; B/X resumes from the pause menu.
Gameplay shows the static menu/pause hint; ordinary telemetry does not redraw it.

![Gameplay card preview](screenshots/3ds-playing.png)
![Settings rendered with the production menu renderer](screenshots/3ds-settings.png)

Both images are host renders using the production menu renderer and current
frontend view data. Physical LCD readability and touch behavior are checked
separately on the device.

Settings are written automatically using two checked generations, retaining a
valid predecessor if writing is interrupted. Available options:

- **Display size:** Original 160×144 or Full height 267×240, centered on the top
  screen. Full height is the initial live default. It preserves the original
  aspect ratio to the nearest pixel and does not crop. SGB output is 256×224
  original or 274×240 full height, with an optional border toggle. Changing size
  or hiding the SGB border clears the old borders. Nearest remains the default.
- **Volume:** 0–100% in 10% steps, plus independent mute and mono/stereo toggles.
  Left/Right adjusts the selected value; A advances it. These are NDSP output
  controls, leaving the core's generated PCM and accuracy signature unchanged.
- **Save states:** Ten ROM-specific slots, with Save, Load and Undo last load.
  Left/Right changes the selected slot. Slot 1 retains the original quick-save
  files. Every slot keeps two checked generations. Loading stays paused and
  clears queued output; B returns to the pause menu and B again resumes.
  Undo-load retains the prior machine state in memory until another game/reset
  or exit; it is not a persistent state history. Battery RAM is part of states.
- **Screenshots:** Take screenshot writes a checked, native-resolution RGB PNG
  to `sdmc:/3ds/vibe-emu/screenshots/`, using the ROM hash and an unused sequence
  number. Exclusive creation prevents overwrites; if the SDK returns a raw
  existing-file error, the next name is tried after checking that path. Existing
  captures are never overwritten. Display scaling does not
  alter the saved image.

The existing ROM library, reset, explicit battery save, and save-and-exit remain
available. Debugger functions are intentionally outside the handheld player UI.
Sleep/resume, fast-forward, custom palettes, remappable controls and the mobile
adapter remain future port work; this does not claim
complete desktop feature parity.

### System & boot

Settings → System & boot selects Auto, Game Boy, Pocket/Light, Super Game Boy,
Super Game Boy 2, Game Boy Color, or Advance (GB/GBC). Auto follows the cartridge
color flag. DMG offers revisions 0/A/B/C, CGB offers 0/A/B/C/D/E, and AGB offers
original (AGB0) or revised boot identity. Choices apply on **Restart with settings**
or the next game load; changing a menu value does not mutate a running machine.
The same typed core models used by desktop implement these choices.

Boot ROMs → hardware family → file selects a user-supplied BIOS under
`sdmc:/3ds/vibe-emu/bootroms/`, or **Skip boot ROM**. Mono families accept 256-byte
files; CGB/AGB accept 2048-byte compact or 2304-byte mapped dumps. Compact dumps
have the cartridge-header hole inserted before mapping. No Nintendo BIOS is
bundled. Wrong-size files are rejected at selection; missing/invalid selected
files fail before replacing the current game. Boot identity and model must match
when loading a state. Skipping boot uses the core's model-specific post-boot state,
including cartridge-header-dependent MGB/AGB registers.

SGB renders the core's border and palette output. SGB1 keeps its faster 4,295,454 Hz
clock and exact audio generation; only presentation is decimated to fit the LCD.
SGB2 uses 4,194,304 Hz. No core cycles are skipped. This is the Game Boy/SGB
subsystem, not a general SNES emulator.

### Video filters

Settings → Video offers Nearest, Horizontal blur, Bilinear, Scanlines, and LCD
grid. These match the desktop preset choices and affect presentation only;
core framebuffer hashes and generated PCM are unchanged. Linear filters use
cached sampling maps. Original-size sampling has no interpolation effect because
source and destination pixels align. Screenshots retain the unfiltered native
image, including the SGB border; filter/scale preferences affect the LCD output.
Optional filters can cost more CPU time than Nearest on this hardware.

### Link cable over Wi-Fi

Load a game, then open Settings → Link cable. On one device choose **Host
connection**; on the other enter the host's IPv4 address and the same port, then
choose **Join peer**. The default port is 5000. Address and port fields open the
3DS software keyboard. Resume both games to use the cable. The desktop Serial /
Link Cable panel speaks the same BGB 1.4 protocol. Both devices must be reachable
on the LAN, and a desktop listener must be allowed through its firewall.

`crates/vibe-emu-link` owns the protocol implementation shared by desktop and
3DS. Only socket transport differs: desktop uses `std::net`, while Horizon uses
libctru's socket ABI, avoiding the SDK/Rust poll mismatch discovered during
telemetry bring-up. Network I/O stays on a worker. The 3DS/shared harness driver
batches CPU work up to known external bit deadlines, stopping on SB/SC writes;
external pulses retain their instruction-boundary timing. Transport waits yield
to the frontend without advancing guest clocks.
Pause/resume is signaled to the peer. Disconnect before loading/undoing a state;
a local state cannot rewind a remote machine. Changing games/resetting closes
the connection. No automatic reconnect silently resumes an abandoned transfer.
The mobile adapter remains a separate, lower-priority follow-up.

### Reproducing hardware feature checks

Preserve the user's exact state hash, slot, machine cycles and settings, then
return to the **pinned stable launcher**. Build the console and reference tools:

```sh
bash scripts/build_3ds_benchmark.sh
cargo build --manifest-path platform/3ds/Cargo.toml --release --bins --examples
cargo build -p vibe-emu-link --release --example hardware_peer
platform/3ds/target/release/examples/feature_fixture boot /tmp/vibe-boot.gbc
platform/3ds/target/release/examples/feature_fixture sgb /tmp/vibe-sgb.gbc
python scripts/publish_3ds_release.py --rom /tmp/vibe-boot.gbc --workload play --frames 1 --warmup 0
# Use the returned release key below.
python scripts/check_3ds_system.py BOOT_RELEASE --rom /tmp/vibe-boot.gbc --output target/3ds-run/system-validation
python scripts/check_3ds_boot.py BOOT_RELEASE --rom /tmp/vibe-boot.gbc
python scripts/publish_3ds_release.py --rom /tmp/vibe-sgb.gbc --workload play --frames 1 --warmup 0
python scripts/check_3ds_system.py SGB_RELEASE --rom /tmp/vibe-sgb.gbc --mode sgb --output target/3ds-run/sgb-validation
python scripts/check_3ds_link.py
```

These are private, self-authored fixtures. The controllers refuse a mismatched
release/ROM and leave failures visible. The boot controller expects its two test
files to be the only boot files in this development SD catalog; it stops if the
selected filename differs. It leaves the authored files installed but restores
Skip selections. Do not use it over pre-existing personal BIOS selections.

Model checks compare the actual hardware model, clock and cartridge-entry
register signature against the host core. The boot stub leaves a marker before
unmapping at FF50; all seven families must execute it and retain selections on
relaunch. The SGB controller compares native pixels to a host reference and all
20 border/filter combinations to the **actual submitted rotated BGR surface**.
The surface is hashed only on an explicit capture, never every frame. The link
controller exchanges 16 bytes in each direction through two emulated serial
controllers, testing the 2DS as TCP host/serial slave and TCP client/serial master
with normal and fast/double-speed clocks. The desktop peer uses the desktop UI's
shared protocol crate; this is not a TCP echo test. Commercial trading/battle
sessions still need broader coverage.

Evidence is written under each controller's output directory. Restore the user's
original system/boot/filter/audio preferences, redeploy their ROM, load the same
slot, verify the exact saved hash and cycle count, then resume. Never compare live
human input against a deterministic replay signature. Keep SDK and desktop test
results separate from hardware evidence.

### UI architecture and validation flow

`menu.rs` owns a platform-independent `View`, `Row`, icon vocabulary, hit testing
and RGB renderer. `frontend_ctru.rs` supplies the menu/action model, and
`console.rs` converts the same image to the existing RGB565 bottom surface.
Menu descriptions are compared before drawing, so idle menus do not redraw.
`preferences.rs`, `capture.rs` and `video.rs` are host-testable; emulator timing
and Game Boy state remain in the core. The DejaVu Sans raster subset is bundled
with its license in `assets/`; `scripts/generate_3ds_font.py` regenerates it with
Pillow. `scripts/generate_3ds_brand.py` derives header/card images and the
application icon from the existing repository logo assets; the app icon is
embedded in its SMDH/3DSX/CIA metadata. PNG encoding uses the `png` crate. No new runtime font dependency exists.

Render a sample with the production menu renderer without hardware with:

```sh
cargo run --manifest-path platform/3ds/Cargo.toml --example menu_preview
```

The default output is `/tmp/vibe-menu.ppm`. For console inspection, send the
existing `screenshot` harness command and read `bottom.png` alongside `frame.png`.
These captures come from the actual menu model and completed game frame;
physical touch, readability and scanout still require device observation.
Only explicit capture requests transfer these images.

The harness adds `settings`, `states`, `back`, `increase`, `decrease`, `scale`,
`volume`, `mute`, `mono`, `slot`, `undo_load` and `capture_file` commands. Scripted
runs reject player-setting mutations and ignore saved preferences. To validate
full-height rendering under the complete route, publish with
`--workload frontend_test --frames 3600 --display-scale full-height`; the ordinary
script default remains original size. The publisher selects `frontend_scaled`
through the existing workload field so the pinned launcher can still parse the
unchanged config schema. Do not add config fields without launcher version
negotiation: its strict deserializer rejects them before booting the payload.
The live `play` workload always uses saved player settings.

Use `scripts/check_3ds_frontend.py RELEASE_KEY --probe --features` with a fresh
private generated ROM to check settings across relaunch, menu captures, numbered
slot isolation, undo-load and PNG persistence in addition to the existing state
and battery tests. The controller restores initial settings afterward and never
writes these probe saves into a personal game's namespace. Before testing, save
and record the tester's active game, slot, state hash and exact machine cycles;
afterward restore that same slot and verify both hash and cycles before resuming.

## System/link feature validation (2026-11-11)

The feature-pass payload `a3445c2abf1c-cb0e9e6effd3` corrects submenu footer text to **B Back**.
Its only executable-source difference from the replay/link-tested
`a3445c2abf1c-0ae61933f50b` is that label branch; source hashes verify this. [Machine-readable evidence](performance-results/new-2ds-system-link-2026-11-11.json)
records the exact build used for each case and the final executable hash.

- **16 model/revision cases** matched host cartridge-entry register signatures and clocks.
- **Seven boot families** executed and unmapped an authored boot stub; selection
  survived relaunch. Wrong-size selection preserved the paused machine and settings.
- **20 SGB/SGB2 border/filter combinations** matched host native pixels and the
  actual submitted BGR buffer. SGB2, native size, LCD grid and hidden-border
  preferences also survived a relaunch into the final build.
- **Four final-build desktop ↔ New 2DS cable cases** passed both TCP/serial roles,
  using normal clocks and CGB fast clocks with double-speed master operation.
- Root debug/release each passed **1599 tests**, with 41 existing ignored. The
  separate 3DS host debug/release suites each passed **26 tests**; **20 Python/native
  tests** passed. Both workspaces passed formatting and strict Clippy; actual
  Horizon strict Clippy/build passed. Gambatte was not run separately.

The final full-height downstairs/Mom/outdoor replay retained the exact earlier
video, completed-image, PCM, dot-count and PC signatures. It presented all
**12,600 frames** at **59.7508 FPS**, with **76.8773 core FPS** and **1.4002 ms**
mean measured draw time. All **10,125,988 stereo PCM frames** were submitted and
played. The zero-underrun acceptance check still **fails**: one intro underrun
first appeared between frames **3893 and 3948**, matching the pre-feature build's
known problem. This pass does not claim that issue was fixed or claim release-ready
commercial link-game compatibility. The user's exact state hash, cycle count,
slot and original preferences were verified before resuming their game.

## Remote development and acceptance

Keep the stable launcher pinned. The existing Linux toolchain and deployment
loop are documented in [3DS_BENCHMARK.md](3DS_BENCHMARK.md); normal executable
updates do not require FBI or SD-card removal.

Build the console payload and host reference, then run the full deterministic
route through the **frontend's** device loop:

```sh
bash scripts/build_3ds_benchmark.sh
cargo build --release --locked --manifest-path platform/3ds/Cargo.toml
python scripts/publish_3ds_release.py --workload frontend_test --frames 3600
python scripts/deploy_3ds_release.py RELEASE_KEY
```

`frontend_test` uses the downstairs/Mom/outdoor input stream and finite,
fresh-cartridge sessions. It requires the same exact signatures, all frames and
PCM completed, zero underruns and full-rate presentation as the original harness.
The finite `intro`, `room` and `outdoor` modes remain available for comparisons.

For interactive development, publish `--workload play`. Its reference is only a
publication sanity check: live input is **not** labeled a verified deterministic
run. The console starts at the ROM library and continues indefinitely once a
ROM is selected. Telemetry keeps bounded frame-time history and reports the
active ROM separately from the deployment's ROM identity.

The authenticated LAN command API supports `play` (open the managed ROM), `menu`,
`resume`, `library`, `up`, `down`, `confirm`, `save_state`, `load_state`, `reset`,
`save_battery`, `screenshot` and `return_launcher`. State-changing commands are
acknowledged only after their operation finishes. Return-to-launcher is verified
by a fresh launcher heartbeat instead of an application acknowledgement.

To exercise actual SD persistence without touching personal saves:

```sh
python scripts/check_3ds_frontend.py --make-probe target/3ds-run/frontend-probe.gb
python scripts/publish_3ds_release.py --workload play --rom target/3ds-run/frontend-probe.gb
python scripts/check_3ds_frontend.py RELEASE_KEY --probe
```

The tiny generated MBC1 battery ROM has a fresh identity and increments a stored
byte once per boot. The controller checks the static gameplay hint, menu navigation,
quick-save/load identity and restored cycles, battery RAM across reset and
process relaunch, and return to the stable launcher. Receipts stay under
`target/3ds-run/frontend-check-*.json`. This verifies persistence and control
flow, not general game accuracy or physical button feel.

Run the full root debug/release suite and strict Clippy, plus the excluded
`platform/3ds` workspace's debug/release tests and Clippy. The build script runs
actual Horizon Clippy. Run `python -m unittest discover -s scripts/tests` for
host/native tooling. Preserve exact manifests and test receipts before another
build; update the results only after the current executable passes on hardware.

## Graphical frontend checkpoint — 2026-11-11

Build `a3445c2abf1c-efba476ac4d0` adds the branded menu/card, centered X prompt,
full-height output, persistent settings, ten slots, undo-load and PNG capture.
The device probe passed settings across process relaunch, exact save/load cycles,
undo-load, original-slot isolation, two distinct PNG files and recovery from an
unsupported command. Steady gameplay kept the bottom card unchanged.

The full-height route completed all 12,600 frames and all 10,125,988 stereo PCM
frames, matching both video signatures, audio, samples, dots and PC exactly.
It measured **77.42 core FPS / 59.73 presented FPS**, with one bottom-card draw.
However, it still recorded **one audio underrun near the intro transition around
frame 3900**, so the strict deployment acceptance gate correctly rejected it.
Full-height scaling is available, but uninterrupted playback through that
transition is not yet validated. This is not a release-readiness claim.

The same final executable also completed the original-size route at **77.72
core / 59.73 presented FPS**, with identical signatures and all frames/samples,
but again one intro underrun. Native drawing cost was **0.62 ms**, essentially
the earlier 0.62 ms sample. The gap is therefore not exclusive to scaling; its
underlying cause remains unisolated. The earlier tear-fix build passed this route
without an underrun. Feature/persistence checks pass, but audio-continuity
acceptance is a known regression requiring a separate performance follow-up.

The renderer uses separately compiled fixed-size paths: original mode avoids
scaling work, and full-height row mappings are computed at compile time. ARM
assembly inspection confirmed that neither path calls software integer division;
the earlier generic scaler had three division call sites inside its loops.
Repeated scaled columns are copied, and borders are cleared only when required.
Full-height copy/flush time averaged **1.43 ms** in the outdoor window, versus
2.47 ms in the initial implementation (about 42% less drawing time). These are
individual exploratory samples, not controlled performance medians or a core
speedup claim. Completed-image and historical accuracy signatures stayed exact.

A per-buffer source-image/damage cache was discarded because it increased
outdoor drawing cost. A smaller completed-image revision cache also failed the
audio continuity gate in both sizes and was removed. Seven/eight-packet audio
startup trials also failed to
remove the underrun and were reverted. Audio retains **eight packets of capacity
and six-packet startup**, and video retains ten buffers/eight-frame startup.
Do not grow these queues without checking physical responsiveness again.

Full root debug/release checks passed **1,598 tests each, 41 ignored**. Separate
frontend checks passed **20 each**, and **18 Python/native tests** passed. Strict
workspace, frontend and Horizon Clippy and formatting passed. Gambatte was not
run. See the [source manifests and receipts](performance-results/new-2ds-graphical-frontend-2026-11-11.json)
for feature checks, failed experiments and exact output evidence.
The tester's saved position was restored and verified at exactly
**2,915,419,584 machine cycles**, with the same ROM and checked state hash,
before returning live control. No FBI reinstall was needed for these iterations.

## Completed-frame capture follow-up — 2026-11-11

Scrolling exposed a horizontal split near the lower part of the emulated image.
The frontend had been copying the working PPU framebuffer after a fixed
70,224-dot budget. Once a game restarted its LCD, or a state restore rebased
that budget, this observation could occur partway through drawing the next
frame. The submitted image then contained portions of two Game Boy frames.

The session now retains the completed image at each `frame_ready` notification,
before clearing the flag and continuing emulation. Both console presentation
paths and remote screenshots use that retained image. Core timing, input
budgets, audio generation and the smaller queue capacities are unchanged.
Restoring a state clears the retained image until the next completion rather
than displaying pixels from the abandoned timeline. This costs one additional
160×144 RGB buffer (90 KiB), without adding a display queue slot.

`video` remains the historical fixed-budget hash for comparisons with existing
accuracy receipts. The additional `display_video` signature covers the actual
completed images supplied to presentation. New host/device references must
match both. Historical references without this field remain usable for rollback
but cannot validate the new display stream. A regression ROM alternates a solid
background at VBlank; independent instruction stepping verifies complete images
while deliberately offset budgets demonstrate the old mixed-frame output.

Build `a3445c2abf1c-a48c82ba5a2a` passed the full 12,600-frame hardware route:
**79.01 core FPS**, **59.72 presented FPS**, all 10,125,988 stereo PCM frames
played, zero underruns and zero normal bottom-screen redraws. The historical
video/audio/dot/sample/PC signatures remained identical to the earlier build;
the new completed-image hash `b04baa56a50d8c6f` matched the host. Root debug and
release suites each passed 1,598 tests (41 ignored); the separate frontend
suites each passed 15, and the host/native tooling passed 17. Workspace,
frontend and Horizon Clippy passed. See the
[retained receipt](performance-results/new-2ds-completed-frames-2026-11-11.json).
The tester's newly saved state was restored at exactly 2,466,618,000 cycles.
The tester confirmed **the tear is gone and audio is smooth** when scrolling
on the physical screen. This observation complements the automated hashes,
which cannot verify LCD scanout on their own. The earlier menu flicker remains
unclassified.

## Earlier latency checkpoint — 2026-11-11

Build `a3445c2abf1c-ec08fa1ea82f` established the smaller queues. Two full 12,600-frame route
runs reached **80.98 core FPS** and **59.73 presented FPS**, with zero audio
underruns, zero submissions over 2 ms late, and **zero bottom-screen redraws**
during normal replay. All frames and 10,125,988 stereo PCM frames completed per
run; measured video/audio, sample count, dots and PC matched the preserved host
reference exactly. A separate intro run also passed. These are acceptance
samples, not controlled optimization medians.

The live hardware controller verified quick-save readback, exact restored cycle
position, battery persistence across reset and process relaunch, blank gameplay,
menu transitions and recovery from an unsupported command. A synthetic battery
ROM isolated these checks from personal game saves. The tester confirmed that
physical controls worked, then reported input delay in the initial frontend.

The follow-up reduced audio capacity from twelve to **eight 1024-stereo-frame
packets**, and display allocation from sixteen to **ten buffers** (~2.75 MiB).
Prefill stays at six audio packets / eight video frames (128 / ~134 ms of
emulated output). Across the matched outdoor window, sampled median audio queue
depth fell from **246.9 ms to 158.0–159.4 ms**, and video backlog from **15 to
9 frames**. The tester's live baseline showed about 238 ms / 14 frames; these
are different observations of the same earlier queue configuration. These
counters measure software buffering, not physical input-to-photon latency.

The tester's exact checked state was restored after the experiments. They
reported the new controls were **noticeably improved, with smooth audio**.
Further latency reduction remains useful, but the smaller queues retained all
frames/samples and passed the transition-heavy route twice without underruns.
The display deadline calculation also now avoids an intermediate overflow after
roughly 4.5 hours; its arithmetic is checked against a 128-bit reference through
the full 32-bit frame range. This is not a multi-hour hardware endurance test.

Both root profiles passed **1598 tests**, with 41 existing ignored; both nested
profiles passed **14 tests**, and **16 Python/native tests** passed. Formatting
and strict Clippy passed, including actual Horizon Clippy/build. The
save-load continuation test compares full machine state and exact audio through
varying instruction/frame boundaries. All current production/test source hashes
match the final device build manifest.

[Machine-readable evidence](performance-results/new-2ds-frontend-2026-11-11.json)
pins manifests, scripts, signatures, live save checks, error handling, latency
observations and test logs. Gambatte remains separate and was not run.

## Filter/link performance implementation

The filter renderer uses packed 32-bit framebuffer writes, a cached horizontally
interpolated column, and a fused scanline/grid effect. This avoids repeated byte
writes and attenuation passes over uncached LINEAR memory. A frozen scalar
reference checks every output pixel for all five filters at GB/SGB dimensions
and both display sizes; the optimization does not change sampling or colors.

The shared link driver's opted-in endpoint permits CPU/peripheral batching while
SC is idle. An SC start ends that batch; active transfers retain instruction
polling. Its clock adapter distinguishes total elapsed dots from the final
instruction's transfer dots, so an idle batch cannot retroactively clock a new
slave transfer. Desktop endpoints that do not use this adapter remain
conservative. The Horizon worker sleeps 1 ms when idle and retains its shorter
active-transfer polling interval. See the
[reproducible performance controller](PERFORMANCE_WORKFLOW.md#3ds-filter-and-connected-idle-profiling).

The managed-only `state_chunk` command reads the selected save slot in bounded
chunks for host backup; it accepts only an offset, not an SD path. Use
`scripts/backup_3ds_state.py` to verify and assemble the backup. This also helped
identify a preexisting save validator bug: period-zero audio envelope triggers
can reload a timer of nine immediately before an envelope sequencer step. The
validator now accepts that legitimate value, with a save/load continuation test
covering DMG, MGB, CGB and AGB. Existing state bytes do not need conversion.

Interactive sessions now report `not_measured_live` for the two rolling video
hashes. Computing them cost roughly 1.1 ms per frame on the console even though
live input has no deterministic reference. All emulated pixels, completed-frame
copies, PCM generation, audio accounting and frame-time telemetry remain active.
Finite scripted runs still hash every measured video/completed frame and PCM
sample; explicit captures still hash the actual submitted framebuffer. A host
regression test compares live and finite execution for identical pixels, machine
snapshots and PCM, and independently recomputes the finite video hashes.

The final lag-fix payload is `a3445c2abf1c-29db41ef799f`. All five filters and an
idle cable sustained approximately 59.6–59.7 presented FPS with zero underruns
in their live checkpoint runs; the longer combined Bilinear/idle-link case also
passed. Four real desktop/2DS transfer cases passed. The deterministic route
retained every expected signature and presented all frames, but still hit the
known single intro speaker underrun. See [measured results and limits](PERFORMANCE.md#new-2ds-filter-and-idle-link-lag-fix-2026-11-12).
