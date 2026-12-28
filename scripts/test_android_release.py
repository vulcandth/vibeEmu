from dataclasses import replace
import unittest

from android_release import APP_ID, CERT, Build, build_id, check_badging, check_signer, identify


class AndroidRelease(unittest.TestCase):
    def test_package_upgrade_and_stable_order(self):
        old = identify(f"package: name='{APP_ID}' versionCode='5' versionName='0.0.1-preview.5'")
        preview = build_id("0.0.1", "app-v0.0.1-preview.6", "6", old.code)
        self.assertEqual(preview, Build("0.0.1-preview.6", 6))
        stable = build_id("0.0.1", "app-v0.0.1", "7", preview.code)
        self.assertEqual(stable, Build("0.0.1", 7))
        for tag, code in [("", "7"), ("core-v0.0.1", "7"), ("app-v0.0.2", "7"),
                          ("app-v0.0.1", "6"), ("app-v0.0.1", "4"), ("app-v0.0.1", "2100000001"),
                          ("app-v0.0.1", "07"), ("app-v0.0.1", "7\n")]:
            with self.subTest(tag=tag, code=code), self.assertRaises(ValueError):
                build_id("0.0.1", tag, code, preview.code)

    def test_ignores_neither_debug_identity_nor_sdk_drift(self):
        build = Build("0.0.1-preview.6", 6)
        metadata = (f"package: name='{APP_ID}' versionCode='6' versionName='{build.name}'\n"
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
