#!/usr/bin/env python3
"""LAN-only installer, dashboard, and bounded benchmark control/telemetry API."""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import io
import json
from pathlib import Path
import secrets
import struct
import zlib
import threading
import time
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from three_ds_deploy import Deployments, digest

ACTIONS = {'intro', 'room', 'pause', 'resume', 'speed_on', 'speed_off', 'return_launcher', 'menu', 'library', 'confirm', 'up', 'down', 'play', 'reset', 'save_state', 'load_state', 'save_battery', 'screenshot', 'settings', 'states', 'back', 'increase', 'decrease', 'scale', 'volume', 'mute', 'mono', 'slot', 'undo_load', 'capture_file', 'system', 'video', 'audio', 'hardware', 'dmg_revision', 'cgb_revision', 'agb_revision', 'boot_roms', 'boot_dmg', 'boot_mgb', 'boot_sgb', 'boot_sgb2', 'boot_cgb', 'boot_agb0', 'boot_agb', 'boot_select', 'filter', 'sgb_border', 'install_boot', 'link', 'link_host', 'link_port', 'link_connect', 'link_listen', 'link_disconnect', 'test_input', 'state_chunk', 'memory_probe'}
SIGNATURE = ('workload', 'warmup', 'frames', 'measured', 'dots', 'video', 'audio_hash', 'samples', 'pc', 'audio_rate', 'audio_mode')


def compare_report(report, expected):
    """Only a completed, fully matched workload can be called verified."""
    if report.get('phase') != 'complete':
        return {'status': 'pending'}
    if expected is None:
        return {'status': 'missing_reference'}
    # Historical releases did not capture completed LCD images. Keep rollback
    # receipts usable, but require the new hash if either side advertises it.
    signature = SIGNATURE + (('display_video',) if 'display_video' in expected or 'display_video' in report else ())
    if expected.get('phase') != 'complete' or any(expected.get(key) is None for key in signature):
        return {'status': 'invalid_reference'}
    mismatch = {key: {'expected': expected.get(key), 'actual': report.get(key)}
                for key in signature if report.get(key) != expected.get(key)}
    return {'status': 'mismatch' if mismatch else 'match', 'differences': mismatch}


class State:
    def __init__(self, root, config):
        self.root, self.config = root, config
        self.lock = threading.Lock()
        self.latest = None
        self.command = None
        self.command_id = time.time_ns() // 1_000_000
        self.completed = set()
        self.deployments = Deployments(root)

    def receive(self, data, address):
        if not isinstance(data, dict) or not isinstance(data.get('report'), dict):
            raise ValueError('expected report object')
        managed = 'deployment_id' in data
        if not managed and (data.get('build') != self.config['build'] or data.get('rom_sha256') != self.config['rom_sha256']):
            raise ValueError('unexpected build or ROM hash')
        run_id = data.get('run_id')
        if not isinstance(run_id, str) or len(run_id) > 100:
            raise ValueError('invalid run identifier')
        report = data['report']
        workload = report.get('workload')
        if not managed and workload not in ('intro', 'room', 'play'):
            raise ValueError('invalid workload')
        if managed:
            expected = self.deployments.reference(data)
        else:
            reference = self.root / f'expected-{workload}.json'
            expected = json.loads(reference.read_text()) if reference.exists() else None
        data = dict(data)
        images = {}
        frame_size = (data.get('frame_width', 160), data.get('frame_height', 144))
        if frame_size not in [(160,144),(256,224)]: raise ValueError('unsupported framebuffer dimensions')
        for field, name, width, height in [('frame_rgb_hex','frame.png',*frame_size),('bottom_rgb_hex','bottom.png',320,240)]:
            pixels = data.pop(field, None)
            if pixels is None: continue
            if not isinstance(pixels,str) or len(pixels)!=width*height*6: raise ValueError('wrong screenshot dimensions')
            raw = bytes.fromhex(pixels)
            def chunk(kind, body):
                return struct.pack('>I',len(body))+kind+body+struct.pack('>I',zlib.crc32(kind+body))
            stride=width*3
            filtered=b''.join(b'\0'+raw[y*stride:(y+1)*stride] for y in range(height))
            images[name]=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(filtered))+chunk(b'IEND',b'')
        entry = dict(data, received_at=time.time(), source_ip=address,
                     verification=compare_report(report, expected))
        with self.lock:
            self.latest = entry
            for name, png in images.items():
                (self.root / name).write_bytes(png)
            with (self.root / 'telemetry.jsonl').open('a') as output:
                output.write(json.dumps(entry, allow_nan=False) + '\n')
            if report.get('phase') == 'complete' and run_id not in self.completed:
                # Use a hash, never a device-supplied path, for persisted results.
                name = hashlib.sha256(run_id.encode()).hexdigest()[:24]
                (self.root / f'result-{name}.json').write_text(json.dumps(entry, indent=2, allow_nan=False)+'\n')
                self.completed.add(run_id)
            if self.command and data.get('command_ack') == self.command['id']:
                self.command = None
            return {'command': self.command}

    def enqueue(self, action, arguments=None):
        if action not in ACTIONS:
            raise ValueError('unknown action')
        if arguments is not None:
            if action not in {'install_boot', 'link_host', 'link_port', 'test_input', 'state_chunk', 'memory_probe'} or not isinstance(arguments,dict) or len(json.dumps(arguments).encode()) > 8192:
                raise ValueError('unsupported or oversized command arguments')
        with self.lock:
            if self.command is not None:
                raise ValueError('a command is still awaiting acknowledgement')
            self.command_id += 1
            self.command = {'id': self.command_id, 'action': action}
            if arguments is not None: self.command['arguments'] = arguments
            return self.command


