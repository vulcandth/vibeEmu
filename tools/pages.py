"""Handwritten pages. The guides and the author's note come straight from main."""

from html import escape

REPO = "https://github.com/vulcandth/vibeEmu"
WEB = "https://vulcandth.github.io/vibeEmu/"
DISCORD = "https://discord.gg/nPUXg3PdcX"
BUILD = REPO + "/blob/main/BUILD.md"
APP_VERSION = "1.0.0"
APP_TAG = "app-v" + APP_VERSION
RELEASE = REPO + "/releases/tag/" + APP_TAG
ARTIFACTS = REPO + "/releases/download/" + APP_TAG + "/"
PACKAGES = (
    ("macOS", (("Disk image", "vibeEmu.dmg"), ("App ZIP", "vibeEmu.app.zip")),
     'Intel and Apple silicon. No Developer ID or notarization. '
     '<a href="https://support.apple.com/en-us/102445">macOS may block the app.</a>'),
    ("Windows", (("x64 Setup", "vibeEmu-windows-x86_64-pc-windows-msvc-setup.exe"),
                 ("x64 ZIP", "vibeEmu-windows-x86_64-pc-windows-msvc.zip"),
                 ("ARM64 Setup", "vibeEmu-windows-aarch64-pc-windows-msvc-setup.exe"),
                 ("ARM64 ZIP", "vibeEmu-windows-aarch64-pc-windows-msvc.zip")),
     'Run Setup or extract the portable ZIP. SmartScreen may warn you about the unsigned files.'),
    ("Linux", (("x64 DEB", "vibeEmu-linux-x86_64-unknown-linux-gnu.deb"),
               ("x64 tar.gz", "vibeEmu-linux-x86_64-unknown-linux-gnu.tar.gz"),
               ("ARM64 DEB", "vibeEmu-linux-aarch64-unknown-linux-gnu.deb"),
               ("ARM64 tar.gz", "vibeEmu-linux-aarch64-unknown-linux-gnu.tar.gz")),
     'Built for Ubuntu 24.04. Install the DEB or extract the portable archive.'),
    ("Android", (("APK", "vibeEmu-android.apk"),),
     'Android 7.0 or later. Install over the existing app. '
     '<a href="../android/#updates">Uninstalling deletes your saves.</a>'),
)
CORES = (
    ("macOS", (("Apple silicon and Intel", "vibeEmu-libretro-macos-universal.zip"),), ''),
    ("Windows", (("x64", "vibeEmu-libretro-windows-x86_64-pc-windows-msvc.zip"),
                 ("ARM64", "vibeEmu-libretro-windows-aarch64-pc-windows-msvc.zip")), ''),
    ("Linux", (("x64", "vibeEmu-libretro-linux-x86_64-unknown-linux-gnu.zip"),
               ("ARM64", "vibeEmu-libretro-linux-aarch64-unknown-linux-gnu.zip")), ''),
    ("Android", (("ARM64", "vibeEmu-libretro-android-arm64-v8a.zip"),), ''),
)
COMMAND = "cargo run --release -p vibe-emu-ui"

# Hardware illustrations live with the site. Keep app captures byte-for-byte
# identical to the checked-in PNGs from the source tree.
HARDWARE = {
    "mobile-system": ("assets/mobile-system-gb.webp", 1920, 1790),
    "adapter-colors": ("assets/adapter-colors.svg", 864, 478),
}
PHOTO_CREDIT = '<a href="https://commons.wikimedia.org/wiki/File:Pokemon_Crystal_Mobile_System_GB.webp">Photo by Luckless Heaven Arcade</a> · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>'
REON = "https://github.com/REONTeam"


def hardware_credit():
    return f'Adapter emulation by the <a href="{REON}">REON Team</a>.'


