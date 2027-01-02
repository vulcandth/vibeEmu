"""Compile the GitHub Pages branch from an adjacent checkout of vibeEmu."""
import argparse
from html import escape, unescape
from pathlib import Path
import re
import shutil
import struct

import markdown
import accuracy
import manual
from pages import BUILD, HARDWARE, PHOTO_CREDIT, REPO, WEB, about, arrow, get, home, icon, rom_hacking, social

OUT = Path(__file__).resolve().parents[1] / "docs"
POLICIES = {
    "privacy": "What vibeEmu stores on your device and what it shares during update checks, online play and RetroAchievements sessions.",
    "code-signing": "Verify a vibeEmu download, check signing fingerprints and review the release process.",
}
GUIDES = {
    **manual.PAGES,
    "guide": ("Desktop help", "HELP", "Open a game, learn the controls, save your progress and use the desktop tools."),
    "android": ("Playing on Android", "ANDROID", "Add games to your Android library, customize touch controls and move saves between devices."),
    "debugger": ("Debugger", "DEBUGGER", "Debug Game Boy code with breakpoints, watchpoints, the Event Viewer, the profiler and graphics and sound inspectors."),
    "saves": ("Save states", "SAVE_STATES", "Quick save, load and undo on desktop and Android. Learn how save states differ from battery saves."),
    "cheats": ("Cheat codes", "CHEATS", "Game Genie and GameShark formats, supported memory banks and automatic shutoff after a set number of frames."),
    "libretro": ("RetroArch", "LIBRETRO", "Build and install the vibeEmu core for RetroArch. Set up controllers, startup firmware, borders and saves."),
    "dmg07": ("Four Player Adapter", "DMG07", "Connect up to four Game Boys. See the DMG-07 protocol, clock measurements and limits."),
    "technical": ("Desktop reference", "DESKTOP", "Look up hardware models, keyboard shortcuts, link cable settings, file locations and the Rust API."),
}
TOP = [("start", "Getting started"), ("manual", "Manual"), ("debugger", "Debugger"),
       ("accuracy", "Accuracy"), ("about", "About")]


def link(url):
    """Keep guides local. Source links resolve against the docs folder on main."""
    path, sep, anchor = url.partition("#")
    for slug, (_, source, _) in GUIDES.items():
        if path == f"../{slug}/":
            return url
        if source and path == f"{source}.md":
            return f"../{slug}/" + sep + anchor
    if path in ("../get/", "../rom-hacking/", "../accuracy/"):
        return url
    if path.startswith("../"):
        dest = path.removeprefix("../")
        if dest == "examples/cloudrise/":
            return "../get/#cloudrise"
        if dest in ("examples/cloudrise/Cloudrise.gb", "examples/cloudrise/Cloudrise.sym"):
            return "../" + dest.removeprefix("examples/")
        kind = "tree" if dest.endswith("/") else "blob"
        return f"{REPO}/{kind}/main/{dest}{sep}{anchor}"
    return url


def md(source):
    # Only parse Markdown from a reviewed checkout.
    return markdown.markdown(source, extensions=["tables", "toc", "fenced_code", "sane_lists", "def_list"])


def write(name, data):
    target = OUT / name
    target.parent.mkdir(parents=True, exist_ok=True)
    data = "\n".join(line.rstrip() for line in data.splitlines())
    target.write_text(data.rstrip() + "\n", encoding="utf-8", newline="\n")


def copy(source, dest):
    path = OUT / dest
    path.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, path)


def photo(repo, prefix):
    def render(name, alt, eager=False):
        if name in HARDWARE:
            img, width, height = HARDWARE[name]
        else:
            source = repo / "docs/screenshots" / (name + ".png")
            img = f"screens/{name}.png"
            copy(source, img)
            width, height = struct.unpack(">II", source.read_bytes()[16:24])
        src = prefix + img
        label = escape(alt)
        lazy = "" if eager else ' loading="lazy"'
        return (f'<a class="photo" href="{src}" aria-label="Enlarge image. {label}">'
                f'<img src="{src}" alt="{label}" width="{width}" height="{height}"{lazy}>'
                f'<span>{icon("zoom")}</span></a>')
    return render