PAGE = '''<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>vibeEmu · New 2DS development</title><style>
body{font:17px system-ui;background:#101820;color:#e7f3f7;max-width:940px;margin:35px auto;padding:0 20px}
a{color:#70d9ff}h1{font-size:30px}section{background:#1a2934;border-radius:12px;padding:20px;margin:18px 0}
img{background:white;padding:18px;width:260px;max-width:85%}button{font:inherit;padding:10px 16px;margin:5px;border:0;border-radius:6px;cursor:pointer}
pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:13px}.metric{font-size:26px;color:#8ce5b7}
</style></head><body><h1>vibeEmu · New 2DS development</h1>
<section><h2>Install on your console</h2><p>In FBI choose <b>Remote Install → Scan QR Code</b>, then launch <b>vibeEmu</b> from HOME.</p>
<img src="qr.svg" alt="FBI installation QR code"><p><a href="benchmark.cia">Download CIA</a> · <a href="manifest.json">Build and SHA-256 manifest</a></p>
<p>Keep the console on this LAN. The frontend opens the ROM library. A selects a game, X opens its menu, and Start/Select belong to the game. Managed scripted runs remain available from the host.</p></section>
<section><h2>Development launcher</h2><p id="launcher">Waiting for launcher status…</p><p>Managed releases are deployed from the host. Leave the launcher running between tests.</p></section>
<section><h2>Live measurements</h2><p id="summary" class="metric">Waiting for the console…</p><p id="fresh"></p>
<p>Core FPS includes exact emulation and 48 kHz audio generation. Wall FPS also includes diagnostic hashes, display and networking. Managed paced mode plays verified 48 kHz stereo audio through the speakers. Native/off modes are uncapped diagnostics without speaker playback. Paced presentation FPS and underruns appear below.</p>
<p><a href="frame.png" target="_blank">View latest captured game frame</a> · <a href="bottom.png" target="_blank">View menu capture</a></p><div id="buttons"></div><p id="message"></p><pre id="details"></pre></section>
<script>
const base=location.pathname; const actions={play:'Play managed ROM',menu:'Open menu',library:'ROM library',up:'Up',down:'Down',confirm:'Select',save_state:'Quick save',load_state:'Quick load',reset:'Reset game',save_battery:'Save game data',screenshot:'Capture frame',return_launcher:'Return to development launcher',intro:'Run intro',room:'Run indoor gameplay',pause:'Pause',resume:'Resume',speed_on:'804 MHz mode + restart',speed_off:'268 MHz mode + restart'};
for(const [action,label] of Object.entries(actions)){let b=document.createElement('button');b.textContent=label;b.dataset.action=action;b.onclick=async()=>{let r=await fetch(base+'command',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({action})});document.querySelector('#message').textContent=await r.text()};document.querySelector('#buttons').append(b)}
async function poll(){try{let s=await(await fetch(base+'status',{cache:'no-store'})).json();let l=s.launcher;document.querySelector('#launcher').textContent=l?`Launcher last seen ${Math.round(Date.now()/1000-l.received_at)}s ago · confirmed ${l.confirmed?.build||'none'}${s.deployment?' · deploying':''}`:'No launcher heartbeat yet';for(let b of document.querySelectorAll('#buttons button')){let managed=s.latest?.launch_mode==='managed_3dsx';let frontend=!!s.latest?.frontend;let scripted=['frontend_test','frontend_scaled'].includes(s.latest?.report?.workload);let allowed=frontend?(scripted?['return_launcher','pause','resume','screenshot']:['play','menu','library','up','down','confirm','save_state','load_state','reset','save_battery','screenshot','return_launcher','pause','resume']):(managed?['return_launcher','pause','resume']:['intro','room','pause','resume','speed_on','speed_off']);b.disabled=!!(l&&Date.now()/1000-l.received_at<5&&!s.deployment)||!allowed.includes(b.dataset.action)||(b.dataset.action==='return_launcher'&&!managed)}if(s.latest){let d=s.latest,r=d.report;document.querySelector('#summary').textContent=`${r.workload}: ${r.phase} · ${(r.core_fps||0).toFixed(2)} core FPS${d.paced ? ` · ${(d.presentation_fps||0).toFixed(2)} presented FPS · ${d.audio_playback?.underruns??0} underruns` : ` · ${(r.realtime*100).toFixed(1)}% core real time`}`;document.querySelector('#fresh').textContent=`Last report ${Math.round(Date.now()/1000-d.received_at)}s ago · signature: ${d.verification.status}`;document.querySelector('#details').textContent=JSON.stringify(d,null,2)}}catch(e){document.querySelector('#fresh').textContent='Connection lost: '+e}setTimeout(poll,1500)}poll();
</script></body></html>'''