# Paired galleries switch to individual frames and captions on narrow screens.
# Minimum space includes the gap and the margins on each side.
PAIRS = {"Play": 684, "Android": 510}
TOUR = {
    "Play": [
        ("play", "Game Boy Color", "Cloudrise running in color"),
        ("play-dmg", "Game Boy", "Cloudrise on the original Game Boy"),
        ("play-sgb", "Super Game Boy", "The demo ROM’s Super Game Boy palettes and border"),
        ("play-sgb-color", "Color with border", "Game Boy Color mode with the cartridge’s Super Game Boy border"),
        ("speed-menu", "Speed", "Choosing the playback speed during Cloudrise"),
        ("game-menu", "Game menu", "Pause, save and screenshot controls over the game"),
    ],
    "Debugger": [
        ("develop", "Develop", "Cloudrise paused in Flight with registers, memory and the game preview"),
        ("develop-running", "Running", "Live registers beside the frozen instruction listing"),
        ("debugger-columns", "Columns", "A compact instruction listing with optional columns hidden"),
        ("symbol-suggestions", "Symbols", "The label DrawBalloon and its local labels beside their bank and address"),
        ("condition", "Conditions", "A breakpoint checking the current scanline and register A"),
        ("condition-syntax", "Syntax", "Condition editor at an RGBDS symbol with its syntax reference open"),
        ("watchpoints", "Watchpoints", "Read and write watchpoints in Cloudrise"),
        ("exceptions", "Exceptions", "Stops for CPU, memory, sprite and display events"),
    ],
    "Event Viewer": [
        ("event-scroll", "Scroll write", "A scroll write selected on the Event Viewer timeline"),
        ("event-interval", "Interval", "The time between two changes to the horizontal scroll register"),
        ("event-break", "Break", "The watchpoint stop four dots after the scroll write"),
    ],
    "Profiler": [
        ("profiler", "Routines", "Cloudrise routines ranked by time in the Profiler"),
        ("routine", "Instructions", "The individual instructions in Ripple"),
        ("call-tree", "Call tree", "The Flight and Scanline routines and the functions they call"),
        ("timing", "Timing", "Timing an interval from Scanline to ScrollLayer.done"),
    ],
    "Video": [
        ("video-map", "BG map", "The lighthouse selected on the background map grid"),
        ("video-tiles", "Tiles", "Tile $B9 in the VRAM grid and its reference at $9911"),
        ("video-sprites", "OAM", "Sprite 17 and its position on the screen"),
        ("video-palettes", "Palettes", "Cloudrise background and sprite colors with their RGB555 values"),
    ],
    "Sound": [
        ("sound", "Live channels", "The four sound channels while Cloudrise plays"),
        ("sound-frozen", "Solo and freeze", "A single channel in the frozen Sound Viewer"),
        ("sound-compact", "Compact view", "The Sound Viewer in a small window"),
    ],
    "Save states": [
        ("save-states", "Desktop", "Desktop save state slots"),
        ("save-states-android-menu", "Android menu", "Quick actions in the Android pause menu"),
        ("android-details", "Resume", "Game details with Resume, Start from title screen and Load save state"),
        ("save-states-android-resume", "Load a state", "Choosing a Quick save by its picture and time on Android"),
        ("android-in-game-save", "Save files", "Export, import and restore an in-game save in Game details"),
        ("android-restore-progress", "Restore", "Playthroughs and touch settings selected for restore on Android"),
    ],
    "Achievements": [
        ("achievements", "Desktop", "A sample set with unlocked achievements and progress counters"),
        ("achievement-unlock", "Unlock", "A badge, title and points in the status bar below the game"),
        ("android-achievement-list", "Android", "A sample achievement set with search and status filters"),
        ("android-achievements", "Sign in", "The RetroAchievements sign-in form with Remember me off"),
    ],
    "Printer": [
        ("print-gallery", "Desktop", "Favorite postcards and PNG export in the print gallery"),
        ("android-prints", "Android", "The Android print gallery with one postcard marked as a favorite"),
        ("android-print", "Share", "Full-size Game Boy Printer picture with Save image, Copy and Share controls"),
    ],
    "Mobile Adapter": [
        ("mobile-system", "Hardware", "A red Mobile Adapter GB connects a white flip phone to a Game Boy Color"),
        ("adapter-colors", "Cable colors", "Three illustrated models. Blue for PDC, red for DDI Pocket and yellow for cdmaOne."),
        ("mobile-adapter", "Peripherals", "Mobile Adapter settings including device color, DNS servers and relay"),
    ],
    "Android": [
        ("android-play", "Portrait", "Cloudrise above the direction pad and face buttons on Android"),
        ("android-held", "Multitouch", "Up, right, A and B pressed together in Cloudrise"),
        ("android-controls", "D-pad", "The highlighted corners show where a diagonal press begins"),
        ("android-arrange", "Layout", "Fast-forward below the action buttons in the layout editor"),
        ("android-unlink", "Move A", "A selected independently above B in the layout editor"),
        ("android-turbo", "Turbo A", "A second A button with turbo beside B and the snap grid visible"),
        ("android-palette", "Colors", "Previewing four sunset shades on the lighthouse and balloon in Cloudrise"),
        ("android-hardware", "Hardware", "Game Boy and Game Boy Color revisions and startup options"),
        ("android-library", "Library", "First launch with Add game and Play demo"),
        ("android-recent", "Last played", "A Cloudrise snapshot on the library’s most recent game"),
    ],
    "Link play": [
        ("link-cable", "Desktop", "Network link host, port and connection controls on desktop"),
        ("android-cable", "Android", "Host, port and connection controls for link play on Android"),
        ("four-player", "Four players", "A desktop guest in the Four Player Adapter lobby with two open ports"),
        ("android-room", "Join a room", "Player numbers, pause status and the Leave room button on Android"),
    ],
    "Cheats": [
        ("cheats", "Desktop", "A Game Genie code and a group of two codes in the desktop player"),
        ("cheat-editor", "Code editor", "A Game Genie code with the original byte, replacement byte and address"),
        ("android-cheats", "Android", "A timed cheat and an active pair of GameShark codes on Android"),
        ("android-cheat-editor", "Duration", "Name, switch and duration for a code on Android"),
    ],
}

