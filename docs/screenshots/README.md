# Desktop gallery

These pictures use [Cloudrise](../../examples/cloudrise/), a Game Boy,
Game Boy Color and Super Game Boy game built with RGBDS. Press **Start**
to play Air Mail or **B** for the free flight shown in these captures.
For just the game, use [F12 in the player](../HELP.md#screenshots).

## Play

![First launch with no game loaded](welcome.png)
![Speed submenu beside the Emulation menu](speed-menu.png)
![The quick game menu over Cloudrise](game-menu.png)

The game fills the space between the menu and the optional status bar.
The player starts at 2×. **View → Window Scale** offers 1× through 6×.

![The 2× player showing a kitten flying over the coast in color](play.png)
![The same frame on the original Game Boy in four shades](play-dmg.png)

**Video & Colors → CGB colors** changes the picture during play.
Both examples below use the same Game Boy Color frame.

![Game Boy Color LCD approximation](play-cgb-lcd.png)
![CGB pixels mapped to the Classic palette](play-cgb-palette.png)

The Super Game Boy adds a 256 × 224 seaside frame. The two captures below
show the adapter’s four screen palettes and the same border around the
full Game Boy Color scene.

![Cloudrise on Super Game Boy](play-sgb.png)
![Game Boy Color with the initial SGB border](play-sgb-color.png)

![The 1× picture-only player](picture-only.png)

**View → Picture Only** hides both bars for a 160 × 144 client area
at 1×. Right-click the game to bring them back.

Open **Tools → Print Gallery** to browse pictures printed by your games.
These three postcards came from pressing **A** in Cloudrise with the
[printer](../DESKTOP.md#game-boy-printer) connected.

![Cloudrise postcards in the print gallery](print-gallery.png)

[Android print gallery](android-prints.png) · [Save and share a print](android-print.png)

## Cheat codes

![Per-game cheat switches](cheats.png)
![Editing a Game Genie code](cheat-editor.png)

[Android list](android-cheats.png) · [Add a cheat](android-cheat-new.png) ·
[Review a code](android-cheat-editor.png) ·
[Formats and examples](../CHEATS.md)

## RetroAchievements

Open **Emulation → Achievements** or **Pause → Achievements** on Android.
The list uses a [local sample](../../crates/vibe-emu-achievements/tests/fixtures/achievements.json).
The gallery never signs in to a real account.

![Desktop sign-in](achievement-login.png)
![Locked and unlocked achievements with a progress counter](achievements.png)
![New unlock below the game picture](achievement-unlock.png)

[Android sign-in](android-achievements.png) ·
[Android sample list](android-achievement-list.png) ·
[Player guide](../DESKTOP.md#retroachievements)

## Develop

![Disassembly, registers, stack, game and memory in Develop](develop.png)

The [debugger walkthrough](../DEBUGGER.md) follows a change to the
horizontal scroll register from a scanline to the instruction responsible.

Press **F9** (**Cmd+P** on macOS) to run. The listing keeps the selected address and its bank
while the game, registers and memory advance. After a breakpoint, click
the picture to continue.

![Running Cloudrise with the ScrollLayer routine and its local labels held in view](develop-running.png)

Right-click the **Game Preview** tab and choose **Open in Separate Window**.
The preview opens at the player’s scale. After a manual pause, click
**Paused** to resume.

![Floating Game Preview with a manual pause and a button to return to Develop](game-preview.png)

**Tools → Detached Debugger** combines Disassembly, Registers and Memory
in a separate window. Follow a stack return address or inspect a byte
without opening another window.

![The detached debugger at a VBlank interrupt](debugger.png)

Use **Columns** to fit more assembly in a narrow panel. Hiding addresses
and instruction bytes leaves the breakpoint gutter and stop marker intact.

![Disassembly with addresses and instruction bytes hidden](debugger-columns.png)

[Symbol suggestions](symbol-suggestions.png) show the bank and address
of each matching RGBDS label. Type a prefix in any letter case.

Select an instruction and press **Shift+F2** to add a condition. Here
the debugger checks line 123 and the low two bits of A.

![Conditional breakpoint on the instruction that changes SCX](condition.png)

This is the Linux dialog. On [Windows](condition-windows.png) the
primary button goes to the left of Cancel. On macOS it goes to the right.

### Event Viewer

[Dark theme](event-viewer.png) · [Light theme](event-light.png)

The background bands show LCD phases. Each marker matches the color of
its source and the stripe beside its row in the event list.

![Horizontal scroll writes over the LCD timing chart](event-scroll.png)

The vertical band of green marks follows the water’s ripples. On line
123 the selected write changes SCX from $FD to $01. The gaps in the
balloon show the time the display hardware spent fetching sprites.

![Time between writes on lines 123 and 125](event-interval.png)

### Profiler

![Routine timings and the fraction of frame time in each routine](profiler.png)

A single display frame contains 25 calls to Ripple. The table separates
each routine’s own work from the time it spent in callees.

![Instructions in Ripple and their individual timing](routine.png)

![Call tree with the Flight routine expanded](call-tree.png)

![Timing from Scanline to ScrollLayer.done](timing.png)

### Sound Viewer

![Pulse, wave and noise channels playing Headwind](sound.png)

Click a trace to freeze all four channels. In this example, the shared
cursor shows the values at sample 453. Solo lets you listen to one channel
while all four waveforms remain visible.

![Frozen waveforms with the first pulse channel soloed](sound-frozen.png)

### Small windows

The Event Viewer, Profiler and Sound Viewer fit in 320 × 240 tool windows.
Switch between **Chart** and **Events** to see the full event list.
Use **Options** for recording settings and export.

![Event Viewer in a small window](event-compact.png)
![Profiler in a small window](profiler-compact.png)
![Four waveforms in a small window](sound-compact.png)

## Inspection

![Following the lighthouse tile in the background map](video-map.png)

![Tile $B9 with its reference in the map](video-tiles.png)

![Sprite 17 selected in the OAM grid and outlined on the game screen](video-sprites.png)

![Background and sprite palettes with the selected RGB555 value](video-palettes.png)

![Watchpoints for the scroll register and current line](watchpoints.png)

![A scroll write and the resulting stop four dots later](event-break.png)

The Water scroll rule matches a write of $01 to SCX. In the captured
frame the bus write occurs on line 123 at dot 374. The stop marker at
dot 378 follows the completed instruction.

## Startup

These 3× LCD captures come from the [original startup programs](../../crates/vibe-emu-frontend/firmware/).
The first shows Cloudrise in Color. The second uses a monochrome header
and **Right + A** to preview four colors. The regular interface checks
start at the cartridge so startup timing never changes the frames they compare.

![Color startup](startup.png)
![Palette preview](startup-palette.png)

## Settings, saves and credits

![Light theme showing general settings](settings.png)
![Sampling, screen effects and CGB colors](video-settings.png)
![Audio output and fast-forward mode](audio-settings.png)

[Android settings](android-settings.png) · [Video & Colors](android-video.png) · [Audio and fast-forward](android-audio.png)

![Keyboard bindings and application shortcuts](controls.png)
![A controller test with the bottom face button and left stick up](controller.png)

![System and boot ROMs with a pending change to built-in startup](system-boot.png)

![Listen or connect in the network link cable settings](link-cable.png)

The [network link cable](../DESKTOP.md#network-link-cable) can pair the
desktop app with [another player on Android](android-cable.png).

![Four Player Adapter lobby with player numbers and status](four-player.png)

[Host a room](../DESKTOP.md#four-player-adapter) on either platform.
[Android players](android-room.png) can also join a desktop host.

![Mobile Adapter GB device and connection settings](mobile-adapter.png)

In **Settings → Peripherals**, select **Mobile Adapter** as the serial
device. See [Mobile Adapter GB setup](../DESKTOP.md#mobile-adapter-gb)
for the network settings and Android controls.

![Settings for breaking on hardware exceptions](exceptions.png)

![Save state slot details and actions](save-states.png)

![Options if the in-game save cannot be written on close](save-error-compact.png)

![Manual update check on the current stable build](updates.png)

![Searching the offline guide for a routine timing example](help-search.png)

![The author’s note, credits and links to SameBoy and BGB](about.png)

## Reproduce the gallery

From the workspace root, run the interaction tests first. They use an
isolated profile under `target/ui-tests/`, bundled fonts and the checked-in demo.
The test-only `tempfile` dependency removes each profile when its test ends.
They need no window, sound card, assembler or graphics adapter.

```sh
cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui visual_tests
```

To render PNGs, use a wgpu adapter or Mesa’s software Vulkan driver.

```sh
cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui visual_tests::screenshots -- --ignored --exact --nocapture
```

Look in `target/ui-screenshots/` for the complete set. It includes
additional menu sizes, dropdowns, the docked and expanded viewer, call
tree, timing intervals, conditional breakpoints, tile references, palettes,
the first launch screen, help and license search. The compact previews
exercise the minimum detached tool size of 320 × 240. Set `VIBE_UI_SCREENSHOTS`
to an absolute directory to store a separate review set. Only the app’s
content is captured. Title bars, system menus and file pickers require
a check on the corresponding desktop.

### Share a gallery

After rendering the PNGs, run the following command from the workspace root.

```sh
python scripts/build_desktop_gallery.py
```

Open `target/ui-screenshots/vibeEmu-gallery.html` in a browser. The file
includes the screenshots and captions and works offline. Use Left and
Right to move between pictures, **Actual size** to inspect a detail and
**Save PNG** to keep the original capture. Share the HTML file on its own.

The script reads the same `VIBE_UI_SCREENSHOTS` directory as the renderer.
It packs just the named Cloudrise views, including the breakpoint editor,
interval timings and offline readers. Edit the `TOUR` list in
[the gallery script](../../scripts/build_desktop_gallery.py) to change the
order or captions. The other captures remain available as individual PNGs.

### Review changes

Set `VIBE_UI_COMPARE=1` on Linux or Windows for the rendering command
to compare the curated images above. The breakpoint dialog has separate
references for the two button orders. Review macOS captures separately
because text sizes and shortcuts differ.

Linux CI runs this check with Mesa and uploads the PNGs and
offline gallery as **desktop-previews** for 14 days, including on a
comparison failure.

The test checks every game pixel at 1× through 6× and reports changed image
dimensions or the bounding box of a visible difference in the curated
frames. Small differences at rasterized edges are tolerated. See
[the comparison code](../../crates/vibe-emu-ui/src/visual_tests/baseline.rs)
for thresholds and filenames.

When a change is intentional, inspect the new captures at their original
size. Check the full text, alignment, edges, disabled controls, cursor
and popup positions. Copy just the approved PNGs here and repeat the
comparison. Keep the remaining previews in the build artifacts.

### Measure Play frame preparation

Run the following release test separately from the screenshot check.
It replays 120 Cloudrise frames after 12 warm-up frames at each scale,
then repaints the last picture 120 times. It measures frame reception,
texture preparation, egui layout and tessellation on the CPU. Emulation,
disk I/O, GPU execution and display synchronization are outside the timer.

```sh
cargo test --locked --release -p vibe-emu-ui --bin vibe-emu-ui visual_tests::render::play_frame_preparation -- --ignored --exact --nocapture --test-threads=1
```

The nearest-neighbor renderer now lets the GPU scale the 160 × 144
picture. During development we compared it with the earlier CPU scaling
path on the same Windows 11 x64 system with Rust 1.98.1. These are
median times per new frame from seven pairs of runs, alternating which
build went first. The byte counts cover only the game texture.

| Window scale | CPU scaling | Native texture | Bytes before | Bytes now |
| --- | ---: | ---: | ---: | ---: |
| 1× | 196.7 µs | 100.4 µs | 92,160 | 92,160 |
| 2× | 623.7 µs | 97.8 µs | 368,640 | 92,160 |
| 4× | 2,643.5 µs | 96.4 µs | 1,474,560 | 92,160 |
| 6× | 5,537.3 µs | 95.5 µs | 3,317,760 | 92,160 |

With unchanged settings and no new frame, a repaint uploads zero game
texture bytes at every tested scale. Timings vary by system. Follow the
[playback workflow](../PERFORMANCE_WORKFLOW.md#measure-desktop-playback)
to time the worker and UI together or measure the core on its own.

### Measure desktop playback

Follow the [playback workflow](../PERFORMANCE_WORKFLOW.md#measure-desktop-playback)
to compare the core, desktop worker and actual window. A useful first
check is to hold Space with a 1,000% limit. On the machine below,
both builds ran Cloudrise at about 597 emulated frames per second. The
old status bar reported **151 FPS** because it counted pictures admitted
to a short queue. The new one reported **597 FPS**. Only the newest
picture needs to reach the display.

These are medians of [five paired runs](../benchmarks/2026-12-21-desktop.json)
with CGB Cloudrise on Windows 11, Core i5-9600K, RTX 3060, Vulkan and
Rust 1.98.1 release builds. We alternated which build ran first. Each
case had one second of warm-up and four seconds of measurement.
Controller polling stayed active when a different window had focus.
Each pair shows `c9c143c` → revised player.

| Workload | Emulated FPS | Fresh pictures/s | 95th percentile UI interval |
| --- | ---: | ---: | ---: |
| Play | 59.7 → 59.7 | 58.7 → 59.7 | 17.8 → 17.4 ms |
| Play, 10× | 597.2 → 597.3 | 59.9 → 59.7 | 17.7 → 17.3 ms |
| Play, uncapped | 2,588 → 2,650 | 42.1 → 59.7 | 68.1 → 17.2 ms |
| Develop | 59.7 → 59.8 | 58.9 → 59.8 | 17.9 → 17.6 ms |
| Develop, uncapped | 2,597 → 2,464 | 29.4 → 59.9 | 96.2 → 18.4 ms |
| Play with debugger | 59.7 → 59.8 | 57.7 → 59.8 | 18.2 → 17.8 ms |
| Play with live events, uncapped | 543.4 → 561.1 | 12.0 → 59.8 | 256.1 → 17.5 ms |

Temporary timers counted completed worker frames and UI passes that
picked up a fresh picture. The timers also measured time between UI
passes. We set the worker speed directly to include an uncapped run
on the old build. Its settings exposed only the percentage limit.

In uncapped Play the 95th percentile of time in the input handler
fell from 66.2 ms to 4 µs. Controller polling used to wait for the
worker to release the machine. The player can now read the multiplayer
mode it saved when loading the ROM. This measures the input handler
alone. Display and device latency depend on the hardware.

Uncapped Develop gave up about 5% of its peak emulation speed in these
runs while picking up twice as many pictures per second. Live event
capture still costs CPU time on every instruction. For maximum speed,
freeze the viewer or close it. The separate core run with audio
processed 2,626 FPS (median of seven runs) with identical final video,
audio, dot counts and PC. Results will vary with the game and system.

### Window presentation

The comparison above used the same default display queue on both builds.
We then tried a separate change to how wgpu presents windows. When a
driver offers **Mailbox**, the app can replace a queued picture with a
newer one before the display refreshes. Other wgpu surfaces keep the
default **AutoVsync** mode. The OpenGL fallback is unchanged.

The [same data file](../benchmarks/2026-12-21-desktop.json) includes
three paired runs at normal speed on the Windows Vulkan device. Each
used one second of warm-up and three seconds of measurement. The middle
run tested Mailbox first. These are median 95th-percentile intervals
between UI passes, with the windows at rest.

| Open windows | AutoVsync | Mailbox |
| --- | ---: | ---: |
| Play | 17.3 ms | 17.2 ms |
| Play and Settings | 31.2 ms | 17.4 ms |
| Play and debugger | 33.5 ms | 17.3 ms |
| Play and live Event Viewer | 33.6 ms | 17.4 ms |
| Play, debugger, video, sound and live events | 21.2 ms | 17.6 ms |

Dragging a window by its title bar is a separate case. During manual
Windows checks, the worker kept running at about 59.7 FPS, but both
presentation modes occasionally went more than 100 ms between UI
passes while dragging.
