# Building vibeEmu

To build just the emulator library, run `cargo build --locked -p vibe-emu-core`.
The core uses only the Rust standard library. Desktop and Android builds use
a C compiler for libmobile, [rcheevos](crates/vibe-emu-achievements/vendor/)
and the TLS library. The Rust API and RetroArch core have no dependency on
the standalone players' network client.

## Prerequisites

### All Platforms

- Install stable Rust with [rustup](https://rustup.rs/). The desktop
  dependencies require Rust 1.95 or newer. The standalone core requires 1.88.
- Install Git to clone the repository.

### Windows

- **Visual Studio Build Tools** or **Visual Studio** with C++ build tools
  - Download from [Visual Studio Downloads](https://visualstudio.microsoft.com/downloads/)
  - Select "Desktop development with C++" workload
  - For x64, the TLS library uses NASM if available and bundled assembly
    objects otherwise. For Windows on Arm, install the LLVM clang-cl tools.
    See the [AWS-LC build requirements](https://aws.github.io/aws-lc-rs/requirements/windows.html).
- For the Android SDK and Rust targets, see [Android app](#android-app).

### Linux

Install the following development packages using your distribution's package manager:

**Ubuntu/Debian:**
```bash
sudo apt-get update
sudo apt-get install -y \
    build-essential \
    libx11-dev \
    libgtk-3-dev \
    libdbus-1-dev \
    libasound2-dev \
    libfontconfig1-dev \
    libudev-dev \
    pkg-config
```

**Fedora/RHEL:**
```bash
sudo dnf install -y \
    gcc \
    gcc-c++ \
    libX11-devel \
    gtk3-devel \
    dbus-devel \
    alsa-lib-devel \
    fontconfig-devel \
    systemd-devel \
    pkg-config
```

**Arch Linux:**
```bash
sudo pacman -S \
    base-devel \
    libx11 \
    gtk3 \
    dbus \
    alsa-lib \
    fontconfig \
    systemd \
    pkg-config
```

### macOS

- **Xcode Command Line Tools**: Install via `xcode-select --install`
- macOS comes with the necessary system libraries for audio and windowing

## Cloning the Repository

```bash
git clone https://github.com/vulcandth/vibeEmu.git
cd vibeEmu
```

## Building

### Standard Build

To build the entire workspace (all crates):

```bash
cargo build
```

For an optimized release build:

```bash
cargo build --release
```

### Android App

The [Android player](docs/ANDROID.md) runs on Android 7.0 (API 24) or later.
The Gradle wrapper builds the Rust bridge for arm64-v8a, armeabi-v7a,
x86_64 and x86. Run these commands from the repository root after installing
Rust and the [platform tools](#prerequisites).

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
cargo install cargo-ndk --locked
```

Install JDK 17 or 21. Use Android Studio’s SDK Manager to install SDK
Platform 36, Build-Tools 36.1.0, NDK 29.0.14206865, Platform-Tools and
Command-line Tools. Accept the SDK licenses. Set `ANDROID_HOME` to the SDK
directory. If you also set `ANDROID_SDK_ROOT`, use the same directory.
The Gradle 8.13 wrapper needs a compatible JDK even if Android Studio
ships with a newer runtime.

On Windows, adjust these example paths for your installation.

```powershell
$env:JAVA_HOME = "C:\Program Files\Java\jdk-17"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:ANDROID_HOME\platform-tools;$env:PATH"
.\android\gradlew.bat --project-dir android :app:assembleDebug
```

On macOS or Linux, set `JAVA_HOME` and `ANDROID_HOME` in your shell and
ensure `cargo` and `cargo-ndk` are on `PATH`.

```sh
bash android/gradlew --project-dir android :app:assembleDebug
```

Install `android/app/build/outputs/apk/debug/app-debug.apk` on your device.
The debug build includes the original Cloudrise demo and offline licenses.
By default, both debug and release use the development ID `com.example.vibeemua`.
Use the packaging command below for the APK that updates players’ installations.

For the same Android checks as CI, add `:app:testDebugUnitTest`,
`:app:assembleDebugAndroidTest` and `:app:lintDebug` to the build command.
See [Android verification](docs/ANDROID.md#verify-the-player) to exercise
the app and capture screenshots on a disposable emulator.

#### Package an Android update

Keep the application ID `io.github.vulcandth.vibeemu.preview` on the first
stable release and on later updates. Android uses this ID and the signing
certificate to find the installed player. The launcher label is **vibeEmu**.

Use the same app tag as the desktop packages. Choose an integer version code
above the last distributed APK, including any test builds with this ID.
Update `vibeEmuPreviousCode` in `android/gradle.properties` after distribution.
Version 1.0.0 used code 10. Private 1.0.1-preview.1 tests used codes 11 through 13.
Version 1.1.0 Preview 1 used code 14. Use code 15 or higher for the next APK.
The release script requires Python 3.11 or newer and Android Build Tools 36.1.0.
Set `APP_TAG` and `ANDROID_CODE` before you run these commands.

```sh
python scripts/android_release.py --tag "$APP_TAG" --code "$ANDROID_CODE" --previous previous.apk
```

Sign `android/app/build/outputs/apk/release/app-release-unsigned.apk`
locally with [apksigner](https://developer.android.com/tools/apksigner)
and the existing player key. Keep signing material outside the repository
and GitHub Actions. Check the finished APK.

```sh
python scripts/android_release.py --tag "$APP_TAG" --code "$ANDROID_CODE" --previous previous.apk --verify signed.apk
```

This checks the package ID, version, supported architectures, Android
versions, label, demo ROM and signing certificate. Test an in-place upgrade
before distributing the APK. Use `vibeEmu-android-preview.apk` for a
prerelease or `vibeEmu-android.apk` for a stable release. Android’s update
checker looks for these names.

Keep Android Developer Console ownership proofs in a separate project.
The release check rejects an APK that contains `assets/adi-registration.properties`.
The Android packaging command remaps the local home directory in Rust paths.
If Gradle reused a library built outside the packaging command, clean the
Android app build and rerun the command before signing.

#### Check an Android upgrade

Use a separate virtual device for upgrades. Keep the application ID and
signing certificate the same for both APKs. Increase the version code.
For local testing, build both revisions with a shared test ID and key.

1. Install the previous build. Add two playthroughs of one game. Make a
   different in-game save in each. Create a Quick save, a numbered slot
   and a resume point. Edit the touch layout, mark a print as a favorite
   and open the demo. Export both in-game saves for comparison. Close the app.
2. Run `adb -s emulator-5554 install -r path/to/candidate.apk` with the
   test device's serial. If the update fails, check the installer error.
   Uninstalling or clearing storage would invalidate the test.
3. Export both in-game saves again. Compare each file with its original
   before resuming. Check both sessions and load the manual slots. Check
   the favorite print, touch layout and old demo. Restart and repeat.
4. On a separate clean device, restore a progress backup. Try a game with
   the same filename and different data before you select the correct ROM.
   Check both playthroughs and all slots.

When a storage format changes, add a test with the previous on-disk
format. Keep the original data until the replacement has been validated
and written successfully. See the `TouchUpgradeTest` and `LibraryFilesTest`
instrumentation tests for examples.

### RetroArch core

Run `python3 scripts/build_libretro.py` or `py -3 scripts/build_libretro.py`
on Windows. Use Python 3.11 or later and Rust for the same architecture as RetroArch.
This builds a native release library with the Rust toolchain and no
desktop windowing or Android dependencies. The script loads the library,
checks all 25 libretro symbols, runs the demo ROM and restores a save state.

Copy the library and its `.info` file from `target/libretro/` as shown
in [vibeEmu for RetroArch](docs/LIBRETRO.md). Keep the license files
with the library when you distribute it. CI also produces a separate
`libretro-*` artifact on each desktop runner.

The release workflows put the library, its `.info` file, licenses, the
installation guide and Cloudrise in a separate ZIP for each desktop
target and for Android ARM64. The macOS library includes both CPU
architectures. The desktop runners load the packaged library on each
supported processor. To repeat that check, extract your own ZIP and run
`python3 scripts/build_libretro.py --check <extracted-directory>`.

For Android, set `ANDROID_NDK_HOME` to the NDK in the Android build
instructions. Install `cargo-ndk` and the `aarch64-linux-android` Rust
target, then run these commands from the repository root.

```sh
cargo ndk -t arm64-v8a --platform 24 -o target/retroarch build --release --locked -p vibe-emu-libretro
python3 scripts/build_libretro.py --android --package target/retroarch/arm64-v8a/libvibeemu_libretro.so target/vibeEmu-libretro-android-arm64-v8a.zip
```

[Install and test the Android library](docs/LIBRETRO.md#android) in RetroArch.

### Building Individual Crates

You can build specific crates independently:

```bash
# Build only the core emulation library
cargo build -p vibe-emu-core

# Build only the UI (automatically builds core as a dependency)
cargo build -p vibe-emu-ui

# Build with optimizations
cargo build -p vibe-emu-ui --release
```

### Build Configurations

The desktop build compiles the bundled LGPL v3 copy of
[libmobile](crates/vibe-emu-mobile/vendor/libmobile-0.2.2/) by default.
To rebuild the application with a modified copy, set `LIBMOBILE_SRC_DIR`
to its source directory before running `cargo build -p vibe-emu-ui`.

#### Without Mobile Adapter GB Support

To build the desktop app without linking libmobile, run

```bash
cargo build -p vibe-emu-ui --no-default-features
```

#### Using System libmobile

To link an installed copy, run

```bash
cargo build -p vibe-emu-ui --no-default-features --features mobile-system
```

If the library is outside the linker's search path, set
`LIBMOBILE_LIB_DIR=/path/to/libdir` before building.

## Running

After building, you can run the emulator directly:

```bash
# Development build
cargo run -p vibe-emu-ui -- path/to/rom.gb

# Release build (better performance)
cargo run -p vibe-emu-ui --release -- path/to/rom.gb
```

For an included game with matching debugger symbols, run

```bash
cargo run --locked --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
```

The [demo](examples/cloudrise/) and [debugger fixture](crates/vibe-emu-ui/tests/fixtures/commands.asm)
are ready to use. RGBDS 1.0.0 is only needed to rebuild or verify them
with `python3 scripts/check_desktop_roms.py`. Append `--debug` to pause at
startup, or `--debug --skip-boot` to pause at the cartridge entry point.

The desktop and Android players embed [vibeEmu startup ROMs](crates/vibe-emu-frontend/firmware/).
Verify their RGBDS builds with `python3 scripts/check_boot_roms.py`. The
separate `cargo run --release -p vibe-emu-frontend --example check_firmware`
command checks startup with Cloudrise. The core ROM suites retain their
own verified images and skip-boot settings.

### Verify achievements

Run `cargo test --locked -p vibe-emu-achievements` for the offline client tests.
The tests exercise login, cartridge identification, memory reads and awards
against local responses. The desktop and Android UI tests use the same
[sample list](crates/vibe-emu-achievements/tests/fixtures/achievements.json).
They require no account, password or public game data.

See [RetroAchievements integration](crates/vibe-emu-achievements/) for
network behavior, optional client registration and manual checks.

### Verify link play

CI runs the shared protocol, desktop and Android bridge tests on
Linux, macOS and Windows. To run those checks locally without an emulator
or a physical device, use the following command.

```sh
cargo test --locked -p vibe-emu-ui -p vibe-emu-frontend -p vibe-emu-android
```

With RGBDS 1.0 on PATH, run `python3 scripts/check_link_cable.py` to
assemble two [test cartridges](crates/vibe-emu-frontend/tests/fixtures/link.asm)
and exchange eight bytes each way over loopback. The check builds the
release player for the shared cable, swaps the clock roles, and compares
both results with the cartridge data. It covers frame-spaced transfers,
consecutive bytes and fast CGB transfers at both CPU speeds.

The [DMG-07 cartridge](crates/vibe-emu-frontend/tests/fixtures/room.asm)
also runs on four separate players. Player 4 starts the exchange. Each
console sends its port ID and its complement. The checker reads the eight
bytes in port order from each console. Player 2 ends the exchange.

- Add `--rooms-only` to test only four-player rooms. With `--android`,
  the checker runs a second room with three desktop players and the AVD.
- Add `--bgb path/to/bgb.exe` on Windows to include a local copy of
  BGB 1.6.6 in both roles and a BGB-to-BGB comparison.
- Add `--android emulator-5554` to run the same exchanges against a
  [test AVD with both debug APKs installed](docs/ANDROID.md#verify-the-player).
  Use its actual serial. The test connects to the emulator’s host loopback
  and checks the game’s temporary battery save.
- Add `--repeat 3` to repeat each pairing. `--stress` adds short or
  zero gaps between fast transfers. A late receiver can miss a byte,
  including in a BGB-to-BGB pair. The checker reports any mismatch as a
  failure. These comparisons help investigate timing differences. A
  hardware verdict would require measurements on a real pair of systems.

## Troubleshooting

### Windows

**Issue**: Build fails with "link.exe not found" or similar C++ linker errors.

**Solution**: Ensure you have Visual Studio Build Tools installed with the "Desktop development with C++" workload. The Rust `cc` crate automatically locates MSVC, but it needs to be installed first. Restart your terminal after installation.

**Issue**: Cannot find `cl.exe` or MSVC compiler.

**Solution**: The `cc` crate usually detects MSVC automatically. If it fails, run the build from a "Developer Command Prompt" or "Developer PowerShell" that comes with Visual Studio, or ensure the MSVC tools are in your PATH.

**Issue**: Android build fails with missing Rust target errors such as `can't find crate for core`.

**Solution**: Install the Android Rust targets:

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
```

**Issue**: Android build fails because `sdkmanager`, the NDK, or `cargo ndk` is missing.

**Solution**: Install Android SDK Command-line Tools, install NDK `29.0.14206865`, and install `cargo-ndk` with `cargo install cargo-ndk`.

### Linux

**Issue**: Build fails with "cannot find -lX11" or similar library errors.

**Solution**: Install the required development packages listed in the Prerequisites section.

**Issue**: Audio doesn't work or build fails with ALSA-related errors.

**Solution**: Ensure `libasound2-dev` (Ubuntu/Debian) or `alsa-lib-devel` (Fedora/RHEL) is installed.

**Issue**: GTK-related build errors for `rfd` (file dialog crate).

**Solution**: Install GTK 3 development headers: `libgtk-3-dev` on Ubuntu/Debian or `gtk3-devel` on Fedora/RHEL.

### macOS

**Issue**: Build fails with C compiler errors.

**Solution**: Install Xcode Command Line Tools: `xcode-select --install`

### General

**Issue**: Rust compiler version errors.

**Solution**: Update your Rust toolchain to the latest stable version:
```bash
rustup update stable
```

**Issue**: Out of memory during build.

**Solution**: The default debug build uses more memory. Try building in release mode or limit parallel jobs:
```bash
cargo build --release -j 2
```

## Development

### Running Tests

Use stable Rust and put `curl` on `PATH` for the first run. The ZIP reader
in the test harness requires Rust 1.89 or newer. The core tests
download missing suites into `crates/vibe-emu-core/test_roms/` and reuse
them on later runs. The emulator itself never invokes `curl`.

Five tests use three [ROMs built from source](crates/vibe-emu-core/tests/rom_inventory.md#running-the-source-built-roms).
On Linux x86-64, install Git, make, a C compiler, Python 3 and Pillow, then
run `bash scripts/prepare_shootout_roms.sh` once. Other hosts can copy the
resulting files into `crates/vibe-emu-core/test_roms/shootout/`. Missing
ROMs in this group count as ignored. To check all five, run
`cargo test -p vibe-emu-core --test rom_catalog shootout:: -- --include-ignored`.

Run `python3 scripts/update_test_status.py` after preparing those files to
refresh [the full report](TEST_STATUS.md). It also runs the tests listed in
each suite's `ignored.txt` and shows their reasons alongside any failures.

Linux CI runs the full core ROM catalog in release mode. To reproduce the
debug run with unit tests, integration tests, public API tests, seven ROMs
and doctests, use `bash scripts/test_core_debug.sh`. With `cargo-llvm-cov`
installed, add `--coverage` to write `lcov.info`. This runs the instrumented
tests with all core features enabled and optimizations disabled.

Keep external crates in the core's `[dev-dependencies]` section. To check
the consumer build, run the following command. Only `vibe-emu-core` should
appear, even with every feature enabled.

```bash
cargo tree --locked -p vibe-emu-core --target all --all-features --edges normal,build
```

```bash
# Test all crates
cargo test

# Test specific crate
cargo test -p vibe-emu-core

# Run tests with output
cargo test -- --nocapture
```

### Core API documentation

For each core change, check what callers observe, even when the Rust
signatures stay the same. Update the affected Rustdoc and any examples
in the [core README](crates/vibe-emu-core/README.md). Use a runnable
example to show how to use a feature or handle a subtle case. The
[trace example](crates/vibe-emu-core/examples/trace.rs) doubles as a
doctest for `GameBoy::set_trace_observer` and needs no external ROM.

From the workspace root, check the links and public documentation,
then run the examples.

```sh
cargo rustdoc --locked -p vibe-emu-core --lib -- -D warnings -D missing-docs -D rustdoc::broken-intra-doc-links
cargo test --locked -p vibe-emu-core --doc
```

Repeat both commands with `--no-default-features`, then with
`--all-features`. Put the feature flag immediately after
`-p vibe-emu-core`. Open `target/doc/vibe_emu_core/index.html` to
review the rendered pages.

### Desktop UI checks

The ordinary desktop tests can run without a display. The optional
[screenshot check](docs/screenshots/README.md#reproduce-the-gallery)
needs a wgpu adapter. On Ubuntu, `libvulkan1` and `mesa-vulkan-drivers`
provide a software renderer for headless hosts. To compare references
and build the same offline gallery as Linux CI, run

```bash
VIBE_UI_COMPARE=1 cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui visual_tests::screenshots -- --ignored --exact --nocapture
python3 scripts/build_desktop_gallery.py
```

The PNGs and `vibeEmu-gallery.html` appear in `target/ui-screenshots/`.
For the independent BGB checks, see
[debugger verification](docs/DEBUGGER.md#check-the-debugger-against-bgb).

### Code Formatting

Format code according to Rust style guidelines:

```bash
cargo fmt --all
```

### Linting

Run Clippy linter:

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

## Releasing the core

Use the last [published crate](https://crates.io/crates/vibe-emu-core/versions)
as the starting point for release notes and migration advice. A version that
only appeared in a development manifest is not a release.

The [1.0.0 changes](crates/vibe-emu-core/README.md#changes-since-010)
extend the 0.1.0 API. Desktop and Android share the workspace version.
The Rust library and libretro implementation each have their own version.

Compare the candidate with the published archive. For 1.0.0, force the
compatibility check even though the major version changes. For later
releases, replace the baseline and choose the intended
[compatibility level](https://doc.rust-lang.org/cargo/reference/semver.html).

```sh
cargo semver-checks check-release -p vibe-emu-core --baseline-version 0.1.0 --release-type patch --all-features
cargo semver-checks check-release -p vibe-emu-core --baseline-version 0.1.0 --release-type patch --only-explicit-features
```

1. Check out the tested commit on `main` with a clean working tree. Check
   `cargo package --list --locked -p vibe-emu-core` for missing fixtures or
   unintended files. Run `cargo publish --dry-run --locked -p vibe-emu-core`.
2. Run `cargo package --locked -p vibe-emu-core`. Extract the resulting
   `.crate` from Cargo's `target/package/` directory outside the workspace.
   Copy only `tpp1.gb`, `redfromoam.gb`, `sgbears.gb` and the three `*_bear.png`
   files from the [prepared fixtures](#running-tests) into the extracted
   crate's `test_roms/shootout/`. Leave the rest of its cache empty.
   In the extracted directory run `cargo test --locked --lib --test integration --test public_api`,
   `cargo test --locked --doc` and `cargo test --locked --release --test roms --test rom_catalog`.
   This checks the unoptimized build and catches missing files that a local
   ROM cache or the workspace's development profile can hide.
3. Once approved for publication, create an annotated Git tag named
   `core-v<version>` for the version in the core manifest. If you have a
   project signing key, use `git tag -s` and `git verify-tag`. The 1.0.0
   release uses unsigned annotated tags (`git tag -a`). Check that
   `git rev-parse 'core-v<version>^{commit}'` gives the tested commit.
4. From that same commit, use an authorized crates.io account to run
   `cargo publish --locked -p vibe-emu-core`. Check that crates.io lists the
   version, then push that tag with `git push origin refs/tags/core-v<version>`.
   Verify the tag target on GitHub and the API documentation on docs.rs.

## Manual Release Binary Workflows (GitHub Actions)

The **Build All Release Binaries** workflow runs the Windows, Linux and
macOS desktop workflows. To include the unsigned Android APK, also supply
the app tag and Android version code. **Build Android Release** runs just
the [Android packaging step](#package-an-android-update).
These jobs produce artifacts for review. Publishing a release is a separate step.

### Running a Single Platform Workflow

1. Open **Actions** and select a desktop build workflow.
2. Select **Run workflow** and choose a branch or tag.
3. For a test build, leave **App tag** empty. A branch build then uses
   `<version>-dev.<run number>`. A tag build uses the checked-out app tag.
4. For release packages from a branch, enter the intended tag. Use
   `app-vX.Y.Z` or `app-vX.Y.Z-preview.N`. The numeric version must match
   [the player version in the workspace](Cargo.toml). Start preview numbers at 1.
5. Run the workflow. Download the artifacts from the run summary.

[The version script](scripts/desktop_release.py) sets `VIBEEMU_APP_VERSION`
before Cargo compiles the player. Check the version in **About** or use
`--version`. Publish the files from inside each artifact under the same tag.
Mark previews as prereleases. Keep the asset names below so
[Check for updates](docs/DESKTOP.md#check-for-updates) can identify desktop
packages for the current operating system and processor.

Native binaries can contain paths from the computer that compiled them.
The release workflows check the player and libretro libraries before packaging.
For a local desktop build, pass [`--remap-path-prefix`](https://doc.rust-lang.org/rustc/remap-source-paths.html)
to Rust for your home directory. Run `python scripts/release_privacy.py <executable>`
on the result before sharing it. Check other private build directories separately.

To verify a release against the public GitHub API from a supported desktop
target, run the following network test. The regular test suite uses local
release data.

```sh
cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui public_desktop_feed -- --ignored --nocapture
```

### Updating an installed player

For each patch, increase the workspace player version and update the lockfile.
For example, a 1.0.1 update uses `app-v1.0.1`. Leave the Rust library and
libretro versions unchanged unless you are also releasing those components.
Test the installers and the [Android upgrade](#check-an-android-upgrade)
against the last distributed packages. Keep a copy of the previous signed APK.

Create a draft release. Include this line in the notes for each preview
and stable app release. State which Windows files are signed, if any.

```markdown
[Downloads by platform](https://vulcandth.github.io/vibeEmu/get/) · [Code signing policy](https://vulcandth.github.io/vibeEmu/code-signing/)
```

Upload the installers, portable archives, APK,
RetroArch packages and `SHA256SUMS.txt`. Compare each upload with its local
digest before you publish. Mark a stable release as **Latest**. Open
**Check for Updates** in the previous release and confirm that **View release**
opens the new tag. The player never installs a package in the background.

### Output Artifacts and Paths

| Platform | Targets | Files under `dist/` |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `vibeEmu-windows-<target>-setup.exe`, `vibeEmu-windows-<target>.zip` |
| Linux | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | `vibeEmu-linux-<target>.deb`, `vibeEmu-linux-<target>.tar.gz` |
| macOS | Universal Intel and Apple silicon | `macos/vibeEmu.dmg`, `macos/vibeEmu.app.zip` |

- [Windows](.github/workflows/build-release-windows.yml) builds an
  [Inno Setup](https://jrsoftware.org/inno-setup) installer from the portable
  files. Both architectures have installation, upgrade and removal checks on
  disposable runners. The EXE files have no publisher signature.
- [Linux](.github/workflows/build-release-linux.yml) runs on Ubuntu 24.04
  for both architectures. `dpkg-shlibdeps` determines the runtime requirements.
  The workflow installs the DEB, checks the launcher and removes the package.
  For a local install from the tarball, put `vibeEmu` in `~/.local/bin` on
  your `PATH`. Merge `share/` into `${XDG_DATA_HOME:-$HOME/.local/share}`.
- [macOS](.github/workflows/build-mac-release.yml) includes the icon and
  license files in `vibeEmu.app/Contents/Resources/`. The workflow checks
  the ad hoc signature and mounts the DMG to verify the application and
  Applications shortcut. Separate Intel and Apple silicon runners extract
  the ZIP and [launch the player](packaging/macos/check-launch.swift)
  with no cartridge, then with Cloudrise in Play and Develop. Each check
  requires a visible window and an initialized graphics context.
  Public distribution still needs Developer ID
  signing and notarization for Gatekeeper to recognize the publisher.

### Icon Updates for Release Packaging

- Windows icon embedding is handled by `crates/vibe-emu-ui/build.rs` using
  `gfx/vibeEmu.ico`.
- macOS uses `gfx/app_icons/macos.png` for the Finder bundle and the
  running app in the Dock. The player uses the transparent logo on all
  systems.
- Linux packages `gfx/app_icons/png/` with a launcher matching the
  Wayland application ID, `com.vibeemu.vibeemu`.
- To refresh generated icon files after updating the source image, run:

```bash
python scripts/generate_app_icons.py
cargo run --locked -p vibe-emu-ui --example macos_icon
```

Then commit updated files under `gfx/` before running release workflows.

## Additional Resources

- [Rust Installation Guide](https://www.rust-lang.org/tools/install)
- [Cargo Book](https://doc.rust-lang.org/cargo/)
- [vibeEmu README](README.md)

## Dependency updates and license report

The desktop uses `eframe` 0.38 and `egui_dock` 0.23. The Intel macOS
executable uses the `glow` renderer in `eframe` to avoid probing Metal.
Other desktop targets probe for a suitable GPU and can fall back to
`glow`. The hardware probe and offscreen screenshot tests use `wgpu` 30
through `eframe::wgpu`. Keep these versions compatible.
Review the [desktop previews](docs/screenshots/) when
updating the renderer, fonts or widgets.

After updating dependency manifests, run `cargo update` and validate with
`cargo deny --locked check`. The audit includes test dependencies used to
fetch and unpack ROMs.

CI regenerates the workspace, core, desktop, libretro, mobile and mobile-sys reports with
cargo-about 0.8.4. Use the same version and commit the updated reports with
dependency changes. The desktop executable embeds its own report at compile
time. **Help → Third-party licenses** works even when the executable is
moved away from the files in the archive.

```bash
cargo install cargo-about --version 0.8.4 --locked
python3 scripts/update_license_reports.py
```

Use `--check` to check for stale reports without writing them. Each `about.hbs`
selects the sections in `scripts/licenses/` that apply to its package. The core
uses its own `about.toml`. The other reports share the root configuration. The script
reads the original notices from the test fixtures and vendored libmobile.
Keep the file hashes in `about.toml` up to date so cargo-about includes both
MIT notices from `rfd` and labels the bundled fonts correctly on every host.

Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test`, and `cargo test --release` before submitting dependency updates.
