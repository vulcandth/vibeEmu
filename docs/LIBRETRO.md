# vibeEmu for RetroArch

This libretro core runs Game Boy and Game Boy Color games.
It also supports Super Game Boy borders and local multiplayer.
The library contains the startup firmware.

## Install

Download the [RetroArch core](https://vulcandth.github.io/vibeEmu/get/#retroarch)
for the operating system and processor that RetroArch uses.
Extract the ZIP. It includes the library, a core information file and the
Cloudrise demo ROM. Keep the files together until installation is complete.

### Desktop

1. In RetroArch, open **Settings → Directory**.
2. Note the paths for **Cores** and **Core Info**.
3. Close RetroArch.
4. Copy the library from the table to **Cores**.
5. Copy `vibeemu_libretro.info` to **Core Info**.
6. Start RetroArch.
7. Select **Load Core → Nintendo - Game Boy / Color (vibeEmu)**.
8. Use **Load Content** to open a `.gb`, `.gbc`, `.dmg` or `.sgb` file.

| Platform | Library |
| --- | --- |
| Windows | `vibeemu_libretro.dll` |
| Linux | `vibeemu_libretro.so` |
| macOS | `vibeemu_libretro.dylib` |

If RetroArch shows only a filename, check the **Core Info** directory.
See [Installing cores](https://docs.libretro.com/guides/download-cores/) for other installation methods.

### Android

Use the ARM64 build with a 64-bit installation of RetroArch.

1. Copy `vibeemu_libretro_android.so` and `Cloudrise.gb` to the folder
   in **Settings → Directory → Downloads**.
2. Close any open game. Select **Unload Core** if it appears.
3. Select **Load Core → Install or Restore a Core** and choose the `.so` file.
4. In **Load Content → File Browser**, turn off **Always Suggest Cores**.
5. Select **Load Core** and choose the installed vibeEmu library.
6. Select **Load Content → Downloads → Cloudrise.gb**.
   Check that the Quick Menu shows **vibeEmu**.

If the file is hidden, turn off **Filter Unknown Extensions** in the file
browser. If another core starts, use **Load Content** instead of History
or a playlist. These can remember the previous core.

RetroArch can store **Core Info** in a private Android folder. You can use
the steps above without changing that folder. To list vibeEmu alongside
other Game Boy cores, copy `vibeemu_libretro.info` to **Core Info**.
If you need a writable folder, record the old path first. Select a new
folder under **Settings → Directory → Core Info**. Run **Online Updater →
Update Core Info Files** to restore the other entries. Quit RetroArch,
copy the vibeEmu file and start RetroArch again.

## Controls

Use the RetroPad D-pad, A, B, Select and Start.
For MBC7 games, move the right analog stick to tilt the cartridge.
The D-pad takes priority while you hold a direction.
Change button assignments under **Quick Menu → Controls**.
For a Super Game Boy game with multiplayer support, assign controllers to ports 1 through 4.
These ports share one console and one picture.

MBC5 and TPP1 games send rumble to the strong motor on port 1.
The frontend and controller must both support rumble.

## Fast-forward sound

RetroArch controls audio timing. In **Settings → Audio**, turn on
**Fast-Forward Audio Speedup** to raise the pitch with the game or
**Fast-Forward Audio Mute** for silence. The [RetroArch audio settings](https://github.com/libretro/RetroArch/blob/master/settings/settings_def_audio_state.h#L27-L36)
apply to the core. The desktop player and Android app have separate settings.

## Core options

Change settings in **Quick Menu → Core Options**.
Close and reopen the game to apply them.

| Option | Values |
| --- | --- |
| Hardware | **Auto** selects Game Boy Color for a color game and Game Boy for other games. **Prefer Color** also selects Super Game Boy for enhanced games without color support. **Prefer Super Game Boy** gives priority to Super Game Boy enhancements. |
| Startup | **Built-in** runs the vibeEmu boot ROM. **Skip** starts at the cartridge entry point. |
| Super Game Boy border | **Show** gives a 256 × 224 picture on Super Game Boy. **Hide** shows the 160 × 144 game area. |

You can also select a specific model.
**Advance** runs Game Boy and Game Boy Color cartridges in the Game Boy Advance compatibility mode.
It cannot run `.gba` files.

## Saves

RetroArch manages battery RAM, the cartridge clock and save states.
Its save RAM file also holds MBC6 flash or MBC7 EEPROM. HuC-3 uses
the separate RTC file for clock registers.
**Restart** restores the initial cartridge banks and retains battery RAM and the clock.
Look in **Settings → Directory** for the save folders.
Back up the battery save before you load an earlier state.
A state includes the cartridge RAM and clock at the time of capture.
Use the same game, model and startup firmware to restore it.

## Cheat codes

In RetroArch, open **Quick Menu → Cheats**. Add a cheat and set
**Handler** to **Emulator**. Enter a
[Game Genie or GameShark code](https://github.com/vulcandth/vibeEmu/blob/main/docs/CHEATS.md).
Join codes with `+` to apply them as a group. Turn on the entry and select
**Apply Changes**. RetroArch manages the list and its own achievement rules.

[RetroArch cheat options](https://docs.libretro.com/guides/cheat-codes/)

## Achievements and other devices

RetroArch handles sign-in, game identification and achievements.
The core supplies a [Game Boy memory map](https://github.com/RetroAchievements/rcheevos/blob/v12.5.0/src/rcheevos/consoleinfo.c)
to frontends that accept it.
The ROM banks follow the current mapping.
Work RAM and cartridge RAM use fixed physical banks so a bank switch cannot hide an achievement variable.

Use the standalone player for the network link cable, Mobile Adapter GB and Game Boy Printer.
The desktop debugger is part of the standalone app.

## Build from source

From the [vibeEmu repository](https://github.com/vulcandth/vibeEmu), run the following command with Rust and Python 3.11 or later installed.

```sh
python3 scripts/build_libretro.py
```

On Windows, use `py -3` in place of `python3`.
The script builds the native release library, checks the exported API and loads the demo ROM.
It verifies a save and restore, then leaves the files in `target/libretro/`.
To build only the library, run `cargo build --release --locked -p vibe-emu-libretro`.

For a direct test on Linux with RetroArch on your path, run the following command.

```sh
retroarch -L target/libretro/vibeemu_libretro.so examples/cloudrise/Cloudrise.gb
```
