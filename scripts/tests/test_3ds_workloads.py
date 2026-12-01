"""Pin the input stream whose route was verified in host frame captures."""
import hashlib
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
from three_ds_workloads import OUTDOOR_CHECKPOINTS, OUTDOOR_WARMUP, outdoor_input


class OutdoorWorkloadTests(unittest.TestCase):
    def test_screenshot_verified_route_is_reproducible(self):
        inputs = outdoor_input(12600)
        self.assertEqual(len(inputs), 12600)
        self.assertEqual(hashlib.sha256(inputs).hexdigest(),
                         'ee3677b85077ccd8c4f7645ff2fbf84a569cd7e10ae988783bc1ef9a32f58305')
        self.assertEqual(outdoor_input(OUTDOOR_WARMUP), inputs[:OUTDOOR_WARMUP])
        self.assertTrue(all(0 < f < len(inputs) for f in OUTDOOR_CHECKPOINTS.values()))


if __name__ == '__main__':
    unittest.main()
