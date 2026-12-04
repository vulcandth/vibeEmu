#!/usr/bin/env bash
# Build the source-only Shootout proposals into the integration test cache.
# Requires Linux x86-64, curl, git, make, a C compiler, Python 3 and Pillow.
set -eu
dest="$(cd "$(dirname "$0")/.." && pwd)/crates/vibe-emu-core/test_roms/shootout"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$dest"

rgbds() {
    local version="$1" sha="$2" dir="$work/rgbds-$1"
    mkdir "$dir"
    curl -fsSL --retry 3 "https://github.com/gbdev/rgbds/releases/download/v$version/rgbds-$version-linux-x86_64.tar.xz" -o "$dir/tools.tar.xz"
    (cd "$dir" && echo "$sha  tools.tar.xz" | sha256sum -c - && tar -xf tools.tar.xz rgbasm rgblink rgbfix rgbgfx)
}
checkout() {
    git init -q "$work/$2"
    git -C "$work/$2" fetch -q --depth 1 "https://github.com/$1/$2.git" "$3"
    git -C "$work/$2" checkout -q --detach FETCH_HEAD
}
rgbds 0.6.1 cfaff18e0db0006863de921d6f5a10eb5fb04dba453f967955a8b0f30bc7ba5b
rgbds 0.8.0 06a157032be07745f6fec584fdb63bda84e453785d7b24cd71874e97e44128e3
checkout aaaaaa123456789 tpp1 1411e886d26a3f57ad9af743b083aadf03e7435d
checkout pinobatch little-things-gb 3fea6a7d4bc4426da948f470f7ae93a8e8fa3ef7
export PATH="$work/rgbds-0.6.1:$PATH"
make -C "$work/tpp1" ROMSIZE=3 RAMSIZE=2
(cd "$work/little-things-gb/redfromoam" && RGBDS="$work/rgbds-0.8.0/" sh mk.sh)
make -C "$work/little-things-gb/sgbears"
(cd "$work" && sha256sum -c <<'SHA'
2f06fd23119536b89e16f4e1c4c30cf4752b0d94413f813260d6ed83d0f15f87  tpp1/testrom.gb
b865b4d90f07bcc07c8c99f361196853c1e524127747ef66ae37416342ba47fa  little-things-gb/redfromoam/redfromoam.gb
043fa5da7e073faf237b1c0d971d9ac7379b4a292ed70a5d66698de452ac9659  little-things-gb/sgbears/sgbears.gb
SHA
)
# Use the author's palette conversion on the original illustrations. The GB
# image is rendered separately, so the test only compares the SNES border.
(cd "$work/little-things-gb/sgbears" && python3 - "$dest" <<'PY'
from pathlib import Path
import sys
from PIL import Image
sys.path.insert(0, "tools")
from v3conv import load_palette_file, quantizetopalette
art = Path("tilesets/v3")
with (art / "palette.txt").open() as f:
    colors = dict(load_palette_file(f))["outer"][0]
palette = Image.new("P", (1, 1))
palette.putpalette(bytes(c for rgb in colors + [colors[0]] * (256 - len(colors)) for c in rgb))
for name in ["papa_bear", "baby_bear", "mama_bear"]:
    with Image.open(art / (name + ".png")) as source:
        quantizetopalette(source.convert("RGB"), palette).convert("RGB").save(Path(sys.argv[1]) / (name + ".png"))
PY
)
cp "$work/tpp1/testrom.gb" "$dest/tpp1.gb"
cp "$work/little-things-gb/redfromoam/redfromoam.gb" "$work/little-things-gb/sgbears/sgbears.gb" "$dest/"
