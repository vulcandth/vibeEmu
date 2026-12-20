# Desktop gallery

These pictures use [Cloudrise](../../examples/cloudrise/), a Game Boy
and Game Boy Color demo built with RGBDS. The gallery renders the user
interface and the game together. Click any image to open the full-size
capture. For just the game, use [F12 in the player](../HELP.md#screenshots).

## Play

![First launch with no game loaded](welcome.png)
![Speed submenu beside the Emulation menu](speed-menu.png)

The game fills the space between the menu and the optional status bar.
The player starts at 2×. **View → Window scale** offers 1× through 6×.

![The 2× player showing a kitten flying over the coast in color](play.png)
![The same frame on the original Game Boy in four shades](play-dmg.png)

![The 1× picture-only player](picture-only.png)

**View → Picture only** hides both bars for a 160 × 144 client area
at 1×. Right-click the game to bring them back.

## Develop

![Disassembly, registers, stack, game and memory in Develop](develop.png)

The [debugger walkthrough](../DEBUGGER.md) follows a change to the
horizontal scroll register from a scanline to the instruction responsible.

**Tools → Detached debugger** combines Disassembly, Registers and Memory
in a separate window. Follow a stack return address or inspect a byte
without opening another window.

![The detached debugger at a VBlank interrupt](debugger.png)

Select an instruction and press **Shift+F2** to add a condition. Here
the debugger checks line 123 and the low two bits of A.

![Conditional breakpoint on the instruction that changes SCX](condition.png)

This is the Linux dialog. On [Windows](condition-windows.png) the
primary button goes to the left of Cancel. On macOS it goes to the right.

### Event Viewer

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

![Sprite 17 selected in the OAM grid and outlined on the game screen](video-sprites.png)

![Watchpoints for the scroll register and current line](watchpoints.png)

![A scroll write and the resulting stop four dots later](event-break.png)

The Water scroll rule matches a write of $01 to SCX. In the captured
frame the bus write occurs on line 123 at dot 322. The stop marker at
dot 326 follows the completed instruction.

## Settings, saves and credits

![Light theme showing general settings](settings.png)

![Settings for breaking on hardware exceptions](exceptions.png)

![Save state slot details and actions](save-states.png)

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
texture bytes at every tested scale. Timings vary by system. Use the
[core performance workflow](../PERFORMANCE_WORKFLOW.md) to measure the
emulator itself.
