import importlib.util
import json
import struct
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('server', Path(__file__).parents[1]/'serve_3ds_benchmark.py')
server = importlib.util.module_from_spec(spec)
spec.loader.exec_module(server)

class TelemetryTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.state = server.State(self.root, {'token':'test','build':'build1','rom_sha256':'rom1'})
        self.report = dict(workload='intro',phase='complete',warmup=300,frames=600,measured=600,
                           dots=42134400,video='a',display_video='c',audio_hash='b',samples=482190,pc='4e65',
                           audio_rate=48000,audio_mode='generated_and_hashed_not_played')
        (self.root/'expected-intro.json').write_text(json.dumps(self.report))
        self.payload = dict(build='build1',rom_sha256='rom1',run_id='1',report=self.report,command_ack=0)
    def tearDown(self): self.temp.cleanup()

    def test_every_signature_field_is_required(self):
        self.assertEqual(server.compare_report(self.report,self.report)['status'],'match')
        for field in server.SIGNATURE:
            changed=dict(self.report);changed[field]='different'
            self.assertEqual(server.compare_report(changed,self.report)['status'],'mismatch',field)
        self.assertEqual(server.compare_report(dict(self.report,phase='warmup'),self.report)['status'],'pending')
        self.assertEqual(server.compare_report(self.report,None)['status'],'missing_reference')

    def test_incomplete_reference_cannot_verify_a_run(self):
        for field in server.SIGNATURE:
            incomplete = dict(self.report)
            del incomplete[field]
            self.assertEqual(server.compare_report(incomplete, incomplete)['status'], 'invalid_reference')
        self.assertEqual(server.compare_report(self.report, dict(self.report, phase='warmup'))['status'], 'invalid_reference')

    def test_completed_display_hash_required_for_new_releases(self):
        legacy = dict(self.report)
        del legacy['display_video']
        self.assertEqual(server.compare_report(legacy, legacy)['status'], 'match')
        self.assertEqual(server.compare_report(legacy, self.report)['status'], 'mismatch')
        self.assertEqual(server.compare_report(self.report, legacy)['status'], 'invalid_reference')
        changed = dict(self.report, display_video='torn image')
        self.assertEqual(server.compare_report(changed, self.report)['status'], 'mismatch')

    def test_commands_retry_until_acknowledged_and_cannot_be_overwritten(self):
        command=self.state.enqueue('room')
        with self.assertRaises(ValueError): self.state.enqueue('intro')
        self.assertEqual(self.state.receive(self.payload,'127.0.0.1')['command'],command)
        self.assertEqual(self.state.receive(self.payload,'127.0.0.1')['command'],command)
        self.assertIsNone(self.state.receive(dict(self.payload,command_ack=command['id']),'127.0.0.1')['command'])
        with self.assertRaises(ValueError): self.state.enqueue('shell')

    def test_feature_arguments_are_bounded_and_action_scoped(self):
        for action in ['install_boot', 'link_host', 'link_port', 'test_input', 'state_chunk', 'memory_probe']:
            for invalid in ['text', ['list'], {'value':'x'*8193}]:
                with self.assertRaises(ValueError): self.state.enqueue(action, invalid)
            command=self.state.enqueue(action, {'value':'10.0.0.38'})
            self.assertEqual(command['arguments'], {'value':'10.0.0.38'})
            self.state.receive(dict(self.payload,command_ack=command['id']),'127.0.0.1')
        with self.assertRaises(ValueError): self.state.enqueue('reset', {'value':'unexpected'})

    def test_interactive_commands_are_bounded_actions_not_verified_replays(self):
        for action in ['play','menu','library','up','down','confirm','save_state','load_state','reset','save_battery','screenshot']:
            command=self.state.enqueue(action)
            self.assertEqual(command['action'],action)
            self.state.receive(dict(self.payload, command_ack=command['id']),'127.0.0.1')
        live=dict(self.payload, report=dict(self.report,workload='play',phase='interactive'))
        self.state.receive(live,'127.0.0.1')
        self.assertEqual(self.state.latest['verification']['status'],'pending')

    def test_wrong_binary_or_rom_is_rejected(self):
        for field in ['build','rom_sha256']:
            with self.assertRaises(ValueError): self.state.receive(dict(self.payload,**{field:'wrong'}),'127.0.0.1')
        self.assertIsNone(self.state.latest)

    def test_completed_run_persisted_once_with_safe_filename(self):
        payload=dict(self.payload,run_id='../../do-not-write')
        self.state.receive(payload,'127.0.0.1');self.state.receive(payload,'127.0.0.1')
        self.assertEqual(len(list(self.root.glob('result-*.json'))),1)
        self.assertEqual(self.state.latest['verification']['status'],'match')

    def test_screenshot_is_bounded_and_written_as_png(self):
        with self.assertRaises(ValueError): self.state.receive(dict(self.payload,frame_rgb_hex='00'),'127.0.0.1')
        self.state.receive(dict(self.payload,frame_rgb_hex='123456'*(160*144)),'127.0.0.1')
        self.assertTrue((self.root/'frame.png').read_bytes().startswith(b'\x89PNG\r\n\x1a\n'))
        self.assertNotIn('frame_rgb_hex',self.state.latest)
        with self.assertRaises(ValueError): self.state.receive(dict(self.payload,bottom_rgb_hex='00'),'127.0.0.1')
        self.state.receive(dict(self.payload,bottom_rgb_hex='abcdef'*(320*240)),'127.0.0.1')
        self.assertTrue((self.root/'bottom.png').read_bytes().startswith(b'\x89PNG\r\n\x1a\n'))
        self.assertNotIn('bottom_rgb_hex',self.state.latest)

    def test_sgb_capture_preserves_border_dimensions_and_rejects_unbounded_images(self):
        self.state.receive(dict(self.payload,frame_width=256,frame_height=224,
                                frame_rgb_hex='123456'*(256*224)),'127.0.0.1')
        png=(self.root/'frame.png').read_bytes()
        self.assertEqual(struct.unpack('>II',png[16:24]),(256,224))
        with self.assertRaises(ValueError):
            self.state.receive(dict(self.payload,frame_width=10000,frame_height=10000,
                                    frame_rgb_hex='00'),'127.0.0.1')

if __name__ == '__main__': unittest.main()
