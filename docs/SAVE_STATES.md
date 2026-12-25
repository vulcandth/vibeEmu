# Save states

A `.vstate` resumes the whole machine at the instant you saved it. A
`.sav` holds the battery data a game reads when it boots. To move a game
between emulators, use the [battery save](../crates/vibe-emu-core/README.md#battery-saves).

**Loading a state also rewinds the game's cartridge RAM and clock.**
The next battery save writes that restored RAM to the current `.sav` path.
Back up the file first if you want to keep later in-game progress. Time
spent on disk adds nothing to the clock in a save state.

## Save, load and undo

On desktop, open **States → Save states** in either workspace. On Android,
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
Desktop gives the elapsed LCD dots. [Android](ANDROID.md) converts them
to elapsed emulation time and shows a preview for each compatible state.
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

**Resume saved game** suggests the newest compatible Quick or numbered
save. Same-second ties favor Quick, then the lowest slot number. You can
select **Before last load** (Recovery) explicitly. **Start without loading**
uses the current battery save and keeps all slots. **Cancel** leaves the
active game alone.

The app checks the selected file again before loading it. If the file is
missing or incompatible, the chooser stays open. Rotation preserves a
pending choice or document picker.
If Android terminates the process, reopen the instance and choose a saved
state. Exiting does not create a state automatically.

When you return to the Android library, vibeEmu writes the battery save
and closes the game before you can change its files. A failed write
leaves the game paused so you can free up storage and try again.
After importing a `.sav`, choose **Start without loading** if asked.
Resuming an older state also restores its older battery data.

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

![Android instance resume chooser](screenshots/save-states-android-resume.png)
