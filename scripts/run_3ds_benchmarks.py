#!/usr/bin/env python3
"""Historical standalone CIA collector; use deploy_3ds_release.py for current builds."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import time
import urllib.request


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('workloads', nargs='+', choices=('intro', 'room'))
    parser.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--timeout', type=float, default=900, help='seconds allowed per workload')
    parser.add_argument('--include-current', action='store_true', help='collect the first workload without restarting it')
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error('timeout must be positive')
    config = json.loads((args.root / 'config.json').read_text())
    base = f'http://{config["server"]}/s/{config["token"]}/'
    # This is a direct LAN service, including on hosts with an HTTP proxy set.
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def request(endpoint, data=None):
        request = urllib.request.Request(
            base + endpoint,
            data=None if data is None else json.dumps(data).encode(),
            headers={'Content-Type': 'application/json'},
        )
        with opener.open(request, timeout=10) as response:
            return json.load(response)

    args.output.mkdir(parents=True, exist_ok=True)
    for name in ('manifest.json', 'expected-intro.json', 'expected-room.json'):
        destination = args.output / name
        source = args.root / name
        if destination.exists() and destination.read_bytes() != source.read_bytes():
            raise RuntimeError(f'{name} differs; choose a new output directory')
        shutil.copyfile(source, destination)

    for index, workload in enumerate(args.workloads):
        initial = request('status')
        if initial['latest'] and (initial['latest'].get('frontend') or initial['latest'].get('launch_mode') == 'managed_3dsx'):
            raise RuntimeError('Use publish_3ds_release.py and deploy_3ds_release.py for current frontends/managed workloads')
        previous = initial['latest']['run_id'] if initial['latest'] else None
        if index == 0 and args.include_current:
            previous = None
        else:
            if initial['command'] is not None:
                raise RuntimeError('a command is already pending; do not replace another controller')
            print('Queue:', request('command', {'action': workload}), flush=True)
        deadline = time.monotonic() + args.timeout
        last_progress = 0
        completed = None
        while time.monotonic() < deadline:
            status = request('status')
            entry = status['latest']
            if entry and time.time() - entry['received_at'] < 20 and entry['run_id'] != previous:
                if entry['build'] != config['build'] or entry['rom_sha256'] != config['rom_sha256']:
                    raise RuntimeError('the console is running an unexpected build or ROM')
                report = entry['report']
                if report['workload'] == workload:
                    if time.monotonic() - last_progress >= 20:
                        print(workload, report['phase'], report['frame'], f'{report["core_fps"]:.2f} core FPS', flush=True)
                        last_progress = time.monotonic()
                    if report['phase'] == 'complete':
                        if entry['paused'] or not entry['new_model'] or not entry['speedup_requested']:
                            raise RuntimeError('expected an unpaused New-model speedup run')
                        if entry['verification']['status'] != 'match':
                            raise RuntimeError(f'accuracy verification failed: {entry["verification"]}')
                        completed = entry
                        # A queued command is removed on the next report that
                        # acknowledges it; do not silently overwrite it meanwhile.
                        if status['command'] is None:
                            break
            time.sleep(2)
        else:
            raise TimeoutError(f'{workload}: no fresh, verified completed run within {args.timeout}s')
        tag = workload + '-' + hashlib.sha256(completed['run_id'].encode()).hexdigest()[:16]
        (args.output / (tag + '.json')).write_text(json.dumps(completed, indent=2) + '\n')
        with opener.open(base + 'frame.png', timeout=10) as response:
            (args.output / (tag + '.png')).write_bytes(response.read())
        print('Verified:', tag, json.dumps(completed['report']), flush=True)


if __name__ == '__main__':
    main()
