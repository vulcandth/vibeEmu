# vibeEmu
[![GitHub License](https://img.shields.io/github/license/vulcandth/vibeEmu)](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)
[![Codecov](https://img.shields.io/codecov/c/github/vulcandth/vibeEmu?label=core%20coverage)](https://app.codecov.io/gh/vulcandth/vibeEmu)
[![Crates.io Version](https://img.shields.io/crates/v/vibe-emu-core?label=vibe-emu-core)](https://crates.io/crates/vibe-emu-core)
[![docs.rs](https://img.shields.io/docsrs/vibe-emu-core)](https://docs.rs/vibe-emu-core)

vibeEmu runs Game Boy and Game Boy Color games on desktop and Android.
The [Rust core](crates/vibe-emu-core/) also works on its own, with no
third-party dependencies.

[Build instructions](BUILD.md) · [Save states](docs/SAVE_STATES.md) · [ROM test results](TEST_STATUS.md) · [Performance](docs/PERFORMANCE.md) · [Third-party licenses](THIRD_PARTY_LICENSES.md)

## Desktop

Run from the workspace root with stable Rust and the
[platform build tools](BUILD.md#prerequisites). Omit the ROM path to start
paused and open a game from the menu.

```sh
cargo run --release -p vibe-emu-ui -- path/to/game.gbc
```

Switch between **Play** and **Develop** without restarting the game. Develop
adds a debugger, a memory editor and views of tiles, maps, sprites and palettes.

<p>
  <a href="docs/screenshots/play.png"><img src="docs/screenshots/play.png" alt="Play workspace with the ROM opening prompt" width="240" /></a>
  <a href="docs/screenshots/develop.png"><img src="docs/screenshots/develop.png" alt="Develop workspace showing colored disassembly, registers, and editable memory" width="520" /></a>
</p>

Play (left) and Develop with a synthetic test ROM (right). Click to enlarge.

### Default controls

| Keys | Action |
| --- | --- |
| Arrows | D-pad |
| A, S | A, B |
| Tab, Enter | Select, Start |
| Space | Hold to fast-forward |
| P, Escape | Pause or resume, open or close the game menu |
| Ctrl/Cmd+O | Open ROM |
| F5, Shift+F5, Ctrl/Cmd+F5 | Quick save, quick load, undo load |
| F12 | Capture a screenshot |
| F11 on Windows or Linux, Ctrl+Cmd+F on macOS | Toggle fullscreen |

Change shortcuts in **Settings → Controls**. An explicit Quit binding to
Escape takes precedence over the game menu. Screenshots follow the selected
view and default to `screenshots/` beside the ROM. **Video & Colors** controls
filtering, palettes and SGB borders. Fast-forward defaults to 2×. At altered
speeds the app mutes the output while audio emulation continues.

### Hardware and boot ROMs

Choose **System & Boot** and **Apply and reload current ROM** after changing
the hardware model or boot ROM. You can also pass `--model` on the command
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

### Logs and crash reports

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
desktop app. The first ROM test run requires `curl` and network access.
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
> <!-- about-page-excerpt:end -->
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
