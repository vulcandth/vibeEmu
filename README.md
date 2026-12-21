# vibeEmu
[![GitHub License](https://img.shields.io/github/license/vulcandth/vibeEmu)](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)
[![Codecov](https://img.shields.io/codecov/c/github/vulcandth/vibeEmu?label=core%20coverage)](https://app.codecov.io/gh/vulcandth/vibeEmu)
[![Crates.io Version](https://img.shields.io/crates/v/vibe-emu-core?label=vibe-emu-core)](https://crates.io/crates/vibe-emu-core)
[![docs.rs](https://img.shields.io/docsrs/vibe-emu-core)](https://docs.rs/vibe-emu-core)

vibeEmu runs Game Boy and Game Boy Color games on desktop and Android.
The [Rust core](crates/vibe-emu-core/) also works on its own, with no
third-party dependencies.

[Build](BUILD.md) · [User guide](docs/HELP.md) · [Debugger](docs/DEBUGGER.md) · [Screenshots](docs/screenshots/) · [Save states](docs/SAVE_STATES.md) · [ROM tests](TEST_STATUS.md) · [Performance](docs/PERFORMANCE.md) · [Licenses](THIRD_PARTY_LICENSES.md)

<p align="center">
  <a href="docs/screenshots/play.png"><img src="docs/screenshots/play.png" alt="Play showing a kitten flying a balloon over the sea in Cloudrise" width="300" /></a>
  <a href="docs/screenshots/develop.png"><img src="docs/screenshots/develop.png" alt="Develop with Cloudrise paused beside its disassembly, registers, stack and memory" width="456" /></a>
</p>

**Play** keeps the game front and center. **Develop** puts the debugger
beside it. Both pictures show [Cloudrise](examples/cloudrise/), the
included Game Boy demo. Click a picture to see it at full size.

## Desktop

With stable Rust and the [platform build tools](BUILD.md#prerequisites)
installed, run this from the workspace root. Use the arrow keys to
steer the balloon. The demo and its RGBDS symbols are ready to use.

```sh
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
```

For your own game, replace everything after `--` with the path to a
`.gb` or `.gbc` file. Omit the arguments to start without a game.
Drop a ROM onto the window or use **File → Open ROM**. Keep favorites
at the top of **File → Recent ROMs** with **Pin ROM**.

On first launch, Play shows a 320 × 288 picture. **View → Window scale**
offers 1× through 6×. For a 160 × 144 game window, select **1×** and
**View → Picture only**. Right-click the picture or press Escape to
restore the controls.

### Explore a running game

In Play, open inspectors from **Tools** without resizing the player.
Choose **View → Develop** to dock them together. Add `--debug` to the
launch command to start in Develop before the first instruction.

While the game runs, [the listing stays where you left it](docs/screenshots/develop-running.png).
Registers, memory, video and sound keep updating. Press **F9** to pause
at the current instruction. After a breakpoint, click the game picture
in any window to continue. A manual pause stays put until you resume it.

<p align="center">
  <a href="docs/screenshots/event-scroll.png"><img src="docs/screenshots/event-compact.png" alt="Event Viewer plotting a frame by scanline and dot" width="250" /></a>
  <a href="docs/screenshots/profiler.png"><img src="docs/screenshots/profiler-compact.png" alt="Profiler listing the routines that draw the balloon and water" width="250" /></a>
  <a href="docs/screenshots/sound.png"><img src="docs/screenshots/sound-compact.png" alt="Sound Viewer showing four synchronized channel waveforms" width="250" /></a>
</p>

- In [Event Viewer](docs/DEBUGGER.md#trace-the-water-effect), follow a
  ripple on line 123 to the instruction that changed the scroll register.
- In [Profiler](docs/DEBUGGER.md#measure-a-routine), record one frame to
  see how much time the 25 calls to `Ripple` took.
- In [Sound Viewer](docs/DEBUGGER.md#listen-to-one-sound-channel), solo
  the Wave channel to hear the bass line of *Headwind*.

The [debugger walkthrough](docs/DEBUGGER.md) also covers conditional
breakpoints, watchpoints, memory edits and the VRAM viewer. In Develop,
use **Debug → Exceptions** to stop on blocked accesses, the HALT bug or
an `LD B,B` marker. All exception checks start off.

**Help** includes the [offline guide](docs/HELP.md), controls, the
[author’s note](#about-the-project) and third-party licenses. Search for
a package and choose **License text** to jump to its notice.

### Default controls

| Keys | Action |
| --- | --- |
| Arrows | D-pad |
| A, S | A, B |
| Tab, Enter | Select, Start |
| Space | Hold to fast-forward |
| P | Pause or resume |
| Escape | Close a menu, leave fullscreen or Picture only, or open the game menu |
| Ctrl/Cmd+O, Ctrl/Cmd+Shift+R | Open ROM, reload ROM |
| Ctrl/Cmd+1, Ctrl/Cmd+2 | Play, Develop |
| Ctrl/Cmd+3 | Toggle Picture only in windowed Play |
| F10, Alt+first letter on Windows or Linux | Open File, open a menu by name |
| Ctrl/Cmd+Comma | Settings |
| F1 on Windows or Linux, Cmd+Shift+/ on macOS | Help |
| Ctrl/Cmd+G, Ctrl/Cmd+F in the debugger | Pause and go to code, search memory |
| F2, Shift+F2 in the debugger | Toggle the breakpoint at the cursor, edit its condition |
| F9, F7, F3, F8 in the debugger | Run or pause, step into, step over, step out |
| Shift+F7, F4, Shift+F4 in the debugger | Next frame, run to cursor, run to cursor ignoring other breaks |
| F6, Shift+F6, Ctrl/Cmd+F8 in the debugger | Jump to cursor, call cursor, pop and jump to a return address |
| F5, Shift+F5, Ctrl/Cmd+F5 | Quick save, quick load, undo load |
| F12 | Capture a screenshot |
| F11 on Windows or Linux, Ctrl+Cmd+F on macOS | Toggle fullscreen |

Change gameplay keys and review shortcuts in **Settings → Controls**.
Select a binding to assign a key, swap two keys or unbind it. Escape
cancels the change. Escape can still be bound to Quit in an ordinary
window. In fullscreen it returns to the window first.

Fast-forward defaults to 2×. Set a limit up to 10× or choose **Unlimited**
in **Settings → General**. Hold Space to use it and release to restore
the normal speed. The FPS counter measures emulated frames, including
frames between screen updates. At altered speeds the app mutes output
while audio emulation continues.

F12 saves the game at its original resolution, including a visible
Super Game Boy border. Scaling, filters and menus stay out of the PNG.
Click **Screenshot saved** in the status bar to copy the path. Open
**Settings → Capture** to see the last path or change the default
`screenshots/` folder beside the ROM. **Video & Colors** controls
filtering, palettes and borders.

### Hardware and boot ROMs

Choose **Emulation → System & Boot** and **Apply and reload ROM** after
changing the hardware model or boot ROM. You can also pass `--model` on the command
line. Use `--bootrom <path>` to supply an image for that model. With boot
skipped, Color and Advance still select palettes from the game header.

| `--model` value | What it runs |
| --- | --- |
| `dmg`, `mgb`, `cgb` | Original Game Boy, Pocket/Light or Color |
| `agb0`, `agb` | Game Boy and Color games with either Advance boot revision |
| `sgb`, `sgb2` | Super Game Boy or Super Game Boy 2 with palettes, borders and up to four controllers |
| `auto-cgb`, `auto-sgb` | Detect the game header and prefer Color or Super Game Boy when both apply |
| `sgb-cgb`, `cgb-sgb` | Color with live SGB commands. Some games only upload their border at SGB startup. |
| `cgb-sgb-border` | Capture the first border during a separate SGB startup, then play in ordinary Color mode. Use `--sgb-bootrom` for this startup. |

Soft reset keeps the cartridge's mapper settings. Power-on reset restores
the startup banks and mapper controls. Both preserve battery RAM and the clock.

### Moving saves between emulators

Copy the `.sav` beside the matching ROM.
vibeEmu replaces this one file atomically. MBC3/MBC30 timers (types `0x0F`
and `0x10`) use the same [48-byte clock footer](https://bgb.bircd.org/rtcsave.html)
as BGB and SameBoy. Type `0x13` stores RAM only. A clock in `.sav` takes
precedence over a separate `.rtc`. vibeEmu leaves any `.rtc` untouched.
For older split saves see [clock import](crates/vibe-emu-core/README.md#battery-saves).

[Save states](docs/SAVE_STATES.md) restore the entire machine, including
battery RAM. Keep a backup of the current `.sav` before loading an older
state if you want to retain both.

### Headless runs

```sh
cargo run --release -p vibe-emu-ui -- game.gb --headless --frames 120
```

The default is 600 frames. `--seconds` takes precedence over `--frames` and
rounds up to a whole frame. See `cargo run -p vibe-emu-ui -- --help` for all
options.

### Network link cable

On desktop, select **Settings → Peripherals → Link Cable (Network)**.
Choose **Listen** on one machine. On the other, enter the listener's host
and port and choose **Connect**. The desktop uses the BGB link protocol.
Disconnect both machines before saving or loading a state.

### Mobile Adapter GB

The desktop build bundles [libmobile](crates/vibe-emu-mobile/vendor/libmobile-0.2.2/)
under the [LGPL v3](crates/vibe-emu-mobile/vendor/libmobile-0.2.2/COPYING.LESSER).
See [build options](BUILD.md#build-configurations) for system or modified
copies and for builds without the adapter.

Select **Settings → Peripherals → Mobile Adapter** on desktop or Android.
Set the device color, metering, DNS servers,
P2P port (default 1027) and optional relay. Numeric IPv4 and IPv6 addresses
can include a port, such as `[::1]:31227`. The default ports are 53 for DNS
and 31227 for the relay. Blank fields clear overrides.

```sh
vibe-emu-ui game.gbc --headless --mobile --mobile-relay 127.0.0.1:31227
```

Add `--mobile` to a headless run to attach the adapter and print the assigned
number when available. Desktop stores the profile in `mobile.config` unless
you pass `--mobile-config <path>`. Android keeps its own profile in app
storage. The adapter pauses with the console and stays connected across a
reset. Disconnect it before saving or loading a state. The backend supports
TCP, DNS over UDP, direct calls and relays. General UDP open and close
commands are unavailable.

### Configuration, logs and crash reports

Desktop keeps `ui.toml`, key bindings and save states in the same profile.

| Platform | Default location |
| --- | --- |
| Windows | `%APPDATA%\vibeemu` |
| macOS | `~/Library/Application Support/vibeEmu` |
| Linux | `~/.config/vibeemu` |

Linux honors `XDG_CONFIG_HOME` for configuration and `XDG_DATA_HOME`
for `mobile.config` (default `~/.local/share/vibeemu`). On macOS, existing
profiles in the earlier Unix locations remain in use.

Desktop crashes write timestamped text reports in `crashes/` beside `ui.toml`
(`%APPDATA%\vibeemu\crashes` on Windows). If unavailable, check `vibeemu-crashes`
in your system temporary directory. Open a report in any text editor to read
the error and backtrace.

Debug builds default to `info` and release builds to `off`. Use
`--log-level info` to override the default. `RUST_LOG` takes precedence
and can filter by module.

To see which OAM rows a DMG program corrupts, enable the core's
[PPU tracing feature](crates/vibe-emu-core/README.md#tracing).

```bash
VIBEEMU_TRACE_OAMBUG=1 RUST_LOG=vibe_emu_core::oambug=trace \
  cargo run -p vibe-emu-ui --features vibe-emu-core/ppu-trace -- path/to/rom.gb
```

## Android

The [Android app](android/) uses the same Rust core through a JNI bridge.
After [setting up the SDK, NDK and Rust targets](BUILD.md#android-app), run
`sh gradlew assembleDebug` in `android/` or `.\gradlew.bat assembleDebug` on
Windows.

## Testing

Run `cargo test` for the workspace or `cargo test -p vibe-emu-ui` for the
desktop app. [Desktop preview checks](docs/screenshots/#reproduce-the-gallery)
exercise both workspaces using the bundled demo. Linux CI publishes the
PNGs and a self-contained HTML gallery in the **desktop-previews** artifact.

The first ROM test run requires `curl` and network access.
The harness caches downloads in `crates/vibe-emu-core/test_roms/`.
Five cases need [three ROMs built from source](crates/vibe-emu-core/tests/rom_inventory.md#running-the-source-built-roms).
Linux CI builds them automatically. The [full report](TEST_STATUS.md#failures)
also runs the four ROMs normally skipped and explains each failure.

Linux CI runs the full core ROM catalog in release mode. To reproduce the
debug run with unit tests, integration tests, public API tests, seven ROMs
and doctests, use `bash scripts/test_core_debug.sh`. With `cargo-llvm-cov`
installed, add `--coverage` to write `lcov.info`. This runs the instrumented
tests with all core features enabled and optimizations disabled.

## About the project

<img src="gfx/vibeEmu_512px.png" alt="vibeEmu Logo" width="250" />

> **AI is a tool, not a crutch.**
>
> <!-- about-page-excerpt:start -->
> *vibeEmu* is a personal project to see how far I could get making an emulator
> using **vibe coding** — describing what you want in natural language and
> letting an asynchronous AI agent do most of the heavy lifting. I chose to do
> this out of fun, to get some exposure to Rust, and to better understand what
> AI is good and bad at, as well as how to interact with it effectively. I also
> wanted an emulator of my own that I could use for other projects.
>
> This project is **not** a statement! I am not endorsing the use of AI, and I
> understand many people have differing opinions about it. vibeEmu passes many
> test ROMs, but I will never claim that it is truly "more accurate" or that it
> contains as much love as the emulators created by the individuals who poured
> their hearts into their work, such as the developers of SameBoy, mGBA, BGB,
> and many many more. AI agents have a tendency to brute-force their way into
> passing tests, whereas the aforementioned emulators are written with deeper
> understanding of the underlying hardware thanks to the effort and expertise
> from their developers.
>
> Although I initially limited myself to vibe coding only, I am less strict about
> limiting myself to it now. I encourage others to open PRs and contribute if
> they'd like. You do **_not_** have to vibe code to contribute! You may use
> vibeEmu to play; I just hope you understand the project for what it is, just
> something fun I did with my spare time.
>
> One final note: the AI did derive some bits of code from other emulators, and
> I have attributed where I felt it was necessary. If you notice any code that
> appears to be derived from elsewhere, please kindly bring it to my attention,
> and I will absolutely provide proper attribution without hesitation.
>
> — Vulcandth
> <!-- about-page-excerpt:end -->
