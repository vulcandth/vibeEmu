"""Checked local deployment registry used by the LAN server."""
import hashlib
import json
import time
from pathlib import Path


def digest(value):
    if not isinstance(value, str) or len(value) != 64 or any(c not in '0123456789abcdef' for c in value):
        raise ValueError('invalid SHA-256')
    return value


def read_object(root, artifact):
    digest(artifact['sha256'])
    size = artifact['bytes']
    if not isinstance(size, int) or not 0 < size <= 16 * 1024 * 1024:
        raise ValueError('invalid object size')
    data = (root / 'objects' / artifact['sha256']).read_bytes()
    if len(data) != size or hashlib.sha256(data).hexdigest() != artifact['sha256']:
        raise ValueError('object digest/size mismatch')
    return data


class Deployments:
    def __init__(self, root):
        self.root = root
        self.launcher = None
        self.command = None
        self.sequence = time.time_ns() // 1_000_000
        self.accepted = {}

    def enqueue(self, key):
        digest(key)
        if self.command:
            raise ValueError('deployment already pending')
        if not self.launcher or time.time() - self.launcher['received_at'] > 15:
            raise ValueError('launcher is not freshly connected')
        record = json.loads((self.root / 'releases' / (key + '.json')).read_text())
        release = record['release']
        for name in ('executable', 'config', 'rom', 'input'):
            read_object(self.root, release[name])
        if not read_object(self.root, release['executable']).startswith(b'3DSX'):
            raise ValueError('not a 3DSX payload')
        if record['reference'].get('phase') != 'complete':
            raise ValueError('incomplete host reference')
        self.sequence += 1
        record['id'] = self.sequence
        (self.root / f'deployment-{self.sequence}.json').write_text(json.dumps(record, indent=2)+'\n')
        self.command = {'id': self.sequence, 'release': release}
        return self.command

    def registered(self, identifier):
        if type(identifier) is not int or identifier <= 0:
            raise ValueError('invalid deployment id')
        return json.loads((self.root / f'deployment-{identifier}.json').read_text())

    def launcher_receive(self, data, address):
        expected = json.loads((self.root / 'launcher.json').read_text())
        if data.get('launcher_sha256') != expected['sha256']:
            raise ValueError('unexpected launcher hash')
        self.launcher = dict(data, received_at=time.time(), source_ip=address)
        if self.command and data.get('command_ack') == self.command['id']:
            record = self.registered(self.command['id'])
            record['failure'] = data.get('error') or 'launcher returned without startup confirmation'
            (self.root / f'deployment-{self.command["id"]}.json').write_text(json.dumps(record,indent=2)+'\n')
            self.command = None
        with (self.root/'launcher-events.jsonl').open('a') as out:
            out.write(json.dumps(self.launcher)+'\n')
        return {'command': self.command}

    def startup(self, data):
        record = self.registered(data.get('deployment_id'))
        if data.get('release') != record['release'] or data.get('launch_mode') != '3dsx':
            raise ValueError('startup identity does not match deployment')
        self.accepted[record['id']] = record
        record['startup'] = dict(data, received_at=time.time())
        (self.root / f'deployment-{record["id"]}.json').write_text(json.dumps(record,indent=2)+'\n')
        if self.command and self.command['id'] == record['id']:
            self.command = None
        self.launcher = None
        return {'accepted': True}

    def reference(self, data):
        record = self.registered(data.get('deployment_id'))
        release = record['release']
        if 'startup' not in record or data.get('build') != release['build'] or data.get('rom_sha256') != release['rom']['sha256'] or data.get('config_sha256') != release['config']['sha256']:
            raise ValueError('unconfirmed or mismatched payload identity')
        return record['reference']