# Heading, explanation and guide link for each visible set of images.
NOTES = {
    "android-play": (
        "Android player",
        "The controls sit below the picture in portrait and on either side in landscape.",
        "Android controls", "android/#play-and-pause",
    ),
    "android-held": (
        "Multitouch controls",
        "Hold a direction with one thumb and press A and B with the other. You can also use two fingers.",
        "Touch controls", "android/#play-and-pause",
    ),
    "android-play+android-held": (
        "Touch controls on Android",
        "Hold a diagonal and both action buttons together. Rotate the phone to move the controls beside the game.",
        "Play on Android", "android/#play-and-pause",
    ),
    "android-controls": (
        "D-pad diagonals",
        "Narrow the highlighted corners to reduce accidental diagonals. Choose Four-way for games that only use four directions.",
        "Customize touch controls", "android/#set-up-your-controls",
    ),
    "android-arrange": (
        "Move fast-forward",
        "Drag fast-forward down from the top of the screen. You can also move the game picture and resize the buttons.",
        "Edit the layout", "android/#edit-the-layout",
    ),
    "android-controls+android-arrange": (
        "Adjust the touch controls",
        "Narrow the D-pad’s diagonal zones in Controls. Use Settings → Layout to move fast-forward within reach of your thumb.",
        "Set up the controls", "android/#set-up-your-controls",
    ),
    "android-unlink": (
        "Position A and B",
        "Move A and B separately. Group the buttons to keep their spacing when you move them together.",
        "Edit the layout", "android/#edit-the-layout",
    ),
    "android-turbo": (
        "Add a turbo button",
        "Hold Turbo A to press A repeatedly, or set it to toggle with a tap. The regular A button still works.",
        "Add or remove buttons", "android/#add-or-remove-buttons",
    ),
    "android-unlink+android-turbo": (
        "A, B and turbo",
        "Move A and B separately and add a turbo button for repeated presses. Turn on the grid to line up the buttons.",
        "Add or remove buttons", "android/#add-or-remove-buttons",
    ),
    "android-palette": (
        "Custom colors",
        "Choose four colors for monochrome games. Preview each shade with the sliders or enter a hex value.",
        "Edit a palette", "android/#picture-sound-and-screenshots",
    ),
    "android-hardware": (
        "Hardware revisions",
        "Select a hardware revision and boot ROM. These must match when you move save states between devices.",
        "Choose hardware", "android/#hardware-and-startup",
    ),
    "android-palette+android-hardware": (
        "Palettes and hardware",
        "Palette changes appear during play. A new model or boot ROM takes effect the next time you open the game.",
        "Hardware and startup", "android/#hardware-and-startup",
    ),
    "android-library": (
        "Android game library",
        "Add a .gb or .gbc file from your phone and give it a name in the library.",
        "Open a game", "android/#your-library",
    ),
    "android-recent": (
        "Recent games",
        "Tap Resume to continue from the moment you left the game. Your manual save slots stay separate.",
        "Automatic sessions", "saves/#android-startup",
    ),
    "android-library+android-recent": (
        "Separate playthroughs",
        "Add the same ROM twice to keep separate playthroughs. Each copy has its own saves and last session.",
        "Organize your library", "android/#your-library",
    ),
    "play": (
        "Game Boy Color",
        "Open a .gb or .gbc file and play with a keyboard or controller. Whole-number scaling keeps the pixels sharp.",
        "Desktop controls", "manual/#desktop-controls",
    ),
    "play-dmg": (
        "Original Game Boy",
        "Pick four shades for monochrome games or try the palettes built into the Game Boy Color boot ROM.",
        "Choose a model", "manual/#models",
    ),
    "play-sgb": (
        "Super Game Boy",
        "Super Game Boy games can set colors for different parts of the screen and draw their own borders.",
        "Super Game Boy settings", "technical/#hardware-and-boot-roms",
    ),
    "play-sgb-color": (
        "Game Boy Color with a border",
        "For cartridges that support both systems, load the Super Game Boy border at startup and play in Game Boy Color mode.",
        "Hardware options", "technical/#hardware-and-boot-roms",
    ),
    "speed-menu": (
        "Playback speed",
        "Hold Space to fast-forward. Sound follows the game speed unless you turn on Mute during fast-forward in Audio.",
        "Speed controls", "guide/#playback-speed",
    ),
    "game-menu": (
        "Quick menu",
        "Press Escape in a window to pause, save a state or take a screenshot.",
        "Keyboard shortcuts", "guide/#default-controls",
    ),
    "develop": (
        "Desktop debugger",
        "Step through assembly with the registers, stack and memory in view. The disassembler reads labels from RGBDS .sym files.",
        "Debugger guide", "debugger/",
    ),
    "develop-running": (
        "Live registers",
        "Registers update during play. The instruction listing stays put until the next pause.",
        "Running and paused views", "debugger/#running-and-paused-views",
    ),
    "debugger-columns": (
        "Disassembly columns",
        "Hide addresses or instruction bytes. Hover over a paused instruction to see both.",
        "Customize the listing", "debugger/#running-and-paused-views",
    ),
    "symbol-suggestions": (
        "Find a label",
        "Type the first letters in any case. Check the bank and address beside each RGBDS label before you jump.",
        "Find a symbol", "manual/#addresses-and-symbols",
    ),
    "condition": (
        "Conditional breakpoints",
        "Stop before an instruction when a register or a byte in memory matches a condition.",
        "Set a condition", "manual/#breakpoint-conditions",
    ),
    "condition-syntax": (
        "Condition syntax",
        "Shift+F2 opens the condition editor. The title shows the exact label at the selected address.",
        "Number formats and operators", "manual/#integer-literals",
    ),
    "watchpoints": (
        "Memory watchpoints",
        "Catch a read or write at an address or across a range. Filter by value to find a particular write.",
        "Set a watchpoint", "debugger/#stop-on-a-write",
    ),
    "exceptions": (
        "Hardware exceptions",
        "Break on an invalid opcode or a blocked VRAM write. You can also use LD B,B as a breakpoint in your code.",
        "Available exceptions", "debugger/#break-on-a-hardware-exception",
    ),
    "event-scroll": (
        "Event Viewer",
        "Plot register writes and hardware events by scanline and dot. Double-click a write to find the instruction that made it.",
        "Trace a register write", "manual/#trace-a-register-write",
    ),
    "event-interval": (
        "Timing between events",
        "Measure the gap between two events in display dots, even across scanlines.",
        "Measure an interval", "manual/#measure-an-interval",
    ),
    "event-break": (
        "Watchpoint stops",
        "See when the hardware received a write and when the CPU stopped at the watchpoint.",
        "Find a stop", "debugger/#find-a-stop-in-the-event-viewer",
    ),
    "profiler": (
        "CPU profiler",
        "Find which routines use the most time, with or without the time spent in calls.",
        "Profile a routine", "debugger/#measure-a-routine",
    ),
    "routine": (
        "Instruction costs",
        "Inspect each instruction’s execution count and total time.",
        "Read the profile", "debugger/#how-to-read-the-numbers",
    ),
    "call-tree": (
        "Call tree",
        "See which callers account for the time spent in a shared routine.",
        "Explore the call tree", "guide/#where-time-went",
    ),
    "timing": (
        "Timing a loop",
        "Measure the shortest and longest times between two addresses or labels.",
        "Set timing points", "manual/#timing-intervals",
    ),
    "video-map": (
        "Background map",
        "Select a cell to see its address, tile and palette. Follow the tile into video memory.",
        "Inspect the map", "manual/#video-memory",
    ),
    "video-tiles": (
        "Tile viewer",
        "Browse both banks of Game Boy Color tile data. Select a tile to find every place it appears on the map.",
        "Inspect tiles", "guide/#maps-and-tiles",
    ),
    "video-sprites": (
        "Sprite memory (OAM)",
        "Click a sprite in the game picture to see its OAM entry, position and tile.",
        "Inspect sprites", "debugger/#follow-a-tile-or-sprite",
    ),
    "video-palettes": (
        "Color palettes",
        "Watch palette changes live. Copy a color as hex or as a Game Boy Color RGB555 value.",
        "Inspect colors", "guide/#sprites-and-palettes",
    ),
    "sound": (
        "Sound Viewer",
        "Compare the two pulse channels, wave and noise on one time scale. Mute each channel separately.",
        "Inspect sound", "manual/#sound-viewer",
    ),
    "sound-frozen": (
        "Channel isolation",
        "Listen to a single channel or freeze all four waveforms while the game runs.",
        "Compare samples", "guide/#comparing-samples",
    ),
    "sound-compact": (
        "Sound registers",
        "Open a channel’s menu to find writes to its registers in the Event Viewer.",
        "Trace a sound channel", "debugger/#listen-to-one-sound-channel",
    ),
    "save-states": (
        "Save states",
        "Each game has ten slots and a quick save. Undo load restores the previous state, including cartridge memory.",
        "Save, load and undo", "saves/#save-load-and-undo",
    ),
    "save-states-android-menu": (
        "Quick saves on Android",
        "Save or load from the pause menu. Use numbered slots for extra checkpoints.",
        "Manage save states", "saves/#save-load-and-undo",
    ),
    "android-details": (
        "Resume or start from the title screen",
        "Resume returns to your last automatic save. Choose Start from title screen to use the game’s own Continue command.",
        "Startup options", "saves/#android-startup",
    ),
    "save-states-android-resume": (
        "Choose an older state",
        "Select a slot by its picture and time. If you have a saved session, Undo load takes you back to it.",
        "Load and undo", "saves/#android-startup",
    ),
    "android-in-game-save": (
        "Transfer an in-game save",
        "Save in the game before exporting a .sav file. After you import a patched save, the game starts from its title screen.",
        "Update a game and its save", "android/#update-a-game-that-needs-a-save-patch",
    ),
    "android-restore-progress": (
        "Restore an Android backup",
        "Choose which playthroughs to restore. They appear as new entries in the library. Keep a separate copy of each ROM.",
        "Back up a library", "manual/#back-up-an-android-library",
    ),
    "cheats": (
        "Game Genie and GameShark",
        "Open Emulation → Cheats to add a code. The desktop player keeps a separate list for each ROM.",
        "Try a code in the demo", "cheats/#try-the-demo-rom",
    ),
    "cheat-editor": (
        "Check a replacement byte",
        "A nine-digit Game Genie code changes a ROM read only if the original byte matches. The ROM file stays intact.",
        "Game Genie formats", "cheats/#game-genie",
    ),
    "android-cheats": (
        "Switch several codes together",
        "In Pause → Cheats, enter one code per line in the same entry. Each Android playthrough has its own list.",
        "Android controls", "android/#cheat-codes",
    ),
    "android-cheat-editor": (
        "Turn off a code automatically",
        "Set Duration to Once for a single frame, or enter a frame count. Pausing stops the countdown.",
        "Duration and timing", "cheats/#set-a-duration",
    ),
    "achievements": (
        "RetroAchievements",
        "Track Casual achievements on desktop and Android. Filter by title or unlock status. This example uses a sample set.",
        "Supported features", "manual/#retroachievements",
    ),
    "achievement-unlock": (
        "Unlock notifications",
        "An unlock appears for four seconds. On the desktop, the badge fits below the picture. On Android it takes the place of the game title or speed readout.",
        "Notification placement", "manual/#retroachievements",
    ),
    "android-achievement-list": (
        "Search the list",
        "Tap Locked to see which challenges remain. Search by title or description. The counters in this sample show partial progress.",
        "Check your progress", "manual/#retroachievements",
    ),
    "android-achievements": (
        "Sign in on Android",
        "Open Achievements from the pause menu. Choose Remember me to stay signed in after you close the app.",
        "Sign in and manage your account", "manual/#retroachievements",
    ),
    "print-gallery": (
        "Game Boy Printer",
        "Print from a compatible game, save favorites and export full-size PNGs.",
        "Set up the printer", "manual/#game-boy-printer",
    ),
    "android-prints": (
        "Print gallery on Android",
        "Keep prints from different games in one album. Tap the heart to mark a favorite.",
        "Set up the Android printer", "android/#game-boy-printer",
    ),
    "android-print": (
        "Share a print",
        "Save a picture to your phone, copy it or share the original 160-pixel-wide PNG.",
        "Prints and exports", "android/#game-boy-printer",
    ),
    "link-cable": (
        "Network link cable",
        "Trade or play head-to-head over a local network. The desktop and Android players can link to each other.",
        "Connect two players", "technical/#network-link-cable",
    ),
    "android-cable": (
        "Link play on Android",
        "Host on your phone or join by IP address. Pausing either game pauses both.",
        "Android link settings", "android/#network-link-cable",
    ),
    "four-player": (
        "Four Player Adapter",
        "Up to four players can join a game that supports the DMG-07. Each player runs a separate copy on desktop or Android.",
        "Host a room", "technical/#four-player-adapter",
    ),
    "android-room": (
        "Join a room on Android",
        "Enter the host’s IP address and port. The lobby shows your player number and which players have paused.",
        "Join from your phone", "android/#four-player-adapter",
    ),
    "mobile-system": (
        "Mobile Adapter GB",
        "This cable connected a Game Boy to a mobile phone. In Japan, players could battle over the phone or trade online.",
        "How the adapter worked", "technical/#mobile-adapter-gb",
    ),
    "adapter-colors": (
        "Mobile Adapter GB models",
        "Nintendo sold a different cable for each phone network. Blue was for PDC, red for DDI Pocket and yellow for cdmaOne.",
        "See the original hardware", "technical/#mobile-adapter-gb",
    ),
    "mobile-adapter": (
        "Mobile Adapter settings",
        "vibeEmu uses your internet connection in place of the phone. REON provides replacement services for compatible games.",
        "Find REON projects", "technical/#reon-projects",
    ),
    "play+play-dmg": (
        "Game Boy and Game Boy Color",
        "Choose Game Boy Color (left) or Game Boy (right) for a dual-mode cartridge. Auto mode reads the cartridge header.",
        "Choose a model", "manual/#models",
    ),
    "speed-menu+game-menu": (
        "Playback controls",
        "Change speed from the Emulation menu. Press Escape in windowed play for quick access to saves and screenshots.",
        "Keyboard shortcuts", "guide/#default-controls",
    ),
}


