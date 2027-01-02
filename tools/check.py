"""Check the public tree, source links and cartridge without a network connection."""
from collections import Counter
from hashlib import sha256
from html.parser import HTMLParser
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urljoin, urlsplit
import re
import sys
import struct

import accuracy
import manual
from pages import APP_VERSION, ARTIFACTS, DISCORD, HARDWARE, NOTES, PACKAGES, PAIRS, PHOTO_CREDIT, CORES, RELEASE, REON, REPO, TOUR

PUBLIC = Path(__file__).resolve().parents[1] / "docs"
BASE = "https://vulcandth.github.io/vibeEmu/"


class Document(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.links, self.ids, self.targets, self.headings = [], set(), set(), Counter()
        self.photos = {}
        self.path = path
        data = path.read_text(encoding="utf-8")
        self.feed(data)
        self.close()
        assert self.targets <= self.ids, (path, self.targets - self.ids)
        assert self.headings["h1"] == 1, path
        assert "localhost" not in data and "127.0.0.1:48763" not in data
        assert not re.search(r"!?\[[^\]\n]+\]\(.*?\.md\)", data)
        body, _, footer = data.partition("<footer>")
        for slug, label in (("privacy", "Privacy policy"), ("code-signing", "Code signing policy")):
            assert f'/{slug}/">{label}</a>' in footer, (path, label)
        if path.parent.name == "get":
            assert 'href="../code-signing/">Code signing policy' in body, path
        if path.parent.name == "code-signing":
            assert f'href="{BASE}privacy/">Privacy policy' in body, path

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag.startswith("h"):
            self.headings[tag] += 1
        if "id" in attrs:
            assert attrs["id"] not in self.ids, (self.path, attrs["id"])
            self.ids.add(attrs["id"])
        if tag == "img":
            for key in ("width", "height", "alt"):
                assert key in attrs, (self.path, attrs)
            assert not urlsplit(attrs["src"]).netloc, (self.path, attrs)
            if "screens/" in attrs["src"]:
                assert attrs["alt"], (self.path, attrs)
            if "screens/" in attrs["src"] or attrs["src"].startswith("assets/banner-"):
                self.photos[attrs["src"]] = int(attrs["width"]), int(attrs["height"])
        for key in ("aria-controls", "aria-labelledby"):
            if key in attrs:
                self.targets.update(attrs[key].split())
        for key in ("href", "src"):
            if key in attrs:
                self.links.append(attrs[key])


def check_tour(documents):
    home = documents["index.html"]
    keys = set()
    for i, (tab, frames) in enumerate(TOUR.items()):
        assert frames, tab
        assert {f"tab-{i}", f"view-{i}"} <= home.ids
        for name, title, alt in frames:
            keys.add(name)
            assert title and alt
            if name in HARDWARE:
                path, width, height = HARDWARE[name]
                assert path in home.links and f"../{path}" in documents["technical/index.html"].links
                assert width and height
                continue
            src = f"screens/{name}.png"
            assert src in home.photos
            if tab == "Play":
                expected = (512, 496) if name.startswith("play-sgb") else (320, 336)
                assert home.photos[src] == expected, src
            if tab == "Android":
                width, height = home.photos[src]
                assert height > width >= 320, src
    for filename in ("index.html", "technical/index.html"):
        document = documents[filename]
        assert REON in document.links
        assert PHOTO_CREDIT in document.path.read_text(encoding="utf-8")
    for project in ("libmobile", "reon", "mobile-relay", "libmobile-bgb", "pages"):
        assert REON + "/" + project in documents["technical/index.html"].links
    assert "SGB" not in TOUR
    assert {"play", "play-dmg", "play-sgb", "play-sgb-color"} <= {name for name, _, _ in TOUR["Play"]}
    for tab in PAIRS:
        frames = [name for name, _, _ in TOUR[tab]]
        paired = set()
        for a, b in zip(frames, frames[1:]):
            key = f"{a}+{b}"
            if key in NOTES:
                assert a not in paired and b not in paired, key
                paired.update((a, b))
                keys.add(key)
        assert paired == {name for name in frames if not name.startswith("play-sgb")}, tab
    retroarch = documents["libretro/index.html"]
    assert {"install", "controls", "core-options", "saves", "build-from-source"} <= retroarch.ids
    guide = documents["android/index.html"]
    assert "verify-the-player" not in guide.ids
    assert {"updates", "your-library", "play-and-pause", "set-up-your-controls",
            "edit-the-layout", "add-or-remove-buttons", "update-a-game-that-needs-a-save-patch"} <= guide.ids
    for editor in ("controls", "arrange", "palette"):
        width, height = guide.photos[f"../screens/android-tablet-{editor}.png"]
        assert width > height >= 480
    phone_shots = {name for name, _, _ in TOUR["Android"]}
    assert {"android-controls", "android-arrange", "android-unlink", "android-turbo"} <= phone_shots
    assert all(f"../screens/{name}.png" in guide.photos for name in phone_shots)
    codes = documents["cheats/index.html"]
    assert {"game-genie", "gameshark", "set-a-duration", "try-the-demo-rom"} <= codes.ids
    assert "../cloudrise/Cloudrise.gb" in codes.links
    assert {"cheats", "cheat-editor", "android-cheats", "android-cheat-editor"} <= {name for name, _, _ in TOUR["Cheats"]}
    for page in ("technical", "android", "manual"):
        assert "../cheats/" in documents[f"{page}/index.html"].links
    states = {name for name, _, _ in TOUR["Save states"]}
    assert {"android-details", "save-states-android-resume", "android-in-game-save", "android-restore-progress"} <= states
    assert all(f"../screens/{name}.png" in guide.links for name in states if "android" in name)
    for page, cable, room in (("android", "android-cable", "android-room"), ("technical", "link-cable", "four-player")):
        doc = documents[f"{page}/index.html"]
        for anchor, image in (("network-link-cable", cable), ("four-player-adapter", room)):
            assert anchor in doc.ids and f"../screens/{image}.png" in doc.photos
    assert "network-rooms" in documents["dmg07/index.html"].ids
    for name, _, _ in TOUR["Printer"]:
        page = "android" if name.startswith("android-") else "technical"
        doc = documents[f"{page}/index.html"]
        assert "game-boy-printer" in doc.ids and f"../screens/{name}.png" in doc.photos
    html = (PUBLIC / "index.html").read_text(encoding="utf-8")
    banner = html.split('<section class="hero">', 1)[1].split("</section>", 1)[0]
    assert f"v{APP_VERSION}" in banner
    assert all(f'href="{target}/"' in banner for target in ("get", "start"))
    assert len(re.findall(r'src="assets/banner-[^"]+[.]png"', banner)) == 3
    assert keys == NOTES.keys() and all(all(note) for note in NOTES.values())
    assert len({note[0] for note in NOTES.values()}) == len(keys)
    assert Counter(re.findall(r'data-view="([^"]+)"', html)) == Counter(keys)
    for doc in documents.values():
        assert DISCORD in doc.links and REPO in doc.links
        for src, size in doc.photos.items():
            path = doc.path.parent / src
            expected = struct.unpack(">II", path.read_bytes()[16:24])
            assert size == expected, (src, expected, size)


def check_accuracy(repo):
    report = accuracy.load(repo)
    summary = f"{report.passed:,} of {report.total:,}"
    home = (PUBLIC / "index.html").read_text(encoding="utf-8")
    intro, gallery = home.split('id="screenshots"', 1)
    assert summary in intro and "Desktop debugger" in intro
    assert all(os in intro for os in ("Windows", "macOS", "Linux", "Android"))
    assert "demo ROM" in gallery.split('class="choices"', 1)[0]
    assert "Cloudrise" not in intro
    setup = (PUBLIC / "get/index.html").read_text(encoding="utf-8")
    app, sample = setup.split('id="cloudrise"', 1)
    assert "Open ROM" in app and "Add game" in app and "Cloudrise" not in app
    assert re.fullmatch(re.escape(REPO) + r"/releases/tag/app-v\d+\.\d+\.\d+", RELEASE) and RELEASE in app
    assert "Cloudrise.gb" in sample and "Cloudrise.sym" in sample
    # Attribution belongs next to the tools, even when their slides rotate.
    for tab, source in (("Debugger", "https://bgb.bircd.org/"),
                        ("Event Viewer", "https://emulicious.net/")):
        panel = gallery.split(f'aria-label="{tab} screenshots"', 1)[1].split("</section>", 1)[0]
        assert source in panel, tab
    content = (PUBLIC / "accuracy/index.html").read_text(encoding="utf-8")
    assert accuracy.page(report).strip() in content
    assert content.count('<th scope="row">') == len(report.suites)
    assert all(name not in content for name in ("Unit Tests", "Integration Tests", "Doc Tests"))
    print(f"Checked {summary} passes across {len(report.suites)} ROM suites.")


def main(repo):
    public_key = (PUBLIC / "code-signing/vibeEmu-release.asc").read_bytes()
    assert public_key == (PUBLIC.parent / "policies/vibeEmu-release.asc").read_bytes()
    # Pin the reviewed public export. Never publish arbitrary keyring contents.
    assert sha256(public_key).hexdigest() == "1b9feb6d121af2adf3f94046ef4781bf9894a7379e04a2d956058155fd7631db"
    assert "0405 457C FC0D 21B3 8A90 522C 0261 7209 A0F1 6F4E" in (PUBLIC / "code-signing/index.html").read_text(encoding="utf-8")
    files = {file.relative_to(PUBLIC).as_posix() for file in PUBLIC.rglob("*") if file.is_file()}
    documents = {name: Document(PUBLIC / name) for name in files if name.endswith(".html")}
    check_tour(documents)
    manual.check(repo, documents)
    apps = {ARTIFACTS + filename for _, packages, _ in PACKAGES for _, filename in packages}
    assert len(apps) == 11
    assert {label: len(files) for label, files, _ in PACKAGES} == {
        "macOS": 2, "Windows": 4, "Linux": 4, "Android": 1,
    }
    cores = {ARTIFACTS + filename for _, packages, _ in CORES for _, filename in packages}
    assert len(cores) == 6
    assert apps | cores | {ARTIFACTS + "SHA256SUMS.txt"} <= set(documents["get/index.html"].links)
    check_accuracy(repo)
    used = set()
    for slug, doc in documents.items():
        base = BASE + slug
        for ref in doc.links:
            if slug == "privacy/index.html" and ref.startswith("mailto:"):
                assert re.fullmatch(r"mailto:[\w.+-]+@[\w.-]+\.\w+", ref), ref
                continue
            url = urljoin(base, ref)
            parts = urlsplit(url)
            assert parts.scheme == "https", (slug, ref)
            path = unquote(parts.path)
            if parts.netloc == "github.com" and path.startswith("/vulcandth/vibeEmu/"):
                source = re.match(r"/vulcandth/vibeEmu/(?:tree|blob)/main/(.+)", path)
                if source:
                    target = repo / source[1]
                    assert target.exists(), target
                    if parts.fragment and target.suffix == ".md":
                        names = re.findall(r"^#+ (.*)$", target.read_text(encoding="utf-8"), re.M)
                        ids = {re.sub(r"[^\w -]", "", name.lower()).replace(" ", "-") for name in names}
                        assert unquote(parts.fragment) in ids, ref
            if parts.netloc != "vulcandth.github.io":
                continue
            assert path.startswith("/vibeEmu/"), ref
            name = path.removeprefix("/vibeEmu/") + ("index.html" if path.endswith("/") else "")
            assert name in files, (slug, name)
            if name != slug:
                used.add(name)
            if parts.fragment:
                assert unquote(parts.fragment) in documents[name].ids, (slug, ref)
    for url in re.findall(r'url\(["\']?([^"\')]+)', (PUBLIC / "assets/site.css").read_text()):
        asset = "assets/" + url
        assert asset in files, url
        used.add(asset)
    assert files - used == {"404.html", ".nojekyll"}, files - used
    for name in used:
        node = PurePosixPath(name)
        if node.parent.name == "screens":
            original = repo / "docs/screenshots" / node.name
        elif name == "cloudrise/LICENSE.txt":
            original = repo / "LICENSE"
        elif node.parent.name == "cloudrise":
            original = repo / "examples/cloudrise" / node.name
        else:
            continue
        assert original.read_bytes() == (PUBLIC / name).read_bytes(), name
    print(f"Checked {len(documents)} pages, {sum(len(doc.links) for doc in documents.values())} URLs and {len(files)} files.")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
