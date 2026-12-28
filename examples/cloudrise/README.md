# Cloudrise

The lighthouse keeper has a boat to catch. Pilot a kitten’s mail balloon,
collect the winged letters and drop them onto the sailboat before time runs
out. Three routes take you from sunrise to moonlight. The 32 KiB cartridge
runs on Game Boy, Game Boy Color and Super Game Boy.

![Air Mail title screen](title.png)
![A winged letter over the bay at sunset](sunset.png)
![Diving toward the boat on the night route](night.png)
![A printed Silver Wings postcard](postmark.png)

## Air Mail

Press **Start** on the title screen. Read the controls and press **Start**
again to take off. You have 30 seconds on each route. Deliver 3 letters
on the first, 4 on the second and 5 on the last.

| Control | Action |
| --- | --- |
| D-pad | Steer. Touch a winged letter to pick it up. |
| A | Drop the letter from your basket. Aim ahead of the boat. |
| Hold B during a drop | Dive straight down at three times the speed. |
| Start | Pause or resume. Press B while paused to return to the title. |

You start each route with a letter. **MAIL** counts how many you still
need to deliver. The arrows show which way the wind will carry the next
letter. A dash means calm air. Watch the direction after each delivery.
If you miss, fly out for a replacement.

Each delivery earns 10 points. A center hit adds 10. Keeping the wings
open for the entire drop adds another 10. Each previous hit in the same
streak adds 10, up to 30. A miss or a new route ends the streak.

Finish all three routes for Bronze Wings. Silver needs 340 points,
Gold needs 450 and a perfect flight earns 540. Press **A** at the finish
to print a postcard with your award and score. **Start** tries again.
The best score lasts until you reset the cartridge or turn it off.

## Free flight

Press **B** on the title screen to hide the menus. Steer with the D-pad.
Press **A** to print the view or **B** to return. The code, pixel art and
music are original and shared under the [project’s MIT license](../../LICENSE).

![Cloudrise in the Game Boy Color player](../../docs/screenshots/play.png)
![The same scene on the original Game Boy](../../docs/screenshots/play-dmg.png)

![Super Game Boy with a seaside frame and four palettes](../../docs/screenshots/play-sgb.png)

From the workspace root, choose a model.

```sh
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model dmg
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model sgb
```

Keep `Cloudrise.sym` beside the ROM to see routine and data names in the
debugger. The [walkthrough](../../docs/DEBUGGER.md) follows a ripple
from the Event Viewer to the instruction that moved it.

## Send a postcard

On desktop, choose **Tools → Peripherals → Game Boy Printer**. On Android,
open **Print gallery** from the pause menu and turn on **Game Boy Printer**.
In free flight, steer the balloon into position and press **A** once. A gull appears over the water
for each strip of paper. When the flock leaves, open **Print gallery** to see
the postcard. Try a few different positions and pick a favorite.

![Cloudrise postcards from three points along the flight](../../docs/screenshots/print-gallery.png)

The [post office](postcard.asm) composes a 160 × 144 scene in working RAM,
rounds the balloon to the nearest tile and sends nine strips over the
serial port. Set a breakpoint at `PrinterPacket` to inspect the command
in A, the length in BC and the data at HL.

## Super Game Boy

In **Emulation → System & Boot**, choose **Super Game Boy** or **Super Game Boy 2**
and reload Cloudrise. Watch the silk change color as you steer through the
sky. The adapter assigns palettes to regions of the screen, so a balloon
crossing a boundary can wear two colors at once.

The [adapter code](adapter.asm) briefly requests two controllers with
`MLT_REQ` to detect the host. It returns to one player, freezes the picture
and uploads the [coastal border](border.asm) through `CHR_TRN` and `PCT_TRN`.
In the debugger, set a breakpoint at `SendPacket` and inspect the bytes
at HL. The final `ATTR_LIN` packet chooses the color bands before
`MASK_EN` reveals the game.

For full Game Boy Color graphics inside the same frame, try **SGB + CGB**
(`--model cgb-sgb`) to run the commands live or **CGB + initial SGB border**
(`--model cgb-sgb-border`) to import just the border at startup.

![Game Boy Color playing with the imported border](../../docs/screenshots/play-sgb-color.png)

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
rgbfix -v -p 0 -t CLOUDRISE -c -s -l 0x33 -k 00 Cloudrise.gb
```

Create `../../target` first if you have never built the workspace. Use
`cargo test -p vibe-emu-ui visual_tests` after a change.

## Things to inspect

* During Air Mail, watch `Waterline` in [harbor.asm](harbor.asm).
  The top 96 lines use signed background tiles. In the bay, alternate
  pairs of lines sample the coast and the balloon in reverse order.
  One pair uses the second map. The next switches to unsigned tile
  numbers so the background can reuse the same 40 tiles as the balloon
  sprites. The reflection uses no additional objects. Line 128 switches
  to the window for the score. The code writes the
  [scroll registers](https://eldred.fr/pandocs/Scrolling.html) and
  [LCDC](https://eldred.fr/pandocs/LCDC.html) in HBlank.
* Press **B** on the title screen for the following free-flight examples.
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