PEERS = [
    ("SameBoy", "https://sameboy.github.io/"),
    ("BGB", "https://bgb.bircd.org/"),
    ("mGBA", "https://mgba.io/"),
    ("Emulicious", "https://emulicious.net/"),
]

# Simple line drawings, sized to sit on the text baseline.
PATHS = {
    "next": "M5 12h14m-6-6 6 6-6 6",
    "prev": "M19 12H5m6-6-6 6 6 6",
    "away": "M6 18 18 6M7 6h11v11",
    "save": "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
    "menu": "M3 6h18M3 12h18M3 18h18",
    "close": "m5 5 14 14M5 19 19 5",
    "pause": "M8 5v14M16 5v14",
    "play": "M7 4l12 8-12 8z",
    "zoom": "M9 4H4v5M15 4h5v5M4 15v5h5M20 15v5h-5",
    "book": "M12 6C8 4 5 4 2 4v15c3 0 6 0 10 2 4-2 7-2 10-2V4c-3 0-6 0-10 2zm0 0v15",
    "down": "m6 9 6 6 6-6",
    "search": "M10 3a7 7 0 1 0 0 14 7 7 0 1 0 0-14m5 12 6 6",
}


def icon(name):
    return (f'<svg class="icon" width="20" height="20" viewBox="0 0 24 24" fill="none" '
            f'stroke="currentColor" stroke-width="2" stroke-linecap="round" '
            f'stroke-linejoin="round" aria-hidden="true"><path d="{PATHS[name]}"/></svg>')


