#!/usr/bin/env python3
"""Back up the selected 3DS save slot without writing any console files."""
import argparse
import hashlib
import json
from pathlib import Path
from check_3ds_system import Harness


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    args = parser.parse_args()
    if args.output.exists():
        parser.error('output already exists')
    harness = Harness(args.root)
    data = bytearray()
    identity = None
    while True:
        receipt = harness.command('state_chunk', {'offset': len(data)})
        if 'state_chunk' not in receipt:
            with (args.root/'telemetry.jsonl').open('rb') as journal:
                start = max(0, journal.seek(0, 2) - 2*1024*1024)
                journal.seek(start)
                lines = journal.read().splitlines()
                if start:
                    lines = lines[1:]
            receipt = next(item for item in (json.loads(line) for line in reversed(lines))
                           if item.get('command_ack') == receipt['command_ack'] and 'state_chunk' in item)
        chunk = receipt['state_chunk']
        if identity is None:
            identity = (chunk['length'], chunk['sha256'])
        assert identity == (chunk['length'], chunk['sha256']), 'save slot changed during backup'
        assert 0 < chunk['length'] <= 16*1024*1024
        assert chunk['offset'] == len(data)
        raw = bytes.fromhex(chunk['hex'])
        assert 0 < len(raw) <= 131072
        data.extend(raw)
        assert len(data) <= chunk['length']
        if len(data) == chunk['length']:
            break
    assert hashlib.sha256(data).hexdigest() == identity[1], 'save backup checksum mismatch'
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open('xb') as output:
        output.write(data)
    print(f'Backed up {len(data)} bytes; SHA-256 {identity[1]}')


if __name__ == '__main__':
    main()
