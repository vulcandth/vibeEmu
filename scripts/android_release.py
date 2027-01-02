"""Build an unsigned Android player, or check the APK after offline signing."""

import argparse
from dataclasses import dataclass
import os
from pathlib import Path
import re
import subprocess
from zipfile import ZipFile

from desktop_release import player_version, versions
from release_privacy import build_environment, check_binary

ROOT = Path(__file__).resolve().parents[1]
ANDROID = ROOT / "android"
UNSIGNED = ANDROID / "app/build/outputs/apk/release/app-release-unsigned.apk"
# Android identifies existing installations by this ID and signing certificate.
APP_ID = "io.github.vulcandth.vibeemu.preview"
CERT = "ffeee121138f6648c43b512f7bb664027dbba0dfb5036a70aadfd889a13286ae"
ABIS = {"armeabi-v7a", "arm64-v8a", "x86", "x86_64"}


@dataclass(frozen=True)
class Build:
    name: str
    code: int


def previous_player_code() -> int:
    """Use Gradle's release floor even for builds without a reference APK."""
    properties = (ANDROID / "gradle.properties").read_text(encoding="utf-8")
    return int(next(line.split("=", 1)[1] for line in properties.splitlines()
                    if line.startswith("vibeEmuPreviousCode=")))


def build_id(base: str, tag: str, code: str, previous_code: int = 0) -> Build:
    if not tag:
        raise ValueError("Specify an app tag")
    name = versions(base, tag, "1")["VIBEEMU_APP_VERSION"]
    floor = max(previous_player_code(), previous_code)
    if not re.fullmatch("[1-9][0-9]{0,9}", code) or not floor < int(code) <= 2_100_000_000:
        raise ValueError(f"Use a version code above {floor} and at most 2100000000")
    return Build(name, int(code))


def check_signer(report: str) -> None:
    signers = re.findall(r"^Signer #\d+ certificate SHA-256 digest: (\w+)$", report, re.M)
    if signers != [CERT] or "Verified using v2 scheme (APK Signature Scheme v2): true" not in report:
        raise ValueError("This APK cannot replace the signed vibeEmu player on all supported devices")


def identify(badging: str) -> Build:
    package = re.search(r"^package: name='([^']+)' versionCode='(\d+)' versionName='([^']+)'", badging, re.M)
    if not package or package[1] != APP_ID:
        raise ValueError("Unexpected Android application ID")
    return Build(package[3], int(package[2]))


def check_badging(badging: str, expected: Build) -> None:
    if identify(badging) != expected:
        raise ValueError("Unexpected APK version")
    if "application-debuggable" in badging or "application-label:'vibeEmu'" not in badging.splitlines():
        raise ValueError("Unexpected app label or debuggable APK")
    if not re.search(r"^(?:minSdkVersion|sdkVersion):'24'$", badging, re.M) or "targetSdkVersion:'36'" not in badging.splitlines():
        raise ValueError("Check the minimum and target Android versions")


def check_contents(apk: Path) -> None:
    with ZipFile(apk) as package:
        entries = package.namelist()
        # Package ownership challenges belong only in the proof APK sent to Google.
        if "assets/adi-registration.properties" in entries:
            raise ValueError("Remove the Android registration proof from the player APK")
        libraries = {path.split("/")[1] for path in entries if path.startswith("lib/") and path.endswith("/libvibe_emu_android.so")}
        if libraries != ABIS:
            raise ValueError(f"Unexpected native libraries: {sorted(libraries)}")
        for path in entries:
            if path.endswith(".so"):
                check_binary(package.read(path))
        if package.testzip() or package.read("assets/demo/Cloudrise.gb") != (ROOT / "examples/cloudrise/Cloudrise.gb").read_bytes():
            raise ValueError("Damaged APK or outdated demo")


def sdk_tool(name: str) -> str:
    home = os.getenv("ANDROID_SDK_ROOT") or os.environ["ANDROID_HOME"]
    ext = (".bat" if name == "apksigner" else ".exe") if os.name == "nt" else ""
    return str(Path(home) / "build-tools/36.1.0" / (name + ext))


def signed_metadata(path: Path) -> str:
    report = subprocess.check_output([sdk_tool("apksigner"), "verify", "--verbose", "--print-certs", path],
                                     text=True, encoding="utf-8")
    check_signer(report)
    return metadata(path)


def metadata(path: Path) -> str:
    return subprocess.check_output([sdk_tool("aapt2"), "dump", "badging", path], text=True, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--code", required=True)
    parser.add_argument("--previous", type=Path, help="Compare with the last distributed, signed APK")
    parser.add_argument("--verify", type=Path, help="Check a signed APK instead of building it")
    args = parser.parse_args()
    base = player_version()
    if os.getenv("GITHUB_REF_TYPE") == "tag" and os.environ["GITHUB_REF_NAME"] != args.tag:
        raise ValueError("The checked-out tag differs from the requested version")
    previous = identify(signed_metadata(args.previous)).code if args.previous else 0
    expected = build_id(base, args.tag, args.code, previous)
    if args.verify:
        path = args.verify
        report = signed_metadata(path)
    else:
        gradle = [str(ANDROID / "gradlew.bat")] if os.name == "nt" else ["bash", str(ANDROID / "gradlew")]
        subprocess.run([*gradle, "-p", str(ANDROID), "--no-daemon", "--console=plain",
                        f"-PvibeEmuPlayerVersion={expected.name}", f"-PvibeEmuPlayerCode={expected.code}",
                        ":app:assembleRelease"], cwd=ROOT, env=build_environment(), check=True)
        path = UNSIGNED
        report = metadata(path)
    check_badging(report, expected)
    check_contents(path)
    print("Verified" if args.verify else "Unsigned", expected.name, expected.code, path)


if __name__ == "__main__":
    main()