def arrow(url, text):
    return f'<a class="arrow" href="{url}">{text} {icon("next")}</a>'


def social(label, prefix):
    """Unmodified SVGs from Bootstrap Icons 1.13.1 (MIT, see assets/Bootstrap-Icons-LICENSE.txt)."""
    kind = label.lower()
    url = {"Discord": DISCORD, "GitHub": REPO}[label]
    return (f'<a class="social {kind}" href="{url}" title="{label}" aria-label="{label}">'
            f'<img src="{prefix}assets/{kind}.svg" width="20" height="20" alt=""><span>{label}</span></a>')


def peers():
    return '<ul class="peers">' + "".join(
        f'<li><a href="{url}">{label} {icon("away")}</a></li>' for label, url in PEERS) + '</ul>'


def slide_note(names, *, visible=False):
    key = "+".join(names)
    title, text, action, dest = NOTES[key]
    state = "" if visible else " hidden"
    credit = f'<p class="inspiration">{PHOTO_CREDIT}</p>' if key == "mobile-system" else ""
    return (f'<div data-view="{key}"{state}>'
            f'<h3>{escape(title)}</h3><p>{escape(text)}</p>{arrow(dest, action)}{credit}</div>')


def home(shot, report):
    choices, slides = [], []
    for i, (tab, shots) in enumerate(TOUR.items()):
        notes = [slide_note([name], visible=(j == 0)) for j, (name, _, _) in enumerate(shots)]
        pair = f' data-pair-width="{PAIRS[tab]}"' if tab in PAIRS else ""
        if pair:
            # Only group adjacent screenshots that have a joint caption.
            # The two wider Super Game Boy windows each get their own turn.
            for first, second in zip(shots, shots[1:]):
                if f"{first[0]}+{second[0]}" in NOTES:
                    notes.append(slide_note([first[0], second[0]]))
        choices.append(f'<a href="#view-{i}" id="tab-{i}">{tab}</a>')
        images = "".join(
            f'<figure data-screen="{name}">{shot(name, alt, eager=(i == 0 and j < 2))}<figcaption>{label}</figcaption></figure>'
            for j, (name, label, alt) in enumerate(shots)
        )
        credit = {
            "Mobile Adapter": hardware_credit(),
            "Debugger": '<a href="https://bgb.bircd.org/">BGB</a> inspired the debugger.',
            "Event Viewer": '<a href="https://emulicious.net/">Emulicious</a> inspired the Event Viewer.',
        }.get(tab)
        source = f'<p class="inspiration">{credit}</p>' if credit else ""
        slides.append(f"""
        <section class="slide" id="view-{i}">
          <div class="gallery set-{shots[0][0]}" role="group" aria-label="{tab} screenshots"{pair}>
            <div class="visual">{images}</div>
            <div class="rail" hidden>
              <span class="frame-title"></span>
              <div class="dots"></div>
              <div class="transport">
                <button class="back" aria-label="Previous view" title="Previous view">{icon("prev")}</button>
                <button class="rotate" aria-label="Pause slideshow">{icon("pause")}{icon("play")}</button>
                <button class="forward" aria-label="Next view" title="Next view">{icon("next")}</button>
              </div>
            </div>
          </div>
          <div class="description" aria-live="off" aria-atomic="true">
            {chr(10).join(notes)}
            {source}
          </div>
        </section>""")
    return f"""
    <section class="hero">
      <div class="wrap">
        <div class="hero-copy">
          <img class="hero-mark" src="assets/mark.png" alt="" width="128" height="128">
          <h1>vibeEmu <span>v{APP_VERSION}</span></h1>
          <p>A <span>Game Boy</span> and <span>Game Boy Color</span> emulator for Windows, macOS, Linux and Android.</p>
          <div class="actions">
            <a class="button" href="get/">{icon("save")} Get vibeEmu</a>
            <a class="button secondary" href="start/">{icon("book")} Getting started</a>
          </div>
        </div>
      </div>
      <div class="hero-scenes" aria-hidden="true">
        <div><img src="assets/banner-silver.png" width="160" height="144" alt=""></div>
        <div><img src="assets/banner-wario.png" width="160" height="144" alt=""></div>
        <div><img src="assets/banner-tetris.png" width="320" height="144" alt=""></div>
      </div>
    </section>
    <section class="wrap discover" aria-label="Accuracy and desktop tools">
      <div>
        <h2>Emulation accuracy</h2>
        <p>vibeEmu passes <strong>{report.passed:,} of {report.total:,}</strong> ROM tests. The tests cover CPU timing, video, sound and peripherals.</p>
        {arrow("accuracy/", "Test results and known failures")}
      </div>
      <div>
        <h2>Desktop debugger</h2>
        <p>Step through code, measure CPU time by routine and trace register writes in the Event Viewer.</p>
        <div class="references">{arrow("debugger/", "Debugger guide")}{arrow("rom-hacking/", "ROM hacking")}</div>
      </div>
    </section>
    <section class="wrap showcase" id="screenshots" aria-labelledby="gallery-title">
      <div class="section-head">
        <div class="gallery-heading">
          <h2 id="gallery-title">Screenshots</h2>
          <p><a href="get/#cloudrise">Download the demo ROM</a></p>
        </div>
        <nav class="choices" aria-label="Screenshot categories">{"".join(choices)}</nav>
      </div>
      {"".join(slides)}
    </section>
    <section class="story">
      <div class="wrap">
        <div>
          <h2>About the project</h2>
          <p>Vulcandth started vibeEmu to learn Rust and experiment with vibe coding.</p>
          {arrow("about/", "Read the author’s note")}
        </div>
        <div>
          <h3>More emulators to try</h3>
          <p>The people behind these emulators have spent years studying the hardware. Their work helped make this project possible.</p>
          {peers()}
        </div>
      </div>
    </section>"""


