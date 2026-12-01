#!/usr/bin/env python3
"""Verify selected models/revisions or SGB/filter output against the host core.

Use only self-authored VIBE TEST fixtures; preserve the player's checkpoint and
return to the stable launcher first. This controller never touches player saves.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time
import urllib.request


class Harness:
    def __init__(self, root):
        self.root = root
        config = json.loads((root/'config.json').read_text())
        self.base = f'http://{config["server"]}/s/{config["token"]}/'
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def request(self, endpoint, data=None):
        request = urllib.request.Request(self.base+endpoint, data=None if data is None else json.dumps(data).encode(), headers={'Content-Type':'application/json'})
        with self.opener.open(request, timeout=10) as response:
            return json.load(response)

    def wait(self, predicate, timeout=90):
        deadline = time.monotonic()+timeout
        while time.monotonic()<deadline:
            status = self.request('status')
            if predicate(status): return status
            time.sleep(.25)
        raise TimeoutError('console operation timed out; inspect status before retrying')

    def current(self):
        d = self.request('status')['latest']
        if time.time()-d['received_at'] > 10: raise RuntimeError('stale console telemetry')
        return d

    def command(self, action, arguments=None, expected=None):
        body = {'action':action}
        if arguments is not None: body['arguments'] = arguments
        command = self.request('command', body)
        d = self.wait(lambda s:(s.get('latest') or {}).get('command_ack')==command['id'])['latest']
        if d['action_result'] != (expected or action)+': ok': raise RuntimeError(d['action_result'])
        return d

    def ready(self, status):
        return status.get('launcher') and time.time()-status['launcher']['received_at']<10 and not status.get('deployment')

    def deploy(self, key):
        if not self.ready(self.request('status')):
            d = self.current()
            if not d.get('link_probe'): raise RuntimeError('Preserve the personal game and return to launcher first')
            self.request('command', {'action':'return_launcher'})
            self.wait(self.ready)
        deployment = self.request('deploy', {'release_key':key})
        self.wait(lambda s:(s.get('latest') or {}).get('deployment_id')==deployment['id'])
        self.command('play')
        return self.command('menu')

    def choice(self, action, value, system=False):
        for _ in range(8):
            settings = self.current()['settings']
            values = settings['system'] if system else settings
            if values[action] == value: return
            self.command(action)
        raise RuntimeError(f'could not select {action}={value}')

    def capture(self, destination):
        d = self.command('screenshot')
        # The one-shot image/hash report can be superseded by a regular heartbeat
        # before /status is read. Recover that exact acknowledged capture receipt
        # from the server journal; never use a different command's surface hash.
        if 'submitted_bgr_sha256' not in d:
            with (self.root/'telemetry.jsonl').open('rb') as journal:
                length=journal.seek(0,2);start=max(0,length-2*1024*1024)
                journal.seek(start);lines=journal.read().splitlines()
                if start:lines=lines[1:]
            matches=[json.loads(line) for line in lines if b'submitted_bgr_sha256' in line]
            d=next(item for item in reversed(matches) if item['command_ack']==d['command_ack'])
        # No other capture is issued until these images have been copied.
        for name in ('frame.png', 'bottom.png'):
            with self.opener.open(self.base+name, timeout=10) as response:
                (destination/name).write_bytes(response.read())
        return d


def reference(rom, settings, boot_dir):
    command = ['platform/3ds/target/release/examples/feature_fixture', 'reference', str(rom), json.dumps(settings), str(boot_dir)]
    return json.loads(subprocess.check_output(command, text=True))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('release_key')
    p.add_argument('--rom', required=True, type=Path)
    p.add_argument('--mode', choices=['models','sgb'], default='models')
    p.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    rom = args.rom.read_bytes()
    if not rom[0x134:0x143].startswith(b'VIBE TEST'): p.error('requires a self-authored VIBE TEST fixture')
    release = json.loads((args.root/'releases'/(args.release_key+'.json')).read_text())['release']
    if release['rom']['sha256'] != hashlib.sha256(rom).hexdigest(): p.error('release ROM mismatch')
    args.output.mkdir(parents=True, exist_ok=True)
    h = Harness(args.root)
    initial = h.deploy(args.release_key)['settings']
    if initial['system']['boot_roms'] != [None]*7:p.error('Select Skip boot ROMs before running authored model/filter fixtures')
    evidence = {'build':release['build'], 'release_key':args.release_key, 'initial_settings':initial, 'cases':[]}
    def record(d, label):
        evidence['cases'].append({'label':label, 'telemetry':d})
        (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n')
        print(label, 'PASS', flush=True)
    def check_model(label):
        h.command('reset')
        d = h.command('menu')
        expected = reference(args.rom, d['settings']['system'], args.output)
        assert d['model']==expected['model'], (d['model'],expected['model'])
        assert d['clock_hz']==expected['clock_hz']
        assert d['link_probe'][:7]==expected['probe'][:7], (d['link_probe'],expected['probe'])
        assert d['boot_mapped']==expected['boot_mapped']
        record(d,label)
    if args.mode=='models':
        for hardware in ['Auto','Dmg','Mgb','Sgb','Sgb2','Cgb','Agb']:
            h.choice('hardware',hardware,True)
            if hardware=='Dmg':
                for rev in ['Rev0','RevA','RevB','RevC']:
                    h.choice('dmg_revision',rev,True);check_model('Dmg '+rev)
            elif hardware=='Cgb':
                for rev in ['Rev0','RevA','RevB','RevC','RevD','RevE']:
                    h.choice('cgb_revision',rev,True);check_model('Cgb '+rev)
            elif hardware=='Agb':
                for original in [True,False]:
                    if h.current()['settings']['system']['agb_original'] != original: h.command('agb_revision')
                    check_model('Agb0' if original else 'Agb')
            else: check_model(hardware)
    else:
        h.choice('scale','FullHeight')
        for hardware in ['Sgb','Sgb2']:
            h.choice('hardware',hardware,True)
            h.command('reset')
            start = h.current()['report']['frame']
            h.wait(lambda s:s['latest']['report']['frame']>start+120)
            h.command('menu')
            for border in [True,False]:
                if h.current()['settings']['sgb_border']!=border: h.command('sgb_border')
                for filter_name in ['Nearest','HorizontalBlur','Bilinear','Scanlines','LcdGrid']:
                    h.choice('filter',filter_name)
                    h.command('resume')
                    h.command('menu')
                    name=f'{hardware}-{border}-{filter_name}'
                    dest=args.output/name;dest.mkdir(exist_ok=True)
                    d=h.capture(dest)
                    expected=reference(args.rom,d['settings']['system'],args.output)
                    assert d['frame_width']==256 and d['frame_height']==224
                    # Decode the PNG with the reference tool and compare the entire
                    # submitted rotated BGR framebuffer, including cleared borders.
                    rendered=subprocess.check_output(['platform/3ds/target/release/examples/feature_fixture','render',str(dest/'frame.png'),json.dumps(d['settings'])],text=True).strip()
                    assert rendered==d['submitted_bgr_sha256'], (rendered,d['submitted_bgr_sha256'])
                    import zlib,struct
                    png=(dest/'frame.png').read_bytes();offset=8;compressed=b''
                    while offset<len(png):
                        size=struct.unpack('>I',png[offset:offset+4])[0]
                        if png[offset+4:offset+8]==b'IDAT':compressed+=png[offset+8:offset+8+size]
                        offset+=size+12
                    raw=zlib.decompress(compressed);stride=256*3+1
                    rgb=b''.join(raw[y*stride+1:(y+1)*stride] for y in range(224))
                    assert hashlib.sha256(rgb).hexdigest()==expected['rgb_sha256']
                    record(d,name)
    # Return all changed preferences to the starting values; the caller restores
    # the personal game only after the entire feature pass is finished.
    for name in ['hardware','dmg_revision','cgb_revision']:
        h.choice(name,initial['system'][name],True)
    if h.current()['settings']['system']['agb_original']!=initial['system']['agb_original']:h.command('agb_revision')
    for name in ['scale','filter']:
        h.choice(name,initial[name])
    if h.current()['settings']['sgb_border']!=initial['sgb_border']:h.command('sgb_border')
    print('Initial preferences restored',flush=True)


if __name__=='__main__':main()
