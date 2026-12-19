# vibeEmu
[![GitHub License](https://img.shields.io/github/license/vulcandth/vibeEmu)](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)
[![Codecov](https://img.shields.io/codecov/c/github/vulcandth/vibeEmu?label=core%20coverage)](https://app.codecov.io/gh/vulcandth/vibeEmu)
[![Crates.io Version](https://img.shields.io/crates/v/vibe-emu-core?label=vibe-emu-core)](https://crates.io/crates/vibe-emu-core)
[![docs.rs](https://img.shields.io/docsrs/vibe-emu-core)](https://docs.rs/vibe-emu-core)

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

vibeEmu is a Game Boy and Game Boy Color emulator written in Rust. It pairs a
platform-agnostic emulation core with a desktop frontend built on
`egui`/`eframe`. The repository also now includes an Android app under
`android/`. Desktop offers Play and Develop workspaces for the same running game, while the
`vibe-emu-core` crate can also be reused as a library in other projects. The
repository is organized as a Cargo workspace with multiple crates:

- `vibe-emu-core` contains the platform-agnostic emulation library.
- `vibe-emu-ui` provides the desktop frontend built on the core crate.
- `vibe-emu-frontend` defines portable preferences, settings categories, and application actions.
- `vibe-emu-mobile` provides Mobile Adapter GB integration (libmobile wrapper).
- `vibe-emu-mobile-sys` builds/links libmobile and exposes minimal FFI.
- `vibe-emu-android` provides the JNI bridge used by the Android app.

## Desktop UI features

- Load a ROM from the command line or from the app menu.
- Configurable keyboard controls with optional gamepad input.
- Screenshot capture and display filter settings.
- [Save states](docs/SAVE_STATES.md): ten slots, quick save/load, import/export, and durable undo-load including cartridge SRAM.
- Selectable serial peripherals, including link cable support and Mobile
  Adapter GB.
- A VRAM viewer for inspecting tiles, maps, sprites, and palettes.
- Play and Develop workspaces with a debugger, memory editor, and dockable panels.
- Configurable hardware models, boot ROMs, palettes, audio, and emulation speed.

<p>
  <a href="docs/screenshots/play.png"><img src="docs/screenshots/play.png" alt="Play workspace with the ROM opening prompt" width="240" /></a>
  <a href="docs/screenshots/develop.png"><img src="docs/screenshots/develop.png" alt="Develop workspace showing colored disassembly, registers, and editable memory" width="520" /></a>
</p>

Play (left) and Develop with a synthetic test ROM (right). Click to enlarge.

## Building

Ensure you have a recent Rust toolchain installed, then build the entire workspace:

```bash
cargo build
```

For better performance when playing games, use a release build:

```bash
cargo build --release
```

### Runtime requirements

- **Windows** and **macOS**: no extra runtime setup beyond the platform system
  libraries used by the app.
- **Linux**: the desktop UI depends on the windowing, audio, and GTK/GLib
  libraries provided by your distribution.

### Build requirements

- **All platforms**: a recent stable Rust toolchain.
- **Windows**: Visual Studio Build Tools or Visual Studio with C++ support.
- **Linux**: a C toolchain plus the GTK3/GLib, X11/Wayland, ALSA, and
  `pkg-config` development packages listed in [BUILD.md](BUILD.md).
- **macOS**: Xcode Command Line Tools.

For detailed platform-specific instructions, troubleshooting, and build configuration options, see [BUILD.md](BUILD.md).

### Android build

The Android project lives in `android/` and builds its native library from the
same workspace sources via `cargo-ndk`.

On Windows, a wrapper-based debug build looks like this:

```powershell
$env:JAVA_HOME="C:\Program Files\Android\Android Studio\jbr"
$env:ANDROID_SDK_ROOT="$env:LOCALAPPDATA\Android\Sdk"
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cd android
.\gradlew.bat assembleDebug
```

See [BUILD.md](BUILD.md) for the required SDK, NDK, and Rust target setup.

### Mobile Adapter GB support (bundled by default)

The desktop UI builds with **Mobile Adapter GB** support enabled by default
using the vendored `crates/vibe-emu-mobile/vendor/libmobile-0.2.2` sources.
This requires a working C toolchain on your platform.

Select **Mobile Adapter** in the desktop serial menu or Android **Settings → Peripherals**.
Choose the device color, metering, DNS servers, P2P port (default 1027), and optional relay, then apply the settings.
DNS and relay fields accept numeric IPv4 or IPv6 addresses with an optional port (for example, `[::1]:31227`).
Blank fields disable the override. DNS defaults to port 53 and relay to port 31227.
The assigned phone number appears in the peripheral settings. Headless mode prints it to standard output.

Headless runs require `--mobile` to attach the adapter. For example,
`vibe-emu-ui game.gbc --headless --mobile --mobile-relay 127.0.0.1:31227` uses a local relay.
Command-line overrides are stored in the adapter profile selected by `--mobile-config`.
Android keeps its own profile in app storage. Adapter time advances with the emulated console and pauses with it.
Reset keeps the external adapter connected. Disconnect it before saving or loading a machine state.
The bundled backend supports TCP, DNS over UDP, direct P2P calls, and relays. Its general UDP open/close commands are unimplemented.

**License Notice**: The bundled `libmobile` library is licensed under the
**GNU Lesser General Public License (LGPL) v3**. See
`crates/vibe-emu-mobile/vendor/libmobile-0.2.2/COPYING.LESSER` for the full
license text.

1. **Use a pre-installed library**: If you already have `libmobile` installed,
   build with the `mobile-system` feature instead of the bundled one. If the
   library is not in the default linker search path, set
   `LIBMOBILE_LIB_DIR=/path/to/libdir`.
   ```bash
   cargo build -p vibe-emu-ui --no-default-features --features mobile-system
   ```

2. **Replace the vendored copy**: Replace
   `crates/vibe-emu-mobile/vendor/libmobile-0.2.2/` with your modified source,
   or point `LIBMOBILE_SRC_DIR` at an alternate libmobile checkout:
   ```bash
   export LIBMOBILE_SRC_DIR=/path/to/your/libmobile
   cargo build -p vibe-emu-ui
   ```

If you want to build the UI without Mobile Adapter GB support entirely:

```bash
cargo build -p vibe-emu-ui --no-default-features
```

## Running

Run the desktop UI with the default debug profile:

```bash
cargo run
```

For better performance when playing games:

```bash
cargo run --release
```

You can optionally pass a ROM path after `--` to open it immediately:

```bash
cargo run -- path/to/rom.gb
```

If no ROM path is supplied, the UI starts paused and you can load one from the
menu.

Soft reset retains the powered cartridge's mapper registers. Power-on reset selects the startup ROM/RAM banks,
disables banked RAM access, and resets mapper controls. Both retain cartridge SRAM and RTC contents.

**Moving saves between emulators.** Copy the `.sav` beside the matching ROM.
vibeEmu replaces this one file atomically. MBC3/MBC30 timers (types `0x0F`
and `0x10`) use the same [48-byte clock footer](https://bgb.bircd.org/rtcsave.html)
as BGB and SameBoy. Type `0x13` stores RAM only. A clock in `.sav` takes
precedence over a separate `.rtc`. vibeEmu leaves any `.rtc` untouched.
For older split saves see [clock import](crates/vibe-emu-core/README.md#battery-saves).

Common arguments:

- `--dmg`: force DMG mode.
- `--dmg-neutral`: use neutral DMG palette settings.
- `--cgb`: force CGB mode.
- `--model <dmg|mgb|sgb|sgb2|cgb|sgb-cgb|cgb-sgb-border|auto-cgb|auto-sgb|agb0|agb>`: select the hardware model or hybrid mode.
  The same models are available in the desktop emulation mode menu.
  AGB0/AGB run GB/GBC cartridges using the original/revised Advance boot ROM.
  SGB/SGB2 support game-supplied palettes, attribute maps, borders, screen masks,
  and up to four controllers through a high-level SGB host. SGB uses the faster
  NTSC clock. Borders display at 256x224, including in screenshots.
  On desktop, connected gamepads occupy stable player slots; the keyboard also
  controls player 1. No SNES BIOS is required. SNES sound commands, uploaded SNES
  programs, BIOS menus/animations, and OBJ_TRN are not emulated; Game Boy audio
  continues to work. Games without their own border use a plain backdrop.
  `sgb-cgb` ("SGB + GBC" in the UI, also accepts the older `cgb-sgb` spelling)
  combines native CGB colors and timing with live SGB commands, like BGB's
  fictional simultaneous mode.
  Games that only upload borders when booted as an SGB may not show a border in
  this mode; it does not perform an SGB preboot to extract a border.
  `cgb-sgb-border` ("GBC + initial SGB border") captures a dual-mode game's
  initial border during an isolated SGB startup, then starts normal CGB gameplay.
  Capture stops at the first completed border or after 600 emulated frames.
  CGB gameplay has no SGB multiplayer, palette commands, or subsequent border changes.
  `auto-cgb` / `auto-sgb` detect both header flags and choose which system to
  prefer for dual-mode games. The legacy "Game Boy or GBC" option ignores SGB.
- `--bootrom <path>`: load a boot ROM file matching the selected model.
  Settings provides separate saved paths for DMG, MGB, SGB, SGB2, CGB, AGB0,
  and AGB. A blank path skips boot execution. On CGB and AGB, monochrome
  games still receive the boot palette selected by their cartridge header.
- `--sgb-bootrom <path>`: override the SGB boot ROM used for initial-border
  capture; `--bootrom` independently selects the CGB gameplay boot ROM.
- `--headless`: run without a window or audio output.
- `--frames <n>`: in headless mode, stop after `n` frames.
- `--seconds <n>`: in headless mode, stop after about `n` seconds.
- `--cycles <n>`: in headless mode, stop after `n` CPU cycles.
- `--mobile`: start with Mobile Adapter GB selected.
- `--mobile-config <path>`: load a Mobile Adapter configuration file.
- `--mobile-device <blue|yellow|green|red>`: choose the Mobile Adapter model.
- `--mobile-unmetered`: mark the Mobile Adapter connection as unmetered.
- `--mobile-dns1 <addr>` / `--mobile-dns2 <addr>`: override Mobile Adapter DNS
  servers.
- `--mobile-relay <addr>`: set the Mobile Adapter relay address.
- `--mobile-p2p-port <port>`: set the Mobile Adapter peer-to-peer port.
- `--mobile-diag`: enable Mobile Adapter diagnostic logging.
- `--keybinds <path>`: use a custom keybind configuration file.
- `--log-level <off|error|warn|info|debug|trace>`: override the default log
  verbosity.

Run `cargo run -- --help` for the full command-line reference.

## Logging

Desktop crashes write timestamped text reports in `crashes/` beside `ui.toml`
(Windows: `%APPDATA%\vibeemu\crashes`). If unavailable, check `vibeemu-crashes`
in your system temporary directory. Open a report in any text editor to read
the error and backtrace.

Debug builds default to `info` logging. Release builds default to `off`.
Override the default with `--log-level`:

```bash
cargo run -p vibe-emu-ui --release -- --log-level info path/to/rom.gb
```

`RUST_LOG` can still be used for per-module filtering. For example:

```bash
RUST_LOG=vibe_emu_ui=debug,vibe_emu_core=trace cargo run -p vibe-emu-ui -- --log-level trace path/to/rom.gb
```

Some trace streams are additionally gated by environment variables such as
`VIBEEMU_TRACE_OAMBUG` and `VIBEEMU_TRACE_LCDC`.

Experimental DMG fetch timing overrides are captured process-wide when the first
PPU is constructed. Set them before starting the emulator. Raster register writes
are sampled at their tile fetch or pixel output stage on both DMG and CGB.

## Controls

The default keyboard controls are:

- **Arrow Keys**: D-pad
- **A**: A button
- **S**: B button
- **Tab**: Select
- **Enter**: Start
- **Space**: Hold to fast-forward
- **F12**: Capture screenshot
- **P**: Pause/unpause emulation
- **Escape**: Open/close the gameplay menu (existing explicit Quit bindings are preserved)
- **Ctrl/Cmd+O**: Open ROM
- **F11** (Windows/Linux), **Ctrl+Cmd+F** (macOS): Toggle fullscreen

Use the **top menu bar** to load ROMs, change settings, capture screenshots, or
open the VRAM Viewer and serial peripheral settings. Screenshot hotkeys are configurable in
**Settings → Settings... → Controls**. Resetting that category restores the new
Escape behavior. Captures default to a `screenshots/` folder next to the ROM;
**Capture** lets you choose another destination. Display filtering is configurable in
**Settings → Settings... → Video & Colors**, including separate horizontal/vertical
sampling and optional scanline/LCD grid effects.
**System & Boot** includes model/revision selection and all model boot ROM paths;
**Video & Colors** includes palettes and **Show SGB border**.
Hiding a border crops the composed image (including SGB colors and masks) to
160x144; screenshots follow the selected view. Use **Apply and reload current ROM**
after changing the model or boot ROM paths. Reset retains the current machine's
settings and any captured initial border. Window Scale offers integer-scaled and
fit-to-screen fullscreen. Speed defaults to 100%, with a 2× fast-forward cap. Altered-speed audio
is muted at the output; the emulated APU continues running.

## Testing

Run the workspace tests with `cargo test`. To select a core suite, use its
module name as a filter, for example `cargo test -p vibe-emu-core blargg::`.

CI runs the complete core test suite, including the revision-specific ROM catalog,
once in Linux release mode. Linux and Windows debug jobs run the core unit,
integration, and public API tests, seven representative ROM cases, and the default
doctests. Linux collects Codecov line coverage during that debug run. Windows
also runs the public API tests in release mode. Run `bash scripts/test_core_debug.sh`
to reproduce the debug selection, or add `--coverage` to generate `lcov.info`
with `cargo-llvm-cov`.

CI caches the boot ROMs in `crates/vibe-emu-core/test_roms/bootroms`. The test
harness checks each image against its pinned SHA-256 before use. On a cold cache
it tries the pinned mirror first and falls back to the original host.

If you are iterating on the frontend, run its tests with:

```bash
cargo test -p vibe-emu-ui
```
