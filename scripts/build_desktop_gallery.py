"""Pack the desktop tour as one offline HTML file using the latest UI captures."""

from __future__ import annotations

import argparse
import base64
import json
import os
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEMPLATE = Path(__file__).with_name("desktop_gallery.html")

# Only include named captures from the synthetic ROM. Extra screenshots in
# the user's output directory must never make it into a shareable file.
TOUR = {
    "Play": [
        (
            "play", "Game Boy Color",
            "At 2×, the game occupies 320 × 288 pixels. The screenshots use the included demo ROM.",
        ),
        (
            "play-dmg", "Original Game Boy",
            "The same ROM also runs in four shades. Choose the original Game Boy in "
            "System & Boot, then reload the game.",
        ),
        (
            "play-cgb-lcd", "Game Boy Color LCD",
            "In Video & Colors, select Game Boy Color LCD to approximate the original display.",
        ),
        (
            "play-cgb-palette", "Game Boy Color in four shades",
            "Select DMG palette to map a color game to the four monochrome shades by brightness.",
        ),
        (
            "play-sgb", "Super Game Boy",
            "Compatible cartridges supply their own borders and can assign colors to regions of the picture.",
        ),
        (
            "play-sgb-color", "Color with a Super Game Boy border",
            "Choose CGB + initial SGB border in System & Boot. Keep the seaside "
            "frame and play with the full Game Boy Color picture.",
        ),
        (
            "picture-only", "Picture only",
            "Choose Picture only to hide both bars. At 1× the game occupies exactly 160 × "
            "144 pixels. Right-click the picture to restore the menus.",
        ),
        (
            "play-6x", "Window scale at 6×",
            "View → Window scale expands each Game Boy pixel to a 6 × 6 square. "
            "Use Actual size to inspect the 960 × 864 picture.",
        ),
        (
            "speed-menu", "Speed menu",
            "Pick a speed while the game stays in view. The submenu opens beside its "
            "parent so every command stays reachable.",
        ),
        (
            "game-menu", "Game menu",
            "Open the menu with Escape in windowed Play to pause, capture a screenshot or switch to Develop.",
        ),
        (
            "welcome", "First launch",
            "Drop a Game Boy or Game Boy Color ROM onto the window, or choose Open ROM to "
            "browse.",
        ),
        (
            "save-states", "Save states",
            "Check the date and system for each slot. Undo load restores the previous machine and cartridge memory.",
        ),
        (
            "save-error-compact", "Saving failed",
            "If the in-game save cannot be written on close, retry, save a copy elsewhere or cancel.",
        ),
        (
            "cheats", "Cheats",
            "Switch codes on or off individually or suspend the whole list for this ROM.",
        ),
        (
            "cheat-editor", "Add a cheat",
            "Check the address and value before saving a Game Genie or GameShark code.",
        ),
        (
            "achievements", "RetroAchievements",
            "Browse badges and filter challenges by title or lock status. This example uses a local sample set.",
        ),
        (
            "achievement-unlock", "Unlock notifications",
            "The badge, title and points appear in the status bar for four seconds.",
        ),
        (
            "print-gallery", "Game Boy Printer",
            "Print from a compatible game. Mark favorites in the gallery, copy a picture or export a PNG.",
        ),
    ],
    "Debug": [
        (
            "develop", "Develop workspace",
            "Arrange code, registers, the game and memory together. Drag a tab to split "
            "the view or double-click it to focus on a single tool.",
        ),
        (
            "develop-running", "Inspect during play",
            "The listing stays still while the registers and memory update. "
            "Press F9 to pause, or Command+P on Mac.",
        ),
        (
            "game-preview", "Floating game",
            "Right-click Game Preview and choose Open in Separate Window. "
            "After a breakpoint, click the picture to continue. "
            "After a manual pause, click Paused.",
        ),
        (
            "debugger", "Detached debugger",
            "Keep the player at its usual size. While paused, double-click a stack "
            "value to open that address in Disassembly.",
        ),
        (
            "debugger-columns", "Disassembly columns",
            "Hide the address or instruction bytes to give the assembly more room. "
            "Hover over a paused line to see the hidden details.",
        ),
        (
            "symbol-suggestions", "RGBDS symbols",
            "Type part of a label in an address field. Check the bank and address "
            "beside each match. Click a name or press Tab to complete it.",
        ),
        (
            "condition", "Breakpoint condition",
            "At $0224 this expression checks line 123 and the two low bits of A. It stops "
            "before the instruction changes the scroll register.",
        ),
        (
            "condition-syntax", "Condition syntax",
            "The title includes the RGBDS symbol at the breakpoint. "
            "The reference lists the operators, number formats and available registers.",
        ),
        (
            "watchpoints", "Watchpoints",
            "Stop when the program writes $01 to SCX. Give the rule a name so you can "
            "recognize it when the debugger pauses.",
        ),
        (
            "exceptions", "Exceptions",
            "Choose the hardware events that deserve a closer look. For a marker in your "
            "own source, enable the LD B,B check and insert that instruction.",
        ),
    ],
    "Event Viewer": [
        (
            "event-viewer", "A frame of LCD activity",
            "The background shows the four LCD phases. Match the markers to the "
            "colors beside each source and event.",
        ),
        (
            "event-light", "Light theme",
            "The same frame with a light background. The markers keep their colors.",
        ),
        (
            "event-scroll", "Register writes",
            "The selected write to SCX changes the horizontal scroll from $FD to $01. "
            "Double-click it to visit the responsible instruction in ScrollLayer.wait.",
        ),
        (
            "event-interval", "Between two writes",
            "Set the starting point on line 123 and move down to line 125. The two scroll "
            "writes are exactly 912 display dots apart.",
        ),
        (
            "event-break", "When a rule fires",
            "The bus write occurs at dot 374. The debugger stops four dots later, after "
            "the instruction finishes. The white ring marks the stop.",
        ),
        (
            "event-compact", "Compact chart",
            "In a 320 × 240 tool window, switch between the chart and the event list. "
            "Sources narrows the view to the registers you care about.",
        ),
    ],
    "Profiler": [
        (
            "profiler", "A frame in detail",
            "One complete frame lasts 70,224 display dots. Separate the work each routine "
            "does itself from the time spent in the functions it calls.",
        ),
        (
            "routine", "Inside Ripple",
            "Each of the 25 calls that shape the water takes 80 dots, including the "
            "return instruction. The listing shows where the time goes.",
        ),
        (
            "call-tree", "Call tree",
            "Expand Flight to see how much time it spends steering the balloon and animating the gulls.",
        ),
        (
            "timing", "Timing an interval",
            "The timing table covers 27 trips from Scanline to ScrollLayer.done. The "
            "shortest takes 344 dots and the longest takes 388.",
        ),
        (
            "profiler-compact", "Compact profiler",
            "Check hot routines beside the game. Open Options to adjust recording or "
            "export a CSV.",
        ),
    ],
    "Sound and video": [
        (
            "sound", "Sound channels",
            "Inspect the two pulse channels, wave and noise on the same time scale.",
        ),
        (
            "sound-frozen", "Solo and freeze",
            "Solo Pulse 1 to hear the melody alone. Click a trace to freeze all four "
            "waveforms and compare their levels at the same instant.",
        ),
        (
            "sound-compact", "Compact sound",
            "All four channels fit in a small, detached tool. Follow a channel’s register "
            "writes into the Event Viewer from its context menu.",
        ),
        (
            "video-map", "Background tiles",
            "Select a tile on the coast to identify the map entry, tile data and palette "
            "that draw it.",
        ),
        (
            "video-tiles", "Tiles",
            "Follow the selected lighthouse tile into VRAM and jump back to its reference on the map.",
        ),
        (
            "video-sprites", "Sprite memory",
            "Select a sprite in the grid to locate it on the screen. Inspect its tile, "
            "position and attributes.",
        ),
        (
            "video-palettes", "Palettes",
            "Inspect background and sprite colors and copy their hex or RGB555 values.",
        ),
    ],
    "Settings and help": [
        (
            "settings", "Preferences",
            "Search for a setting or browse by category. This is the light theme.",
        ),
        (
            "video-settings", "Video & Colors",
            "Choose pixel sampling, a screen effect and a color mode independently.",
        ),
        (
            "audio-settings", "Audio",
            "Keep the pitch during fast-forward, raise it with the game speed or mute the sound.",
        ),
        (
            "controls", "Keyboard",
            "Open Controls from Emulation on Windows or Linux, or from vibeEmu on Mac. "
            "Select an action to change its key. Escape cancels.",
        ),
        (
            "controller", "Controller",
            "The left stick points up and the bottom face button is held. "
            "Each action accepts a primary and an alternate input.",
        ),
        (
            "system-boot", "System and startup",
            "Choose the hardware and set the startup behavior for empty slots. "
            "A file chosen for one model takes priority over the default.",
        ),
        (
            "link-cable", "Network link cable",
            "Link two games over a trusted network. Listen on one device, then enter its "
            "address and port on the other. Either player can use Android or desktop.",
        ),
        (
            "four-player", "Four Player Adapter",
            "Host a room or join another player on the same network. The lobby shows "
            "which games have answered the adapter and who has paused.",
        ),
        (
            "mobile-adapter", "Mobile Adapter GB",
            "Select Mobile Adapter in Peripherals to set the device color, DNS servers, "
            "peer-to-peer port and optional relay. Choose Apply and reconnect after editing.",
        ),
        (
            "updates", "Check for updates",
            "Choose whether to include preview builds. View release opens the download "
            "page in your browser. This example shows a development build.",
        ),
        (
            "help", "Offline guide",
            "Press F1 on Windows and Linux or Command+Shift+/ on Mac to open the guide.",
        ),
        (
            "help-search", "Search the guide",
            "Find searches all topics. A search for 64 dots leads to the difference "
            "between timing a routine up to its return and including that instruction.",
        ),
        (
            "license-search", "License reader",
            "Third-party notices ship inside the application. Search for a package and "
            "jump directly to its license text.",
        ),
        (
            "about", "About vibeEmu",
            "The author’s note explains how vibeEmu was made and invites players to try "
            "SameBoy and BGB, two emulators that inspired the project.",
        ),
    ],
}


