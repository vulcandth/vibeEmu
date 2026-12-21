"""Handwritten pages. The guides and the author's note come straight from main."""

from html import escape

REPO = "https://github.com/vulcandth/vibeEmu"
WEB = "https://vulcandth.github.io/vibeEmu/"
DISCORD = "https://discord.gg/nPUXg3PdcX"
BUILD = REPO + "/blob/main/BUILD.md"
COMMAND = "cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb"

# Paired galleries switch to individual frames and captions on narrow screens.
# Minimum space includes the gap and the margins on each side.
PAIRS = {"Play": 684, "Android": 510}
TOUR = {
    "Play": [
        ("play", "Game Boy Color", "Cloudrise running in color"),
        ("play-dmg", "Game Boy", "Cloudrise on the original Game Boy"),
        ("speed-menu", "Speed", "Choosing the playback speed during Cloudrise"),
        ("game-menu", "Game menu", "Pause, save and screenshot controls over the game"),
    ],
    "SGB": [
        ("play-sgb", "Super Game Boy", "A village, pines and a sailboat frame the Super Game Boy picture"),
        ("play-sgb-color", "Color with border", "Cloudrise in full color inside its Super Game Boy border"),
    ],
    "Debugger": [
        ("develop", "Develop", "Cloudrise paused in Flight with registers, memory and the game preview"),
        ("develop-running", "Running", "Live registers beside the frozen instruction listing"),
        ("debugger-columns", "Columns", "A compact instruction listing with optional columns hidden"),
        ("condition", "Conditions", "A breakpoint checking the current scanline and register A"),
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
        ("save-states-android-resume", "Resume", "Resume options on Android"),
    ],
    "Mobile Adapter": [
        ("mobile-adapter", "Peripherals", "Mobile Adapter settings including device color, DNS servers and relay"),
    ],
    "Android": [
        ("android-play", "Portrait", "Cloudrise above the direction pad and face buttons on Android"),
        ("android-held", "Multitouch", "Up, right, A and B pressed together in Cloudrise"),
        ("android-controls", "Layout", "Previewing the size and position of the Android controls"),
        ("android-settings", "Settings", "The Android player’s searchable settings"),
        ("android-palette", "Colors", "Previewing four sunset shades on the lighthouse and balloon in Cloudrise"),
        ("android-hardware", "Hardware", "Game Boy and Game Boy Color revisions and startup options"),
        ("android-library", "Library", "First launch with Add game and Play demo"),
        ("android-recent", "Last played", "A Cloudrise snapshot on the library’s most recent game"),
    ],
    "Link cable": [
        ("link-cable", "Desktop", "Network link host, port and connection controls on desktop"),
        ("android-cable", "Android", "Listen and Connect buttons above Mobile Adapter GB on Android"),
    ],
}