ADAPTER = """[Nintendo released the Mobile Adapter GB in Japan in 2001](https://www.nintendo.co.jp/kessan/annual0603e.pdf#page=13).
One end plugged into a Game Boy Color or Game Boy Advance. The other
plugged into a mobile phone. A game could dial another player or go
online through a service called Mobile System GB.

ADAPTER_PHOTO

In the Japanese edition of Pokémon Crystal, you could battle a friend
over the phone or leave a Pokémon at the Trade Corner and check back
later for a trade. [Nintendo ended the service on December 14, 2002](https://www.nintendo.co.jp/n07/index.html).

The [cable color](https://bulbapedia.bulbagarden.net/wiki/Mobile_Game_Boy_Adapter)
identified the phone type. Nintendo sold blue, red and yellow models.
The company announced a green model but did not sell it.

ADAPTER_COLORS

### Using the adapter today

vibeEmu emulates the adapter on desktop and Android using
[libmobile](https://github.com/REONTeam/libmobile). Your internet
connection takes the place of the phone. You need a compatible game
and a service that supports the feature you want to use.
A game's ordinary link cable mode uses the [network link cable](#network-link-cable).

### REON projects

The [REON Team](https://github.com/REONTeam) is rebuilding Mobile System GB.
Their [talk and slides](https://archive.fosdem.org/2024/schedule/event/fosdem-2024-1718-a-game-boy-and-his-cellphone/)
show the hardware and how the games used it.

- [reon](https://github.com/REONTeam/reon) contains the game servers, including the Trade Corner.
- [mobile-relay](https://github.com/REONTeam/mobile-relay) connects two players for a direct call.
- [libmobile-bgb](https://github.com/REONTeam/libmobile-bgb) lets you try the adapter with BGB.
- [Archived pages](https://github.com/REONTeam/pages) show what players could browse on the original service.

### Adapter settings"""


