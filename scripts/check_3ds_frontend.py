#!/usr/bin/env python3
"""Exercise graphical menus, checked states and battery reload on the remote frontend.

Use --make-probe PATH to create a private, fresh battery-test ROM; publish it
as workload play, then supply that release key here. This only touches its own
ROM-hash save namespace. Live save checks require a generated probe; use the
frontend_test workload for deterministic gameplay without personal save writes.
"""
import argparse
import hashlib
import json
from pathlib import Path
import time
import urllib.request


def make_probe(path):
    rom = bytearray(32768)
    rom[0x100:0x103] = bytes([0xc3, 0x50, 0x01])
    rom[0x134:0x13d] = b'VIBE TEST'
    rom[0x147] = 3  # MBC1 + RAM + battery
    rom[0x149] = 2  # 8 KiB
    # Increment one persisted byte exactly once per power-on, then idle.
    code = bytes([0x3e, 0x0a, 0xea, 0x00, 0x00, 0xfa, 0x00, 0xa0,
                  0x3c, 0xea, 0x00, 0xa0, 0x18, 0xfe])
    rom[0x150:0x150+len(code)] = code
    # Fresh identity keeps this test isolated from prior runs and personal saves.
    rom[0x300:0x308] = time.time_ns().to_bytes(8, 'little')
    checksum = 0
    for b in rom[0x134:0x14d]: checksum = (checksum - b - 1) & 255
    rom[0x14d] = checksum
    path.write_bytes(rom)
    print(hashlib.sha256(rom).hexdigest())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('release_key', nargs='?')
    p.add_argument('--make-probe', type=Path)
    p.add_argument('--probe', action='store_true')
    p.add_argument('--features', action='store_true', help='also exercise graphical menus, settings, numbered slots, undo-load and PNG capture')
    p.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    args = p.parse_args()
    if args.make_probe:
        make_probe(args.make_probe)
        return
    if not args.release_key: p.error('release key required')
    if not args.probe: p.error('live persistence checks require --probe and a fresh generated probe ROM')
    record=json.loads((args.root/'releases'/(args.release_key+'.json')).read_text())
    artifact=record['release']['rom']
    probe=(args.root/'objects'/artifact['sha256']).read_bytes()
    code=bytes([0x3e,0x0a,0xea,0,0,0xfa,0,0xa0,0x3c,0xea,0,0xa0,0x18,0xfe])
    if len(probe)!=32768 or hashlib.sha256(probe).hexdigest()!=artifact['sha256'] or probe[0x134:0x13d]!=b'VIBE TEST' or probe[0x147]!=3 or probe[0x149]!=2 or probe[0x150:0x15e]!=code:
        p.error('release does not contain the generated battery probe; refusing live save operations')
    config = json.loads((args.root/'config.json').read_text())
    base = f'http://{config["server"]}/s/{config["token"]}/'
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def req(endpoint, data=None):
        r = urllib.request.Request(base+endpoint, data=None if data is None else json.dumps(data).encode(), headers={'Content-Type':'application/json'})
        return json.load(opener.open(r, timeout=10))
    def wait(predicate, description, timeout=90):
        until = time.monotonic()+timeout
        while time.monotonic()<until:
            s=req('status')
            if predicate(s): return s
            time.sleep(.25)
        raise TimeoutError(description)
    def ready(s): return bool(s.get('launcher')) and time.time()-s['launcher']['received_at']<10 and not s.get('deployment')
    def launch():
        s=req('status')
        if not ready(s):
            req('command', {'action':'return_launcher'})
            wait(ready,'return to launcher')
        deployment=req('deploy', {'release_key':args.release_key})
        s=wait(lambda s:(s.get('latest') or {}).get('deployment_id')==deployment['id'] and s['latest'].get('screen')=='library','frontend library')
        assert s['latest'].get('playback_error') is None, s['latest']
        print('Frontend launched', deployment['id'], flush=True)
        return deployment['id']
    def command(action, expected=None):
        print('Checking', action, flush=True)
        c=req('command', {'action':action})
        if action=='return_launcher':
            wait(ready,'return to launcher')
            return None
        s=wait(lambda s:(s.get('latest') or {}).get('command_ack')==c['id'],action)
        d=s['latest']
        assert d['action_result']==(expected or action)+': ok',d['action_result']
        assert d.get('playback_error') is None,d.get('playback_error')
        return d
    def running():
        d=wait(lambda s:(s.get('latest') or {}).get('screen')=='game' and s['latest']['report'].get('frame',0)>120,'live frames')['latest']
        assert d['bottom_mode']=='hint',d['bottom_mode']
        assert d['audio_playback']['underruns']==0,d['audio_playback']
        stable=wait(lambda s:(s.get('latest')or{}).get('report',{}).get('frame',0)>d['report']['frame']+30,'steady gameplay hint')['latest']
        assert stable['bottom_draws']==d['bottom_draws'], 'static gameplay hint redrew during steady play'
        assert stable['bottom_mode']=='hint' and stable['audio_playback']['underruns']==0
        return stable
    def screenshot(name):
        command('screenshot')
        with opener.open(base+'bottom.png',timeout=10) as response:
            (args.root/name).write_bytes(response.read())
    def feature_checks():
        before=command('settings');initial=before['settings'];checks={'initial_settings':initial}
        screenshot(f'frontend-menu-{identifier}-settings.png')
        changed=command('scale');assert changed['settings']['scale']!=initial['scale']
        changed=command('volume');assert changed['settings']['volume']!=initial['volume']
        changed=command('mute');assert changed['settings']['muted']!=initial['muted']
        changed=command('mono');assert changed['settings']['mono']!=initial['mono']
        checks['changed_settings']=changed['settings']
        command('return_launcher');launch();command('play')
        reopened=command('settings');assert reopened['settings']==checks['changed_settings']
        # Restore output preferences before checking game persistence.
        command('scale');command('mute');command('mono')
        for _ in range(11):
            now=req('status')['latest']['settings']
            if now['volume']==initial['volume']:break
            command('volume')
        assert req('status')['latest']['settings']==initial
        command('states');slot=command('slot');assert slot['settings']['state_slot']!=initial['state_slot']
        a=command('save_state');command('resume')
        wait(lambda s:(s.get('latest')or{}).get('machine_cycles',0)>a['machine_cycles']+70_224*30,'advance before numbered load')
        b=command('menu');loaded=command('load_state')
        assert loaded['machine_cycles']==a['machine_cycles'] and loaded['state_sha256']==a['state_sha256']
        undone=command('undo_load');assert undone['machine_cycles']==b['machine_cycles'] and undone['undo_available']
        command('states')
        for _ in range(10):
            if req('status')['latest']['settings']['state_slot']==initial['state_slot']:break
            command('decrease', expected='slot')
        original=command('load_state');assert original['state_sha256']==saved['state_sha256']
        command('menu');one=command('capture_file');two=command('capture_file')
        assert one['screenshot_path'].endswith('.png') and one['screenshot_path']!=two['screenshot_path']
        screenshot(f'frontend-menu-{identifier}-paused.png')
        checks.update(numbered_saved=a,numbered_loaded=loaded,undo=undone,screenshot_paths=[one['screenshot_path'],two['screenshot_path']],restored_settings=req('status')['latest']['settings'])
        command('resume');running();command('menu')
        return checks
    def ram(n): return hashlib.sha256(bytes([(n-1)&255])+bytes([255])*8191).hexdigest()
    records=[]
    identifier=launch()
    if args.features:screenshot(f'frontend-menu-{identifier}-library.png')
    command('play');running()
    # Unsupported benchmark commands must surface an error and stop safely.
    bad=req('command', {'action':'intro'})
    failed=wait(lambda s:(s.get('latest') or {}).get('command_ack')==bad['id'],'error response')['latest']
    assert failed['screen']=='menu' and failed['bottom_mode']=='error' and failed['paused']
    time.sleep(1.5)
    assert req('status')['latest']['machine_cycles']==failed['machine_cycles']
    first=command('menu')
    if args.probe: assert first['battery_ram_sha256']==ram(1), first['battery_ram_sha256']
    saved=command('save_state')
    assert saved['state_sha256'] and saved['screen']=='menu'
    command('resume')
    wait(lambda s:s['latest'].get('machine_cycles',0)>saved['machine_cycles']+70_224*60,'advance after state')
    command('menu')
    restored=command('load_state')
    assert restored['state_sha256']==saved['state_sha256']
    assert restored['machine_cycles']==saved['machine_cycles']
    command('resume');running();command('menu')
    command('reset');running();reset=command('menu')
    if args.probe: assert reset['battery_ram_sha256']==ram(2), reset['battery_ram_sha256']
    command('library');command('screenshot')
    command('return_launcher');wait(ready,'final return')
    records.append({'deployment_id':identifier,'saved':saved,'restored':restored,'reset':reset})
    if args.probe:
        identifier=launch();command('play');running();reloaded=command('menu')
        assert reloaded['battery_ram_sha256']==ram(3),reloaded['battery_ram_sha256']
        records.append({'deployment_id':identifier,'battery_after_relaunch':reloaded})
        command('return_launcher');wait(ready,'return after battery relaunch')
    features=None
    if args.features:
        identifier=launch();command('play');command('menu')
        # Establish a fresh slot-zero checkpoint for this separate feature session.
        saved=command('save_state');features=feature_checks();command('return_launcher')
    out=args.root/f'frontend-check-{records[0]["deployment_id"]}.json'
    out.write_text(json.dumps({'release_key':args.release_key,'probe':args.probe,'passed':True,'records':records,'features':features},indent=2)+'\n')
    print('Verified live UI, state restore and battery reload:',out,flush=True)


if __name__=='__main__': main()
