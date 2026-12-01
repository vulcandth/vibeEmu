# 3DS frontend notices

vibeEmu is MIT-licensed; see [LICENSE](LICENSE). This frontend uses the portable
core without libmobile, the desktop UI, or their additional dependencies.

- [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) contains the Cargo dependency
  notices for the nested lockfile, including ctru-rs/ctru-sys, pthread-3ds and
  shim-3ds. Reproduce it from the repository root using cargo-about 0.8.4:

  ```bash
  target/3ds-tools/cargo/bin/cargo-about generate --locked --offline \
    --manifest-path platform/3ds/Cargo.toml --config platform/3ds/about.toml \
    platform/3ds/about.hbs -o platform/3ds/THIRD_PARTY_LICENSES.md
  ```

- The graphical menus use a raster subset of DejaVu Sans. Preserve the
  [font copyright and license](assets/FONT-LICENSE.txt); DejaVu changes are
  public domain. `scripts/generate_3ds_font.py` generates this asset with Pillow,
  which is a host tool and is not linked into the app.
- PNG screenshot encoding uses the `png` crate and its dependencies, included
  in the generated Cargo notice report above.
- The core contains APU and DMG PPU/DMA algorithms derived from
  [SameBoy](https://github.com/LIJI32/SameBoy). Preserve
  [its MIT notice](licenses/SameBoy-MIT.txt).
- The connection-completion workaround follows the documented 3DS behavior in
  [RetroArch net_socket.c](https://github.com/libretro/RetroArch/blob/master/libretro-common/net/net_socket.c).
  Preserve [that file's MIT notice](licenses/RetroArch-network-MIT.txt).
- `benchmark.rsf` is adapted from
  [Steveice10/buildtools](https://github.com/Steveice10/buildtools/blob/master/3ds/template.rsf).
  The application identity, speed/memory settings, and service/filesystem
  permissions were changed for this benchmark. Preserve
  [its MIT notice](licenses/buildtools-MIT.txt).
- `src/loader_ctru.c` implements the Rosalina target/argument IPC protocol
  informed by [devkitPro/3ds-hbmenu](https://github.com/devkitPro/3ds-hbmenu/blob/master/source/loaders/rosalina.c).
  Credit to the original hbmenu authors, including smea, fincs, GEMISIS and
  mtheall, and WinterMute for the netloader. Upstream permits code reuse with
  attribution in its [README](https://github.com/devkitPro/3ds-hbmenu#contributing);
  this notice does not assign an invented SPDX license to that upstream code.
- The native SDK links [libctru](https://github.com/devkitPro/libctru), under
  [the zlib notice](licenses/libctru-Zlib.txt). The Rust wrappers' notice is also
  retained in [licenses/ctru-rs-Zlib.txt](licenses/ctru-rs-Zlib.txt).
- devkitARM supplies the C runtime and compiler support library. Preserve
  [newlib notices](licenses/newlib-COPYING.txt) and the
  [GCC Runtime Library Exception](licenses/GCC-runtime-exception.txt) with
  [GPLv3](licenses/GPL-3.0.txt). Upstream sources are
  [devkitPro/newlib](https://github.com/devkitPro/newlib) and
  [GCC](https://gcc.gnu.org/). Tool versions and the exact SDK image/layers are
  recorded in the generated build manifest; these notice copies do not replace
  that provenance.

Rust's standard library is built from the recorded nightly toolchain; its
[license notices](https://github.com/rust-lang/rust/tree/master/LICENSES) also
apply. SDK executables, cargo-3ds, makerom and the Python QR generator are build
or host tools rather than code embedded by this app; their distributions retain
their own notices.

The input game ROM is separately supplied by the tester. This repository's MIT
license grants no rights to that ROM. Local CIA artifacts embed it and are not
public release assets. Keep this notice directory and generated license report
with any shared benchmark source/binary bundle.
