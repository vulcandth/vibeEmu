# Building vibeEmu

This document provides detailed build instructions for vibeEmu on Windows, Linux, and macOS platforms.

## Prerequisites

### All Platforms

- **Rust toolchain**: Install the latest stable Rust toolchain from [rustup.rs](https://rustup.rs/).
  The desktop dependency stack requires Rust 1.95 or newer; the standalone core
  requires Rust 1.88 or newer.
- **Git**: For cloning the repository

### Windows

- **Visual Studio Build Tools** or **Visual Studio** with C++ build tools
  - Download from [Visual Studio Downloads](https://visualstudio.microsoft.com/downloads/)
  - Select "Desktop development with C++" workload
  - This provides the MSVC compiler that Rust's `cc` crate uses to compile the bundled `libmobile` C library
- **Android Studio** with the Android SDK, SDK Command-line Tools, and NDK if you want to build the Android app
- **Rust Android targets** if you want to build the Android app:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
  ```

### Linux

Install the following development packages using your distribution's package manager:

**Ubuntu/Debian:**
```bash
sudo apt-get update
sudo apt-get install -y \
    build-essential \
    libx11-dev \
    libgtk-3-dev \
    libasound2-dev \
    pkg-config
```

**Fedora/RHEL:**
```bash
sudo dnf install -y \
    gcc \
    gcc-c++ \
    libX11-devel \
    gtk3-devel \
    alsa-lib-devel \
    pkg-config
```

**Arch Linux:**
```bash
sudo pacman -S \
    base-devel \
    libx11 \
    gtk3 \
    alsa-lib \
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

The repository includes an Android app under `android/` plus an in-repo JNI bridge crate at `crates/vibe-emu-android`.

On Windows, make sure these components are installed first:

- Android SDK platform `android-36`
- Android SDK Build-Tools `36.1.0`
- Android NDK `29.0.14206865`
- Android SDK Command-line Tools
- `cargo-ndk`:
  ```bash
  cargo install cargo-ndk
  ```

If Android Studio installed the SDK into the default location, the wrapper build should work once `JAVA_HOME` points at the bundled JBR:

```powershell
$env:JAVA_HOME="C:\Program Files\Android\Android Studio\jbr"
$env:ANDROID_SDK_ROOT="$env:LOCALAPPDATA\Android\Sdk"
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cd android
.\gradlew.bat assembleDebug
```

The debug APK is written to `android/app/build/outputs/apk/debug/app-debug.apk`.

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

#### Without Mobile Adapter GB Support

If you don't need Mobile Adapter GB support or want to avoid the C toolchain requirement:

```bash
cargo build -p vibe-emu-ui --no-default-features
```

#### Using System libmobile

If you have `libmobile` installed on your system and prefer to use it instead of the bundled version:

```bash
cargo build -p vibe-emu-ui --no-default-features --features mobile-system
```

**Note**: This requires `libmobile` to be installed and discoverable by the
linker. If needed, set `LIBMOBILE_LIB_DIR=/path/to/libdir` before building.

## Running

After building, you can run the emulator directly:

```bash
# Development build
cargo run -p vibe-emu-ui -- path/to/rom.gb

# Release build (better performance)
cargo run -p vibe-emu-ui --release -- path/to/rom.gb
```

The release build provides significantly better emulation performance and is recommended for playing games.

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

```bash
# Test all crates
cargo test

# Test specific crate
cargo test -p vibe-emu-core

# Run tests with output
cargo test -- --nocapture
```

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

## Manual Release Binary Workflows (GitHub Actions)

The repository includes manually triggered workflows for release binaries:

- **Build Windows Release Binaries** (`.github/workflows/build-release-windows.yml`)
- **Build Linux Release Binaries** (`.github/workflows/build-release-linux.yml`)
- **Build macOS Release Binaries** (`.github/workflows/build-mac-release.yml`)
- **Build All Release Binaries** (`.github/workflows/build-release-all.yml`)

### Running a Single Platform Workflow

1. Open the repository **Actions** tab.
2. Select the platform workflow.
3. Click **Run workflow**.
4. Download artifacts from the workflow run summary.

### Output Artifacts and Paths

- **Windows**
  - Targets: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`
  - Build output: `target/<target>/release/vibe-emu-ui.exe`
  - Uploaded artifact: `vibeEmu-windows-<target>` as `dist/vibeEmu-windows-<target>.zip`
    containing `vibeEmu.exe`, `LICENSE`, and `THIRD_PARTY_LICENSES.md`
- **Linux**
  - Targets: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`
  - ARM64 builds require the GitHub-hosted `ubuntu-24.04-arm` runner (public-repo ARM runner availability required)
  - Build output: `target/<target>/release/vibe-emu-ui`
  - Uploaded artifact: `vibeEmu-linux-<target>` as `dist/vibeEmu-linux-<target>.tar.gz`
    containing `vibeEmu`, `LICENSE`, and `THIRD_PARTY_LICENSES.md`
- **macOS**
  - Targets: `x86_64-apple-darwin`, `aarch64-apple-darwin` (combined into a universal app)
  - Build output: `vibeEmu.app/Contents/MacOS/vibeEmu`
  - Uploaded artifact: `vibeEmu-macos-universal` as `dist/macos/vibeEmu.app.zip`
    with legal files embedded at
    `vibeEmu.app/Contents/MacOS/{LICENSE,THIRD_PARTY_LICENSES.md}`

### Icon Updates for Release Packaging

- Windows icon embedding is handled by `crates/vibe-emu-ui/build.rs` using
  `gfx/vibeEmu.ico`.
- macOS app bundle icon is generated from `gfx/vibeEmu_512px.png`.
- To refresh generated icon files after updating the source image, run:

```bash
python scripts/generate_app_icons.py
```

Then commit updated files under `gfx/` before running release workflows.

## Additional Resources

- [Rust Installation Guide](https://www.rust-lang.org/tools/install)
- [Cargo Book](https://doc.rust-lang.org/cargo/)
- [vibeEmu README](README.md)

## Dependency updates and license report

Keep `eframe`, `egui_dock`, and every platform-specific `wgpu` dependency on
compatible releases. Currently `egui_dock` 0.21 requires egui 0.36, so the
desktop uses `eframe` 0.36.2 and `wgpu` 30. Upgrade to egui 0.37 only when
a compatible docking release is available.

After updating dependency manifests, run `cargo update` and validate with
`cargo deny --locked check`. The audit includes test dependencies used to
fetch and unpack ROMs.

CI compares the checked-in license report against cargo-about 0.8.4. Use the
same version locally and commit the regenerated report with dependency updates:

```bash
cargo install cargo-about --version 0.8.4 --locked
cargo about generate --locked --config about.toml about.hbs -o THIRD_PARTY_LICENSES.md
```

Also regenerate the reports shipped with individual crates, using each crate's
own template and configuration (run from the repository root):

```bash
for crate in vibe-emu-core vibe-emu-ui vibe-emu-mobile vibe-emu-mobile-sys; do
    cargo about generate --locked \
        --manifest-path "crates/$crate/Cargo.toml" \
        --config "crates/$crate/about.toml" \
        "crates/$crate/about.hbs" -o "crates/$crate/THIRD_PARTY_LICENSES.md"
done
```

Keep the explicit license-file clarifications in `about.toml` when updating
dependencies. In particular, `rfd` bundles two MIT notices; listing both avoids
platform-dependent file selection and preserves both copyright notices.

Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test`, and `cargo test --release` before submitting dependency updates.
Both test runs include the Gambatte ROMs. Use `cargo gambatte_test` to run that suite alone.
