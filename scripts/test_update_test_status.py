import unittest
from unittest.mock import patch

from update_test_status import categorize_tests, collect_test_results, format_pass_rate, main, render_markdown


class TestStatusIdentityTests(unittest.TestCase):
    def test_rounding_preserves_partial_results(self):
        for passed, total, expected in [
            (0, 0, "0.0%"), (0, 1, "0.0%"), (1, 1, "100.0%"),
            (7176, 7180, "99.9%"), (8364, 8368, "99.95%"),
            (1, 100_000, "0.001%"), (99_999, 100_000, "99.999%"),
        ]:
            with self.subTest(passed=passed, total=total):
                self.assertEqual(format_pass_rate(passed, total), expected)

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

    def test_failure_summary_distinguishes_skips_from_other_failures(self):
        categories = categorize_tests({
            ("rom_catalog", "suite::known"): "failed",
            ("rom_catalog", "suite::passing"): "passed",
            ("roms", "mealybug::mbc_mbc3_rtc"): "failed",
            ("unit/core", "suite::known"): "failed",
        })
        skips = {"suite::known": "No verdict.", "suite::passing": "Old reason."}
        with patch("update_test_status.rom_skip_reasons", return_value=skips):
            report = render_markdown(categories, [["cargo", "test", "--", "--include-ignored"]], 101)
        summary, details = report.split("## Detailed Results")
        self.assertIn("Cargo exited with code 101.", summary)
        self.assertIn("skips by default", summary)
        self.assertIn("## Failures", summary)
        self.assertIn("No verdict.", summary)
        self.assertNotIn("suite::passing", summary)
        self.assertEqual(summary.count("Outside the ROM skip lists"), 2)
        self.assertEqual(details.count("No verdict."), 1)

    def test_success_has_no_failure_section(self):
        categories = categorize_tests({("unit/core", "smoke"): "passed"})
        report = render_markdown(categories, [["cargo", "test"]], 0)
        self.assertNotIn("## Failures", report)
        self.assertNotIn("skips by default", report)

    def test_incomplete_run_preserves_the_report(self):
        partial = [
            "Running tests/roms.rs (target/release/deps/roms-abcd)",
            "test suite::passed ... ok",
        ]
        for result in [(0, []), (101, partial), (-15, partial + ["test suite::other ... FAILED"])]:
            with (
                self.subTest(result=result),
                patch("update_test_status.run_command", return_value=result),
                patch("update_test_status.TEST_STATUS_FILE") as report,
                patch("update_test_status.sys.stderr"),
            ):
                self.assertEqual(main(), 1)
                report.write_text.assert_not_called()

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
