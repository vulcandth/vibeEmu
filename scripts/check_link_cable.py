"""Check the shared desktop/Android cable using two original RGBDS cartridges.

By default run two instances of vibeEmu. With --bgb, also compare BGB 1.6.6
on Windows in each host and clock role, including a BGB-only control.
Pass --android emulator-5554 to pair the desktop player with a local Android
Studio emulator that has both debug APKs installed. Every check expects the
bytes in the two cartridges, regardless of emulator.
"""

from __future__ import annotations

import argparse
import base64
from collections.abc import Callable
import json
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import time

from android_device import APP, virtual_device
from check_debugger_stops import state_fields
from check_desktop_roms import ROOT, build

SOURCE = ROOT / "crates/vibe-emu-frontend/tests/fixtures/link.asm"
# Index by the receiving player's clock role. The leading 08 is the byte count.
EXPECTED = ("083dff009172b10766", "084c00ff1324a9547c")
# Flags for CGB fast serial, a frame gap, groups of 64 delay iterations
# and double CPU speed. Give fast receivers two synchronization
# intervals (about 2 ms) to rearm SC. Keep shorter gaps as explicit
# stress cases, including the 1 ms double-speed BGB 1.6.6 comparison.
MODES = {
    "spaced": (0, 1, 0, 0), "burst": (0, 0, 0, 0),
    "fast": (1, 0, 8, 0), "fast-double": (1, 0, 16, 1),
}


def compile_probe() -> Path:
    result = subprocess.run(
        ["cargo", "build", "--locked", "--release", "-p", "vibe-emu-frontend",
         "--example", "link_probe", "--message-format=json-render-diagnostics"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True,
    )
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item.get("executable") and item.get("target", {}).get("name") == "link_probe":
            return Path(item["executable"]).resolve(strict=True)
    raise RuntimeError("Cargo did not report the link_probe executable")


def cartridges(work: Path, flags: tuple[int, int, int, int], android: bool = False) -> None:
    fast, gap, settle, double = flags
    for clock in (0, 1):
        defines = (f"MASTER={clock}", f"FAST={fast}", f"GAP={gap}", f"SETTLE={settle}", f"DOUBLE={double}")
        header = ["-t", "LINKPROBE"] + (["-c"] if fast else [])
        build(work, SOURCE, f"link{clock}.gb", *header, defines=defines)
        if android:
            build(work, SOURCE, f"guest{clock}.gb", *header, "-m", "3", "-r", "2",
                  defines=(*defines, "BATTERY=1"))


def player(work: Path, program: Path, bgb: bool, listen: bool, port: int, clock: int):
    mode = "listen" if listen else "connect"
    rom = f"link{clock}.gb"
    if bgb:
        # Break immediately after the last write, before execution enters
        # the idle loop. Each process uses its own disposable settings path.
        args = ["-headless", "-ini", f"local{clock}.ini", "-nowriteini", "-br", "0200",
                "-rom", rom, "-stateonexit", f"end{clock}.sna", "-" + mode, f"127.0.0.1:{port}"]
    else:
        args = [mode, str(port), rom]
    return subprocess.Popen([program, *args], cwd=work, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))


def local_port() -> int:
    with socket.socket() as address:
        address.bind(("127.0.0.1", 0))
        return address.getsockname()[1]


