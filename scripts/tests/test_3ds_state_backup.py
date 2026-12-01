import hashlib
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parents[1]))

spec = importlib.util.spec_from_file_location('backup', Path(__file__).parents[1]/'backup_3ds_state.py')
backup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backup)


class BackupTests(unittest.TestCase):
    def run_backup(self, root, data, mutate=None):
        class Peer:
            def __init__(self, unused):
                self.calls = 0
            def command(self, action, arguments):
                self.calls += 1
                assert action == 'state_chunk'
                offset = arguments['offset']
                chunk = dict(offset=offset, length=len(data), sha256=hashlib.sha256(data).hexdigest(),
                             hex=data[offset:offset+5].hex())
                if mutate:
                    mutate(chunk, self.calls)
                return {'state_chunk': chunk}
        with patch.object(backup, 'Harness', Peer), patch('sys.argv', ['backup', str(root/'save.vstate')]):
            backup.main()

    def test_reassembles_and_verifies_multiple_chunks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.run_backup(root, b'preserve this exact state')
            self.assertEqual((root/'save.vstate').read_bytes(), b'preserve this exact state')

    def test_corruption_leaves_no_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaises(AssertionError):
                self.run_backup(root, b'checkpoint', lambda c, n: c.update(sha256='0'*64))
            self.assertFalse((root/'save.vstate').exists())

    def test_changed_slot_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaises(AssertionError):
                self.run_backup(root, b'checkpoint', lambda c, n: c.update(sha256='0'*64) if n==2 else None)
            self.assertFalse((root/'save.vstate').exists())

    def test_existing_backup_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'save.vstate').write_bytes(b'original')
            with self.assertRaises(SystemExit):
                self.run_backup(root, b'checkpoint')
            self.assertEqual((root/'save.vstate').read_bytes(), b'original')
