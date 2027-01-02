from dataclasses import replace
from io import BytesIO
import unittest
from zipfile import ZipFile

from android_release import (ABIS, APP_ID, CERT, Build, build_id, check_badging, check_contents, check_signer,
                             identify, previous_player_code)


class AndroidRelease(unittest.TestCase):
    def test_registration_proof_cannot_ship_in_player(self):
        apk = BytesIO()
        with ZipFile(apk, "w") as package:
            package.writestr("assets/adi-registration.properties", b"test proof")
        with self.assertRaisesRegex(ValueError, "registration proof"):
            check_contents(apk)

    def test_checks_every_native_library_even_for_a_single_affected_abi(self):
        apk = BytesIO()
        with ZipFile(apk, "w") as package:
            for abi in sorted(ABIS):
                package.writestr(f"lib/{abi}/libvibe_emu_android.so", b"library")
            package.writestr("lib/arm64-v8a/libother.so", b"C:/Users/Example/.cargo/registry")
        with self.assertRaisesRegex(ValueError, "build path"):
            check_contents(apk)

    def test_package_upgrade_and_stable_order(self):
        preview = identify(f"package: name='{APP_ID}' versionCode='9' versionName='0.0.1-preview.6'")
        floor = previous_player_code()
        self.assertGreaterEqual(floor, preview.code)
        # A stale --previous APK must not weaken the release floor.
        for old in (0, 5, preview.code):
            with self.subTest(old=old), self.assertRaises(ValueError):
                build_id("1.0.0", "app-v1.0.0", str(floor), old)
        newer = build_id("1.0.0", "app-v1.0.0-preview.1", str(floor + 1))
        self.assertEqual(newer, Build("1.0.0-preview.1", floor + 1))
        valid = str(newer.code + 1)
        stable = build_id("1.0.0", "app-v1.0.0", valid, newer.code)
        self.assertEqual(stable, Build("1.0.0", newer.code + 1))
        for tag, code in [("", valid), ("core-v1.0.0", valid), ("app-v1.0.1", valid),
                          ("app-v1.0.0", str(newer.code)), ("app-v1.0.0", "2100000001"),
                          ("app-v1.0.0", "0" + valid), ("app-v1.0.0", valid + "\n")]:
            with self.subTest(tag=tag, code=code), self.assertRaises(ValueError):
                build_id("1.0.0", tag, code, newer.code)

    def test_ignores_neither_debug_identity_nor_sdk_drift(self):
        build = Build("1.0.0", 10)
        metadata = (f"package: name='{APP_ID}' versionCode='10' versionName='{build.name}'\n"
                    "minSdkVersion:'24'\ntargetSdkVersion:'36'\napplication-label:'vibeEmu'\n")
        check_badging(metadata, build)
        check_badging(metadata.replace("minSdkVersion", "sdkVersion"), build)
        for wrong in (metadata.replace(APP_ID, "com.example.vibeemua"),
                      metadata.replace("24", "26"), metadata.replace("36", "35"),
                      metadata + "application-debuggable\n", metadata.replace("vibeEmu", "vibeEmu Preview")):
            with self.assertRaises(ValueError):
                check_badging(wrong, build)
        with self.assertRaises(ValueError):
            check_badging(metadata, replace(build, code=7))

    def test_rejects_unrelated_multiple_or_incompatible_signers(self):
        signer = f"Signer #1 certificate SHA-256 digest: {CERT}\n"
        report = "Verified using v2 scheme (APK Signature Scheme v2): true\n" + signer
        check_signer(report)
        for wrong in (report + signer.replace("#1", "#2"), report.replace(CERT, "00"),
                      report.replace("true", "false"), ""):
            with self.assertRaises(ValueError):
                check_signer(wrong)
