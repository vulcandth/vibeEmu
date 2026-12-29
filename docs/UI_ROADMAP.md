# Remaining UI work

## Desktop UI and debugger

- [x] Use compact Play and temporary Picture only windows, with an adjustable
  status bar and keyboard access to the desktop menus.
- [x] Share menu commands, shortcuts, field validation, dialog buttons and
  secondary windows. Use native macOS menus and platform icon packaging.
- [x] Restore dock layouts and return detached tools to their previous
  groups. Keep the player compact when following a link from another tool.
- [x] Add the Event Viewer, instruction and routine profiling, interval
  timing, caller and callee views, and CSV export.
- [x] Add the Sound Viewer with synchronized channel graphs, solo and
  mute controls, sample inspection and links to registers and events.
- [x] Add opt-in exception breaks and [check the debugger commands](DEBUGGER.md#check-the-debugger-against-bgb)
  with keyboard tests, a real worker and independent BGB stops.
- [x] Link disassembly, RGBDS symbols, byte and register edits, conditional
  breakpoints, watchpoints and video inspection.
- [x] Include an offline Help reader, an author’s note, links to other
  emulators and searchable third-party licenses.
- [x] Exercise workflows on the [RGBDS demo](../examples/cloudrise/) and
  compare [curated desktop screenshots](screenshots/) in CI.
- [x] [Measure Play frame preparation](screenshots/README.md#measure-play-frame-preparation)
  using the same Cloudrise frames and settings before and after the
  rendering change.
- [x] Ship [original startup ROMs](../crates/vibe-emu-frontend/firmware/)
  on desktop and Android with per-model file overrides and a skip option.

## Implementation follow-ups

- [ ] Complete customizable application/controller bindings and keyboard-only navigation.
- [x] Build a responsive [Android player](ANDROID.md) with an offline demo,
  game details, favorites, search, recent artwork and save backups.
- [x] Validate cartridge capabilities, mobile adapter settings and battery
  files through the Android JNI bridge.
- [x] Share [network link play](DESKTOP.md#network-link-cable) across
  desktop and [Android](ANDROID.md#network-link-cable). Test clock roles,
  peer pauses, transfer data and cancellation with original RGBDS cartridges.
- [x] Track [RetroAchievements in Casual mode](DESKTOP.md#retroachievements)
  on desktop and [Android](ANDROID.md#retroachievements).
- [x] Host and join [DMG-07 rooms](DMG07.md) from desktop and Android.
- [x] Collect [Game Boy Printer](DESKTOP.md#game-boy-printer) prints and
  export PNG files on desktop and Android.
- [ ] Replace remaining numeric JNI commands and JSON replies with typed operations.
- [ ] Check sustained frame pacing on physical displays at different
  refresh rates with audio enabled.
- [ ] Add content-derived ROM identities, global/game overrides, inherited-value UI,
  migrations, and defaults for the remaining settings categories.
- [x] Add editable touch controls, haptics, gamepad and keyboard remapping
  and a test layout on Android.
- [x] Capture Android screenshots with optional display filtering and SGB
  borders, copy and share them, and preview compatible save slots.
- [ ] Add controller profiles, manual player assignment, rapid fire and motion sources.
- [x] Share hardware selection, revision checks and save compatibility across
  desktop and Android. Keep each player's existing revision defaults.
- [x] Choose monochrome presets or edit four colors on desktop and Android.
  Preview Android colors on a standalone Cloudrise frame.
- [ ] Finish palette import/export, LCD-off colors, additional scaling and
  border policies and remaining desktop screenshot options.
- [ ] Add memory and register edit history, expressions beyond the existing
  watchpoint value filter and a diagnostic console.
- [ ] Add audio device, rate and latency controls.
- [x] Save changed battery RAM during desktop play. Offer another location
  if the final write fails. Support import, export and recovery. Show slot
  thumbnails and local time.

## Save states

- [x] Implement core-owned versioned snapshots for all models and mapper state,
  CPU/MMU/PPU/APU/timer/DMA/serial/input, RTC, SGB and hybrid borders.
- [x] Restore all cartridge SRAM by default; atomically preserve a pre-load
  recovery state for undo and conflict recovery, including after restart.
- [x] Add ten slots, quick/recovery slots, metadata, import/export and undo-load
  on desktop and Android. Reject link/Mobile Adapter sessions in the core.
- [x] Add automated round-trip, continuation, SRAM/recovery, failure-path, desktop
  worker/render and Android JNI/dialog coverage.
- [x] Bound imported audio phases, cover storage/import failure paths, and keep
  States/Help visible at default desktop 2x size and in wrapped layouts.
- [x] Make Android Quick actions discoverable, confirm replacement/load, return to
  gameplay after restore, and retain visible errors and pending work across rotation.
- [x] Keep an automatic session for each Android library entry, separate from
  Quick, numbered and recovery slots. Offer a title-screen start and a manual
  state picker. Boot with the current in-game save after an import or ROM replacement.
- [ ] On Windows, macOS and Linux, cancel imports and exports and reopen the
  [state browser](SAVE_STATES.md) while a file operation is pending.
- [ ] On Android hardware, check the state picker with a cloud provider,
  a controller and a restart after the OS terminates the process.
- [ ] Check recovery from interrupted writes on the target storage devices.

## Verification requiring Matthew or another tester

- [x] Verify Windows tab drags, splits, grouping and layout restoration after restart.
- [x] Exercise Play, Picture only, Develop and Settings on Linux X11 at 100% and 150%.
- [x] Exercise Play, Picture only, Develop, fullscreen and Settings on a private
  headless Wayland display (Sway, floating windows) at 100% and 200%.
- [ ] Check live AppKit menus and the Dock on macOS and exercise docking,
  keyboard navigation and multiple physical monitors on macOS and Wayland.
- [x] Exercise Android activity recreation, quick focus changes, rotation,
  multi-touch, save previews, undo and picker cancellation on a virtual phone.
- [ ] Check Android process termination, split windows, controller reconnects,
  physical haptics and TV navigation on supported devices.
- [ ] Complete release smoke tests on supported desktop and Android devices.
- [ ] If the SGB2 TRN Stress crash recurs, provide its crash report and reproduction
  steps. The prior title-screen and controller-input probes did not reproduce it.

## Deferred implementation

- [ ] Add bounded rewind, deterministic recording/replay for reverse execution,
  cheats, and cheat search.
- [ ] Add advanced display/color/audio effects, WAV/stem and PNG-sequence recording.
- [ ] Add paired local machines, camera, MBC7 motion/rumble, infrared and SGB PAL.
