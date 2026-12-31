# Cheat codes

| Player | Open the editor |
| --- | --- |
| Desktop | **Emulation → Cheats** (Ctrl+K or Command+K) |
| Android | **Pause → Cheats** |
| RetroArch | [Quick Menu → Cheats](LIBRETRO.md#cheat-codes) |

On desktop and Android, choose **Add cheat**. Paste a code, give it an optional
name and select **Save**. To switch several codes together, put each code on
its own line in the same entry. You can also separate codes with `+`.
On desktop, **Code formats** opens the relevant page of the offline guide
in a separate window. You can keep your draft open while you read.

The editor detects the format and shows the target address and value for
a single code. Check the game, region and revision before you use a code.
Back up your [in-game save](DESKTOP.md#moving-saves-between-emulators)
before you experiment. A code can change data that the game saves.

## Try the demo ROM

Use the [Air Mail version of Cloudrise](../examples/cloudrise/Cloudrise.gb).
Try one code at a time.

| Code | Effect |
| --- | --- |
| `99E-3BE-2AA` | Start each route with 99 seconds. Enable it before you start a route. |
| `01596DD8` | Hold the timer at 59 seconds during a route. Turn it off to let the clock count down. |

The first code replaces the initial time only when the game reads it.
The second writes a new time each frame. Turning off the first code
takes effect on the next route.

![The desktop editor checks the original byte before replacing the timer](screenshots/cheat-editor.png)

## Game Genie

Enter six or nine hexadecimal digits. The hyphens are optional.
Both forms change what the game reads from a ROM address.
The nine-digit form applies only when the original byte matches.
This can limit a code to a particular bank or game revision.
The ROM file stays unchanged.

For example, `99E-3BE-2AA` substitutes `$99` for `$30` at `$1E3B`.
The shorter form `99E-3BE` substitutes `$99` at the same address
regardless of the original value.

## GameShark

Enter eight hexadecimal digits in the order **type, value, address low
byte, address high byte**. For example, `01596DD8` writes `$59` to
`$D86D` at the start of vertical blanking.

| Type | Destination |
| --- | --- |
| `01` | Current cartridge RAM or work RAM bank (`$A000–$DFFF`), or high RAM (`$FF80–$FFFE`) |
| `80–8F` | Cartridge RAM bank 0–15 at `$A000–$BFFF` |
| `90–97` | Work RAM at `$C000–$DFFF`. The lower half is always bank 0. In the upper half, 0 and 1 both select bank 1. Banks 2–7 require Game Boy Color mode. |

A write to an unavailable bank has no effect. Codes cannot write to
the clock, mapper controls, interrupt registers or other I/O ports.
MBC6 uses 4 KiB RAM banks numbered 0–7. Codes cannot change its flash
or the MBC7 serial EEPROM. The emulator applies writes without running
a cheat cartridge's interrupt routine.

## Set a duration

Open the entry on desktop or Android and choose **Duration**.

| Setting | Effect |
| --- | --- |
| **Once (1 frame)** | GameShark writes once at the next vertical blank (VBlank). Game Genie changes ROM reads until that VBlank. |
| **Set frame count** | Enter 1 to 999,999. The code turns off after that many VBlanks. |
| **Until turned off** | The code stays on across sessions until you turn it off. This is the default. |

For a one-time change, start a route in the demo ROM. Set `01596DD8` to
**Once (1 frame)**. The timer jumps to 59 seconds and continues to count down.
Turn the entry on again to repeat the change.

The count advances with the game, including during fast-forward. It stops
while paused, while cheats are off, during the boot ROM and while the LCD is off.
A Game Genie code has no effect if the game never reads that address
before the code expires.

## Turn off or remove a code

- Clear an entry to stop it. **Enable cheats** switches the entire list
  off or on and keeps each selection.
- To remove an entry, choose **Edit** (the pencil on Android), then **Delete**.
- For conflicting codes, the last matching code in the list wins.
- Turning off a code cannot undo past RAM writes. If a game already saved
  an unwanted change, turn off the code before you restore your backup.

Desktop keeps one list per ROM in the [user data folder](DESKTOP.md#configuration-logs-and-crash-reports)
under `cheats/`. Android keeps a separate list for each playthrough.
The list retains your durations. Timed entries start off when you reopen
the game or reload the list. Resetting the machine or loading a state
does not restart a countdown. Loading a state restores its RAM. Exporting a
`.sav` copies the in-game save, including any changes already saved.
The file contains no cheat list.

[Game Genie encoding](https://www.devrs.com/gb/files/gg.html) ·
[Pan Docs](https://github.com/gbdev/pandocs/blob/master/src/Shark_Cheats.md) ·
[GameShark banks](https://github.com/pret/pokecrystal/wiki/Discovering-GameShark-cheat-codes)
