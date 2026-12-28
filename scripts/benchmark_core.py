#!/usr/bin/env python3
"""Compare two profile_core binaries using alternating runs and output checksums."""

import argparse
from pathlib import Path
import statistics
import subprocess
import sys


def windows_sample(command):
    """Read whole-process cycles for this child without changing its timed loop."""
    import ctypes
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.QueryProcessCycleTime.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_uint64)]
    kernel.QueryProcessCycleTime.restype = wintypes.BOOL
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL

    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as child:
        # Keep a query-only handle through exit. This also counts startup,
        # warmup, hashing and audio drain, unlike the harness's elapsed time.
        query_limited_information = 0x1000
        handle = kernel.OpenProcess(query_limited_information, False, child.pid)
        if not handle:
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            output, _ = child.communicate()
            if child.returncode:
                raise subprocess.CalledProcessError(child.returncode, command, output)
            cycles = ctypes.c_uint64()
            if not kernel.QueryProcessCycleTime(handle, ctypes.byref(cycles)):
                raise ctypes.WinError(ctypes.get_last_error())
            return f"{output.strip()} process_cycles={cycles.value}"
        finally:
            kernel.CloseHandle(handle)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("rom", type=Path)
    parser.add_argument("--frames", type=int, default=1800)
    parser.add_argument("--warmup", type=int, default=300)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--silent", action="store_true")
    parser.add_argument("--process-cycles", action="store_true",
                        help="record Windows whole-process CPU cycles for each run")
    args = parser.parse_args()
    if args.frames <= 0 or args.warmup < 0 or args.runs <= 0:
        parser.error("frames and runs must be positive; warmup must be nonnegative")
    if args.process_cycles and sys.platform != "win32":
        parser.error("--process-cycles requires Windows")

    times = {"baseline": [], "candidate": []}
    expected = None
    for run in range(args.runs):
        order = ["baseline", "candidate"] if run % 2 == 0 else ["candidate", "baseline"]
        for name in order:
            command = [
                str(getattr(args, name).resolve()),
                str(args.rom.resolve()),
                str(args.frames),
                str(args.warmup),
                "silent" if args.silent else "audio",
            ]
            if args.process_cycles:
                output = windows_sample(command)
            else:
                output = subprocess.check_output(command, text=True).strip()
            print(f"{name} run={run + 1} {output}", flush=True)
            fields = dict(field.split("=", 1) for field in output.split())
            signature = {key: fields[key] for key in (
                "model", "frames", "warmup", "audio", "dots", "video",
                "audio_hash", "samples", "pc",
            )}
            if expected is None:
                expected = signature
            if signature != expected:
                raise SystemExit(f"emulation output mismatch: {signature} != {expected}")
            times[name].append(float(fields["seconds"]))

    baseline = statistics.median(times["baseline"])
    candidate = statistics.median(times["candidate"])
    print(
        f"median baseline={baseline:.6f}s candidate={candidate:.6f}s "
        f"speedup={baseline / candidate:.3f}x "
        f"time_reduction={100 * (1 - candidate / baseline):.2f}%"
    )


if __name__ == "__main__":
    main()
