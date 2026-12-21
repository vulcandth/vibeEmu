"""Check the public tree, source links and cartridge without a network connection."""
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urljoin, urlsplit
import re
import sys

PUBLIC = Path(__file__).resolve().parents[1] / "docs"
BASE = "https://vulcandth.github.io/vibeEmu/"


class Document(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.links, self.ids, self.targets, self.headings = [], set(), set(), Counter()
        self.path = path
        data = path.read_text(encoding="utf-8")
        self.feed(data)
        self.close()
        assert self.targets <= self.ids, (path, self.targets - self.ids)
        assert self.headings["h1"] == 1, path
        assert "localhost" not in data and "127.0.0.1:48763" not in data
        assert not re.search(r"!?\[[^\]\n]+\]\(.*?\.md\)", data)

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
        for key in ("aria-controls", "aria-labelledby"):
            if key in attrs:
                self.targets.update(attrs[key].split())
        for key in ("href", "src"):
            if key in attrs:
                self.links.append(attrs[key])


def main(repo):
    files = {file.relative_to(PUBLIC).as_posix() for file in PUBLIC.rglob("*") if file.is_file()}
    documents = {name: Document(PUBLIC / name) for name in files if name.endswith(".html")}
    used = set()
    for slug, doc in documents.items():
        base = BASE + slug
        for ref in doc.links:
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
