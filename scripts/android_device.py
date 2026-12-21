"""ADB commands restricted to an explicitly selected Android Studio virtual device."""

from collections.abc import Callable
import os
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]
APP = "com.example.vibeemua"
APK = ROOT / "android/app/build/outputs/apk"


def find_adb() -> str:
    for name in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        if sdk := os.getenv(name):
            path = Path(sdk) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")
            if path.is_file():
                return str(path)
    return shutil.which("adb") or "adb"


def virtual_device(serial: str, install: bool = False) -> Callable[..., bytes]:
    if not re.fullmatch(r"emulator-[0-9]+", serial):
        raise ValueError("Choose a disposable Android Studio AVD by serial, e.g. emulator-5554.")
    adb = find_adb()

    def run(*args: str, timeout: int = 60) -> bytes:
        return subprocess.run(
            [adb, "-s", serial, *args], check=True, stdout=subprocess.PIPE, timeout=timeout
        ).stdout

    def prop(key: str) -> bytes:
        return run("shell", "getprop", key).strip()

    if prop("ro.kernel.qemu") != b"1" and prop("ro.boot.qemu") != b"1":
        raise ValueError("The selected device is not a virtual device.")
    if prop("sys.boot_completed") != b"1":
        raise ValueError("Wait for the virtual device to finish starting.")
    if install:
        packages = [APK / "debug/app-debug.apk", APK / "androidTest/debug/app-debug-androidTest.apk"]
        if not all(package.is_file() for package in packages):
            raise FileNotFoundError("Build :app:assembleDebug and :app:assembleDebugAndroidTest first.")
        for package in packages:
            run("install", "-r", "-t", str(package), timeout=120)

    return run