def get():
    def download_rows(groups, kind):
        rows = []
        for system, packages, note in groups:
            links = "".join(
                f'<a data-file="{name}" href="{ARTIFACTS}{name}" aria-label="Download {kind} for {system}, {label}">{label}</a>'
                for label, name in packages)
            detail = f'<p>{note}</p>' if note else ""
            rows.append(f'<li><strong>{system}</strong><div>{links}</div>{detail}</li>')
        return "".join(rows)

    platform = "".join(f'<li><a href="{BUILD}#{anchor}">{name} {icon("away")}</a></li>'
                       for name, anchor in [("Windows", "windows"), ("macOS", "macos"),
                                            ("Linux", "linux"), ("Android", "android-app")])
    return f"""
    <div class="wrap obtain" data-release="{APP_TAG}">
      <h1>Get vibeEmu</h1>
      <nav class="lead" id="availability" aria-label="Downloads"><a href="#binaries">Desktop and Android</a><a href="#retroarch">RetroArch</a><a href="#build">Source</a><a href="#cloudrise">Demo ROM</a></nav>
      <section class="packages" id="binaries" aria-labelledby="preview">
        <h2 id="preview">vibeEmu <span data-version>{APP_VERSION}</span></h2>
        <p>Back up your <code>.sav</code> files or <a href="../android/#back-up-a-library">export your Android library</a> before you update.</p>
        <ul>{download_rows(PACKAGES, "vibeEmu")}</ul>
        <div class="references">
          {arrow("../manual/#install-the-desktop-player", "Installation and updates")}
          <a class="arrow" data-notes href="{RELEASE}">Release notes {icon("next")}</a>
          <a class="arrow" data-file="SHA256SUMS.txt" href="{ARTIFACTS}SHA256SUMS.txt">SHA-256 checksums {icon("next")}</a>
          {arrow("../code-signing/", "Code signing policy")}
        </div>
      </section>
      <section class="packages" id="retroarch">
        <h2>RetroArch cores</h2>
        <p>Choose the build that matches your copy of RetroArch. Each ZIP includes the core, its <code>.info</code> file and the demo ROM.</p>
        <ul>{download_rows(CORES, "the RetroArch core")}</ul>
        <div class="references">{arrow("../libretro/#desktop", "Desktop setup")}{arrow("../libretro/#android", "Android setup")}{arrow("../libretro/#core-options", "Core options")}</div>
      </section>
      <section id="build" class="download">
        <div>
          <h2>Build from source</h2>
          <p>The manual and screenshots follow the <a href="{REPO}/tree/main">main branch</a>.</p>
          <ul class="peers">{platform}</ul>
          <div class="actions">
            <a class="button" href="{REPO}/archive/refs/heads/main.zip">{icon("save")} Source ZIP</a>
            <a class="arrow" href="{BUILD}">Build instructions {icon("away")}</a>
          </div>
          {arrow("../libretro/#build-from-source", "Build the RetroArch core")}
        </div>
        <div class="example">
          <h3>Run on desktop</h3>
          <p>Run this command in the project folder.</p>
          <pre><code>{escape(COMMAND)}</code></pre>
          <p>Choose <strong>File → Open ROM</strong> or drop a <code>.gb</code> or <code>.gbc</code> file onto the window.</p>
          {arrow("../manual/#desktop-controls", "Desktop controls")}
          <h3>Play on Android</h3>
          <p>Open a ROM with vibeEmu in your file manager or tap <strong>Add game</strong> in the library.</p>
          {arrow("../manual/#touch-controls", "Android controls")}
        </div>
      </section>
      <section class="library" id="cloudrise">
        <h2>Demo ROM</h2>
        <p>Cloudrise is an <a href="../cloudrise/LICENSE.txt">MIT-licensed</a> Game Boy game. Press <strong>Start</strong> to deliver mail or <strong>B</strong> for free flight.</p>
        <p>For the <a href="../debugger/">debugger walkthrough</a>, keep the ROM and symbols in the same folder.</p>
        <div class="actions">
          <a class="arrow" href="../cloudrise/Cloudrise.gb" download>{icon("save")} Cloudrise.gb</a>
          <a href="../cloudrise/Cloudrise.sym" download>Symbols</a>
          <a href="{REPO}/tree/main/examples/cloudrise">RGBDS source</a>
        </div>
      </section>
      <section class="library">
        <h2>Rust library</h2>
        <p><a href="https://crates.io/crates/vibe-emu-core">vibe-emu-core</a> runs without a window or sound device. <a href="../technical/#rust-library">Run a frame in Rust</a> · <a href="{REPO}/releases">All releases</a></p>
      </section>
    </div>"""


