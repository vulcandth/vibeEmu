## Hardware and startup

The model selects the emulated hardware.
The boot ROM initializes it before the game starts.
These settings also determine which save states the player can load.

**Caution.** A reload ends the current session. Save in the game before you apply a change.

1. On desktop, select **Emulation → System & Boot**. On Android, open **Settings → System & Boot**.
2. Select a model and a boot option.
3. To use them now, select **Apply and reload ROM** on desktop or **Apply and reload** on Android.

### Models

| `--model` | Hardware |
| --- | --- |
| `dmg` | Original Game Boy. |
| `mgb` | Game Boy Pocket or Light. |
| `cgb` | Game Boy Color. A monochrome game can use a color palette. |
| `agb0`, `agb` | Game Boy and Color modes of the Game Boy Advance. Each option selects a different startup revision. |
| `sgb`, `sgb2` | Super Game Boy or Super Game Boy 2. The game can supply palettes, a border and local multiplayer commands. |
| `auto-cgb`, `auto-sgb` | Use the cartridge header. Give priority to Color or Super Game Boy respectively when the game supports both. |
| `sgb-cgb`, `cgb-sgb` | Run in Color mode and accept live Super Game Boy commands. |
| `cgb-sgb-border` | Start a separate Super Game Boy session to obtain the first border. Run the game in Color mode with that border. |

**Advance** selects the hardware behavior for older cartridges. The player cannot load `.gba` games.

The default revision for the original Game Boy is DMG-B on desktop and DMG-C on Android.
Both use CGB-E for Color.
If you transfer a state, select the revision that the state specifies.

### Boot ROMs

New installations use the built-in vibeEmu boot ROMs.
A custom file for a model takes priority over the built-in image.
On desktop, **Empty slots** selects the fallback for models without a file.
Select **Skip boot** to start those games at the cartridge entry point.

On Android, a custom file must also be enabled.
To skip startup, turn off the custom file and **Built-in startup**.
To cancel a change, tap **Discard pending changes**.

For a monochrome game on Color or Advance, hold a direction during the built-in startup.
Hold A or B with the direction for another palette.
Release the buttons before the game starts.
With no input, the boot ROM selects colors from the cartridge header.

### Super Game Boy borders

A compatible game sends its border to the adapter.
Some games send it only during a Super Game Boy startup.
Use **CGB + initial SGB border** on desktop to keep that border in Color mode.
The separate startup does not supply later changes to the border.

The visible game area measures 160 × 144 pixels.
The full picture with the border measures 256 × 224 pixels.

### Reset

Select **Reset** on desktop or **Restart game** on Android.
The player restores the initial memory banks and cartridge settings.
It keeps battery RAM and the cartridge clock.
A reset ends a link session and starts a new printer roll.

## Picture and sound

### Window size

Use **View → Window Scale** for a whole-number multiple of the original size.
Use **Fit to screen** to fill the available space.
**Picture only** removes the bars from a desktop Play window.
Right-click the picture or press **Escape** to restore them.

### Colors and filters

**Settings → Video & Colors** controls the picture and the Super Game Boy border.
For monochrome games, select **Classic**, **LCD green**, **Greyscale** or **Sunset**.
You can also change the four shades individually.

On Android, tap **Edit colors** and select a swatch.
Enter a six-digit hexadecimal color or adjust red, green and blue.
**Blend middle shades** calculates the two intermediate colors from the first and last shades.
**Apply** stores the result under **Custom**.

Android displays scanlines and the LCD grid at 3× or larger.
On Android, **Integer scaling** uses whole pixels when there is sufficient space.
Change it in **Video & Colors** or [edit the layout](#move-and-resize-buttons).
Color games and Super Game Boy games retain their own palettes.

### Audio

On desktop, select an output device in **Settings → Audio → Device**.
**System default** follows the computer's output setting.
If you disconnect the selected device, the player tries the default output until the device returns.

On desktop and Android, sound plays at the game speed above 100%.
For example, at 2× the pitch rises by one octave.
To turn off sound above 100%, select **Settings → Audio → Mute during fast-forward**.
Speeds below 100% are silent.
On Android, use **Settings → Layout → + → Mute** to add a sound button.

To isolate one hardware channel on desktop, use the [Sound Viewer](#sound-viewer).

### Screenshots

| Platform | Command | Output |
| --- | --- | --- |
| Desktop | **Tools → Capture Screenshot** or **F12** | A PNG at the original size. A visible border stays in the picture. |
| Android | **Pause → Screenshot** | Original pixels, a picture with the border, or a 4× picture with the display filter. |

Desktop saves the PNG in `screenshots/` beside the ROM by default.
Use **Settings → Capture** to change the folder.
Click **Screenshot saved** in the status bar to copy the path.
Window scaling, filters and menus do not appear in the desktop PNG.

On Android, **Save image** writes a file.
**Copy** sends the picture to the clipboard.
**Share** opens the Android app chooser.
