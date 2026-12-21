"""Handwritten pages. The guides and the author's note come straight from main."""

from html import escape

REPO = "https://github.com/vulcandth/vibeEmu"
WEB = "https://vulcandth.github.io/vibeEmu/"
DISCORD = "https://discord.gg/nPUXg3PdcX"
BUILD = REPO + "/blob/main/BUILD.md"
COMMAND = "cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb"

# Screenshot stems, captions and deep links into the same guides we publish.
TOUR = [
    ("Play", "A window just for the game",
     "Steer the balloon in Cloudrise. Switch between Game Boy Color and the four shades of the original Game Boy, or hide the menus for a picture-only window.",
     "Player controls", "guide/#default-controls",
     [("play", "Game Boy Color", "Cloudrise running in color"),
      ("play-dmg", "Game Boy", "Cloudrise on the original Game Boy"),
      ("speed-menu", "Speed", "Choosing the playback speed during Cloudrise"),
      ("game-menu", "Game menu", "Pause, save and screenshot controls over the game")]),
    ("Debugger", "Step through a frame",
     "Pause on a named routine, follow a call or watch a byte change. Keep the game beside the code, or move an inspector to a second display.",
     "Open the debugger", "debugger/",
     [("develop", "Develop", "Cloudrise paused in Flight with registers, memory and the game preview"),
      ("develop-running", "Running", "Live registers beside the frozen instruction listing"),
      ("debugger-columns", "Columns", "A compact instruction listing with optional columns hidden"),
      ("condition", "Conditions", "A breakpoint checking the current scanline and register A"),
      ("watchpoints", "Watchpoints", "Read and write watchpoints in Cloudrise"),
      ("exceptions", "Exceptions", "Stops for CPU, memory, sprite and display events")]),
    ("Event Viewer", "Follow a ripple",
     "Pick a line on the water to find the scroll write that moved it. Jump from the event to the instruction and stop there on the next frame.",
     "Trace the water effect", "debugger/#trace-the-water-effect",
     [("event-scroll", "Scroll write", "A scroll write selected on the Event Viewer timeline"),
      ("event-interval", "Interval", "The time between two changes to the horizontal scroll register"),
      ("event-break", "Break", "The watchpoint stop four dots after the scroll write")]),
    ("Profiler", "Where did the frame go?",
     "Record one frame, compare routine costs and see which instructions take the most time. The walkthrough measures each call to Cloudrise’s Ripple routine.",
     "Measure a routine", "debugger/#measure-a-routine",
     [("profiler", "Routines", "Cloudrise routines ranked by time in the Profiler"),
      ("routine", "Instructions", "The individual instructions in Ripple"),
      ("call-tree", "Call tree", "The Flight and Scanline routines and the functions they call"),
      ("timing", "Timing", "Timing an interval from Scanline to ScrollLayer.done")]),
    ("Video", "Find the lighthouse tile",
     "Select a point on the map to find its tile and palette. Pick a sprite in the game preview to see its position, attributes and graphics.",
     "Inspect tiles and sprites", "debugger/#follow-a-tile-or-sprite",
     [("video-map", "BG map", "The lighthouse selected on the background map grid"),
      ("video-tiles", "Tiles", "Tile $B9 in the VRAM grid and its reference at $9911"),
      ("video-sprites", "OAM", "Sprite 17 and its position on the screen"),
      ("video-palettes", "Palettes", "Cloudrise background and sprite colors with their RGB555 values")]),
    ("Sound", "Listen to one channel",
     "Isolate the melody or the percussion. Freeze the four waveforms to compare samples while the game keeps playing.",
     "Explore the Sound Viewer", "debugger/#listen-to-one-sound-channel",
     [("sound", "Live channels", "The four sound channels while Cloudrise plays"),
      ("sound-frozen", "Solo and freeze", "A single channel in the frozen Sound Viewer"),
      ("sound-compact", "Compact view", "The Sound Viewer in a small window")]),
    ("Save states", "Return to the same moment",
     "Save a checkpoint, try a different route and undo a load if you change your mind. On Android, choose where to resume when you open the game.",
     "Manage save states", "saves/",
     [("save-states", "Desktop", "Desktop save state slots"),
      ("save-states-android-menu", "Android menu", "Quick actions in the Android pause menu"),
      ("save-states-android-resume", "Resume", "Resume options on Android")]),
    ("Mobile Adapter", "Mobile Adapter GB",
     "Connect a compatible game on desktop or Android. Choose the device color, set up a direct connection or use a relay, and check the phone number assigned to the adapter.",
     "Set up the adapter", "technical/#mobile-adapter-gb",
     [("mobile-adapter", "Peripherals", "Mobile Adapter settings including device color, DNS servers and relay")]),
]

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


