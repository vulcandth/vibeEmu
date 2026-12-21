"""Assemble the original frontend firmware and check its embedded copies."""

from __future__ import annotations

import argparse
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIRMWARE = ROOT / "crates/vibe-emu-frontend/firmware"
PALETTES = ROOT / "crates/vibe-emu-core/src/cgb_boot.rs"
MODELS = {
    "mono": ("dmg0", "dmg", "mgb"),
    "sgb": ("sgb", "sgb2"),
    "color": ("cgb0", "cgb", "agb0", "agb"),
}


def export_palettes(directory: Path) -> None:
    """Use the same tables as skip-boot without exporting a new core API.

    Check each table's shape before assembling. Palette windows can straddle
    two RGB555 palettes, so verify every overlap, including unaligned ones.
    The title keys and colors in the core are adapted from SameBoy v1.0.2
    (BootROMs/cgb_boot.asm), © 2015–2025 Lior Halphon, MIT (Expat).
    """
    source = PALETTES.read_text(encoding="utf-8")

    def check(condition: bool, label: str) -> None:
        if not condition:
            raise ValueError(f"Review {label} in {PALETTES.name} and the firmware lookup")

    def table(name: str) -> str:
        match = re.search(rf"const {name}:\s*[^\n]+?=\s*\[(.*?)\];", source, re.S)
        if not match:
            raise ValueError(f"Missing {name} in {PALETTES.name}")
        return re.sub(r"//[^\n]*", "", match[1])

    def numbers(text: str) -> list[int]:
        return [int(word.strip(), 0) for word in text.split(",") if word.strip()]

    sums = bytes(numbers(table("CHECKSUMS")))
    selections = bytes(numbers(table("PALETTE_SELECTIONS")))
    letters = re.search(r'const FOURTH_LETTERS: .*?b"([^"]+)"', source)
    if not letters:
        raise ValueError(f"Missing FOURTH_LETTERS in {PALETTES.name}")
    keys = letters[1].encode("ascii")
    check(len(sums) == 79 and len(keys) == 29, "title keys")
    check(len(selections) == 65 + len(keys) and all(n & 31 < 30 for n in selections),
          "palette selections")

    words = {}
    for name, addr, colors in re.findall(
        r"const PAL_(\w+): ScratchPalette = \(0x(\w+), \[([^]]+)\]\);", source
    ):
        offset = int(addr, 16)
        values = numbers(colors)
        check(int(name, 16) == offset and len(values) == 4, name)
        data = b"".join(value.to_bytes(2, "little") for value in values)
        for index, byte in enumerate(data, offset):
            check(words.setdefault(index, byte) == byte, f"palette offset {index}")
    triplets = bytes(int(n, 16) for n in re.findall(r"PAL_([A-F0-9]+)", table("TRIPLETS")))
    check(len(triplets) == 90, "palette triplets")
    check(all(i in words for start in triplets for i in range(start, start + 8)),
          "palette windows")
    check(max(words) == 262, "palette extent")
    # Keep the offsets used by the WRAM work area. The last 8-byte window
    # begins at $ff, so reading it crosses the page boundary.
    for name, data in {
        "sums": sums, "letters": keys, "selections": selections,
        "triplets": triplets, "colors": bytes(words.get(i, 0) for i in range(263)),
    }.items():
        (directory / f"{name}.bin").write_bytes(data)


def assemble(directory: Path, source: str, model: str) -> bytes:
    obj = directory / f"{model}.o"
    image = obj.with_suffix(".bin")
    subprocess.run(
        ["rgbasm", "-Wall", "-Werror", "-I", directory, "-D", f"MODEL_{model.upper()}=1",
         "-o", obj, f"{source}.asm"],
        cwd=FIRMWARE, check=True,
    )
    # These are boot images. Never run rgbfix or insert a cartridge header.
    subprocess.run(
        ["rgblink", "-x", "-p", "0", "-o", image, obj], cwd=FIRMWARE, check=True,
    )
    data = image.read_bytes()
    if len(data) != (0x900 if source == "color" else 0x100):
        raise ValueError(f"{model} has an unexpected image size")
    if data[0xfe:0x100] != b"\xe0\x50" or any(data[0x100:0x200]):
        raise ValueError(f"{model} must unmap at $00fe and leave the cartridge header open")
    return data


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="update the embedded images")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="vibeemu-boot-") as directory:
        work = Path(directory)
        try:
            export_palettes(work)
            built = {
                FIRMWARE / "prebuilt" / f"{model}.bin": assemble(work, source, model)
                for source, variants in MODELS.items() for model in variants
            }
        except FileNotFoundError as error:
            parser.error(f"{error}. Put RGBDS 1.0 on PATH.")
        except subprocess.CalledProcessError as error:
            return error.returncode
    failed = False
    for path, data in built.items():
        if path.is_file() and path.read_bytes() == data:
            status = "OK"
        elif args.write:
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(data)
            status = "Updated"
        else:
            failed = True
            status = "Missing or stale"
        print(status, path.relative_to(ROOT))
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
