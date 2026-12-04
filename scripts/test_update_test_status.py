import unittest

from update_test_status import categorize_tests, collect_test_results


class TestStatusIdentityTests(unittest.TestCase):
    def test_shared_rom_names_remain_in_both_suites(self):
        results = collect_test_results([
            "Running tests/rom_catalog.rs (target/release/deps/rom_catalog-abcd)",
            "test mooneye::utils/dump_boot_hwio.gb ... ok",
            "test wilbertpol::utils/dump_boot_hwio.gb ... FAILED",
        ])
        categories = categorize_tests(results)
        roms = categories["ROM Test Suites"]
        self.assertEqual(roms.total, 2)
        self.assertEqual(roms.modules["mooneye"].passed, 1)
        self.assertEqual(roms.modules["wilbertpol"].failed, 1)

    def test_repeated_output_within_one_command_is_not_double_counted(self):
        results = collect_test_results([
            "Running unittests src/lib.rs (target/release/deps/vibe_emu_core-abcd)",
            "test nested_subprocess_test ... ok",
            "test nested_subprocess_test ... ok",
            r"Running unittests src/lib.rs (target\release\deps\vibe_emu_android-abcd.exe)",
            "test nested_subprocess_test ... ok",
        ])
        self.assertEqual(len(results), 2)
        self.assertEqual(results[("unit/vibe_emu_core", "nested_subprocess_test")], "passed")
        self.assertEqual(results[("unit/vibe_emu_android", "nested_subprocess_test")], "passed")


if __name__ == "__main__":
    unittest.main()
