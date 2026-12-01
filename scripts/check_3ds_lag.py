#!/usr/bin/env python3
"""Measure 3DS filters and an idle network link from a preserved checkpoint.

Save and record a checkpoint before running and leave controls idle. This script
restores its settings and state afterward; it does not overwrite save slots.
Timings use counter differences because loading a state retains lifetime totals.
"""
import argparse
import json
from pathlib import Path
import subprocess

from check_3ds_system import Harness


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    parser.add_argument('--checkpoint', type=Path,
                        default=Path('target/3ds-run/lag-user-checkpoint.json'))
    parser.add_argument('--frames', type=int, default=600)
    parser.add_argument('--port', type=int, default=15022)
    cases = ['Nearest', 'HorizontalBlur', 'Bilinear', 'Scanlines', 'LcdGrid', 'Nearest-linked']
    parser.add_argument('--cases', nargs='+', choices=cases + ['Bilinear-linked'], default=cases)
    args = parser.parse_args()
    if not 60 <= args.frames <= 3600:
        parser.error('frames must be 60 to 3600')
    harness = Harness(args.root)
    saved = json.loads(args.checkpoint.read_text())
    config = json.loads((args.root/'config.json').read_text())
    host = config['server'].rsplit(':', 1)[0]
    current = harness.current()
    if current.get('active_rom_sha256') != saved['active_rom_sha256']:
        parser.error('checkpoint belongs to a different game')
    if current['settings'] != saved['settings']:
        parser.error('restore checkpoint preferences before measuring')
    if current.get('link'):
        parser.error('disconnect the existing link before measuring')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    results = []
    harness.command('menu')
    try:
        for name in args.cases:
            linked = name.endswith('-linked')
            harness.choice('filter', name.removesuffix('-linked'))
            loaded = harness.command('load_state')
            assert loaded['state_sha256'] == saved['state_sha256']
            assert loaded['machine_cycles'] == saved['machine_cycles']
            peer = None
            try:
                if linked:
                    harness.command('link_host', {'value': host})
                    harness.command('link_port', {'value': str(args.port)})
                    peer = subprocess.Popen(
                        ['target/release/examples/hardware_peer', '--port', str(args.port)],
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    harness.command('link_connect')
                    harness.wait(lambda s: bool(((s.get('latest') or {}).get('link') or {}).get('connected')))
                before = harness.command('resume')
                frame = before['report']['frame']
                harness.wait(lambda s: s['latest']['report']['frame'] >= frame + args.frames, 180)
                result = harness.command('menu')
                results.append({'case': name, 'before': before, 'result': result})
                args.output.write_text(json.dumps(results, indent=2) + '\n')
                frames = result['report']['frame'] - before['report']['frame']
                seconds = result['report']['core_seconds'] - before['report']['core_seconds']
                print(name, 'core', round(frames / seconds, 2), 'draw ms',
                      round(result['presentation_ms_total'] / max(1, result['presentation_frames']), 3),
                      'present', round(result['presentation_fps'], 2),
                      'underruns', result['audio_playback']['underruns'], flush=True)
            finally:
                if peer:
                    try:
                        harness.command('link_disconnect')
                    finally:
                        peer.terminate()
                        peer.wait(timeout=10)
    finally:
        harness.command('menu')
        harness.command('link_host', {'value': saved['settings']['link_host']})
        harness.command('link_port', {'value': str(saved['settings']['link_port'])})
        harness.choice('filter', saved['settings']['filter'])
        restored = harness.command('load_state')
        assert restored['state_sha256'] == saved['state_sha256']
        assert restored['machine_cycles'] == saved['machine_cycles']
        assert restored['settings'] == saved['settings']
        harness.command('resume')


if __name__ == '__main__':
    main()
