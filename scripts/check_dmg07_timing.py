#!/usr/bin/env python3
"""Check the DMG-07 fit against bbbbbr's four published hardware captures.

Usage and provenance are in docs/DMG07.md. These files contain transitions
sampled at 25 MHz. This is a reader for those specific captures, not for
general Saleae files. No download, device access or emulator is required.
"""

from argparse import ArgumentParser
from array import array
from bisect import bisect_right
from hashlib import sha256
from pathlib import Path
from statistics import median
import struct
from zipfile import ZipFile


# SHA-256 in order of increasing number of data bytes per console.
INPUTS = (
    "e0e7b7c32f0ab9565ae3536d741f5e46388c6e26d3e5c92bed05c98e98f44085",
    "57822e8bef819310498116ad2933c703de1b4fdbc9ecf33f6c9b3b8b35e0a060",
    "fb0b38bd3e12cc314ce9651169f230a87694f662e01ec902351134879356ed8f",
    "d617c4f849a58f003747fd2676bab7172e29ae05d507dee9d8c43ba3a0777820",
)


def transitions(capture, channel):
    """Read transition positions. Validate every block against its end tick."""
    data = capture.read(f"digital-{channel}.bin")
    assert struct.unpack_from("<8sII", data) == (b"<SALEAE>", 2, 100)
    assert struct.unpack_from("<d", data, 17) == (25_000_000.0,)
    offset = 43 + data[41] * 8  # optional trigger position
    count, = struct.unpack_from("<Q", data, offset)
    offset += 8
    points = array("Q")
    for index in range(count):
        start, end, high, length = struct.unpack_from("<QQHQ", data, offset)
        offset += 26
        if not index:
            first = high
            tick = start
        assert tick == start and high == first ^ (len(points) & 1)
        # Each interval is one plus a big-endian variable length integer.
        # The initial group has six value bits, the rest have seven.
        more = False
        value = 0
        for part in data[offset:offset + length]:
            width = 7 if more else 6
            value = (value << width) | (part & ((1 << width) - 1))
            more = part & (1 << width)
            if not more:
                tick += value + 1
                points.append(tick)
                value = 0
        assert not more and tick == end
        offset += length
    return first, points


def bus(capture):
    """Sample both data lines on rising edges, MSB first."""
    level, clocks = transitions(capture, 5)
    gb, replies = transitions(capture, 4)
    hub, outbound = transitions(capture, 6)
    starts = []
    tx = bytearray()
    rx = bytearray()
    previous = -2501
    bits = 0
    for i, t in enumerate(clocks):
        if t - previous > 2500:  # 100 microseconds separates byte bursts
            assert not bits
            start = t
            a = b = 0
        if not level ^ (i & 1):
            a = (a << 1) | (gb ^ (bisect_right(replies, t) & 1))
            b = (b << 1) | (hub ^ (bisect_right(outbound, t) & 1))
            bits += 1
            if bits == 8:
                # Exclude isolated edges at the capture boundaries.
                starts.append(start)
                tx.append(a)
                rx.append(b)
                bits = 0
        previous = t
    assert not bits and len(starts) == len(tx)
    return starts, tx, rx


def runs(size, ticks, tx, rx):
    width = size * 4
    for i in range(12, len(rx) - 4):
        if rx[i:i + 4] != b"\xcc" * 4:
            continue
        # The final $AA overlaps the first $CC. The previous complete
        # exchange supplies RATE, and the header after it clocks in SIZE.
        assert tx[i - 3:i + 1] == b"\xaa" * 4
        rate = tx[i - 5]
        first = i + 4
        end = next((n for n in range(first, len(rx), width)
                    if rx[n:n + width] == b"\xff" * width), None)
        if end is None or end <= first + width:
            continue
        packets = range(first, end - width, width)
        stride = median(ticks[p + j + 1] - ticks[p + j]
                        for p in packets for j in range(width - 1))
        period = median(ticks[p + width] - ticks[p] for p in packets)
        # Check the occupied port separately. The fourth slot returns
        # changing values even with a single console on the first port.
        residue = b"\xaa" * min(size, 3) + (b"\x04" if size == 4 else b"")
        assert rx[first:first + size] == residue
        for p in range(first + width, end, width):
            start = p - width + 1
            assert rx[p:p + size] == tx[start:start + size]

        def interval(at, length):
            return (ticks[at + length] - ticks[at]) * 40  # nanoseconds

        # Some full $FF packets have no matching command on this wire.
        stop = end - width * (1 if size <= 2 else 2) + 1
        command = tx[stop:stop + 3] == b"\xff" * 3
        transitions = (interval(i - 4, 4), interval(i, 4),
                       interval(end - width, width), interval(end, width))
        yield rate, stride * 40, period * 40, command, transitions


def check(path, size):
    with ZipFile(path) as capture:
        ticks, tx, rx = bus(capture)
    errors = []
    commands = 0
    for rate, stride, period, command, changes in runs(size, ticks, tx, rx):
        step = (1_001_640 if size <= 2 else 1_000_980) + (rate >> 4) * 105_085
        minimum = 16_992_000 + (rate & 15) * 997_600
        full = 4 * size * step + (371_300 if size <= 2 else 376_400)
        expected = (minimum - 22_800, minimum + 67_000,
                    max(minimum - 155_000, full - 67_000),
                    max(minimum + 110_500, full + 84_900 * size - 180_800))
        boundary = max(abs(a - b) for a, b in zip(changes, expected))
        errors.append((abs(stride - step), abs(period - max(minimum, full)), boundary))
        commands += command
    gap, packet, control = map(max, zip(*errors))
    print(f"{size} byte(s) per port, {len(ticks)} transfers, {len(errors)} runs, "
          f"{commands} restarts requested on port 1. Max errors in ns, "
          f"median byte {gap:g}, median packet {packet:g}, transition {control:g}.")
    assert len(errors) == (511, 510, 272, 511)[size - 1]
    assert commands == (465, 505, 272, 430)[size - 1]
    assert gap < 100 and packet < 1000 and control < 10_000


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    paths = {sha256(file.read_bytes()).hexdigest(): file for file in args.directory.glob("*.sal")}
    for size, digest in enumerate(INPUTS, start=1):
        if digest not in paths:
            parser.error(f"Missing verified capture for SIZE {size}. See docs/DMG07.md.")
        check(paths[digest], size)


if __name__ == "__main__":
    main()