def check_android(work: Path, vibe: Path, run: Callable[..., bytes], clock: int) -> bool:
    # Send only the fixture's non-padding bytes. The test saves its result
    # through the app's cartridge API. No library games or private files.
    rom = (work / f"guest{1 - clock}.gb").read_bytes().rstrip(b"\0")
    payload = base64.urlsafe_b64encode(rom).decode("ascii").rstrip("=")
    port = local_port()
    job = player(work, vibe, False, True, port, clock)
    try:
        log = run("shell", "am", "instrument", "--user", "0", "-w", "-r",
                  "-e", "class", f"{APP}.LinkSessionTest#pairedDesktopCartridge",
                  "-e", "linkPort", str(port), "-e", "linkRom", payload,
                  "-e", "linkExpected", EXPECTED[1 - clock],
                  f"{APP}.test/androidx.test.runner.AndroidJUnitRunner", timeout=30).decode(errors="replace")
        stdout, stderr = job.communicate(timeout=15)
    finally:
        if job.poll() is None:
            job.kill()
            job.communicate()
    host = stdout.decode("ascii", errors="replace").strip()
    guest = re.search(r"INSTRUMENTATION_STATUS: linkResult=([0-9a-f]+)", log)
    ok = (job.returncode == 0 and host == EXPECTED[clock] and guest is not None
          and guest[1] == EXPECTED[1 - clock] and "OK (1 test)" in log)
    source = "desktop" if clock else "Android"
    print(f"  vibeEmu / Android, {source} clocks the transfer   {'OK' if ok else 'FAILED'}", flush=True)
    if not ok:
        print(host, stderr.decode(errors="replace"), log[-2200:])
    return ok


def check_pair(work: Path, pair: tuple[Path, Path], bgb: Path | None, clock: int) -> bool:
    port = local_port()
    jobs = []
    roles = (clock, 1 - clock)
    expected = [EXPECTED[role] for role in roles]
    actual = []
    try:
        for i, program in enumerate(pair):
            jobs.append(player(work, program, program == bgb, i == 0, port, roles[i]))
            if i == 0:
                time.sleep(0.1)
        end = time.monotonic() + 15
        for job, program, role in zip(jobs, pair, roles):
            try:
                stdout, stderr = job.communicate(timeout=max(0.1, end - time.monotonic()))
                if job.returncode:
                    actual.append(f"exit {job.returncode} {stderr.decode(errors='replace').strip()}")
                elif program == bgb:
                    actual.append(state_fields(work / f"end{role}.sna")["WRAM"][:9].hex())
                else:
                    actual.append(stdout.decode("ascii").strip())
            except subprocess.TimeoutExpired:
                actual.append("timeout")
    finally:
        for job in jobs:
            if job.poll() is None:
                job.kill()
                job.communicate()
    label = " / ".join("BGB" if path == bgb else "vibeEmu" for path in pair)
    result = "OK" if actual == expected else f"expected {expected}, received {actual}"
    source = "listener" if clock else "client"
    print(f"  {label}, {source} clocks the transfer   {result}", flush=True)
    return actual == expected


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bgb", type=Path, help="Path to a local bgb.exe")
    parser.add_argument("--android", metavar="SERIAL", help="Pair with an Android Studio virtual device")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--stress", action="store_true",
                        help="Also run fast transfers with short or no receiver turnaround")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    android = virtual_device(args.android) if args.android else None
    vibe = compile_probe()
    bgb = args.bgb.resolve(strict=True) if args.bgb else None
    modes = dict(MODES)
    if args.stress:
        modes["fast-double-short"] = (1, 0, 8, 1)
        modes["fast-short"] = (1, 0, 1, 0)
        modes["fast-immediate"] = (1, 0, 0, 0)
    pairs = [(vibe, vibe)]
    if bgb:
        pairs.extend([(bgb, bgb), (vibe, bgb), (bgb, vibe)])
    failures = total = 0
    with tempfile.TemporaryDirectory(prefix="vibeemu-cable-") as temp:
        for name, flags in modes.items():
            folder = Path(temp) / name
            folder.mkdir()
            cartridges(folder, flags, android is not None)
            for iteration in range(args.repeat):
                print(f"{name} {iteration + 1}/{args.repeat}", flush=True)
                for pair in pairs:
                    for clock in (0, 1):
                        # Never accept a previous run's BGB state as fresh output.
                        for state in folder.glob("end*.sna"):
                            state.unlink()
                        total += 1
                        failures += not check_pair(folder, pair, bgb, clock)
                if android:
                    for clock in (0, 1):
                        total += 1
                        failures += not check_android(folder, vibe, android, clock)
    print(f"{total - failures}/{total} link pairs exchanged both payloads")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
