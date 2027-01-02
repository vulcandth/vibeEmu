import contextlib
import io
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from build_libretro import CRATE, ROOT, package


class RetroArchRelease(unittest.TestCase):
    def test_one_core_with_matching_info_demo_and_notices(self):
        for filename, expected, android in (
            ("vibeemu_libretro.dll", "vibeemu_libretro.dll", False),
            ("libvibeemu_libretro.dylib", "vibeemu_libretro.dylib", False),
            ("libvibeemu_libretro.so", "vibeemu_libretro.so", False),
            ("libvibeemu_libretro.so", "vibeemu_libretro_android.so", True),
        ):
            with self.subTest(filename=filename, android=android), TemporaryDirectory() as tmp:
                folder = Path(tmp)
                library = folder / filename
                library.write_bytes(b"library")
                (folder / "Cloudrise.sav").write_bytes(b"private")
                archive = folder / "output" / "core.zip"
                with contextlib.redirect_stdout(io.StringIO()):
                    package(library, archive, android=android)
                with ZipFile(archive) as dist:
                    info = "vibeemu_libretro.info"
                    self.assertCountEqual(dist.namelist(), [
                        expected, info, "Cloudrise.gb", "LICENSE", "README.md", "THIRD_PARTY_LICENSES.md",
                    ])
                    self.assertEqual(dist.read(expected), library.read_bytes())
                    self.assertEqual(dist.read(info), (CRATE / info).read_bytes())
                    self.assertEqual(dist.read("Cloudrise.gb"), (ROOT / "examples/cloudrise/Cloudrise.gb").read_bytes())
                    self.assertEqual(dist.read("THIRD_PARTY_LICENSES.md"), (CRATE / "THIRD_PARTY_LICENSES.md").read_bytes())

    def test_missing_or_misnamed_android_library(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "core.zip"
            for filename, content in (("bad.dll", b"library"), ("empty.so", b"")):
                library = Path(tmp) / filename
                library.write_bytes(content)
                with self.assertRaises(ValueError):
                    package(library, out, android=True)
                self.assertFalse(out.exists())

    def test_private_build_path_blocks_archive_creation(self):
        with TemporaryDirectory() as tmp:
            library = Path(tmp) / "vibeemu_libretro.dll"
            library.write_bytes(b"C:/Users/Example/.cargo/registry")
            archive = Path(tmp) / "core.zip"
            with self.assertRaises(ValueError):
                package(library, archive)
            self.assertFalse(archive.exists())


if __name__ == "__main__":
    unittest.main()
