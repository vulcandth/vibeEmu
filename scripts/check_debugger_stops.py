"""Check the desktop debugger fixture with a local copy of BGB 1.6.6.

This optional Windows check reads the existing test cases. It doesn't install
an emulator or change reference values. Regular cargo tests use the checked-in
register snapshots and don't require BGB.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import tempfile
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "crates/vibe-emu-ui/tests/fixtures"


def state_fields(state: Path) -> dict[str, bytes]:
    """Read the named fields of a local BGB state for the optional checks."""
    data = state.read_bytes()
    if data[:7] != b"BGB1.0\0":
        raise ValueError("Expected a BGB 1.0 state container")
    fields = {}
    pos = 11
    while pos < len(data):
        end = data.index(0, pos)
        name = data[pos:end].decode("ascii")
        pos = end + 5
        size = int.from_bytes(data[pos - 4:pos], "little")
        fields[name] = data[pos:pos + size]
        pos += size
    if pos != len(data):
        raise ValueError("Incomplete BGB state")
    return fields


def registers(state: Path) -> str:
    """Read only the named CPU fields and the initialized WRAM byte."""
    fields = state_fields(state)
    pairs = [int.from_bytes(fields[k], "little") for k in ("PC", "SP", "AF", "BC", "DE", "HL")]
    bank = int.from_bytes(fields["irombank"], "little")
    return " ".join(f"{v:04X}" for v in pairs) + (
        f" {bank:02X} {fields['WRAM'][0]:02X} {fields['HALT'][0]}"
    )


def stop(bgb: Path, work: Path, index: int, flags: list[str], *, system: str = "DMG") -> str:
    state = work / f"stop{index}.sna"
    # Default auto selection boots the SGB-enhanced fixture in SGB mode.
    # Force monochrome timing except when exercising the SGB receiver.
    modes = {"DMG": ["-set", "SystemMode=0"], "SGB": []}
    subprocess.run(
        [str(bgb), "-hf", "-ini", str(work / "test.ini"), "-nowriteini",
         *modes[system], *flags, "-rom", "commands.gb", "-stateonexit", state.name],
        cwd=work,
        check=True,
        timeout=10,
    )
    return registers(state)


def cases(filename: str):
    for line in (FIXTURES / filename).read_text(encoding="ascii").splitlines():
        if line and not line.startswith("#"):
            yield line.split()


def check(bgb: Path, work: Path) -> int:
    fixture = FIXTURES / "commands.gb"
    rom = work / fixture.name
    shutil.copyfile(fixture, rom)
    checked = 0
    errors = 0
    for kind, query, *expected in cases("commands.txt"):
        # The idle loop also serves as an exit for deliberately unmapped banks.
        if kind == "br":
            flags = ["-br", query if query.startswith("0280") else f"{query},0280"]
        elif kind == "wp":
            flags = ["-wp", query, "-br", "0280"]
        else:
            raise ValueError(kind)
        actual = stop(bgb, work, checked, flags)
        if actual.split() != expected:
            print(f"{kind} {query} expected {' '.join(expected)}, got {actual}")
            errors += 1
        checked += 1
    for key, flag, system, start, origin in cases("exceptions.txt"):
        # Redirect Steps after register/WRAM initialization in the private copy.
        data = bytearray(fixture.read_bytes())
        data[0x160:0x163] = b"\xc3" + int(start, 16).to_bytes(2, "little")
        data[0x14e:0x150] = bytes(2)
        data[0x14e:0x150] = (sum(data) & 0xffff).to_bytes(2, "big")
        rom.write_bytes(data)
        flags = ["-set", f"{flag}=1", "-br", "0280"]
        pc = stop(bgb, work, checked, flags, system=system).split()[0]
        if pc != origin:
            print(f"{system} {key} expected PC {origin}, got {pc}")
            errors += 1
        checked += 1
    print(f"Checked {checked} BGB stops, {errors} differences")
    return int(errors > 0 or not checked)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bgb", type=Path, required=True, help="Path to bgb.exe")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="vibeemu-stops-") as directory:
        return check(args.bgb.resolve(strict=True), Path(directory))


if __name__ == "__main__":
    raise SystemExit(main())