def handler_for(state):
    prefix = '/s/' + state.config['token'] + '/'
    class Handler(BaseHTTPRequestHandler):
        def reply(self, code, content, kind='application/json'):
            if not isinstance(content, bytes):
                content = json.dumps(content, allow_nan=False).encode()
            self.send_response(code)
            self.send_header('Content-Type', kind)
            self.send_header('Content-Length', str(len(content)))
            self.send_header('Cache-Control', 'no-store')
            self.end_headers()
            self.wfile.write(content)

        def endpoint(self):
            if not self.path.startswith(prefix):
                self.reply(404, {'error':'not found'})
                return None
            return self.path[len(prefix):]

        def do_GET(self):
            endpoint = self.endpoint()
            if endpoint is None: return
            if endpoint == '': self.reply(200, PAGE.encode(), 'text/html; charset=utf-8')
            elif endpoint == 'status':
                with state.lock: self.reply(200, {'latest':state.latest, 'command':state.command, 'launcher':state.deployments.launcher, 'deployment':state.deployments.command})
            elif endpoint.startswith('objects/'):
                try:
                    key = digest(endpoint.removeprefix('objects/'))
                    self.reply(200, (state.root/'objects'/key).read_bytes(), 'application/octet-stream')
                except (ValueError, OSError): self.reply(404, {'error':'object not found'})
            elif endpoint in ('benchmark.cia', 'qr.svg', 'manifest.json', 'frame.png', 'bottom.png'):
                path = state.root / endpoint
                if not path.is_file(): self.reply(503, {'error':'artifact not ready'}); return
                self.reply(200, path.read_bytes(), {'benchmark.cia':'application/octet-stream','qr.svg':'image/svg+xml','manifest.json':'application/json','frame.png':'image/png','bottom.png':'image/png'}[endpoint])
            else: self.reply(404, {'error':'not found'})

        def do_POST(self):
            endpoint = self.endpoint()
            if endpoint is None: return
            try:
                length = int(self.headers.get('Content-Length', '0'))
                if not 0 < length <= 1048576: raise ValueError('invalid request length')
                self.connection.settimeout(5)
                def reject_constant(value): raise ValueError('non-finite JSON value')
                data = json.loads(self.rfile.read(length), parse_constant=reject_constant)
                if endpoint == 'telemetry': result = state.receive(data, self.client_address[0])
                elif endpoint == 'command': result = state.enqueue(data.get('action'), data.get('arguments'))
                elif endpoint == 'deploy':
                    with state.lock: result = state.deployments.enqueue(data.get('release_key'))
                elif endpoint == 'launcher':
                    with state.lock:
                        result = state.deployments.launcher_receive(data, self.client_address[0])
                        if state.command and state.command['action'] == 'return_launcher': state.command = None
                elif endpoint == 'startup':
                    with state.lock: result = state.deployments.startup(data)
                else: self.reply(404, {'error':'not found'}); return
                self.reply(200, result)
            except (ValueError, TypeError, AttributeError, KeyError, OSError) as error:
                self.reply(400, {'error':str(error)})

        def log_message(self, format, *args):
            # Avoid putting the access token into routine access logs.
            if args and isinstance(args[0], str) and '/telemetry ' in args[0]: return
            print(f'{self.client_address[0]} {self.command} {args[1:]}', flush=True)
    return Handler


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path('target/3ds-run'))
    parser.add_argument('--bind', default='10.0.0.38')
    parser.add_argument('--port', type=int, default=8765)
    parser.add_argument('--prepare', action='store_true')
    args = parser.parse_args()
    root = args.root.resolve(); root.mkdir(parents=True, exist_ok=True)
    config_path = root/'config.json'
    if not config_path.exists():
        config_path.write_text(json.dumps({'token':secrets.token_urlsafe(24),'server':f'{args.bind}:{args.port}',
            'build':'pending','rom_sha256':'pending'}, indent=2)+'\n')
        config_path.chmod(0o600)
    config = json.loads(config_path.read_text())
    if config['server'] != f'{args.bind}:{args.port}': parser.error('bind/port must match the compiled server config')
    url=f'http://{config["server"]}/s/{config["token"]}/'
    import qrcode
    import qrcode.image.svg
    qr=qrcode.make(url+'benchmark.cia', image_factory=qrcode.image.svg.SvgPathImage)
    buffer=io.BytesIO(); qr.save(buffer); (root/'qr.svg').write_bytes(buffer.getvalue())
    print('Dashboard: '+url, flush=True)
    if not args.prepare:
        ThreadingHTTPServer((args.bind,args.port),handler_for(State(root,config))).serve_forever()


if __name__ == '__main__': main()
