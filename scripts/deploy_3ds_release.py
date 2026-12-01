#!/usr/bin/env python3
"""Return to the stable launcher, deploy, verify a run, and return ready again."""
import argparse
import hashlib
import json
from pathlib import Path
import time
import urllib.request


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('release_key', nargs='?')
    p.add_argument('--previous', action='store_true', help='redeploy the previous confirmed executable release reported by the launcher')
    p.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    p.add_argument('--timeout', type=int, default=900)
    args = p.parse_args()
    if bool(args.release_key) == args.previous:
        p.error("supply a release key or --previous")
    config = json.loads((args.root/'config.json').read_text())
    base = f'http://{config["server"]}/s/{config["token"]}/'
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def request(endpoint, data=None):
        r = urllib.request.Request(base+endpoint, data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
        return json.load(opener.open(r,timeout=10))
    def launcher_ready(status):
        return status.get('launcher') and time.time()-status['launcher']['received_at']<10 and not status.get('deployment')
    def wait_launcher():
        deadline = time.monotonic()+90
        while time.monotonic()<deadline:
            s = request('status')
            if launcher_ready(s): return s
            time.sleep(1)
        raise TimeoutError('launcher did not return; check the console before retrying')
    s = request('status')
    if not launcher_ready(s):
        if s.get('latest') and s['latest'].get('launch_mode') == 'managed_3dsx' and time.time()-s['latest']['received_at']<10:
            request('command',{'action':'return_launcher'})
        s = wait_launcher()
    if args.previous:
        previous = s["launcher"].get("previous")
        if not previous:
            raise RuntimeError("launcher has no previous confirmed release")
        args.release_key = hashlib.sha256(json.dumps(previous, sort_keys=True).encode()).hexdigest()
        record = json.loads((args.root/"releases"/(args.release_key+".json")).read_text())
        if record["release"] != previous:
            raise RuntimeError("previous release does not match the host record")
    deployed = request('deploy',{'release_key':args.release_key})
    print('Deployment queued:',deployed['id'],deployed['release']['build'],flush=True)
    deadline = time.monotonic()+args.timeout
    last_progress = 0
    while time.monotonic()<deadline:
        s = request('status');d=s.get('latest')
        record=json.loads((args.root/f'deployment-{deployed["id"]}.json').read_text())
        if record.get('failure'): raise RuntimeError(record['failure'])
        if d and d.get('deployment_id')==deployed['id'] and time.time()-d['received_at']<20:
            if d.get('playback_error'): raise RuntimeError(d['playback_error'])
            r=d['report']
            if time.monotonic()-last_progress>20:
                print(r['workload'],r['phase'],r['frame'],round(r['core_fps'],2),flush=True);last_progress=time.monotonic()
            if r['phase']=='complete':
                if d['verification']['status']!='match': raise RuntimeError(d['verification'])
                if not d['new_model'] or not d['speedup_requested'] or d['paused']: raise RuntimeError('unexpected device/run mode')
                record['result']=d
                (args.root/f'deployment-{deployed["id"]}.json').write_text(json.dumps(record,indent=2)+'\n')
                if d.get('paced'):
                    audio = d.get('audio_playback') or {}
                    if audio.get('backend') != 'ndsp' or audio.get('rate') != 48000 or audio.get('channels') != 2:
                        raise RuntimeError('paced run did not use the expected speaker backend')
                    if not (audio.get('input_samples', 0) > 0 and audio['input_samples'] == audio.get('submitted_samples') == audio.get('played_samples')):
                        raise RuntimeError('speaker sample accounting differs')
                    if audio.get('measured_samples') != r['samples'] or audio.get('measured_pcm_hash') != r['audio_hash']:
                        raise RuntimeError('speaker PCM differs from exact reference')
                    if audio.get('underruns') != 0 or audio.get('queued_samples') != 0:
                        raise RuntimeError('speaker underrun or incomplete drain: '+str(audio))
                    if d.get('presented_frames') != r['frame']:
                        raise RuntimeError('not every emulated frame was presented')
                    if d.get('presentation_fps', 0) < 59.0:
                        raise RuntimeError('paced presentation below 59 FPS: '+str(d.get('presentation_fps')))
                with opener.open(base+'frame.png',timeout=10) as frame:
                    (args.root/f'deployment-{deployed["id"]}.png').write_bytes(frame.read())
                request('command',{'action':'return_launcher'})
                ready=wait_launcher()
                if ready['launcher'].get('confirmed') != deployed['release']:
                    raise RuntimeError('launcher did not retain the confirmed deployment')
                record['returned_launcher']=ready['launcher']
                (args.root/f'deployment-{deployed["id"]}.json').write_text(json.dumps(record,indent=2)+'\n')
                print('Verified output and returned to launcher:',deployed['id'],flush=True)
                return
        time.sleep(2)
    raise TimeoutError('deployment never produced a verified completed run')


if __name__ == '__main__': main()
