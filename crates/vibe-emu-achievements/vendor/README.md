# rcheevos

The desktop and Android players compile a subset of the upstream
[rcheevos 12.5.0 C release](https://github.com/RetroAchievements/rcheevos/tree/1433173220a7eaede6a9ed7a18e94117be1821e0).
CI compares each file byte for byte with that commit, including the
[MIT license](rcheevos-12.5.0/LICENSE) and the Aladdin Enterprises notice in
[md5.c](rcheevos-12.5.0/src/rhash/md5.c).

The [published Rust binding](https://crates.io/crates/rcheevos-sys/0.1.0)
builds rcheevos 11.6. That release lacks
`rc_client_set_allow_background_memory_reads`, which keeps reads of the
live Game Boy on the emulation thread. It also lacks the `badge_url` and
`badge_locked_url` fields that supply the artwork. The upstream C project
has no Cargo manifest. No Rust crate or generated bindings are vendored.

[build.rs](../build.rs) uses `cc` to compile the C client, Connect API,
runtime and message digest. The [adapter](../src/client.c) contains the
player-specific code. Keeping these files in the source archive lets a
source ZIP build offline after Cargo fetches dependencies, including when
cross-compiling for Android. No build script downloads or patches C code.

For updates, verify the upstream tag, replace the selected files with
the same paths from that tag and review the API changes in `rc_client.h`.
Update the pinned commit and path in the license job in
[`ci.yml`](../../../.github/workflows/ci.yml), the versioned paths in
`build.rs` and the license generator, and this reference. Run
`python scripts/update_license_reports.py`, the workspace tests and the
Android build. The default tests use only local responses.
