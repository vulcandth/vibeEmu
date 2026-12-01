#!/usr/bin/env python3
"""Execute self-authored boot ROMs on hardware and verify every family handoff."""
import argparse
import hashlib
import json
from pathlib import Path
from check_3ds_system import Harness, reference


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('release_key');p.add_argument('--rom',required=True,type=Path)
    p.add_argument('--root',type=Path,default=Path('target/3ds-run'))
    p.add_argument('--output',type=Path,default=Path('target/3ds-run/boot-validation'))
    args=p.parse_args();args.output.mkdir(parents=True,exist_ok=True)
    rom=args.rom.read_bytes()
    if not rom[0x134:0x143].startswith(b'VIBE TEST BOOT'):p.error('requires the authored boot fixture')
    release=json.loads((args.root/'releases'/(args.release_key+'.json')).read_text())['release']
    if release['rom']['sha256']!=hashlib.sha256(rom).hexdigest():p.error('release ROM mismatch')
    h=Harness(args.root);initial=h.deploy(args.release_key)['settings']
    if initial['system']['boot_roms']!=[None]*7:p.error('Preserve personal BIOS choices and select Skip before running this isolated test')
    # This fixture leaves B=0x5a, then unmaps itself at FF50 exactly at PC=0100.
    mono=bytearray(256);mono[:5]=bytes([0x06,0x5a,0xc3,0xfc,0]);mono[252:]=bytes([0x3e,1,0xe0,0x50])
    compact=mono+bytearray(0x700)
    names=['vibe-test-boot-color.bin','vibe-test-boot-mono.bin']
    for name,data,family in [(names[0],compact,4),(names[1],mono,0)]:
        (args.output/name).write_bytes(data)
        h.command('install_boot',{'name':name,'family':family,'hex':data.hex(),'sha256':hashlib.sha256(data).hexdigest()})
    evidence={'build':release['build'],'release_key':args.release_key,'cases':[]}
    for family,(hardware,action) in enumerate(zip(['Dmg','Mgb','Sgb','Sgb2','Cgb','Agb','Agb'],['boot_dmg','boot_mgb','boot_sgb','boot_sgb2','boot_cgb','boot_agb0','boot_agb'])):
        h.choice('hardware',hardware,True)
        if hardware=='Agb' and h.current()['settings']['system']['agb_original']!=(family==5):h.command('agb_revision')
        h.command('boot_roms');h.command(action)
        # Fresh development SD setup has these two authored fixtures. If a user
        # has installed other boot files, stop on the name check, never guess.
        for _ in range(1 if family>=4 else 2):h.command('down')
        d=h.command('boot_select')
        expected_name=names[0 if family>=4 else 1]
        assert d['settings']['system']['boot_roms'][family]==expected_name,'Unexpected SD catalog: select the fixture manually before retrying'
        h.command('reset');d=h.command('menu')
        host=reference(args.rom,d['settings']['system'],args.output)
        assert d['model']==host['model'] and d['link_probe'][:7]==host['probe'][:7]
        assert d['link_probe'][1]==0x5a and not d['boot_mapped']
        mapped=mono+bytearray(0x800) if family>=4 else mono
        assert d['boot_sha256']==hashlib.sha256(mapped).hexdigest()
        evidence['cases'].append({'family':action,'telemetry':d})
        (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n')
        print(action,'executed and unmapped: PASS',flush=True)
    before=h.current()['settings']
    after=h.deploy(args.release_key)
    assert after['settings']==before,'boot selection did not survive a relaunch'
    assert after['link_probe'][1]==0x5a and not after['boot_mapped']
    evidence['relaunch']=after
    # All starting selections must be Skip for this intentionally isolated test.
    for action in ['boot_dmg','boot_mgb','boot_sgb','boot_sgb2','boot_cgb','boot_agb0','boot_agb']:
        h.command('boot_roms');h.command(action);h.command('boot_select')
    for action in ['hardware','dmg_revision','cgb_revision']:h.choice(action,initial['system'][action],True)
    if h.current()['settings']['system']['agb_original']!=initial['system']['agb_original']:h.command('agb_revision')
    evidence['restored_settings']=h.current()['settings']
    (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n')
    print('Boot selection persisted across relaunch; original Skip choices restored',flush=True)


if __name__=='__main__':main()
