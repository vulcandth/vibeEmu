<img align="right" width="96" src="gfx/vibeEmu_logo_no_text_407px.png" alt="" /><br /><br />

# vibeEmu<br clear="right" />

[![Join the vibeEmu Discord](https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white)](https://discord.gg/nPUXg3PdcX)
[![GitHub License](https://img.shields.io/github/license/vulcandth/vibeEmu?logo=github)](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)
[![Codecov](https://img.shields.io/codecov/c/github/vulcandth/vibeEmu?label=core%20coverage)](https://app.codecov.io/gh/vulcandth/vibeEmu)
[![Crates.io Version](https://img.shields.io/crates/v/vibe-emu-core?label=vibe-emu-core)](https://crates.io/crates/vibe-emu-core)
[![docs.rs](https://img.shields.io/docsrs/vibe-emu-core)](https://docs.rs/vibe-emu-core)

A Game Boy and Game Boy Color emulator for desktop and Android, written in Rust.
Both players support [link play](docs/DESKTOP.md#network-link-cable),
[four-player rooms](docs/DESKTOP.md#four-player-adapter),
[Game Genie and GameShark codes](docs/CHEATS.md),
[RetroAchievements](docs/DESKTOP.md#retroachievements),
[cartridge rumble](docs/DESKTOP.md#cartridge-rumble),
[Mobile Adapter GB](docs/DESKTOP.md#mobile-adapter-gb) and a
[Game Boy Printer gallery](docs/DESKTOP.md#game-boy-printer).
The desktop app also includes a [debugger](docs/DEBUGGER.md).
The [emulation core](crates/vibe-emu-core/) runs on its own with just
the Rust standard library.

[Website](https://vulcandth.github.io/vibeEmu/) · [Download](https://vulcandth.github.io/vibeEmu/get/) · [Build](BUILD.md) · [Getting started](https://vulcandth.github.io/vibeEmu/start/) · [Manual](https://vulcandth.github.io/vibeEmu/manual/) · [Debugger](https://vulcandth.github.io/vibeEmu/debugger/) · [RetroArch](docs/LIBRETRO.md) · [Cartridges](crates/vibe-emu-core/README.md#cartridge-controllers) · [Rust API](https://docs.rs/vibe-emu-core/)

## About the project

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

## Try it

With the [build tools](BUILD.md#prerequisites) installed, start the desktop
player from the workspace root.

```sh
cargo run --release -p vibe-emu-ui
```

Drop a `.gb` or `.gbc` file onto the window. On [Android](docs/ANDROID.md),
open the file with vibeEmu or tap **Add game** in the library. An optional
[demo ROM](examples/cloudrise/) comes with the source and the Android app.

[Desktop guide](docs/DESKTOP.md) · [Android guide](docs/ANDROID.md) · [Build the APK](BUILD.md#android-app) · [RetroArch core](docs/LIBRETRO.md)

## Contributing

Pull requests and [bug reports](https://github.com/vulcandth/vibeEmu/issues) are welcome.
For emulation issues, include the game or test ROM, hardware model, and steps to reproduce.

[Running tests](BUILD.md#running-tests) · [ROM test results](TEST_STATUS.md) · [Desktop screenshots](docs/screenshots/) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_LICENSES.md)

[RetroAchievements verification](docs/RETROACHIEVEMENTS.md)

[Privacy policy](https://vulcandth.github.io/vibeEmu/privacy/) · [Code signing policy](https://vulcandth.github.io/vibeEmu/code-signing/)
