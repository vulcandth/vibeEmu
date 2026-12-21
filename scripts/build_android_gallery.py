#!/usr/bin/env python3
"""Capture the real Android player on a disposable Android Studio virtual device."""

import argparse
import html
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
APP = "com.example.vibeemua"
APK = ROOT / "android/app/build/outputs/apk"
SCENES = {
    "play": ("android-play", "Portrait controls under the LCD"),
    "wide": ("android-wide", "Landscape play with room for both thumbs"),
    "held": ("android-held", "Holding a diagonal and A + B together"),
    "sgb": ("android-sgb", "Super Game Boy border and palettes"),
    "controls": ("android-controls", "Touch layout editor"),
    "palette": ("android-palette", "Editing four shades with a live Cloudrise preview"),
    "hardware": ("android-hardware", "Hardware revisions and startup images"),
    "library": ("android-library", "First launch and the included demo"),
    "recent": ("android-recent", "Most recently played game"),
    "details": ("android-details", "Game files and battery saves"),
    "pause": ("save-states-android-menu", "Pause menu and quick actions"),
    "slots": ("save-states-android", "Save slots with previews"),
    "resume": ("save-states-android-resume", "Choosing a compatible state"),
    "settings": ("android-settings", "Player settings"),
    "capture": ("android-capture", "Capture, copy and share a picture"),
}


def find_adb() -> str:
    for name in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        if sdk := os.getenv(name):
            path = Path(sdk) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")
            if path.is_file():
                return str(path)
    return shutil.which("adb") or "adb"


def capture(serial: str, install: bool) -> dict[str, bytes]:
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

    # The test refuses an existing library, uses the bundled Cloudrise ROM and
    # only saves frames when the player owns the active window.
    result = run(
        "shell", "am", "instrument", "--user", "0", "--no-window-animation", "-w",
        "-e", "gallery", "true", "-e", "class", f"{APP}.PlayerJourneyTest",
        f"{APP}.test/androidx.test.runner.AndroidJUnitRunner", timeout=360,
    ).decode(errors="replace")
    print(result.strip())
    if not re.search(r"(?m)^OK \(1 test\)\s*$", result):
        raise RuntimeError("Gallery test failed. No screenshots were updated.")

    images = {}
    for key, (name, _) in SCENES.items():
        png = run("exec-out", "cat", f"/sdcard/Android/data/{APP}/files/android-{key}.png")
        if not png.startswith(b"\x89PNG\r\n\x1a\n") or not png.endswith(b"IEND\xae\x42\x60\x82"):
            raise ValueError(f"Missing or incomplete scene {key}")
        w, h = struct.unpack(">II", png[16:24])
        if min(w, h) < 320 or (key == "wide" and h >= w) or (key == "play" and w >= h):
            raise ValueError(f"Unexpected dimensions for {key} ({w} × {h})")
        images[f"{name}.png"] = png
    if len(set(images.values())) != len(SCENES):
        raise ValueError("Duplicate screenshots. Inspect the virtual device and run again.")
    return images


def gallery() -> str:
    cards = []
    for name, caption in SCENES.values():
        label = html.escape(caption)
        cards.append(
            f'<figure><a href="{name}.png"><img src="{name}.png" loading="lazy" alt="{label}">'
            f'</a><figcaption>{label}</figcaption></figure>'
        )
    return """<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>vibeEmu for Android</title>
<style>
body{background:#151e31;color:#f3f7ff;font:1rem/1.5 system-ui;margin:2rem auto;max-width:84rem;padding:0 1rem}
main{display:grid;gap:1rem;grid-template-columns:repeat(auto-fit,minmax(min(100%,21rem),1fr))}
figure{background:#0a1222;margin:0;padding:1rem;border-radius:1rem;display:grid;gap:1rem}
a{display:grid;place-items:center}img{display:block;width:100%;height:31rem;object-fit:contain}
figcaption{text-align:center}h1{color:#7ee1f3}
</style>
<h1>vibeEmu for Android</h1>
<p>Cloudrise on the Android player. Select a capture for its original pixels.</p>
<main>""" + "\n".join(cards) + "</main></html>\n"


def guide_images(images: dict[str, bytes], tablet: bool) -> dict[str, bytes]:
    """A tablet run should never overwrite all of the portrait phone examples."""
    controls = images["android-controls.png"]
    width, height = struct.unpack(">II", controls[16:24])
    if tablet != (width > height):
        raise ValueError("Start the phone in portrait for --docs or the tablet in landscape for --tablet-docs.")
    if tablet:
        return {"android-tablet-controls.png": controls, "android-tablet-palette.png": images["android-palette.png"]}
    return images


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True, help="Explicit AVD serial from adb devices")
    parser.add_argument("--install", action="store_true", help="Install the two local debug APKs first")
    guide = parser.add_mutually_exclusive_group()
    guide.add_argument("--docs", action="store_true", help="Refresh the Android guide’s phone images")
    guide.add_argument("--tablet-docs", action="store_true", help="Refresh the guide’s tablet controls and palette editors")
    parser.add_argument("--output", type=Path, help="Local gallery folder")
    args = parser.parse_args()
    images = capture(args.serial, args.install)
    guide = guide_images(images, args.tablet_docs) if args.docs or args.tablet_docs else {}
    folder = args.output or ROOT / "target" / ("android-tablet-gallery" if args.tablet_docs else "android-gallery")
    folder.mkdir(parents=True, exist_ok=True)
    for name, data in images.items():
        (folder / name).write_bytes(data)
    for name, data in guide.items():
        (ROOT / "docs/screenshots" / name).write_bytes(data)
    index = folder / "index.html"
    index.write_text(gallery(), encoding="utf-8")
    print(f"Saved {len(images)} captures and {index}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        print(error, file=sys.stderr)
        sys.exit(1)