def png(path: Path) -> tuple[int, int, str]:
    data = path.read_bytes()
    if not data.startswith(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") or len(data) < 24:
        raise ValueError(f"Expected a PNG screenshot at {path}")
    width, height = struct.unpack_from(">II", data, 16)
    return width, height, "data:image/png;base64," + base64.b64encode(data).decode("ascii")


def render(directory: Path) -> str:
    groups = []
    for section, views in TOUR.items():
        entries = [
            (slug, title, description, *png(directory / f"{slug}.png"))
            for slug, title, description in views
        ]
        groups.append((section, entries))

    # No host paths, timestamps, external requests or JavaScript dependencies.
    _, _, logo = png(ROOT / "gfx/vibeEmu_logo_no_text_407px.png")
    data = json.dumps(groups, ensure_ascii=False, separators=(",", ":"))
    template = TEMPLATE.read_text(encoding="utf-8")
    return template.replace("__LOGO__", logo).replace("__DATA__", data.replace("<", r"\u003c"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--screenshots", type=Path,
        default=Path(os.environ.get("VIBE_UI_SCREENSHOTS") or ROOT / "target/ui-screenshots"),
        help="directory produced by visual_tests::screenshots",
    )
    parser.add_argument("--output", type=Path, help="default: vibeEmu-gallery.html beside the PNGs")
    args = parser.parse_args()
    output = args.output or args.screenshots / "vibeEmu-gallery.html"
    try:
        contents = render(args.screenshots)
        output.write_text(contents, encoding="utf-8", newline="\n")
    except (OSError, ValueError) as error:
        parser.exit(1, f"Could not build the desktop gallery. {error}\n")
    print(f"Wrote {sum(map(len, TOUR.values()))} screenshots to {output}")


if __name__ == "__main__":
    main()
