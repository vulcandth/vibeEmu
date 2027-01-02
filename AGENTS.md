# AGENT Instructions

This repository contains **vibeEmu**, a cycle-accurate Game Boy / Game Boy Color emulator written in Rust. The core emulation
lives in `crates/vibe-emu-core/src/` (modules for the CPU, MMU, PPU, APU, timer, cartridge, input, serial, audio, and the `GameBoy` facade). The
`crates/vibe-emu-ui/` crate provides the `egui` + `eframe` frontend, while core integration tests reside under `crates/vibe-emu-core/tests/`. Assets such as logos
live in `gfx/`, test-only reference screenshots live under `crates/vibe-emu-core/tests/reference_screenshots/`, and a patched
copy of `libmobile` is vendored under `crates/vibe-emu-mobile/vendor/`.

## Before you write code
- Prefer original implementations. When adapting code, verify its license is compatible, credit the author and license beside the adapted section, and update the relevant `about.hbs` templates and generated `THIRD_PARTY_LICENSES.md` reports.
- Read `README.md`, the relevant modules, and existing tests to understand the current architecture and command-line options.
- For performance work, read [the current results](docs/PERFORMANCE.md) and
  [the reproducible workflow and resume guide](docs/PERFORMANCE_WORKFLOW.md).
- Keep changes scoped to the subsystem you are improving. Coordinate updates that touch shared scheduling/state (e.g.
  `gameboy.rs`, `hardware.rs`, or timing-critical code) to avoid regressions in other modules.
- Maintain the separation between platform-agnostic emulator logic and platform-specific frontends. Windowing, input, and audio
  plumbing should stay outside of the core emulation modules.

## Coding guidelines
- Use idiomatic Rust (edition 2024). Document new public APIs with Rustdoc where it clarifies hardware behaviour and annotate
  tricky timing or hardware quirks with inline comments.
- For every `vibe-emu-core` change, check the affected Rustdoc against actual behaviour, including existing APIs.
  Add or update runnable examples where they help callers, then [verify the docs and doctests](BUILD.md#core-api-documentation).
- Keep `vibe-emu-core` free of external runtime and build dependencies under every feature. Minimize dev dependencies and limit them to the test harness.
- If you add dependencies, update `Cargo.toml`, `Cargo.lock`, and any related documentation. Prefer upstream dependencies. Vendor a crate only when a necessary patch cannot be consumed upstream. Changes to vendored crates should be
  isolated to `vendor/` with a clear explanation of why the patch is necessary.
- Update documentation or CLI help when you change user-facing behaviour.

## Testing & tooling
Run the full suite whenever you touch Rust code or modify build configuration:
1. `cargo fmt --all`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test`
4. `cargo test --release`

Note: The `TEST_STATUS.md` report can be regenerated with `python scripts/update_test_status.py` but is not required for CI.

> **Speeding up local workflows:** When you are iterating on a change that only affects a single crate you can target that crate
> with `cargo fmt -p <crate>`, `cargo clippy -p <crate> -- -D warnings`, and `cargo test -p <crate>`. This keeps feedback cycles
> short while preserving the expectation that the full workspace suite passes before you submit a pull request.

Integration tests automatically download required ROM bundles into `test_roms/` on first run; ensure network access is available
and leave the archive intact for subsequent runs. Investigate failing third-party ROMs instead of deleting or disabling tests.

## Releases and the website
- Update and publish `gh-pages` as part of a full, stable release. Keep the public website, manuals, policies, screenshots
  and download links aligned with the latest stable release.
- For previews and other prereleases, put changes, download links, compatibility notes and testing instructions in the
  GitHub prerelease notes. Leave `gh-pages` unchanged. Keep any proposed website updates in local release notes until
  the full release.

## Additional expectations
- Add or update unit/integration tests when fixing bugs or introducing behaviour, especially around CPU/APU/PPU timing and other
  hardware edge cases.
- Keep commits and PRs focused, and use descriptive prefixes such as `ppu: fix mode 3 timing`. Reference the tests you ran in the
  PR description.
- Preserve determinism where possible—avoid introducing sources of randomness that would break reproducibility.
- Treat existing player data as persistent across updates. For Android storage changes, test the previous on-disk format and
  [check an in-place upgrade](BUILD.md#check-an-android-upgrade) with a disposable library and saves.

Following these guidelines keeps vibeEmu maintainable, accurate, and easy for future contributors to navigate.
