#!/usr/bin/env python3
"""Run a real-ROM desktop peer and a transparent packet trace for 3DS diagnosis.

Preserve the console checkpoint first. Requires the local trade_peer example.
This never writes the supplied ROM/state or any cartridge battery file.
"""
import argparse
import json
from pathlib import Path
import select
import socket
import subprocess
import time


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--rom', required=True, type=Path)
    p.add_argument('--state', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    p.add_argument('--direction', choices=['device-client', 'device-host'], required=True)
    p.add_argument('--device', default='10.0.0.25')
    args = p.parse_args()
    # A trace is evidence: a rerun must not truncate an earlier attempt.
    args.output.mkdir(parents=True, exist_ok=False)
    client = args.direction == 'device-client'
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(('0.0.0.0' if client else '127.0.0.1', 15022 if client else 15023))
    listener.listen(1)
    listener.settimeout(1)
    command = ['target/release/examples/trade_peer', '--rom', str(args.rom), '--state', str(args.state), '--output', str(args.output), '--port', '15023']
    if not client:
        command += ['--connect', '127.0.0.1']
    with (args.output/'peer.log').open('w') as peer_log:
        peer = subprocess.Popen(command, stdout=peer_log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 60
            while True:
                if peer.poll() is not None:
                    raise RuntimeError('Desktop peer exited; inspect peer.log')
                try:
                    a, _ = listener.accept()
                    break
                except socket.timeout:
                    if time.monotonic() >= deadline:
                        raise TimeoutError('No cable connection within 60 seconds') from None
            b = socket.create_connection(('127.0.0.1', 15023) if client else (args.device, 15022), timeout=10)
            for sock in [a, b]:
                sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                sock.settimeout(None)
            buffers = {a: bytearray(), b: bytearray()}
            with a, b, (args.output/'packets.jsonl').open('w', buffering=1) as log:
                while peer.poll() is None:
                    ready, _, _ = select.select([a, b], [], [], 1)
                    closed = False
                    for source in ready:
                        data = source.recv(65536)
                        if not data:
                            closed = True
                            break
                        (b if source is a else a).sendall(data)
                        buffer = buffers[source]
                        buffer.extend(data)
                        while len(buffer) >= 8:
                            packet = bytes(buffer[:8]);del buffer[:8]
                            direction = 'device_to_desktop' if (source is a) == client else 'desktop_to_device'
                            log.write(json.dumps({'time':time.time(),'direction':direction,'command':packet[0],'data':packet[1],'control':packet[2],'flags':packet[3],'timestamp':int.from_bytes(packet[4:],'little')})+'\n')
                    if closed:
                        break
            print('Cable closed; desktop peer remains available for inspection', flush=True)
            peer.wait()
        finally:
            listener.close()
            if peer.poll() is None:
                peer.terminate();peer.wait(timeout=5)


if __name__ == '__main__':
    main()
