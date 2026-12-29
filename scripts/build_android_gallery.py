#!/usr/bin/env python3
"""Capture the real Android player on a disposable Android Studio virtual device."""

import argparse
import html
from pathlib import Path
import re
import struct
import subprocess
import sys

from android_device import APP, ROOT, virtual_device

SCENES = {
    "play": ("android-play", "Portrait controls under the LCD"),
    "wide": ("android-wide", "Landscape play with room for both thumbs"),
    "held": ("android-held", "Holding a diagonal and A + B together"),
    "sgb": ("android-sgb", "Super Game Boy border and palettes"),
    "controls": ("android-controls", "D-pad diagonal zones and touch settings"),
    "arrange": ("android-arrange", "Placing fast-forward beside the action buttons"),
    "integer-scaling": ("android-integer-scaling", "The whole-number scale after resizing the game screen"),
    "unlink": ("android-unlink", "Changing the spacing between A and B"),
    "turbo": ("android-turbo", "An optional Turbo A button and the snap grid"),
    "palette": ("android-palette", "Editing four shades with a live Cloudrise preview"),
    "hardware": ("android-hardware", "Hardware revisions and startup images"),
    "cable": ("android-cable", "Network link cable settings"),
    "cheats": ("android-cheats", "Individual codes and groups for one playthrough"),
    "cheat-new": ("android-cheat-new", "Adding a cheat to the current playthrough"),
    "cheat-editor": ("android-cheat-editor", "Review a Game Genie code before saving"),
    "achievements": ("android-achievements", "Sign in to RetroAchievements in Casual mode"),
    "achievement-list": ("android-achievement-list", "Unlocked achievements and progress in a sample set"),
    "room": ("android-room", "Four Player Adapter lobby"),
    "prints": ("android-prints", "Game Boy Printer album and favorites"),
    "print": ("android-print", "Save, copy or share a printed postcard"),
    "library": ("android-library", "First launch and the included demo"),
    "recent": ("android-recent", "Most recently played game"),
    "details": ("android-details", "Game details and file actions"),
    "in-game-save": ("android-in-game-save", "Export a battery save, restore the previous one or change the cover"),
    "restore-progress": ("android-restore-progress", "Review new playthroughs before restoring a library"),
    "pause": ("save-states-android-menu", "Pause menu and quick actions"),
    "slots": ("save-states-android", "Save slots with previews"),
    "resume": ("save-states-android-resume", "Choosing a compatible state"),
    "settings": ("android-settings", "Player settings"),
    "video": ("android-video", "CGB colors, display scaling and the four monochrome shades"),
    "audio": ("android-audio", "Audio output and fast-forward sound"),
    "capture": ("android-capture", "Capture, copy and share a picture"),
}


def capture(serial: str, install: bool) -> dict[str, bytes]:
    run = virtual_device(serial, install)
    # The test refuses an existing library, uses the bundled Cloudrise ROM and
    # only saves frames when the player owns the active window.
    scenes = (
        f"{APP}.PlayerJourneyTest",
        f"{APP}.ArrangementTest#resizingTheScreenPreservesIntegerScalingAndShowsTheEffectiveScale",
        f"{APP}.AchievementsTest#credentialsAreTemporaryAndResultsAreSearchable",
        f"{APP}.CheatTest#editCodesAndReopenGame",
        f"{APP}.ProgressUiTest#previewShowsBothCopiesAndProtectsExistingLayouts",
        f"{APP}.ProgressUiTest#changingBoxArtNeverInvokesRomOrSaveActionsAndRemovalCanBeCanceled",
    )
    result = run(
        "shell", "am", "instrument", "--user", "0", "--no-window-animation", "-w",
        "-e", "gallery", "true", "-e", "class", ",".join(scenes),
        f"{APP}.test/androidx.test.runner.AndroidJUnitRunner",
        # A snapshot waits for window focus, then copies and compresses the display.
        # Allow the gallery to grow without changing individual UI wait limits.
        timeout=180 + 30 * len(SCENES),
    ).decode(errors="replace")
    print(result.strip())
    if not re.search(rf"(?m)^OK \({len(scenes)} tests\)\s*$", result):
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
<p>The Android player with the demo ROM and a sample achievement set. Select a capture for its original pixels.</p>
<main>""" + "\n".join(cards) + "</main></html>\n"


def guide_images(images: dict[str, bytes], tablet: bool) -> dict[str, bytes]:
    """A tablet run should never overwrite all of the portrait phone examples."""
    controls = images["android-controls.png"]
    width, height = struct.unpack(">II", controls[16:24])
    if tablet != (width > height):
        raise ValueError("Start the phone in portrait for --docs or the tablet in landscape for --tablet-docs.")
    if tablet:
        return {
            f"android-tablet-{name}.png": images[f"android-{name}.png"]
            for name in ("controls", "arrange", "palette")
        }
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
