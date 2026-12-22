# rcheevos

These files come from [RetroAchievements/rcheevos v12.5.0](https://github.com/RetroAchievements/rcheevos/tree/1433173220a7eaede6a9ed7a18e94117be1821e0).
They are unmodified. See the [MIT license](rcheevos-12.5.0/LICENSE)
and the Aladdin Enterprises notice in [md5.c](rcheevos-12.5.0/src/rhash/md5.c).

The player needs the C client, Connect API, runtime and message digest.
The published `rcheevos-sys` 0.1.0 crate contains 11.6 and requires bindgen.
The C adapter in [client.c](../src/client.c) uses the 12.5 API. Building
the selected sources with `cc` keeps desktop and Android builds offline
after Cargo fetches dependencies. The build omits the toolkit, editor,
disc readers and support for other file formats.

For updates, verify the upstream tag, replace the selected files with
the same paths from that tag and review the API changes in `rc_client.h`.
Update `build.rs`, the versioned paths, the license templates and this
reference. Run `python scripts/update_license_reports.py`, the workspace
tests and the Android build. The tests use only local responses.