def home(shot, report):
    choices, slides = [], []
    for i, (tab, title, caption, action, dest, shots) in enumerate(TOUR):
        choices.append(f'<a href="#view-{i}" id="tab-{i}">{tab}</a>')
        images = "".join(
            f'<figure>{shot(name, alt, eager=(i == 0 and j < 2))}<figcaption>{label}</figcaption></figure>'
            for j, (name, label, alt) in enumerate(shots)
        )
        slides.append(f"""
        <section class="slide" id="view-{i}">
          <div class="gallery set-{shots[0][0]}" role="group" aria-label="{tab} screenshots">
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
          <div class="description">
            <h3>{title}</h3>
            <p>{caption}</p>
            {arrow(dest, action)}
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
        <h2>ROM hacking with AI</h2>
        <p>Ask a coding agent to replay a tricky input, watch memory and find the instruction that moved your character. It can use the Rust library directly.</p>
        {arrow("rom-hacking/", "Try a sample prompt")}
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
        </div>
      </section>
      <section class="download demo" id="cloudrise">
        <div>
          <h2>Cloudrise</h2>
          <p>Fly a kitten’s balloon over the coast at sunrise. Use the D-pad to steer. This <a href="../cloudrise/LICENSE.txt">MIT-licensed</a> RGBDS demo has color and monochrome graphics and a four-channel soundtrack.</p>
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
    prompt = """Help me debug movement in my Game Boy ROM hack. Use the ROM and matching RGBDS .sym file in this project. Work locally and leave my ROM, source and saves untouched.

Build a small Rust program with vibe-emu-core 0.1.0. Load the ROM with Cartridge::try_from_bytes, choose the target hardware and find the input routine and player X coordinate in the symbols. If a label is unclear, ask me.

Save a checkpoint before the first controllable input poll. Replay it twice, once with no buttons and once holding Right. Watch writes to X and bound each run to 60 frames. Report the ROM bank and instruction address of the first differing write, the old and new values, and the matching source line if available. Give me the program and a command to repeat it. If you can’t reproduce the issue, show me where each run stopped."""
    return f"""
    <article class="wrap narrow hacking">
      <h1>ROM hacking with an AI agent</h1>
      <p class="lead">Which instruction moved your character one pixel too far? An AI coding agent can use <a href="https://crates.io/crates/vibe-emu-core/0.1.0">vibe-emu-core</a> directly from Rust to replay an input, watch memory and find the write.</p>
      <h2>A prompt to try</h2>
      <p>Give your agent access to the project and a matching ROM and symbol file. Add the model, the names of any routines you know and the steps that trigger the bug.</p>
      <pre data-copy="Copy prompt" class="prompt">{escape(prompt)}</pre>
      <h2>Try it on Cloudrise</h2>
      <p>The demo’s <code>Steer</code> routine reads the D-pad. The <a href="../examples/steering.rs" download="main.rs">Rust example</a> uses the symbols to stop just before that read on a Game Boy Color. It saves the machine, runs to <code>DrawBalloon</code> and then replays the same moment with Right held.</p>
      <div class="probe" aria-label="Cloudrise balloon position">
        <table>
          <thead><tr><th scope="col">Input</th><th scope="col">Balloon X</th><th scope="col">First write</th></tr></thead>
          <tbody>
            <tr><th scope="row">Neutral</th><td>40 → 40</td><td>None</td></tr>
            <tr><th scope="row">Right</th><td>40 → 41</td><td><code>00:0267</code></td></tr>
          </tbody>
        </table>
      </div>
      <p><a href="{REPO}/blob/main/examples/cloudrise/cloudrise.asm#L197-L218">In the source</a>, <code>inc [hl]</code> adds one to <code>wX</code> at <code>$C0A3</code>. You can open the same ROM in the <a href="../debugger/">desktop debugger</a> and set a write watchpoint there to see it happen.</p>
      <h2>Run it yourself</h2>
      <ol>
        <li>Use Rust 1.88 or newer. Run <code>cargo new cloudrise-check</code> and enter that directory.</li>
        <li>Save <a href="../cloudrise/Cloudrise.gb" download>Cloudrise.gb</a> and <a href="../cloudrise/Cloudrise.sym" download>Cloudrise.sym</a> alongside <code>Cargo.toml</code>. Replace <code>src/main.rs</code> with the <a href="../examples/steering.rs" download="main.rs">example program</a>.</li>
        <li>Run these commands in the directory with the ROM.</li>
      </ol>
      <pre><code>cargo add vibe-emu-core@=0.1.0
cargo run</code></pre>
      <p>The program reads the ROM and symbols into memory. It uses no window, audio device or battery save. If you adapt it for a different game, update the bank numbers and symbols together.</p>
      <div class="source">{arrow("https://docs.rs/vibe-emu-core/0.1.0/vibe_emu_core/", "Explore the Rust API")}{arrow("../technical/#rust-library", "Run a frame")}</div>
    </article>"""
