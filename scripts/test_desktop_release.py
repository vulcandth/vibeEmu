import os
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from desktop_release import MANIFEST, main, player_version, versions


class DesktopVersions(unittest.TestCase):
    def test_release_preview_and_development(self):
        for tag, expected in [
            ("app-v0.2.0", "0.2.0"),
            ("app-v0.2.0-preview.10", "0.2.0-preview.10"),
            ("", "0.2.0-dev.37"),
        ]:
            with self.subTest(tag=tag):
                fields = versions("0.2.0", tag, "37")
                self.assertEqual(fields["VIBEEMU_APP_VERSION"], expected)
                self.assertEqual(fields["VIBEEMU_DEB_VERSION"], expected.replace("-", "~"))
                self.assertEqual(fields["VIBEEMU_VERSION_NUMBER"], "0.2.0")

    def test_unknown_and_mismatched_tags_cannot_reach_package_commands(self):
        for tag in ("app-v1.0.0", "core-v0.2.0", "app-v0.2.0-preview.01", "app-v0.2.0\nVAR=x",
                    "app-v0.2.0-rc.1", "app-v0.2.0+local", "app-v0x2y0", "0.2.0"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                versions("0.2.0", tag, "1")

    def test_checked_out_tag_and_dispatch_input_must_agree(self):
        with MANIFEST.open("rb") as manifest:
            self.assertEqual(tomllib.load(manifest)["package"]["version"], {"workspace": True})
        base = player_version()
        with tempfile.TemporaryDirectory() as directory:
            env = Path(directory) / "env"
            with patch.dict(os.environ, dict(GITHUB_ENV=str(env), GITHUB_RUN_NUMBER="2",
                            GITHUB_REF_TYPE="tag", GITHUB_REF_NAME=f"app-v{base}", APP_TAG="")):
                main()
                lines = env.read_text(encoding="utf-8")
                self.assertIn(f"VIBEEMU_APP_VERSION={base}\n", lines)
                self.assertIn("VIBEEMU_DEB_MAINTAINER=", lines)
                os.environ["APP_TAG"] = f"app-v{base}-preview.1"
                with self.assertRaises(ValueError):
                    main()
                self.assertEqual(env.read_text(encoding="utf-8"), lines)


if __name__ == "__main__":
    unittest.main()