def article(repo, slug, name, source):
    shot = photo(repo, "../")
    if source:
        raw = (repo / f"docs/{source}.md").read_text(encoding="utf-8").split("\n", 1)[1]
        source_url = f"{REPO}/blob/main/docs/{source}.md"
    else:
        raw = manual.source(slug)
        source_url = f"{REPO}/tree/gh-pages/manual"
    if slug == "guide":
        raw = raw.replace("Select Mobile Adapter instead for games that use it.", "See [Mobile Adapter GB and REON projects](DESKTOP.md#mobile-adapter-gb) for games that use a phone.")
        raw = raw.replace("Use the topic list above to browse.", "Open Help → vibeEmu Help in the app to browse topics.")
        raw = re.sub(r"(?<=\w) >[ \n]+", " → ", raw)
        raw = ("[Getting started](../start/) · [Technical manual](../manual/) · [Android](ANDROID.md)\n\n"
               + raw
               .replace("### Picture size", "[All keyboard shortcuts](DESKTOP.md#default-controls)\n\n### Picture size")
               .replace("### Quick save and undo", "[More about save states](SAVE_STATES.md)\n\n### Quick save and undo")
               .replace("### Printing a picture", "![System and boot settings for the built-in ROM](screenshots/system-boot.png)\n\n[Startup options and palettes](DESKTOP.md#hardware-and-boot-roms)\n\n### Printing a picture")
               .replace("## The debugger", "## The debugger\n\n[Debugger walkthrough](DEBUGGER.md)"))
    if slug == "android":
        # Give standalone portrait captures the same scale and captions as
        # the phone strips, regardless of the surrounding guide text.
        def phone_link(match):
            src = match[1]
            with (repo / "docs" / src).open("rb") as image:
                width, height = struct.unpack(">II", image.read(24)[16:])
            return match[0][1:] if height > width else match[0]

        raw = re.sub(r"(?m)^!\[[^\n]+\]\((screenshots/[\w-]+\.png)\)$", phone_link, raw)
        raw = raw.replace("## Mobile Adapter GB\n", "## Mobile Adapter GB\n\n[Original hardware and REON projects](DESKTOP.md#mobile-adapter-gb)\n")
        # The screenshot tooling belongs in the contributor guide on GitHub.
        raw = raw.split("## Verify the player", 1)[0]
    if slug == "debugger":
        raw = ("The desktop debugger takes inspiration from [BGB](https://bgb.bircd.org/). "
               "The [Emulicious](https://emulicious.net/) Event Viewer inspired the timeline of hardware events.\n\n" + raw)
        raw = raw.replace("## Trace the water effect", "![Cloudrise in the Develop workspace](screenshots/develop.png)\n\n## Trace the water effect")
    if slug == "technical":
        raw = raw.replace("## Mobile Adapter GB\n", "## Mobile Adapter GB\n\n" + ADAPTER + "\n")
        core = (repo / "crates/vibe-emu-core/README.md").read_text(encoding="utf-8")
        example = re.search(r"```toml.*?```rust.*?\n```", core, re.S)[0]
        example = example.replace("## Run a frame", "### Run a frame")
        raw += f"""

## Rust library

[vibe-emu-core](https://crates.io/crates/vibe-emu-core) runs with the Rust standard library alone.
The host application provides input, display, audio output and real-time pacing.\n[Trace a button press in the demo ROM](../rom-hacking/) or follow the example below.
See the [API documentation](https://docs.rs/vibe-emu-core/) and [core guide](../crates/vibe-emu-core/README.md).

{example}

## Testing and accuracy

The [ROM test results](../accuracy/) describe which ROMs the emulator passes
and where it still falls short. Even a passing test can miss hardware behavior.
See [how to run the tests]({BUILD}#running-tests) and [performance measurements](../docs/PERFORMANCE.md).
"""
    html = md(raw)
    if slug == "debugger":
        # Keep the existing fragment in links to the worked example.
        html = html.replace('id="trace-the-water-effect">Trace the water effect',
                            'id="trace-the-water-effect">Find a scroll register write')
    html = re.sub(r'href="([^"]+)"', lambda m: f'href="{link(m[1])}"', html)
    html = re.sub(r'<img alt="([^"]+)" src="screenshots/([\w-]+)\.png" />',
                  lambda m: shot(m[2], unescape(m[1])), html)
    html = re.sub(r'<a href="screenshots/([\w-]+)\.png">',
                  lambda m: f'<a class="inspect" href="../screens/{m[1]}.png">', html)
    if slug == "android":
        # Turn a whole line of screenshot links into a strip of related
        # pictures. Leave mixed links and ordinary guide prose untouched.
        def strip(match):
            cards = []
            for filename, label in re.findall(r'<a class="inspect" href="../screens/([\w-]+)\.png">([^<]+)</a>', match[0]):
                cards.append(f'<figure>{shot(filename, unescape(label))}<figcaption>{label}</figcaption></figure>')
            return '<div class="phone-shots">' + "".join(cards) + '</div>'
        html = re.sub(r'<p>(?:<a class="inspect" href="../screens/[\w-]+\.png">[^<]+</a>(?: · )?)+</p>', strip, html)
    for filename in re.findall(r'href="../screens/([\w-]+\.png)"', html):
        copy(repo / "docs/screenshots" / filename, "screens/" + filename)
    html = html.replace("<table>", '<div class="table" role="region" aria-label="Reference table" tabindex="0"><table>').replace("</table>", "</table></div>")
    if slug == "technical":
        setup = shot("mobile-system", "A mobile phone connected to a Game Boy Color by a red Mobile Adapter GB")
        colors = shot("adapter-colors", "Blue PDC cable, red DDI Pocket cable and yellow cdmaOne cable")
        html = html.replace("<p>ADAPTER_PHOTO</p>", f'<figure class="device">{setup}<figcaption>{PHOTO_CREDIT}</figcaption></figure>')
        html = html.replace("<p>ADAPTER_COLORS</p>", f'<figure class="device">{colors}<figcaption>Mobile Adapter GB cable types</figcaption></figure>')
    headings = re.findall(r'<h([23]) id="([^"]+)">(.+?)</h\1>', html)
    topics = "".join(f'<li class="level-{level}"><a href="#{id_}">{title}</a></li>\n'
                     for level, id_, title in headings)
    def permalink(match):
        level, anchor, title = match.groups()
        name = escape(unescape(re.sub(r"<[^>]*>", "", title)))
        return (f'<h{level} id="{anchor}">{title}'
                f'<a class="permalink" href="#{anchor}" aria-label="Link to {name}">#</a></h{level}>')

    html = re.sub(r'<h([23]) id="([^"]+)">(.+?)</h\1>', permalink, html)
    links = "".join(f'<li><a href="../{path}/">{title}</a></li>'
                    for path, (title, _, _) in GUIDES.items() if path != slug)
    return f"""
    <div class="wrap manual">
      <aside>
        <details open>
          <summary>On this page {icon("down")}</summary>
          <nav aria-label="Page sections">
            <label class="filter" hidden>{icon("search")}<input type="search" aria-label="Search this page" placeholder="Search this page"></label>
            <p class="empty" role="status" hidden>No matching topics</p>
            <ul class="topics">{topics}</ul>
          </nav>
          <nav aria-label="Related documentation"><ul>{links}</ul></nav>
        </details>
      </aside>
      <article class="text article-{slug}">
        <h1>{name}</h1>
        {html}
        <div class="source">{arrow(source_url, "Page source")}<a href="#top">Back to top ↑</a></div>
      </article>
    </div>"""


