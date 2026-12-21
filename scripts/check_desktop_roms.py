"""Rebuild the two desktop ROMs with RGBDS 1.0 and check for stale artifacts."""

from __future__ import annotations

import argparse
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEMO = ROOT / "examples/cloudrise"
FIXTURES = ROOT / "crates/vibe-emu-ui/tests/fixtures"


def build(
    work: Path, source: Path, rom: str, *flags: str, symbols: bool = False, defines: tuple[str, ...] = ()
) -> dict[Path, bytes]:
    def run(*args: str | Path) -> None:
        subprocess.run(args, cwd=source.parent, check=True)

    obj = work / source.with_suffix(".o").name
    image = work / rom
    sym = image.with_suffix(".sym")
    definitions = [arg for name in defines for arg in ("-D", name)]
    run("rgbasm", "-Wall", "-Werror", *definitions, "-o", obj, source.name)
    run("rgblink", "-n", sym, "-o", image, obj)
    run("rgbfix", "-v", "-p", "0", *flags, image)
    files = {source.parent / image.name: image.read_bytes()}
    if symbols:
        files[source.parent / sym.name] = sym.read_bytes().replace(b"\r\n", b"\n")
    return files


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="update the ROMs and Cloudrise symbols")
    args = parser.parse_args()
    # Build both before writing anything. The command tests need a symbol-free ROM.
    with tempfile.TemporaryDirectory(prefix="vibeemu-rgbds-") as directory:
        work = Path(directory)
        try:
            expected = build(
                work, DEMO / "cloudrise.asm", "Cloudrise.gb", "-t", "CLOUDRISE",
                "-c", "-s", "-l", "0x33", "-k", "00", symbols=True
            )
            commands = build(
                work, FIXTURES / "commands.asm", "commands.gb",
                "-s", "-l", "0x33", "-m", "1", "-t", "COMMANDS",
            )
            expected.update(commands)
        except FileNotFoundError as error:
            parser.error(f"{error}. Put RGBDS 1.0 on PATH.")
        except subprocess.CalledProcessError as error:
            return error.returncode

    failed = False
    for path, data in expected.items():
        current = path.read_bytes() if path.is_file() else b""
        if path.suffix == ".sym" and not args.write:
            current = current.replace(b"\r\n", b"\n")
        if current == data:
            status = "OK"
        elif args.write:
            path.write_bytes(data)
            status = "Updated"
        else:
            failed = True
            status = "Missing or stale"
        print(status, path.relative_to(ROOT))
    if failed:
        print("After reviewing the sources, use --write to regenerate the files.")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
