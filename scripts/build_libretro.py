#!/usr/bin/env python3
"""Build the native RetroArch core or package and test a release archive."""

import argparse
import ctypes as c
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile

from release_privacy import build_environment, check_binary

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "crates/vibe-emu-libretro"
NAME = "vibeemu_libretro"
SUFFIX = {"win32": ".dll", "darwin": ".dylib", "linux": ".so"}[sys.platform]
# These are the only support files shipped alongside a core, on every platform.
SUPPORT = {
    NAME + ".info": CRATE / (NAME + ".info"),
    "LICENSE": ROOT / "LICENSE",
    "THIRD_PARTY_LICENSES.md": CRATE / "THIRD_PARTY_LICENSES.md",
    "README.md": ROOT / "docs/LIBRETRO.md",
    "Cloudrise.gb": ROOT / "examples/cloudrise/Cloudrise.gb",
}
ENTRY_POINTS = """
api_version init deinit set_environment set_video_refresh set_audio_sample
set_audio_sample_batch set_input_poll set_input_state set_controller_port_device
get_system_info get_system_av_info get_region load_game load_game_special
unload_game get_memory_data get_memory_size run reset serialize_size serialize
unserialize cheat_set cheat_reset
""".split()


class Info(c.Structure):
    _fields_ = [("name", c.c_char_p), ("version", c.c_char_p), ("extensions", c.c_char_p),
                ("fullpath", c.c_bool), ("block_extract", c.c_bool)]


class Game(c.Structure):
    _fields_ = [("path", c.c_char_p), ("data", c.c_void_p), ("size", c.c_size_t),
                ("meta", c.c_char_p)]


def build():
    # Use the artifact Cargo actually linked, including a custom target dir.
    output = subprocess.check_output([
        "cargo", "build", "--locked", "--release", "-p", "vibe-emu-libretro",
        "--message-format=json-render-diagnostics",
    ], cwd=ROOT, env=build_environment(), text=True, encoding="utf-8")
    for line in output.splitlines():
        msg = json.loads(line)
        if msg["reason"] == "compiler-artifact" and msg["target"]["name"] == NAME:
            return next(Path(p) for p in msg["filenames"] if p.endswith(SUFFIX))
    raise RuntimeError("Cargo did not produce the host libretro library")


def check(path, info_text, rom):
    # A Rust unit test cannot detect missing exports or a bad dynamic link.
    # Load the staged library in a real C ABI consumer on each desktop OS.
    core = c.CDLL(str(path))
    for name in ENTRY_POINTS:
        getattr(core, "retro_" + name).restype = None
    core.retro_api_version.restype = c.c_uint
    core.retro_load_game.restype = c.c_bool
    core.retro_get_memory_size.restype = c.c_size_t
    core.retro_get_memory_data.restype = c.c_void_p
    core.retro_cheat_set.argtypes = [c.c_uint, c.c_bool, c.c_char_p]
    core.retro_cheat_reset.argtypes = []
    core.retro_serialize_size.restype = c.c_size_t
    core.retro_serialize.restype = core.retro_unserialize.restype = c.c_bool
    core.retro_serialize.argtypes = core.retro_unserialize.argtypes = [c.c_void_p, c.c_size_t]
    if core.retro_api_version() != 1:
        raise RuntimeError("Unexpected API version")
    info = Info()
    core.retro_get_system_info(c.byref(info))
    with (CRATE / "Cargo.toml").open("rb") as manifest:
        expected = tomllib.load(manifest)["package"]["version"]
    if info.version != expected.encode():
        raise RuntimeError(f"Expected libretro version {expected}, got {info.version!r}")
    if (info.fullpath or info.name != b"vibeEmu" or
            f'supported_extensions = "{info.extensions.decode()}"' not in info_text):
        raise RuntimeError("The info file and core disagree")
    data = c.create_string_buffer(rom)
    game = Game(None, c.addressof(data), len(rom), None)
    core.retro_init()
    try:
        if not core.retro_load_game(c.byref(game)):
            raise RuntimeError("Could not load the demo ROM")
        try:
            core.retro_run()
            # System RAM is memory ID 2. The demo selects Color in Auto.
            ram = core.retro_get_memory_data(2)
            if not ram or core.retro_get_memory_size(2) != 32768:
                raise RuntimeError("Missing Color work RAM")
            buf = c.create_string_buffer(core.retro_serialize_size())
            if not buf or not core.retro_serialize(buf, len(buf)):
                raise RuntimeError("Save state failed")
            core.retro_reset()
            if not core.retro_unserialize(buf, len(buf)) or core.retro_get_memory_data(2) != ram:
                raise RuntimeError("Could not restore the demo with stable RAM pointers")
            # Cloudrise uses WRAM banks 0 and 1. Exercise the two cheat exports
            # through the host ABI in unused bank 7, including a joined code.
            scratch = (c.c_ubyte * 2).from_address(ram + 0x7123)
            scratch[:] = (0, 0)
            core.retro_cheat_set(0, True, b"97AB23D1+97CD24D1")
            for _ in range(300):  # Give the built-in startup ROM time to finish.
                core.retro_run()
                if scratch[:] == [0xAB, 0xCD]:
                    break
            else:
                raise RuntimeError("GameShark codes did not reach work RAM")
            core.retro_cheat_reset()
            scratch[:] = (0, 0)
            core.retro_run()
            if scratch[:] != [0, 0]:
                raise RuntimeError("GameShark codes still active after reset")
        finally:
            core.retro_unload_game()
    finally:
        core.retro_deinit()


def package(library: Path, archive: Path, *, android=False):
    """Package only the named build outputs. Never bundle a local target directory."""
    suffixes = (".so",) if android else (".dll", ".dylib", ".so")
    if library.suffix not in suffixes or not library.stat().st_size:
        raise ValueError("Expected a nonempty libretro library for this platform")
    check_binary(library.read_bytes())
    name = NAME + ("_android" if android else "") + library.suffix
    archive.parent.mkdir(exist_ok=True, parents=True)
    with ZipFile(archive, "w", ZIP_DEFLATED) as out:
        out.write(library, name)
        for filename, source in SUPPORT.items():
            out.write(source, filename)
    with ZipFile(archive) as result:
        if result.testzip() or result.read(name) != library.read_bytes():
            raise RuntimeError("Damaged libretro archive")
    print(f"Packaged {name} in {archive}")


def verify(directory: Path):
    """Load a trusted package on its native runner, including cross builds."""
    path = directory.resolve() / (NAME + SUFFIX)
    check(path, (directory / (NAME + ".info")).read_text(encoding="utf-8"),
          (directory / "Cloudrise.gb").read_bytes())
    print(f"Verified {len(ENTRY_POINTS)} exports, demo startup, save/restore and cheats in {path}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--package", nargs=2, type=Path, metavar=("LIBRARY", "ZIP"))
    mode.add_argument("--check", type=Path, metavar="DIRECTORY", help="Load an unpacked, trusted desktop build")
    parser.add_argument("--android", action="store_true", help="Use Android's core filename")
    args = parser.parse_args()
    if args.package:
        package(*args.package, android=args.android)
        return
    if args.android:
        parser.error("--android requires --package")
    if args.check:
        verify(args.check)
        return
    source = build()
    out = ROOT / "target/libretro"
    out.mkdir(parents=True, exist_ok=True)
    path = out / (NAME + SUFFIX)
    shutil.copyfile(source, path)
    for filename, source in SUPPORT.items():
        shutil.copyfile(source, out / filename)
    verify(out)


if __name__ == "__main__":
    main()