def page(slug, name, description, content):
    error = slug == "404"
    root = "/vibeEmu/" if error else ("../" if slug else "./")
    path = slug + "/" if slug else ""
    title = (name + " · vibeEmu") if name else "vibeEmu · Game Boy and Game Boy Color emulator"
    current = slug
    nav = []
    for destination, label in TOP:
        active = ' aria-current="page"' if destination == current else ""
        nav.append(f'<a href="{root}{destination + "/" if destination else ""}"{active}>{label}</a>')
    canonical = '<meta name="robots" content="noindex">' if error else f'<link rel="canonical" href="{WEB}{path}">'
    script = f'<script type="module" src="{root}assets/downloads.js"></script>' if slug == "get" else ""
    active = ' aria-current="page"' if slug == "get" else ""
    write("404.html" if error else path + "index.html", f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{escape(title)}</title>
  <meta name="description" content="{escape(description)}">
  <meta name="theme-color" content="#fffaf5">
  <meta property="og:title" content="{escape(title)}">
  <meta property="og:description" content="{escape(description)}">
  <meta property="og:image" content="{WEB}screens/develop.png">
  {canonical}
  <link rel="icon" type="image/png" href="{root}assets/favicon.png">
  <link rel="preload" as="font" href="{root}assets/dm-sans.woff2" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="{root}assets/site.css">
  <script src="{root}assets/site.js" defer></script>
  {script}
</head>
<body id="top">
  <a class="skip" href="#main">Skip to content</a>
  <header>
    <div class="wrap bar">
      <a class="brand" href="{root}" aria-label="vibeEmu home"><img src="{root}assets/mark.png" width="39" height="39" alt="">vibeEmu</a>
      <nav id="navigation" aria-label="Main">
        {"".join(nav)}
      </nav>
      <div class="community">{social("Discord", root)}{social("GitHub", root)}</div>
      <a class="button small" href="{root}get/"{active} aria-label="Get vibeEmu" title="Get vibeEmu">{icon("save")} <span>Get vibeEmu</span></a>
      <button class="menu" hidden aria-expanded="false" aria-controls="navigation" aria-label="Menu">{icon("menu")}{icon("close")}</button>
    </div>
  </header>
  <main id="main">{content}
  </main>
  <footer>
    <div class="wrap">
      <a class="brand" href="{root}"><img src="{root}assets/mark.png" width="32" height="32" alt="">vibeEmu</a>
      <nav aria-label="Footer">
        <a href="{root}manual/">Technical manual</a>
        <a href="{root}about/">About</a>
        <a href="{REPO}/issues">Report a bug</a>
        <a href="https://docs.rs/vibe-emu-core/">Rust API</a>
        <a href="{REPO}/blob/main/LICENSE">License</a>
        <a href="{root}privacy/">Privacy policy</a>
        <a href="{root}code-signing/">Code signing policy</a>
        {social("Discord", root)}{social("GitHub", root)}
      </nav>
    </div>
  </footer>
  <dialog aria-labelledby="caption">
    <div class="lightbox">
      <div><p id="caption"></p><button aria-label="Previous screenshot" id="prev">{icon("prev")}</button><button aria-label="Next screenshot" id="next">{icon("next")}</button><button aria-label="Close" id="close" autofocus>{icon("close")}</button></div>
      <a id="full" title="Open original image"></a>
    </div>
  </dialog>
</body>
</html>""")


def build(repo):
    copy(OUT.parent / "policies/vibeEmu-release.asc", "code-signing/vibeEmu-release.asc")
    copy(repo / "gfx/app_icons/png/128x128.png", "assets/mark.png")
    copy(repo / "gfx/app_icons/png/32x32.png", "assets/favicon.png")
    copy(repo / "LICENSE", "cloudrise/LICENSE.txt")
    (OUT / ".nojekyll").touch()
    for suffix in ["gb", "sym"]:
        filename = f"Cloudrise.{suffix}"
        copy(repo / "examples/cloudrise" / filename, "cloudrise/" + filename)
    source = (repo / "README.md").read_text(encoding="utf-8")
    note = source.split("## About the project\n", 1)[1].split("<!-- about-page-excerpt:end -->", 1)[0]
    note = re.sub(r"^> ?", "", note, flags=re.M).replace("<!-- about-page-excerpt:start -->", "")
    report = accuracy.load(repo)
    page("accuracy", "Emulation accuracy", "Game Boy test ROM results by suite, with source links and remaining failures.", accuracy.page(report))
    page("rom-hacking", "ROM hacking", "Use RGBDS symbols and a memory watchpoint in the desktop debugger to find the code that moves a character.", rom_hacking())
    page("", "", "Game Boy and Game Boy Color emulator for Windows, macOS, Linux and Android. Includes a desktop debugger, Event Viewer and profiler.", home(photo(repo, ""), report))
    page("get", "Get vibeEmu", "Download vibeEmu for Windows, macOS, Linux, Android or RetroArch. Get the source code and demo ROM.", get())
    page("about", "About the project", "A note from Vulcandth about vibe coding, learning Rust and the people who inspired vibeEmu.", about(md(note)))
    for slug, description in POLICIES.items():
        policy = (OUT.parent / "policies" / f"{slug}.md").read_text(encoding="utf-8")
        title = policy.splitlines()[0].removeprefix("# ")
        page(slug, title, description, f'<article class="wrap narrow text">{md(policy)}</article>')
    for slug, (title, source, description) in GUIDES.items():
        page(slug, title, description, article(repo, slug, title, source))
    page("404", "Page not found", "This page could not be found.",
         f'<section class="wrap narrow"><h1>Page not found</h1>{arrow("/vibeEmu/", "Back to vibeEmu")}</section>')


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path, help="Path to the main branch checkout")
    build(parser.parse_args().repository.resolve())
