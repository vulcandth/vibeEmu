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
        "A pocket-sized player",
        "Play with the controls below the picture, or turn your phone sideways to move the buttons to either side.",
        "Play on Android", "android/#play-and-pause",
    ),
    "android-held": (
        "Hold a diagonal and both buttons",
        "Slide into the upper-right corner of the D-pad to steer. Roll your other thumb between B and A to press both at once.",
        "Learn the touch controls", "android/#play-and-pause",
    ),
    "android-play+android-held": (
        "Take Cloudrise with you",
        "The buttons move as you press them. Hold a diagonal with one thumb and roll the other between B and A to press both together.",
        "Play on Android", "android/#play-and-pause",
    ),
    "android-controls": (
        "Fit the buttons to your grip",
        "Move the controls higher, make the buttons larger or swap sides. Try the layout before you return to your game.",
        "Edit the layout", "android/#set-up-your-controls",
    ),
    "android-settings": (
        "Find a setting by name",
        "Search for “volume” or “border” to jump to the right section. The game stays paused while you make changes.",
        "Explore the Android guide", "android/",
    ),
    "android-controls+android-settings": (
        "Set up your controls",
        "Try a new touch layout with the game safely paused. Prefer a gamepad? Remap its buttons and let the touch controls hide when it connects.",
        "Adjust the controls", "android/#set-up-your-controls",
    ),
    "android-palette": (
        "Paint the sunset in four colors",
        "Choose a swatch, move the sliders or paste a hex color. Cloudrise shows the result while your game stays paused. Apply the palette to monochrome games when you like the look.",
        "Edit a palette", "android/#picture-sound-and-screenshots",
    ),
    "android-hardware": (
        "Match the hardware in a save",
        "Moving a save state from desktop? Choose the same Game Boy or Game Boy Color revision. Hardware and startup changes take effect on your next launch.",
        "Choose a revision", "android/#hardware-and-startup",
    ),
    "android-palette+android-hardware": (
        "Bring your own colors",
        "Preview each of the four shades on Cloudrise. The palette can change during play. Choosing a new hardware revision or boot ROM waits until you reload.",
        "Edit a palette", "android/#picture-sound-and-screenshots",
    ),
    "android-library": (
        "Start with the included game",
        "Play Cloudrise offline straight from the library, or choose a Game Boy or Game Boy Color file from your device.",
        "Open a game", "android/#your-library",
    ),
    "android-recent": (
        "Recognize where you left off",
        "The most recent game has a picture from your last session. Tap Play to open it and choose a save state if one is available.",
        "Manage your progress", "android/#keep-or-move-your-progress",
    ),
    "android-library+android-recent": (
        "Keep playthroughs separate",
        "Start with the included demo or add your own games. Each copy gets its own saves and a picture from your last session.",
        "Organize your library", "android/#your-library",
    ),
    "play": (
        "Fly over the lighthouse",
        "Use the arrow keys to steer the kitten’s balloon. The Color player shows the changing sky and the reflection of the sun on the water.",
        "Player controls", "guide/#default-controls",
    ),
    "play-dmg": (
        "Four shades of green",
        "The same Cloudrise ROM draws the scene on the original Game Boy. Switch hardware models to see how the colors translate into four shades.",
        "Choose a model", "guide/#choosing-hardware",
    ),
    "play-sgb": (
        "A coast beyond the screen",
        "Cloudrise draws a village, pines and a little sailboat around the game. On Super Game Boy, the balloon changes color as it crosses the four bands of sky, shore and sea.",
        "Fly Cloudrise", "get/#cloudrise",
    ),
    "play-sgb-color": (
        "Keep the border in Color",
        "The balloon keeps its red stripes all the way down to the water. Choose CGB + initial SGB border to play with Game Boy Color graphics inside the same seaside frame.",
        "Choose a model", "technical/#hardware-and-boot-roms",
    ),
    "speed-menu": (
        "Set the pace",
        "Choose a speed from the Emulation menu or enter your own percentage. Hold Space to fast-forward, then release it to return to the selected speed.",
        "Playback speed", "guide/#playback-speed",
    ),
    "game-menu": (
        "Stay in the game",
        "Press Escape during windowed play to pause, save a state or take a screenshot. Choose Develop to bring up the debugger.",
        "Player controls", "guide/#default-controls",
    ),
    "develop": (
        "Pause inside Flight",
        "Cloudrise is waiting for the next update. Step through Flight with the game, registers, stack and memory beside the code.",
        "Open the debugger", "debugger/",
    ),
    "develop-running": (
        "Keep your place in the code",
        "While the balloon flies, the registers and game preview update. The instruction listing stays where you left it until you pause again.",
        "Inspect a running game", "debugger/#running-and-paused-views",
    ),
    "debugger-columns": (
        "Make room for assembly",
        "Hide addresses and instruction bytes to move the code left. Hover over a paused instruction to see the details you hid.",
        "Choose the columns", "debugger/#running-and-paused-views",
    ),
    "condition": (
        "Stop on line 123",
        "This breakpoint at $0224 checks the scanline and the low two bits of register A. It catches one scroll change before the instruction runs.",
        "Set a condition", "debugger/#stop-on-one-scanline",
    ),
    "watchpoints": (
        "Catch a memory write",
        "The Water scroll rule stops on a write of $01 to SCX. Give each rule a name so you know which access paused the game.",
        "Add a watchpoint", "debugger/#stop-on-a-write",
    ),
    "exceptions": (
        "Break on hardware events",
        "Choose which unusual accesses should pause the game. The LD B,B option also lets you put a breakpoint marker in your own assembly.",
        "Choose exceptions", "debugger/#break-on-a-hardware-exception",
    ),
    "event-scroll": (
        "Follow a ripple",
        "The highlighted write changes the horizontal scroll from $FD to $01. Double-click it to find the instruction that shifted the water.",
        "Trace the water effect", "debugger/#trace-the-water-effect",
    ),
    "event-interval": (
        "Measure two scanlines",
        "The markers sit on scroll writes at lines 123 and 125. The gap is exactly 912 display dots, the time it takes to draw two full lines.",
        "Measure an interval", "guide/#measuring-time-between-events",
    ),
    "event-break": (
        "Find the write that stopped play",
        "The diamond marks the scroll write. The CPU finishes the instruction four dots later, which explains the gap between the event and the stop.",
        "Locate a stop", "debugger/#find-a-stop-in-the-event-viewer",
    ),
    "profiler": (
        "Where did the frame go?",
        "Rank Cloudrise’s routines by time spent in their own instructions. Ripple runs 25 times and takes 2,000 of the frame’s 70,224 dots.",
        "Measure a routine", "debugger/#measure-a-routine",
    ),
    "routine": (
        "Inside Ripple",
        "The profiler breaks Ripple down into 11 instructions. Each call takes 80 dots, including 16 for the return at $024A.",
        "Read the numbers", "debugger/#how-to-read-the-numbers",
    ),
    "call-tree": (
        "Follow the call tree",
        "Expand Flight to follow the calls that steer the balloon and animate the gulls. The Scanline branch shows what runs as the display draws each line.",
        "Explore the call tree", "guide/#where-time-went",
    ),
    "timing": (
        "Compare 27 trips through the code",
        "The interval from Scanline to ScrollLayer.done takes between 344 and 388 dots. The timing table shows how much the cost changes from one call to the next.",
        "Time a loop", "guide/#measuring-a-loop",
    ),
    "video-map": (
        "Find the lighthouse",
        "The background grid divides the coast into 8 × 8 tiles. Select cell (17, 8) to see its map address, $9911, and the palette used to draw it.",
        "Explore the map", "debugger/#follow-a-tile-or-sprite",
    ),
    "video-tiles": (
        "Follow tile $B9 into VRAM",
        "The grid shows both banks of tile graphics. The selected tile comes from bank 0 at $8B90. Pick its reference at $9911 to jump back to the map.",
        "Inspect a tile", "guide/#maps-and-tiles",
    ),
    "video-sprites": (
        "Locate sprite 17",
        "Choose a sprite in the game picture to find its entry in sprite memory (OAM). Its position and tile number explain what appears at that spot.",
        "Inspect a sprite", "debugger/#follow-a-tile-or-sprite",
    ),
    "video-palettes": (
        "Pick a color from the game",
        "Compare background and sprite palettes. Select a swatch to copy its color as a hex value or in the Game Boy Color’s RGB555 format.",
        "Explore palettes", "guide/#sprites-and-palettes",
    ),
    "sound": (
        "Hear the four channels",
        "The two pulse channels play the melody and arpeggio. Wave carries the bass and Noise supplies the drums. The four traces share a clock.",
        "Open the Sound Viewer", "guide/#sound-viewer",
    ),
    "sound-frozen": (
        "Isolate the melody",
        "Solo Pulse 1 to hear it on its own. Freeze the waveforms to compare all four channels at the same instant while the game keeps playing.",
        "Compare samples", "guide/#comparing-samples",
    ),
    "sound-compact": (
        "Keep the music beside the game",
        "All four channels fit in a small window. Open a channel’s menu to trace its register writes in the Event Viewer.",
        "Follow a sound channel", "debugger/#listen-to-one-sound-channel",
    ),
    "save-states": (
        "Return to a saved moment",
        "Choose a numbered slot or use Quick save for a single checkpoint. Undo load brings you back to the moment before the last load.",
        "Manage desktop saves", "saves/#save-load-and-undo",
    ),
    "save-states-android-menu": (
        "Save from the pause menu",
        "On Android, tap Quick save to capture the game where you are. Open Save states to choose a numbered slot instead.",
        "Save and load on Android", "saves/#save-load-and-undo",
    ),
    "save-states-android-resume": (
        "Pick up where you left off",
        "When you reopen a game on Android, choose whether to resume a saved state or start the game normally.",
        "Android startup", "saves/#android-startup",
    ),
    "link-cable": (
        "Play together over a network",
        "Open a link-compatible game on each device. Choose Listen on one, then connect from the other using the same port. Either player can use Android or desktop.",
        "Connect two games", "technical/#network-link-cable",
    ),
    "android-cable": (
        "Join a game from your phone",
        "Pause your game and open Peripherals. Enter the other player’s address, tap Connect and resume both games. Opening the menu pauses your partner too.",
        "Set up a link on Android", "android/#network-link-cable",
    ),
    "mobile-adapter": (
        "Mobile Adapter GB",
        "Connect a compatible game on desktop or Android. Choose the device color, set a peer-to-peer port or enter a relay address.",
        "Set up the adapter", "technical/#mobile-adapter-gb",
    ),
    "play+play-dmg": (
        "One game, two screens",
        "Cloudrise draws the same sunrise in full color and in the original Game Boy’s four shades. Both player windows are shown at their original size.",
        "Choose a model", "guide/#choosing-hardware",
    ),
    "speed-menu+game-menu": (
        "Controls within reach",
        "Change the playback speed from the Emulation menu. Press Escape during windowed play for quick access to save states, screenshots and the debugger.",
        "Player controls", "guide/#default-controls",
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
          </div>
        </section>""")
    return f"""
    <section class="hero">
      <div class="wrap">
        <h1><img src="assets/title.svg" alt="vibeEmu" width="246" height="45"></h1>
        <p>A Game Boy and Game Boy Color emulator for desktop and Android.</p>
        <div class="actions">
          <a class="button" href="get/">{icon("save")} Get vibeEmu</a>
          <a class="button secondary" href="guide/">{icon("book")} User guide</a>
        </div>
      </div>
    </section>
    <section class="wrap showcase" id="screenshots" aria-labelledby="gallery-title">
      <div class="section-head">
        <h2 id="gallery-title">Screenshots</h2>
        <nav class="choices" aria-label="Screenshot categories">{"".join(choices)}</nav>
      </div>
      {"".join(slides)}
    </section>
    <section class="wrap discover" aria-label="Accuracy and development">
      <div>
        <h2>Emulation accuracy</h2>
        <p>vibeEmu passes <strong>{report.passed:,} of {report.total:,}</strong> ROM test cases across {len(report.suites)} suites. See how it handles sprite timing, sound, cartridge clocks and more.</p>
        {arrow("accuracy/", "Explore the test results")}
      </div>
      <div>
        <h2>ROM hacking</h2>
        <p>Which instruction moves the balloon? Follow a button press from the D-pad to a byte in memory using the debugger and Cloudrise’s RGBDS symbols.</p>
        {arrow("rom-hacking/", "Trace a button press")}
      </div>
    </section>
    <section class="story">
      <div class="wrap">
        <div>
          <h2>About the project</h2>
          <p>Vulcandth built vibeEmu as a personal experiment in vibe coding, to learn Rust and explore how AI handles emulator development.</p>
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
      <p class="lead" id="availability">Build the app from source. The demo ROM is ready to download and works in other Game Boy emulators too.</p>
      <section hidden id="binaries" aria-labelledby="packages">
        <h2 id="packages">Desktop downloads</h2>
        <p></p><ul class="peers"></ul>
      </section>
      <section class="download">
        <div>
          <h2>Build the app</h2>
          <p>Install Rust and the tools for your platform. The source includes the desktop and Android apps, the Rust core and Cloudrise.</p>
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
      <p>SameBoy and BGB helped inspire vibeEmu. If you’re looking for an emulator to play games or study the hardware, give these projects a look.</p>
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
      <p class="lead">Start with something you can see in the game. In Cloudrise, pressing Right nudges the balloon across the sky. Let’s find the instruction that moves it.</p>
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
