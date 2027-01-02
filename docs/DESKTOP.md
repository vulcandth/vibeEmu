# Desktop reference

[Player guide](HELP.md) · [Debugger walkthrough](DEBUGGER.md) · [Save states](SAVE_STATES.md) · [Build instructions](../BUILD.md)

Choose **File → Open ROM** or drop a `.gb` or `.gbc` file onto the player
or the detached **Game Preview** window.
Add `--debug` to the launch command to pause before the first instruction.
Use `cargo run --release -p vibe-emu-ui -- --help` for the full list of options.

## Install or run from a folder

Download a [desktop release](https://github.com/vulcandth/vibeEmu/releases)
for your operating system and processor. The installer and portable versions
use the same [settings](#configuration-logs-and-crash-reports) and game files.

| System | Install | Portable |
| --- | --- | --- |
| Windows | Run the setup EXE. Use the Start menu to open vibeEmu. The desktop shortcut is optional. | Extract the ZIP. Run `vibeEmu.exe`. |
| macOS | Open the DMG. Drag vibeEmu to Applications and eject the disk image. | Extract the app ZIP and open `vibeEmu.app`. |
| Linux | On a compatible Debian or Ubuntu system, open the DEB in your package manager. | Extract the tarball and run `./vibeEmu`. |

The universal Mac app uses OpenGL on Intel and prefers Metal on Apple silicon.

Keep the ROM in a writable folder so the player can save your game.
To remove an installation, use **Installed apps** in Windows, move the
app to the Trash on macOS, or remove the `vibeemu` package on Linux.

## Check for updates

Select **Help → Check for Updates** on Windows or Linux. On macOS,
select **vibeEmu → Check for Updates**. The player requests the public
GitHub release list only when you run this command. It sends no ROM or
account data.

Select **Include preview builds** to see prereleases. This starts enabled
in preview and development builds. A development build shows the latest
published version without comparing it to your checkout.

Select **View release** to open the download page. Close the player before
you run the new installer or replace the portable application. Updates
leave your settings, battery saves and save states in place.

## Default controls

| Keys | Action |
| --- | --- |
| Arrows | D-pad |
| A, S | A, B |
| Tab, Enter | Select, Start |
| Space | Hold to fast-forward |
| P | Pause or resume |
| Escape | Close a menu, leave fullscreen or Picture Only, or open the game menu |
| Ctrl/Cmd+O, Ctrl/Cmd+Shift+R | Open ROM, Reload ROM |
| Ctrl/Cmd+W | Close ROM. On macOS, close the front tool instead when it has focus. |
| Ctrl/Cmd+1, Ctrl/Cmd+2 | Play, Develop |
| Ctrl/Cmd+3 | Toggle Picture Only in windowed Play |
| Ctrl/Cmd with + or − | Increase or decrease the window scale in Play |
| F10, Alt+first letter on Windows or Linux | Open File, open a menu by name |
| Ctrl/Cmd+Comma | Settings |
| Ctrl/Cmd+K | Cheats |
| F1 on Windows or Linux, Cmd+Shift+/ on macOS | Help |
| Ctrl/Cmd+G, Ctrl/Cmd+F in the debugger | Pause and go to code, search memory |
| F2, Shift+F2 in the debugger | Toggle the breakpoint at the cursor, edit its condition |
| F9 on Windows or Linux, Cmd+P on macOS | Run or pause |
| F7, F3, F8 in the debugger | Step Into, Step Over, Step Out |
| Shift+F7, F4, Shift+F4 in the debugger | Next frame, run to cursor, run to cursor ignoring other breaks |
| F6, Shift+F6, Ctrl/Cmd+F8 in the debugger | Jump to cursor, call cursor, pop and jump to a return address |
| F5, Shift+F5, Ctrl/Cmd+F5 | Quick Save, Quick Load, Undo Load |
| F12 | Capture a screenshot |
| F11 on Windows or Linux, Ctrl+Cmd+F on macOS | Toggle fullscreen |

In MBC7 games, hold a D-pad direction to tilt the cartridge. Release
the D-pad to return to level.

On macOS, use **Edit** to copy selected text from About, Help and error
messages. Cut and Paste work in text fields. Use **Cmd+Q** to quit.

Choose **Emulation → Controls** on Windows or Linux, or **vibeEmu → Controls**
on macOS. This opens **Settings → Controls**. Select **Keyboard** to change
gameplay keys and review shortcuts.
Select a binding to assign a key, swap two keys or unbind it. Escape
cancels the change. Escape can still be bound to Quit in an ordinary
window. In fullscreen it returns to the window first.

In **Settings → Controls → Controller**, press a button to see its name
and highlight the matching actions. Select a **Primary** or **Alternate**
binding, then press a button or move a stick to assign it. If the input
is already in use, confirm the swap or move. **Restore defaults** affects
only the selected tab.

By default, the D-pad and left stick move the player. The bottom and
right face buttons act as A and B. Hold the right bumper or trigger to
fast-forward. The button names describe their position on the controller.

[Keyboard assignments](screenshots/controls.png) · [Controller test](screenshots/controller.png)

Fast-forward defaults to 2×. Set a limit up to 10× or choose **Unlimited**
in **Settings → General**. Hold Space to use it and release to restore
the normal speed. The FPS counter measures emulated frames, including
frames between screen updates.

To keep playing while you use another window, leave **Settings → General →
Pause when switching to another app** off. Turn it on to pause when you
leave vibeEmu. Switching to a detached debugger window does not trigger
automatic pause. A manual pause stays in effect when you return.

[Settings → Audio](screenshots/audio-settings.png) has three **Fast-forward**
options for speeds above 100%, including **Unlimited**. The default,
**Keep pitch**, shortens the audio while keeping notes near their
original pitch. **Speed up audio** raises the pitch by one octave at
2×. **Mute** silences fast-forward. Speeds below 100% are silent.

In **Settings → Audio → Device**, select **System default** to follow
the computer’s audio output. If you select a specific device and unplug
it, vibeEmu tries the default output until that device returns.

F12 saves the game at its original resolution, including a visible
Super Game Boy border. Scaling, filters and menus stay out of the PNG.
Click **Screenshot saved** (**Saved** in a small window) to copy the path. Open
**Settings → Capture** to see the last path or change the default
`screenshots/` folder beside the ROM.

In [Settings → Video & Colors](screenshots/video-settings.png), choose
**Sampling** to set how pixels blend when the window scales. Use
**Screen effect** to add scanlines or an LCD grid. You can change either
setting independently.

The default for **CGB colors** is **Unfiltered**.

- **Game Boy Color LCD** approximates a reflective screen. It softens
  contrast and mixes the red, green and blue channels. See the
  [BGB display measurements](https://bgb.bircd.org/reality/index.html)
  and [GBCC display notes](https://gbcc.dev/technology/) for background.
- **DMG palette** maps each CGB pixel to one of four brightness levels.
  Choose Classic, LCD green, Grayscale or Sunset under **Monochrome palette**,
  or edit the four shades. The lightest pixels use the first shade.

Both modes leave SGB borders, debugger values and F12 images intact.
[Android](ANDROID.md#picture-sound-and-screenshots) has the same color choices.

## Cartridge rumble

Games with an MBC5 or TPP1 motor vibrate the active controller. In Super
Game Boy multiplayer, only player 1 gets rumble. To turn it off, clear
**Cartridge rumble** in **Settings → Controls → Controller**.

Windows and Linux require a controller driver with force feedback.
On macOS 11 or later, the controller must support Apple’s game controller
haptics. If macOS cannot tell two controllers apart, try connecting just one.

## Hardware and boot ROMs

Choose **Emulation → System & Boot** to change the hardware model or boot ROM.
Each file you choose takes priority over the **Empty slots** setting.
New profiles use the [built-in vibeEmu ROM](../crates/vibe-emu-frontend/firmware/).
Older profiles keep **Skip boot** so their existing save states can still
load. Save your game before you select **Apply and reload ROM**.

During the color startup animation, hold a direction to preview a
monochrome game's colors. Hold A or B as well for two other palettes per
direction. Release the controls before play. With no input, Color and
Advance select colors from the header. Automatic colors also work when
you skip boot.

![The built-in color startup and palette preview](screenshots/startup-palette.png)

Use `--model` to select hardware and `--bootrom <path>` for a personal image.
`--skip-boot` bypasses all startup ROMs for one session, including the SGB
border donor. It leaves your saved settings intact. Headless runs skip
the built-in animation and still honor configured files.

| `--model` value | What it runs |
| --- | --- |
| `dmg`, `mgb`, `cgb` | Original Game Boy, Pocket/Light or Color |
| `agb0`, `agb` | Game Boy and Color games with either Advance boot revision |
| `sgb`, `sgb2` | Super Game Boy or Super Game Boy 2 with palettes, borders and up to four controllers |
| `auto-cgb`, `auto-sgb` | Detect the game header and prefer Color or Super Game Boy when both apply |
| `sgb-cgb`, `cgb-sgb` | Color with live SGB commands. Some games only upload their border at SGB startup. |
| `cgb-sgb-border` | Capture the first border during a separate SGB startup, then play in ordinary Color mode. Use `--sgb-bootrom` for this startup. |

**CGB + initial SGB border** shows the game's first Super Game Boy border
if available. Monochrome games keep their usual Game Boy Color palette.

**Reset** restores the startup banks and cartridge controls. Battery RAM and
the clock survive. With boot disabled, execution resumes at `$0100`.

## Moving saves between emulators

Use the game's Save command, then choose **File → Export In-Game Save (.sav)…**.
Choose a different filename for the copy. Export works during link play.

To use a patched save, open the matching ROM. Disconnect any serial device
and choose **File → Import In-Game Save (.sav)…**. Confirm the restart,
then use Continue in the game. **File → Restore Previous Save…** swaps
back to the in-game save from before the import. A save has no ROM
identifier. Only the game can verify its contents.

The desktop player writes the `.sav` next to the ROM. It checks battery
RAM every quarter second and saves after two matching readings of changed
RAM. It also checks for unsaved changes before closing or replacing the
game. Each write includes the cartridge clock if present.

Two windows can start from the same `.sav`. Each has its own copy in
memory. The last window to save replaces the whole file, even if another
program edited it. An idle window does not overwrite the other player's
progress when it closes. Use separate ROM folders to keep both saves.
Close the game before you use an external save patcher.

If a write fails, **Unsaved** appears in the status bar. The player keeps
running and retries. If the [final write fails](screenshots/save-error-compact.png), choose **Retry** or
**Save As…** to write a copy elsewhere. **Cancel** keeps the game open.

The file `.vibeemu-saves.lock` coordinates writes between windows. The
operating system releases the lock when the writer exits. The last import
backup ends in `.sav.vibeemu-backup`. If an interrupted import leaves
`.sav.vibeemu-pending`, move it to a safe location before importing again.
It contains the in-game save from before the import.

MBC3/MBC30 timers (types `0x0F`
and `0x10`) use the same [48-byte clock footer](https://bgb.bircd.org/rtcsave.html)
as BGB and SameBoy. Type `0x13` stores RAM only. A clock in `.sav` takes
precedence over a separate `.rtc`. vibeEmu leaves any `.rtc` untouched.
For older split saves see [clock import](../crates/vibe-emu-core/README.md#battery-saves).

Keep the entire `.sav` when moving a game. MBC6 stores downloaded games
in flash, MBC7 stores progress in EEPROM and HuC-3 stores its clock
after RAM. See [battery save formats](../crates/vibe-emu-core/README.md#battery-saves).

[Save states](SAVE_STATES.md) restore the entire machine, including
cartridge storage. Keep a backup of the current `.sav` before loading an older
state if you want to retain both. By default the cartridge clock advances
by the time since you saved the state. Turn off **Settings → General →
Keep clock running on load** to restore the exact saved time.

## Headless runs

```sh
cargo run --release -p vibe-emu-ui -- game.gb --headless --frames 120
```

The default is 600 frames. `--seconds` takes precedence over `--frames` and
rounds up to a whole frame. See `cargo run -p vibe-emu-ui -- --help` for all
options.

## Cheat codes

Open a game and choose **Emulation → Cheats → Add cheat…**. Paste a Game
Genie or GameShark code and select **Save**. Use **Edit…** to change a code
or delete it. Copies of the same ROM share a list. A different revision or
patch gets its own list.
Use **Duration** to apply a code once or for a set number of frames.
Timed codes are off when you reopen the game.

[Code formats, examples and save precautions](CHEATS.md)

![Game Genie and GameShark codes for the demo ROM](screenshots/cheats.png)

## RetroAchievements

1. Open a game. To start at the first instruction, open it with `--debug`.
2. Choose **Emulation → Achievements**.
3. Enter your [RetroAchievements](https://retroachievements.org/) username and password.
4. To stay signed in after you quit, select **Remember me**.
5. Choose **Sign in**. Check the game title before you play.

While signed in, the player sends each game's ROM hash, gameplay status
and unlocks to RetroAchievements. The ROM stays on your computer.
You can close the window while you play.

By default, you stay signed in until you quit vibeEmu. **Remember me**
stores your username and a login token in Windows Credential Manager,
macOS Keychain or a Linux Secret Service. The player never saves your
password. If the token expires, sign in again.

To remove the sign-in, choose **Emulation → Achievements → Sign out**.
You can do this before you open another game.

![RetroAchievements list with a local sample set](screenshots/achievements.png)

Choose **Locked** to see unfinished challenges. Search by title or
description. **Challenge active** means you can complete the final condition.
Some challenges show a progress counter during play and in the list.
The list loads badge images
from RetroAchievements as you scroll. A trophy takes the place of a missing image.

![An unlock in the status bar below the game](screenshots/achievement-unlock.png)

A new unlock shows for four seconds in the status bar. With the bar hidden,
look in the margin around the picture or in the window title. If the picture
fills a borderless screen, check **Achievements** after play. Unlocks never
cover or resize the picture. Both examples use a local sample set.

The player supports [Casual mode](https://docs.retroachievements.org/general/glossary#casual).
You can use fast-forward, [save states](SAVE_STATES.md#achievement-progress)
and the debugger. **Load** and **Undo load** restore unfinished attempts.
Restarting the game or loading a state without progress starts a new attempt.
Earned achievements stay unlocked. Hardcore mode and leaderboard submissions
are unavailable.

- **Access denied** — Sign in at [RetroAchievements](https://retroachievements.org/)
  and check that you verified your email address. Then sign in again in vibeEmu.
- **No achievement set found** — Check **Supported Game Files** on the
  game's RetroAchievements page. Different regions, revisions and patches
  can have different hashes.
- **Waiting to sync** — Keep the game open and signed in until the
  connection returns. Pending unlocks exist only in memory.
- **Unsupported** — The current runtime cannot evaluate this challenge.

[Android setup](ANDROID.md#retroachievements) · [RetroArch setup](LIBRETRO.md#achievements-and-other-devices)

## Game Boy Printer

1. Open **Tools → Peripherals** and choose **Game Boy Printer**.
2. Use the print command in a compatible game. To try it with
   the [demo ROM](../examples/cloudrise/), press **A**.
3. Click **Print saved** in the status bar or open **Tools → Print Gallery**.
   Browse with the arrow keys, choose **Favorite** to collect a picture, or
   **Export PNG** to save it at its full 160-pixel width.

![Three original Cloudrise postcards in the desktop print gallery](screenshots/print-gallery.png)

Prints live in the **Print folder** shown in Peripherals. Multi-part prints
can grow while you watch. Let the game finish before copying or exporting.
The print area omits blank paper feeds. Density adjusts the gray levels and
motor timing is approximate. A new roll starts after 4,608 rows or when you
switch games, reset, or disconnect. Deleting a print also removes its PNG
from the gallery folder. Copies you exported elsewhere stay intact.

Choose **None** in Peripherals to disconnect. The gallery stays available
with the printer off and even with no game loaded. In-game saves work
while printing. Disconnect before using [save states](SAVE_STATES.md).

## Network link cable

Link two copies of vibeEmu on desktop or [Android](ANDROID.md#network-link-cable).
The cable uses the [BGB 1.4 protocol](https://bgb.bircd.org/bgblink.html).
Use a trusted network. The connection is unencrypted and accepts one
player without a password.

1. Open a compatible game on each device. On desktop choose **Tools →
   Peripherals → Link Cable (Network)**.
2. Choose **Listen** on one device. The default TCP port is 5000.
   Choose **Copy IP Address** to copy its private IPv4 address.
3. On the other device enter the listener’s local IP address and the same
   port, then choose **Connect**. Use `127.0.0.1` for two copies on the
   same computer. To keep both saves, use separate ROM folders.
4. Resume both games and select their multiplayer modes. Either game can
   supply the serial clock, regardless of who chose Listen.

![Network link cable with the host, port and two connection actions](screenshots/link-cable.png)

If the connection fails, check the address, port and whether the network
permits devices to communicate with one another. **Partner paused** means
the other player needs to resume. Press **P** to keep your game paused
after they resume. Ending a connection leaves your own pause in place.
On a slow connection, the picture can briefly hold while the game waits
for a reply, even during fast-forward. The menus remain available.

Use **Disconnect**, **Stop listening** or **Cancel connection** before using
[save states](SAVE_STATES.md). In-game saves still work. Restarting,
closing or replacing the game ends the connection. Stored host and port
settings never start a session automatically.

## Four Player Adapter

Use a game that supports the [Four Player Adapter (DMG-07)](DMG07.md).
Each player runs a separate copy on desktop or [Android](ANDROID.md#four-player-adapter).
Use a trusted network. Anyone who can reach the port can join an open
room. The connection is unencrypted.

1. Open the game on each device. Choose **Tools → Peripherals →
   Four Player Adapter**.
2. On one device, choose **Host room**. The host is Player 1.
   Choose **Copy IP Address** and select the address on your shared
   network. Give the other players that address and the TCP port
   (5001 by default).
3. On each other device, enter the host address and port. Choose
   **Join room**. Check your player number in the lobby.
4. Resume all copies. Select the game's multiplayer mode. Wait for the
   other games to join before you start the match.

![A guest in the four-player lobby](screenshots/four-player.png)

**Connected** means the player has joined the room. **Ready** means
their game has answered the adapter. The game controls the minimum
number of players and when play starts. To add players during a match,
return to the game's lobby first.

A pause stops all players. The lobby shows who must resume.
Use in-game saves. **Leave room** frees your port on the adapter.
**Close room** disconnects everyone. Restarting or replacing the game
also disconnects that player. The cable and adapter remember their host
and port settings separately.

## Mobile Adapter GB

The desktop build bundles [libmobile](../crates/vibe-emu-mobile/vendor/libmobile-0.2.2/)
under the [LGPL v3](../crates/vibe-emu-mobile/vendor/libmobile-0.2.2/COPYING.LESSER).
See [build options](../BUILD.md#build-configurations) for system or modified
copies and for builds without the adapter.

Open **Settings → Peripherals**. For the serial device, choose
**Mobile Adapter** on desktop. On [Android](ANDROID.md#mobile-adapter-gb),
choose **Mobile Adapter GB** in **Serial device**.
Use the adapter with a game that supports it. Set the device color,
metering, DNS servers, P2P port (default 1027) and optional relay.
On desktop, click **Mobile** in the status bar to reopen **Peripherals**.
Choose **Apply and reconnect** after you change the settings.

![Mobile Adapter GB settings on desktop](screenshots/mobile-adapter.png)

Numeric IPv4 and IPv6 addresses
can include a port, such as `[::1]:31227`. The default ports are 53 for DNS
and 31227 for the relay. Blank fields clear overrides.

```sh
vibe-emu-ui game.gbc --headless --mobile --mobile-relay 127.0.0.1:31227
```

Add `--mobile` to a headless run to attach the adapter and print the assigned
number when available. Desktop stores the profile in `mobile.config` unless
you pass `--mobile-config <path>`. Android keeps its own profile in app
storage. The adapter pauses with the console and stays connected across a
reset. Disconnect it before saving or loading a state. The backend supports
TCP, DNS over UDP, direct calls and relays. General UDP open and close
commands are unavailable.

## Configuration, logs and crash reports

Open **Help → Troubleshooting** to check the app and core versions,
operating system, processor architecture, renderer and active console.
**Copy troubleshooting info** copies the preview. You can paste it into
a [bug report](https://github.com/vulcandth/vibeEmu/issues).

Desktop keeps `ui.toml`, key bindings and save states in the same profile.

| Platform | Default location |
| --- | --- |
| Windows | `%APPDATA%\vibeemu` |
| macOS | `~/Library/Application Support/vibeEmu` |
| Linux | `~/.config/vibeemu` |

Linux honors `XDG_CONFIG_HOME` for configuration and `XDG_DATA_HOME`
for `mobile.config` and `cheats/` (default `~/.local/share/vibeemu`). On macOS, existing
profiles in the earlier Unix locations remain in use.

Rust panics write timestamped text reports in `crashes/` beside `ui.toml`
(`%APPDATA%\vibeemu\crashes` on Windows). If unavailable, check `vibeemu-crashes`
in your system temporary directory. Open a report in any text editor to read
the app version, operating system, processor architecture, error and backtrace.
If the player cannot open a window, include the error message in your bug report.

Debug builds default to `info` and release builds to `off`. Use
`--log-level info` to override the default. `RUST_LOG` takes precedence
and can filter by module.

To see which OAM rows a DMG program corrupts, enable the core's
[PPU tracing feature](../crates/vibe-emu-core/README.md#tracing).

```bash
VIBEEMU_TRACE_OAMBUG=1 RUST_LOG=vibe_emu_core::oambug=trace \
  cargo run -p vibe-emu-ui --features vibe-emu-core/ppu-trace -- path/to/rom.gb
```
