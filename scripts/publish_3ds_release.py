#!/usr/bin/env python3
"""Publish hashed 3DS payload/data plus an independently executed host reference."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


from three_ds_workloads import OUTDOOR_WARMUP, outdoor_input, room_buttons


def put(root, data):
    if not 0 < len(data) <= 16 * 1024 * 1024:
        raise ValueError('invalid artifact size')
    key = hashlib.sha256(data).hexdigest()
    (root/'objects').mkdir(parents=True, exist_ok=True)
    path = root/'objects'/key
    if path.exists() and path.read_bytes() != data:
        raise ValueError('existing object hash mismatch')
    temporary = path.with_suffix('.part')
    temporary.write_bytes(data)
    temporary.replace(path)
    return {'sha256':key, 'bytes':len(data)}


def run_config(workload,frames,warmup,presentation,telemetry_ms,display_scale='native'):
    """Keep the pinned launcher's five-field wire schema backward compatible."""
    if display_scale!='native' and workload!='frontend_test':
        raise ValueError('display scale is only valid for frontend_test; live play uses saved settings')
    if display_scale not in ('native','full-height'): raise ValueError('unknown display scale')
    if workload=='frontend_test' and display_scale=='full-height': workload='frontend_scaled'
    return {'workload':workload,'frames':frames,'warmup':warmup,'presentation':presentation,'telemetry_ms':telemetry_ms}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    parser.add_argument('--binary', type=Path, default=Path('platform/3ds/target/armv6k-nintendo-3ds/release/vibe-emu-3ds.3dsx'))
    parser.add_argument('--build')
    parser.add_argument('--rom', type=Path, default=Path('polishedcrystal-debug-3.2.3.gbc'))
    parser.add_argument('--workload', choices=['intro','room','outdoor','frontend_test','play'], default='intro')
    parser.add_argument('--frames', type=int, default=600)
    parser.add_argument('--warmup', type=int)
    parser.add_argument('--presentation', choices=['native','vblank','off'], default='native')
    parser.add_argument('--display-scale',choices=['native','full-height'],default='native',help='display size for scripted frontend replay (live play uses saved settings)')
    parser.add_argument('--telemetry-ms', type=int, default=1000)
    parser.add_argument('--input', type=Path, help='optional exact active-low input bytes, one per frame')
    args = parser.parse_args()
    warmup = args.warmup if args.warmup is not None else (OUTDOOR_WARMUP if args.workload in ('outdoor','frontend_test') else 6600 if args.workload == 'room' else 0 if args.workload == 'play' else 300)
    if args.workload in ('frontend_test','play'):
        args.presentation = 'vblank'
    if not 1 <= args.frames <= 36000 or not 0 <= warmup <= 36000 or not 250 <= args.telemetry_ms <= 10000:
        parser.error('out-of-range run parameters')
    binary = args.binary.read_bytes()
    if not binary.startswith(b'3DSX'): parser.error('payload is not 3DSX')
    build = args.build or json.loads((args.root/'manifest.json').read_text())['build']
    if build.encode() not in binary: parser.error('build identifier is not embedded in payload')
    inputs = args.input.read_bytes() if args.input else outdoor_input(warmup + args.frames) if args.workload in ('outdoor','frontend_test') else bytes(room_buttons(f) if args.workload == 'room' else 0xff for f in range(warmup + args.frames))
    if len(inputs) != warmup + args.frames: parser.error('input length must equal warmup + frames')
    try:
        config=run_config(args.workload,args.frames,warmup,args.presentation,args.telemetry_ms,args.display_scale)
    except ValueError as error: parser.error(str(error))
    release = {'build':build, 'executable':put(args.root,binary), 'config':put(args.root,json.dumps(config,sort_keys=True).encode()), 'rom':put(args.root,args.rom.read_bytes()),'input':put(args.root,inputs)}
    payload = json.dumps(release,sort_keys=True).encode()
    key = hashlib.sha256(payload).hexdigest()
    temporary = args.root/('reference-'+key+'.json')
    temporary.write_bytes(payload)
    host = 'platform/3ds/target/release/vibe-emu-3ds'
    result = subprocess.run([host,'--release-data',str(args.root),str(temporary)],capture_output=True,text=True,check=True)
    reference = json.loads(result.stdout)
    if reference['phase'] != 'complete': raise ValueError('host reference did not complete')
    (args.root/'releases').mkdir(exist_ok=True)
    record = {'release':release,'reference':reference}
    archive = args.root/'builds'/release['executable']['sha256']/'manifest.json'
    if archive.exists():
        record['build_manifest'] = json.loads(archive.read_text())
    (args.root/'releases'/(key+'.json')).write_text(json.dumps(record,indent=2)+'\n')
    print(json.dumps({'release_key':key,'build':build,'executable_sha256':release['executable']['sha256'],'config_sha256':release['config']['sha256']}))


if __name__ == '__main__': main()
