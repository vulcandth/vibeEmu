# Cloudrise

Fly the kitten’s balloon over a lighthouse at sunrise. Use the D-pad to
steer. The ROM works on both the original Game Boy and Game Boy Color.
The code, tile art, sprites and music are original and shared under the
[project’s MIT license](../../LICENSE).

![Cloudrise in the Game Boy Color player](../../docs/screenshots/play.png)
![The same scene on the original Game Boy](../../docs/screenshots/play-dmg.png)

Run either command from the workspace root to try the color or
four-shade version.

```sh
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model dmg
```

Keep `Cloudrise.sym` beside the ROM to see routine and data names in the
debugger. The [walkthrough](../../docs/DEBUGGER.md) follows a ripple
from the Event Viewer to the instruction that moved it.

## Rebuild

The ROM and symbols are included so desktop tests and screenshot builds
need no assembler. With RGBDS 1.0.0 on PATH, check both this demo and the
debugger fixture from the repository root. Add `--write` to regenerate them.

```sh
python scripts/check_desktop_roms.py
```

To rebuild only Cloudrise, run these commands in this directory.

```sh
rgbasm -Wall -Werror -o ../../target/cloudrise.o cloudrise.asm
rgblink -n Cloudrise.sym -o Cloudrise.gb ../../target/cloudrise.o
rgbfix -v -p 0 -t CLOUDRISE -c Cloudrise.gb
```

Create `../../target` first if you have never built the workspace. Use
`cargo test -p vibe-emu-ui visual_tests` after a change.

## Things to inspect

* Open **Sound Viewer** and solo Wave to hear the bass line of
  “Headwind”. Pulse 1 plays the melody, Pulse 2 plays an arpeggio on
  the right, and Noise plays drums on the left. Each sixteenth note
  lasts eight VBlanks. The 16-bar score in [music.asm](music.asm) loops
  after 2,048 frames. Right-click a graph to follow its register writes
  in the Event Viewer.
* In Event Viewer, select **None** under Sources, then enable **SCX**.
  Watch the clouds and the water move at different rates. Select the
  change on line 123 and follow it into `ScrollLayer.wait`. Choose
  **Set start** and press **Down** to measure the 912 dots to line 125.
* In Profiler, record one frame. Look for one VBlank, 27 visits to the
  `Scanline` interrupt handler and 25 calls to `Ripple`. Its ten instructions
  before the return take 64 dots. Including the return brings that to 80.
* In Timing, enter `Scanline` for both endpoints and record several frames.
  Two successive water updates are two scanlines, or 912 dots, apart.

![The four channels playing Headwind in Sound Viewer](../../docs/screenshots/sound.png)

See [desktop screenshots](../../docs/screenshots/README.md) to reproduce
these captures or build an offline gallery.
