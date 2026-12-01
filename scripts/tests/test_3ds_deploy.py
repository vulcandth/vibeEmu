import hashlib
import json
from pathlib import Path
import sys
import tempfile
import time
import unittest
sys.path.insert(0, str(Path(__file__).parents[1]))
from three_ds_deploy import Deployments, read_object
from publish_3ds_release import put, run_config


class DeploymentTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.registry = Deployments(self.root)
        self.release = dict(build='test-build', executable=put(self.root, b'3DSXtest'),
                            rom=put(self.root, b'rom'), input=put(self.root, b'input'),
                            config=put(self.root, b'config'))
        self.key = hashlib.sha256(json.dumps(self.release,sort_keys=True).encode()).hexdigest()
        (self.root/'releases').mkdir()
        (self.root/'releases'/f'{self.key}.json').write_text(json.dumps(dict(release=self.release,reference={'phase':'complete'})))
        (self.root/'launcher.json').write_text(json.dumps({'sha256':'a'*64}))
        self.heartbeat = dict(launcher_sha256='a'*64,command_ack=0)
        self.registry.launcher_receive(self.heartbeat,'127.0.0.1')

    def test_scaled_replay_preserves_pinned_launcher_wire_schema(self):
        config=run_config('frontend_test',3600,9000,'vblank',1000,'full-height')
        self.assertEqual(config,dict(workload='frontend_scaled',frames=3600,warmup=9000,presentation='vblank',telemetry_ms=1000))
        self.assertEqual(run_config('frontend_test',3600,9000,'vblank',1000)['workload'],'frontend_test')
        with self.assertRaises(ValueError):run_config('play',600,0,'vblank',1000,'full-height')

    def test_corrupt_download_and_path_escape_are_rejected(self):
        item = self.release['rom']
        (self.root/'objects'/item['sha256']).write_bytes(b'bad')
        with self.assertRaises(ValueError): self.registry.enqueue(self.key)
        with self.assertRaises(ValueError): read_object(self.root,dict(sha256='../outside',bytes=1))
        self.assertIsNone(self.registry.command)

    def test_missing_or_stale_launcher_cannot_receive_deployment(self):
        self.registry.launcher['received_at'] = time.time()-20
        with self.assertRaises(ValueError): self.registry.enqueue(self.key)
        self.registry.launcher = None
        with self.assertRaises(ValueError): self.registry.enqueue(self.key)

    def test_startup_identity_and_confirmation_required(self):
        command = self.registry.enqueue(self.key)
        data = dict(deployment_id=command['id'],build='test-build',rom_sha256=self.release['rom']['sha256'],config_sha256=self.release['config']['sha256'])
        with self.assertRaises(ValueError): self.registry.reference(data)
        with self.assertRaises(ValueError): self.registry.startup(dict(deployment_id=command['id'],release={},launch_mode='3dsx'))
        self.registry.startup(dict(deployment_id=command['id'],release=self.release,launch_mode='3dsx'))
        self.assertEqual(self.registry.reference(data),{'phase':'complete'})
        self.assertIsNone(self.registry.command)
        with self.assertRaises(ValueError): self.registry.reference(dict(data,build='different'))

    def test_failed_payload_returns_without_losing_release(self):
        command = self.registry.enqueue(self.key)
        with self.assertRaises(ValueError): self.registry.enqueue(self.key)
        self.registry.launcher_receive(dict(self.heartbeat,command_ack=command['id'],error='hash mismatch'),'127.0.0.1')
        self.assertEqual(self.registry.registered(command['id'])['failure'],'hash mismatch')
        self.assertIsNone(self.registry.command)
        self.assertEqual(self.registry.enqueue(self.key)['release'],self.release)

    def test_wrong_launcher_identity_is_rejected(self):
        with self.assertRaises(ValueError): self.registry.launcher_receive(dict(self.heartbeat,launcher_sha256='b'*64),'127.0.0.1')


if __name__ == '__main__': unittest.main()