def about(author):
    return f"""
    <article class="wrap narrow">
      <h1>About the project</h1>
      <div class="note">{author}</div>
      <h2>Other emulators to try</h2>
      <p><a href="https://bgb.bircd.org/">BGB</a> inspired the desktop debugger. <a href="https://emulicious.net/">Emulicious</a> inspired the Event Viewer.</p>
      {peers()}
      <h2>Community</h2>
      <p><a href="{DISCORD}">vibeEmu Discord</a> · <a href="{REPO}">GitHub</a></p>
      <p><a href="{REPO}/issues">Report a bug</a> with the game or test ROM name, hardware model and steps to reproduce the problem.</p>
      <p>vibeEmu and Cloudrise use the <a href="{REPO}/blob/main/LICENSE">MIT license</a>. The app includes <a href="{REPO}/blob/main/THIRD_PARTY_LICENSES.md">third-party notices</a> under <strong>Help → Third-party licenses</strong>. This site uses <a href="../assets/DM-Sans-OFL.txt">DM Sans</a> and <a href="../assets/Bootstrap-Icons-LICENSE.txt">Bootstrap Icons</a>.</p>
    </article>"""


def rom_hacking():
    return f"""
    <article class="wrap narrow hacking">
      <h1>ROM hacking</h1>
      <p class="lead">A write watchpoint stops the CPU when the game changes a value in memory. This example tracks the X coordinate in the demo ROM.</p>
      <h2>Trace a button press</h2>
      <ol>
        <li>Save <a href="../cloudrise/Cloudrise.gb" download>Cloudrise.gb</a> and <a href="../cloudrise/Cloudrise.sym" download>Cloudrise.sym</a> in the same folder. Open the ROM in vibeEmu. The debugger uses the symbols to show the names from the <a href="{REPO}/tree/main/examples/cloudrise">RGBDS source</a>.</li>
        <li>Wait for the balloon to appear. Leave the controls alone for now. Choose <strong>View → Develop</strong>, then <strong>Tools → Watchpoints</strong>.</li>
        <li>Enter <code>wX</code> or <code>$C0A3</code>, select <strong>Write</strong> and leave <strong>Value</strong> empty. Press <strong>Enter</strong> to add the rule.</li>
        <li>Return to the game preview. If the game is paused, press <strong>F9</strong> or <strong>Command+P</strong> on macOS to run. Press <strong>Right</strong> once. The debugger stops at the first write to the balloon’s X coordinate.</li>
      </ol>
      <p>In the instruction listing, look for <code>!</code> beside <code>inc [hl]</code> at <code>00:0267</code>. This is the instruction that wrote to <code>wX</code>. The <code>&gt;</code> marker shows where execution will continue.</p>
      <div class="probe" aria-label="Cloudrise balloon position">
        <table>
          <thead><tr><th scope="col">Input</th><th scope="col">Balloon X</th><th scope="col">First write</th></tr></thead>
          <tbody>
            <tr><th scope="row">Neutral</th><td>40 → 40</td><td>None</td></tr>
            <tr><th scope="row">Right</th><td>40 → 41</td><td><code>00:0267</code></td></tr>
          </tbody>
        </table>
      </div>
      <p>Compare the stop with <a href="{REPO}/blob/main/examples/cloudrise/cloudrise.asm#L197-L218"><code>Steer</code> in the source</a>. It checks the right edge before adding one to the position. For your own ROM, substitute the variable name from your symbol file.</p>
      <p>{arrow("../debugger/#stop-on-a-write", "More ways to use watchpoints")}</p>
      <h2>Repeat the check in Rust</h2>
      <p>The <a href="../examples/steering.rs" download="main.rs">Rust example</a> saves a checkpoint at <code>Steer</code>, runs with no input and then replays the same moment with Right held.</p>
      <ol>
        <li>Use Rust 1.88 or newer. Run <code>cargo new cloudrise-check</code> and enter that directory.</li>
        <li>Save <a href="../cloudrise/Cloudrise.gb" download>Cloudrise.gb</a> and <a href="../cloudrise/Cloudrise.sym" download>Cloudrise.sym</a> alongside <code>Cargo.toml</code>. Replace <code>src/main.rs</code> with the <a href="../examples/steering.rs" download="main.rs">example program</a>.</li>
        <li>Run these commands in the directory with the ROM.</li>
      </ol>
      <pre><code>cargo add vibe-emu-core@1
cargo run</code></pre>
      <p>The program reads the ROM and symbols into memory. It uses no window, audio device or battery save. If you adapt it for a different game, update the bank numbers and symbols together.</p>
      <details class="agent-tip">
        <summary>Optional prompt for an AI coding agent</summary>
        <pre data-copy="Copy prompt" class="prompt">Use the vibe-emu-core Rust crate to diagnose why my character moves twice when I press Right once.</pre>
      </details>
      <div class="source">{arrow("https://docs.rs/vibe-emu-core/1.0.0/vibe_emu_core/", "Rust API")}{arrow("../technical/#rust-library", "Run a frame")}</div>
    </article>"""
