#!/usr/bin/env python3
"""Exercise desktop/3DS BGB link in both TCP and serial roles with authored ROMs.

The desktop peer is the exact protocol crate used by vibe-emu-ui. Preserve the
user's checkpoint before running. Uses the existing pinned development launcher.
"""
import argparse
import json
from pathlib import Path
import subprocess
import time
from check_3ds_system import Harness


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--root',type=Path,default=Path('target/3ds-run'))
    p.add_argument('--output',type=Path,default=Path('target/3ds-run/link-validation'))
    p.add_argument('--port',type=int,default=15021)
    args=p.parse_args();args.output.mkdir(parents=True,exist_ok=True)
    h=Harness(args.root)
    peer='target/release/examples/hardware_peer'
    config=json.loads((args.root/'config.json').read_text());host=config['server'].rsplit(':',1)[0]
    evidence={'cases':[]}
    for fast in [False,True]:
        for device_master in [False,True]:
            name=f'{"device-client-master" if device_master else "device-host-slave"}-{"fast-double" if fast else "normal"}'
            rom=args.output/(name+'.gbc')
            generate=[peer,'--rom',str(rom)]
            if device_master: generate+=['--master']
            if device_master and fast: generate+=['--fast','--double']
            subprocess.run(generate,check=True)
            published=json.loads(subprocess.check_output(['python3','scripts/publish_3ds_release.py','--root',str(args.root),'--rom',str(rom),'--workload','play','--frames','1','--warmup','0'],text=True))
            d=h.deploy(published['release_key'])
            if d['settings']['system']['boot_roms'] != [None]*7:p.error('Select Skip boot ROMs before running the authored link fixtures')
            h.choice('hardware','Cgb',True)
            h.command('reset');h.command('menu')
            h.command('link_host',{'value':host});h.command('link_port',{'value':str(args.port)})
            command=[peer,'--port',str(args.port)]
            if not device_master:
                h.command('link_listen');command+=['--connect',d['source_ip'],'--master']
                if fast: command+=['--fast','--double']
            with (args.output/(name+'.log')).open('w') as log:
                process=subprocess.Popen(command,stdout=log,stderr=subprocess.STDOUT)
                try:
                    if device_master: h.command('link_connect')
                    connected=h.wait(lambda s:(s.get('latest')or{}).get('link',{}).get('connected'))['latest']
                    h.command('test_input',{'buttons':239,'frames':60})
                    h.command('resume')
                    expected=list(range(160,176) if device_master else range(32,48))
                    def completed(s):
                        probe=(s.get('latest')or{}).get('link_probe')or[]
                        return len(probe)==33 and probe[:16]==expected and probe[32]==66
                    result=h.wait(completed)['latest']
                    code=process.wait(timeout=10)
                    assert code==0,(name,code)
                    assert 'PASS:' in (args.output/(name+'.log')).read_text()
                    evidence['cases'].append({'name':name,'release':published,'connected':connected,'result':result,'desktop_log':(args.output/(name+'.log')).read_text()})
                    (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n')
                    print(name,'PASS',flush=True)
                finally:
                    if process.poll() is None: process.terminate();process.wait(timeout=5)
            h.command('menu');h.command('link_disconnect')
    h.choice('hardware','Auto',True)
    print('All four physical link cases passed; restore the personal game after remaining tests.',flush=True)


if __name__=='__main__':main()