# Heading, explanation and guide link for each visible set of images.
NOTES = {
    "android-play": (
        "Android player",
        "Play in portrait with the buttons below the picture. In landscape, the controls sit on either side of the game.",
        "Android controls", "android/#play-and-pause",
    ),
    "android-held": (
        "Multitouch controls",
        "Press two directions at once for a diagonal. Slide your thumb between A and B to hold both down.",
        "Touch controls", "android/#play-and-pause",
    ),
    "android-play+android-held": (
        "Touch controls on Android",
        "Use diagonals on the D-pad and press A and B together. The controls respond visually to each touch and move beside the game in landscape.",
        "Play on Android", "android/#play-and-pause",
    ),
    "android-controls": (
        "Button layout",
        "Adjust button size, height and opacity or swap sides. Preview the layout before you return to the game.",
        "Customize touch controls", "android/#set-up-your-controls",
    ),
    "android-settings": (
        "Android settings",
        "Search by name to find controls, hardware options and display settings while the game is paused.",
        "Android guide", "android/",
    ),
    "android-controls+android-settings": (
        "Touch and gamepad settings",
        "Adjust the size and placement of the touch controls, remap a gamepad or hide the on-screen buttons when you connect a controller.",
        "Set up your controls", "android/#set-up-your-controls",
    ),
    "android-palette": (
        "Custom colors",
        "Give monochrome games a custom four-color palette. Adjust the sliders or enter exact hex values and preview the result before applying it.",
        "Edit a palette", "android/#picture-sound-and-screenshots",
    ),
    "android-hardware": (
        "Hardware revisions",
        "Select a Game Boy or Game Boy Color revision and choose a boot ROM. Match the original settings when moving a save state from another device.",
        "Choose hardware", "android/#hardware-and-startup",
    ),
    "android-palette+android-hardware": (
        "Palettes and hardware",
        "Preview colors for monochrome games and apply them during play. Changes to the hardware model or boot ROM take effect when you reopen the game.",
        "Hardware and startup", "android/#hardware-and-startup",
    ),
    "android-library": (
        "Android game library",
        "Add a Game Boy or Game Boy Color ROM from your device. Play demo opens the included game offline.",
        "Open a game", "android/#your-library",
    ),
    "android-recent": (
        "Recent games",
        "A snapshot shows where you left off. Reopen the game and choose a save state or start it normally.",
        "Manage saves", "android/#keep-or-move-your-progress",
    ),
    "android-library+android-recent": (
        "Separate playthroughs",
        "Keep multiple copies of the same game in your Android library. Each has its own saves and a picture from the last session.",
        "Organize your library", "android/#your-library",
    ),
    "play": (
        "Game Boy Color",
        "Open a .gb or .gbc file and play with a keyboard or controller. Resize the window in whole steps to keep the pixels sharp.",
        "Desktop controls", "guide/#default-controls",
    ),
    "play-dmg": (
        "Original Game Boy",
        "Run monochrome games in four shades. Choose a palette or switch to Game Boy Color to see how the same cartridge looks on newer hardware.",
        "Choose a model", "guide/#choosing-hardware",
    ),
    "play-sgb": (
        "Super Game Boy",
        "Super Game Boy games can supply a custom border and assign colors to regions of the screen. The border shown here comes from the game cartridge.",
        "Super Game Boy settings", "technical/#hardware-and-boot-roms",
    ),
    "play-sgb-color": (
        "Game Boy Color with a border",
        "Some cartridges support both systems. Choose CGB + initial SGB border to load the game’s Super Game Boy border at startup, then play in Game Boy Color mode.",
        "Hardware options", "technical/#hardware-and-boot-roms",
    ),
    "speed-menu": (
        "Playback speed",
        "Slow the game down or set a faster speed. Hold Space to fast-forward and release it to return to your setting.",
        "Speed controls", "guide/#playback-speed",
    ),
    "game-menu": (
        "Quick menu",
        "Press Escape in windowed play to pause, save a state or capture the game screen. Choose Develop to open the debugger.",
        "Keyboard shortcuts", "guide/#default-controls",
    ),
    "develop": (
        "Desktop debugger",
        "Step through assembly with registers, stack, memory and the game in view. Load an RGBDS .sym file to see your own labels in the disassembly.",
        "Debugger guide", "debugger/",
    ),
    "develop-running": (
        "Live registers",
        "Run the game while you watch the registers and the preview. The instruction listing holds its place until you pause.",
        "Running and paused views", "debugger/#running-and-paused-views",
    ),
    "debugger-columns": (
        "Disassembly columns",
        "Hide addresses or instruction bytes to give labels and assembly more room. Hover over an instruction while paused to see the hidden values.",
        "Customize the listing", "debugger/#running-and-paused-views",
    ),
    "condition": (
        "Conditional breakpoints",
        "Stop only when a register, memory value or scanline matches a condition. A breakpoint inside a busy loop can catch one iteration without stopping on every pass.",
        "Set a condition", "debugger/#stop-on-one-scanline",
    ),
    "watchpoints": (
        "Memory watchpoints",
        "Break when the game reads or writes a chosen address. Filter by value to catch the instruction that changed a variable or hardware register.",
        "Set a watchpoint", "debugger/#stop-on-a-write",
    ),
    "exceptions": (
        "Hardware exceptions",
        "Pause on an invalid opcode or a write to inaccessible video memory. Enable LD B,B to use that instruction as a breakpoint in your own assembly.",
        "Available exceptions", "debugger/#break-on-a-hardware-exception",
    ),
    "event-scroll": (
        "Event Viewer",
        "Plot register writes and hardware events by scanline and dot. Double-click a write to find the instruction that made it.",
        "Trace a register write", "debugger/#trace-the-water-effect",
    ),
    "event-interval": (
        "Timing between events",
        "Mark an event and select another to measure the gap in display dots. Use the result to check whether a register update ran on the intended scanline.",
        "Measure an interval", "guide/#measuring-time-between-events",
    ),
    "event-break": (
        "Watchpoint stops",
        "Find the memory access that triggered a watchpoint. The timeline distinguishes the moment the hardware saw the write from the point where the CPU stopped.",
        "Find a stop", "debugger/#find-a-stop-in-the-event-viewer",
    ),
    "profiler": (
        "CPU profiler",
        "Record one or more frames to find the most expensive routines. Compare time spent on each routine’s own instructions with the time spent in functions it calls.",
        "Profile a routine", "debugger/#measure-a-routine",
    ),
    "routine": (
        "Instruction costs",
        "Open a routine to see how often each instruction ran and how much time it used. Branches and repeated instructions can account for most of a loop’s cost.",
        "Read the profile", "debugger/#how-to-read-the-numbers",
    ),
    "call-tree": (
        "Call tree",
        "Follow a call from the main loop or an interrupt handler. Compare callers to find which path spends the most time in a shared routine.",
        "Explore the call tree", "guide/#where-time-went",
    ),
    "timing": (
        "Timing a loop",
        "Choose two addresses or labels and compare the shortest and longest time between them. This helps find paths that sometimes miss a display deadline.",
        "Set timing points", "guide/#measuring-a-loop",
    ),
    "video-map": (
        "Background map",
        "Pick a cell on the grid to find its address, tile and palette. Follow the tile into video memory while the game runs.",
        "Inspect the map", "debugger/#follow-a-tile-or-sprite",
    ),
    "video-tiles": (
        "Tile viewer",
        "Browse both banks of Game Boy Color video memory. Select a tile to find where the background map uses it and jump to a matching cell.",
        "Inspect tiles", "guide/#maps-and-tiles",
    ),
    "video-sprites": (
        "Sprite memory (OAM)",
        "Pick a sprite in the game picture to see its position, tile and attributes. Selecting an OAM entry highlights the corresponding sprite.",
        "Inspect sprites", "debugger/#follow-a-tile-or-sprite",
    ),
    "video-palettes": (
        "Color palettes",
        "Compare background and sprite palettes as the game updates them. Copy a color as a hex value or in the Game Boy Color’s RGB555 format.",
        "Inspect colors", "guide/#sprites-and-palettes",
    ),
    "sound": (
        "Sound Viewer",
        "Compare the two pulse channels, wave channel and noise channel on the same time scale. Mute a channel to hear what it contributes.",
        "Inspect sound", "guide/#sound-viewer",
    ),
    "sound-frozen": (
        "Channel isolation",
        "Solo a channel to hear it on its own. Freeze the waveforms to compare all four channels at the same instant while the game keeps playing.",
        "Compare samples", "guide/#comparing-samples",
    ),
    "sound-compact": (
        "Sound registers",
        "Keep a compact waveform display next to your game. Open a channel’s menu to find writes to its sound registers in the Event Viewer.",
        "Trace a sound channel", "debugger/#listen-to-one-sound-channel",
    ),
    "save-states": (
        "Save states",
        "Keep ten numbered slots and a quick save for each game. Undo load restores the machine and cartridge memory to the moment before you loaded a state.",
        "Save, load and undo", "saves/#save-load-and-undo",
    ),
    "save-states-android-menu": (
        "Quick saves on Android",
        "Open the pause menu to save or load a checkpoint. Use numbered slots to keep several points in the same game.",
        "Manage save states", "saves/#save-load-and-undo",
    ),
    "save-states-android-resume": (
        "Resuming a game",
        "On Android, reopen a game from the library to resume a saved state or start from the title screen.",
        "Startup options", "saves/#android-startup",
    ),
    "link-cable": (
        "Network link cable",
        "Trade or play against a friend in games with link cable support. Connect two computers, two Android devices or one of each on a trusted network.",
        "Connect two players", "technical/#network-link-cable",
    ),
    "android-cable": (
        "Link play on Android",
        "Host a game on your phone or join the other player by IP address. Opening the pause menu pauses the linked game on both devices.",
        "Android link settings", "android/#network-link-cable",
    ),
    "mobile-adapter": (
        "Mobile Adapter GB",
        "Use the network features of games made for the Mobile Adapter GB. On desktop and Android you can choose an adapter model and configure a peer connection or relay.",
        "Configure the adapter", "technical/#mobile-adapter-gb",
    ),
    "play+play-dmg": (
        "Game Boy and Game Boy Color",
        "Choose a hardware model to see how a game looks on each system. On the left, a dual-mode cartridge runs in color. On the right, the same ROM runs in the original Game Boy’s four shades.",
        "Choose a model", "guide/#choosing-hardware",
    ),
    "speed-menu+game-menu": (
        "Playback controls",
        "Change speed from the Emulation menu. Press Escape during windowed play to pause, save a state or take a screenshot.",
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
    return (f'<div data-view="{key}"{state}>'
            f'<h3>{escape(title)}</h3><p>{escape(text)}</p>{arrow(dest, action)}</div>')


def home(shot, report):
    choices, slides = [], []
    for i, (tab, shots) in enumerate(TOUR.items()):
        notes = [slide_note([name], visible=(j == 0)) for j, (name, _, _) in enumerate(shots)]
        pair = f' data-pair-width="{PAIRS[tab]}"' if tab in PAIRS else ""
        if pair:
            for j in range(0, len(shots) - 1, 2):
                notes.append(slide_note([shots[j][0], shots[j + 1][0]]))
        choices.append(f'<a href="#view-{i}" id="tab-{i}">{tab}</a>')
        images = "".join(
            f'<figure data-screen="{name}">{shot(name, alt, eager=(i == 0 and j < 2))}<figcaption>{label}</figcaption></figure>'
            for j, (name, label, alt) in enumerate(shots)
        )
        credit = {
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
        <h1><img src="assets/title.svg" alt="vibeEmu" width="246" height="45"></h1>
        <p>A <span>Game Boy</span> and <span>Game Boy Color</span> emulator for Windows, macOS, Linux and Android.</p>
        <div class="actions">
          <a class="button" href="get/">{icon("save")} Get vibeEmu</a>
          <a class="button secondary" href="guide/">{icon("book")} User guide</a>
        </div>
      </div>
    </section>
    <section class="wrap discover" aria-label="Accuracy and desktop tools">
      <div>
        <h2>Emulation accuracy</h2>
        <p>vibeEmu passes <strong>{report.passed:,} of {report.total:,}</strong> ROM tests across {len(report.suites)} suites. They check CPU timing, graphics, sound and cartridge behavior.</p>
        {arrow("accuracy/", "Test results and known failures")}
      </div>
      <div>
        <h2>Desktop debugger</h2>
        <p>Set breakpoints, step through assembly and profile slow frames. Trace a graphics glitch back to a register write in the Event Viewer.</p>
        <div class="references">{arrow("debugger/", "Debugger guide")}{arrow("rom-hacking/", "ROM hacking")}</div>
      </div>
    </section>
    <section class="wrap showcase" id="screenshots" aria-labelledby="gallery-title">
      <div class="section-head">
        <div class="gallery-heading">
          <h2 id="gallery-title">Screenshots</h2>
          <p>The game shown here is <a href="get/#cloudrise">Cloudrise</a>, the included demo ROM.</p>
        </div>
        <nav class="choices" aria-label="Screenshot categories">{"".join(choices)}</nav>
      </div>
      {"".join(slides)}
    </section>
    <section class="story">
      <div class="wrap">
        <div>
          <h2>About the project</h2>
          <p>Vulcandth started vibeEmu to learn Rust and find out how far vibe coding could take a Game Boy emulator.</p>
          {arrow("about/", "Read the author’s note")}
        </div>
        <div>
          <h3>More emulators to try</h3>
          <p>The people behind these emulators have spent years studying the hardware. Their work helped make this project possible.</p>
          {peers()}
        </div>
      </div>
    </section>"""


def get(shot):
    platform = "".join(f'<li><a href="{BUILD}#{anchor}">{name} {icon("away")}</a></li>'
                       for name, anchor in [("Windows", "windows"), ("macOS", "macos"),
                                            ("Linux", "linux"), ("Android", "android-app")])
    return f"""
    <div class="wrap obtain">
      <h1>Get vibeEmu</h1>
      <p class="lead" id="availability">Build the app from source. You can download the Cloudrise demo ROM separately and play it in other Game Boy emulators.</p>
      <section hidden id="binaries" aria-labelledby="packages">
        <h2 id="packages">Desktop downloads</h2>
        <p></p><ul class="peers"></ul>
      </section>
      <section class="download">
        <div>
          <h2>Build the app</h2>
          <p>Install Rust and the tools for your platform. The source includes the desktop and Android apps, the Rust core and the Cloudrise demo ROM.</p>
          <ul class="peers">{platform}</ul>
          <div class="actions">
            <a class="button" href="{REPO}/archive/refs/heads/main.zip">{icon("save")} Source ZIP</a>
            <a class="arrow" href="{BUILD}">Build instructions {icon("away")}</a>
          </div>
        </div>
        <div class="example">
          <h3>Run Cloudrise on desktop</h3>
          <p>Extract the ZIP and run this in the folder that contains <code>Cargo.toml</code>.</p>
          <pre><code>{escape(COMMAND)}</code></pre>
          {arrow("../guide/", "Learn the controls")}
          <h3>Play on Android</h3>
          <p>Open the library and choose <strong>Play demo</strong>. Cloudrise comes with the app.</p>
          {arrow("../android/", "See the Android guide")}
        </div>
      </section>
      <section class="download demo" id="cloudrise">
        <div>
          <h2>Cloudrise</h2>
          <p>Fly a kitten’s balloon over the coast at sunrise. Use the D-pad to steer. This <a href="../cloudrise/LICENSE.txt">MIT-licensed</a> RGBDS demo runs on Game Boy, Game Boy Color and Super Game Boy with a four-channel soundtrack.</p>
          <p>Choose <strong>Super Game Boy</strong> in System &amp; Boot or use <code>--model sgb</code> to see the seaside border.</p>
          <p>Keep <code>Cloudrise.sym</code> next to the ROM to see named routines in the <a href="../debugger/">debugger walkthrough</a>.</p>
          <div class="actions">
            <a class="button" href="../cloudrise/Cloudrise.gb" download>{icon("save")} Cloudrise.gb</a>
            <a href="../cloudrise/Cloudrise.sym" download>Symbols</a>
            <a href="{REPO}/tree/main/examples/cloudrise">RGBDS source</a>
          </div>
        </div>
        <div class="visual demo-play">{shot('play', 'The Cloudrise balloon in color', eager=True)}</div>
      </section>
      <section class="library">
        <h2>Using Rust?</h2>
        <p>Install <a href="https://crates.io/crates/vibe-emu-core">vibe-emu-core</a> to add emulation to your own project. See the <a href="../technical/#rust-library">library example</a> or browse <a href="{REPO}/releases">all GitHub releases</a>.</p>
      </section>
    </div>"""


def about(author):
    return f"""
    <article class="wrap narrow">
      <h1>About the project</h1>
      <div class="note">{author}</div>
      <h2>Other emulators to try</h2>
      <p>SameBoy and BGB helped inspire vibeEmu. The desktop debugger draws on <a href="https://bgb.bircd.org/">BGB</a>, and the Event Viewer draws on <a href="https://emulicious.net/">Emulicious</a>. Try these emulators for yourself.</p>
      {peers()}
      <h2>Community</h2>
      <p><a href="{DISCORD}">Join the vibeEmu Discord</a> to ask questions, share what you’re working on or talk about Game Boy emulation.</p>
      <p><a href="{REPO}/issues">Report a bug</a> with the game or test ROM name, hardware model and steps to reproduce it. Code, documentation and test cases are welcome on <a href="{REPO}">GitHub</a>.</p>
      <p>vibeEmu and Cloudrise use the <a href="{REPO}/blob/main/LICENSE">MIT license</a>. The app includes <a href="{REPO}/blob/main/THIRD_PARTY_LICENSES.md">third-party notices</a> under <strong>Help → Third-party licenses</strong>. This site uses <a href="../assets/DM-Sans-OFL.txt">DM Sans</a> and <a href="../assets/Bootstrap-Icons-LICENSE.txt">Bootstrap Icons</a>.</p>
    </article>"""


def rom_hacking():
    return f"""
    <article class="wrap narrow hacking">
      <h1>ROM hacking</h1>
      <p class="lead">Use a watchpoint and RGBDS symbols to find the code that changes a character’s position. This example uses Cloudrise, the demo ROM included with vibeEmu.</p>
      <h2>Trace a button press</h2>
      <ol>
        <li>Save <a href="../cloudrise/Cloudrise.gb" download>Cloudrise.gb</a> and <a href="../cloudrise/Cloudrise.sym" download>Cloudrise.sym</a> in the same folder. Open the ROM in vibeEmu. The debugger uses the symbols to show the names from the <a href="{REPO}/tree/main/examples/cloudrise">RGBDS source</a>.</li>
        <li>Wait for the balloon to appear. Leave the controls alone for now. Choose <strong>View → Develop</strong>, then <strong>Tools → Watchpoints</strong>.</li>
        <li>Enter <code>wX</code> or <code>$C0A3</code>, select <strong>Write</strong> and leave <strong>Value</strong> empty. Press <strong>Enter</strong> to add the rule.</li>
        <li>Return to the game preview. If the game is paused, press <strong>F9</strong> to run. Press <strong>Right</strong> once. The debugger stops at the first write to the balloon’s X coordinate.</li>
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
      <p>Compare the stop with <a href="{REPO}/blob/main/examples/cloudrise/cloudrise.asm#L197-L218"><code>Steer</code> in the source</a>. It checks the right edge before adding one to the position. On your own project, start with a variable you recognize, watch it change and follow the write back to your code.</p>
      <p>{arrow("../debugger/#stop-on-a-write", "More ways to use watchpoints")}</p>
      <h2>Repeat the check in Rust</h2>
      <p>To check a change after each rebuild, you can script the same experiment. The <a href="../examples/steering.rs" download="main.rs">Rust example</a> saves a checkpoint at <code>Steer</code>, runs with no input and then replays the same moment with Right held.</p>
      <ol>
        <li>Use Rust 1.88 or newer. Run <code>cargo new cloudrise-check</code> and enter that directory.</li>
        <li>Save <a href="../cloudrise/Cloudrise.gb" download>Cloudrise.gb</a> and <a href="../cloudrise/Cloudrise.sym" download>Cloudrise.sym</a> alongside <code>Cargo.toml</code>. Replace <code>src/main.rs</code> with the <a href="../examples/steering.rs" download="main.rs">example program</a>.</li>
        <li>Run these commands in the directory with the ROM.</li>
      </ol>
      <pre><code>cargo add vibe-emu-core@=0.1.0
cargo run</code></pre>
      <p>The program reads the ROM and symbols into memory. It uses no window, audio device or battery save. If you adapt it for a different game, update the bank numbers and symbols together.</p>
      <details class="agent-tip">
        <summary>Optional prompt for an AI coding agent</summary>
        <pre data-copy="Copy prompt" class="prompt">Use the vibe-emu-core Rust crate to diagnose why my character moves twice when I press Right once.</pre>
      </details>
      <div class="source">{arrow("https://docs.rs/vibe-emu-core/0.1.0/vibe_emu_core/", "Explore the Rust API")}{arrow("../technical/#rust-library", "Run a frame")}</div>
    </article>"""
