# Save states

A `.vstate` resumes the whole machine at the instant you saved it. A
`.sav` holds the battery data a game reads when it boots. To move a game
between emulators, use the [battery save](../crates/vibe-emu-core/README.md#battery-saves).

**Loading a state also rewinds the game's cartridge RAM.**
The next battery save writes that restored RAM to the current `.sav` path.
Back up the file first if you want to keep later in-game progress.

By default, desktop and Android add the time since the state was saved to
the cartridge's running clock. For example, save at 10 PM and load six
hours later. The clock reads 4 AM the next day when the game next checks it.
The game itself resumes at the saved frame. To restore the exact saved
time instead, turn off **Settings → General → Keep clock running on load**.
This also applies to **Undo load**, imported states and Android **Resume**.
It does not change how a game loads a battery save or start a stopped clock.

## Save, load and undo

On desktop, open **States → Save States** in either workspace. On Android,
open **Pause → Save states**. Disconnect any serial accessory first, including
the printer. End any pending connection or listener. Each side of
a link can still use its own in-game battery save. A disconnected port
or an internal loopback works with save states.

| Action | Desktop shortcut | What happens |
| --- | --- | --- |
| Quick save | F5 | Capture the current machine in the Quick slot. |
| Quick load | Shift+F5 | Restore Quick and keep the previous machine in Recovery. |
| Undo load | Ctrl/Cmd+F5 | Swap the running machine with Recovery. Repeat to switch back. |

Each game has ten numbered slots in addition to Quick and Recovery.
**Export current state** captures the running machine and
**Import and load** restores a file. Canceling a picker leaves the machine
and slots alone.

Before loading a slot or importing a file, the app validates the incoming
state and saves the current machine to Recovery. If either step fails, the
game stays where it was. Recovery survives a restart and gets replaced on
the next successful load. Export anything you want to keep longer.

## Finding compatible states

Slots are grouped by a SHA-256 hash of the ROM bytes. Renaming a desktop
ROM keeps its slots. Changing the contents, including through a debugger
patch, changes the hash. Desktop stores slots under `states/` beside
`ui.toml`. Android keeps a separate `states/` directory for each game
instance, even if two instances use the same ROM.

A load requires the same ROM, hardware revision, boot image and SGB mode.
States exclude ROM images, file paths, external devices, host audio queues
and debugger settings. Both apps show the hardware and capture time.
Both show the captured frame for compatible slots. On desktop, hover
over a preview to see it at full size. The date uses local time when
available. [Android](ANDROID.md) also gives elapsed emulation time.
Both browsers check a state before offering Load. If the revision
differs, the slot names the hardware it needs. Switch to that revision
and reload the game to try again. An unavailable slot is still occupied.
Loading restores the saved frame. The next frames use your current
monochrome palette.

## Achievement progress

While [RetroAchievements](DESKTOP.md#retroachievements) tracks the game,
the players save partial challenge progress with each checkpoint.
For example, if a challenge counts ten items, a state made at six
items restores the counter to six. **Undo load** restores the previous
counter. A state without matching progress starts a new attempt.

A load cannot remove an earned achievement. Pending network submissions
exist only in memory. Wait for them to sync before you close the game.
Loading a state on its own cannot sign you in.

## Android startup

Each library entry has its own automatic session. **Resume** restores that
session and applies your clock setting. To boot with the battery save,
choose **Game details → Start from title screen**.

With automatic saving enabled, vibeEmu takes a snapshot every 30 seconds
during play, when the app goes into the background and when you leave a
game. If Android stops the app abruptly, you can lose progress since the
last completed snapshot. An active link or serial accessory prevents
snapshots. See [Android save settings](ANDROID.md#play-and-pause).

An imported or restored `.sav` or a replacement ROM clears the resume
choice. The next **Play** boots the game with its current in-game save.
The player also checks the battery file before it resumes a session.
If the file has changed, you can cancel or boot from the title screen.

The automatic session has separate storage. Updating the app leaves Quick,
numbered and **Before last load** slots in place. To use them, select
**Game details → Load save state…** or **Pause → Save states**. The chooser
checks the selected file again before loading. If you load a manual state
from the library while a session is available, **Undo load** returns you
to that session. A failed load leaves your game unchanged. Rotation
preserves the chooser and document picker.

## Format and storage

Version 1 limits the **whole file** to 16 MiB. Its 44-byte header holds the
eight bytes `VIBESTAT`, a little-endian 32-bit version and a 32-byte SHA-256
digest of the following JSON payload. The loader checks the header, checksum,
array lengths, hardware state and game identity before installing the machine.

The optional `frontend` byte array holds up to 1 MiB before JSON encoding.
For RetroAchievements, it contains `VRA`, a version byte of 1, the
little-endian 32-bit game ID and the rcheevos runtime record. The player
stores no username, password or sign-in token in this record.

The core writes private slots to a temporary file in the same directory,
syncs the file and atomically replaces the destination. On Unix it also syncs
the directory. An Android document provider controls the durability of an
export. See [the codec](../crates/vibe-emu-core/src/save_state.rs) and
[slot storage](../crates/vibe-emu-core/src/state_store.rs) for the Rust API.

## Screenshots

![Desktop slot browser with a Quick save and an empty Recovery slot](screenshots/save-states.png)

![Android pause menu with quick actions](screenshots/save-states-android-menu.png)

![Android save slots showing a Cloudrise preview](screenshots/save-states-android.png)

![Choose a manual save state in Android Game details](screenshots/save-states-android-resume.png)
