import os
from pathlib import Path
import unittest
from unittest.mock import patch

from release_privacy import build_environment, check_binary


class ReleasePrivacy(unittest.TestCase):
    def test_rejects_native_paths_even_when_verified_on_another_host(self):
        for path in (r"C:\Users\Example Name\.cargo\registry\src\lib.rs",
                     r"c:\\users\\Example Name\\AppData\\Local\\Temp\\test.c",
                     "/Users/Example Name/Documents/project/main.rs",
                     "/home/Example Name/.rustup/toolchains/file.rs"):
            for encoding in ("utf-8", "utf-16le"):
                with self.subTest(encoding=encoding), self.assertRaises(ValueError) as error:
                    check_binary(b"\x01\x02" + path.encode(encoding))
                self.assertNotIn("Example Name", str(error.exception))

    def test_rejects_custom_home_and_accepts_ci_and_project_accounts(self):
        with patch.object(Path, "home", return_value=Path("D:/custom home")):
            with self.assertRaises(ValueError):
                check_binary(b"D:/custom home/dev/game.rs")
            check_binary(b"/build/.cargo/lib.rs\0C:\\Users\\runneradmin\\.cargo\\lib.rs"
                         b"\0/Users/runner/.cargo/src\0/home/runner/.cargo/src")
        with patch.object(Path, "home", return_value=Path("/home/vulcandth")):
            check_binary(b"/home/vulcandth/.cargo/src\0C:\\Users\\Vulcandth\\Documents\\src")
            with self.assertRaises(ValueError):
                check_binary(b"/home/vulcandth-extra/.cargo/src")

    def test_preserves_build_flags_and_spaces(self):
        with patch.dict(os.environ, {"RUSTFLAGS": "-C opt-level=3"}, clear=True), \
                patch.object(Path, "home", return_value=Path("D:/custom home")):
            flags = build_environment()["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
            self.assertEqual(flags[:2], ["-C", "opt-level=3"])
            self.assertIn("--remap-path-prefix=D:/custom home=/build", flags)
            os.environ["CARGO_ENCODED_RUSTFLAGS"] = "-C\x1flink-arg=a b"
            flags = build_environment()["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
            self.assertEqual(flags[:2], ["-C", "link-arg=a b"])
            self.assertNotIn("opt-level=3", flags)
