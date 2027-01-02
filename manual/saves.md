## Save files

A **battery save** contains the data the cartridge retains when you switch off the console.
A **save state** also captures the CPU, memory, display, sound and other devices at one instant.

| File | Use |
| --- | --- |
| `.sav` | Continue from the game's save command or transfer progress to another emulator. |
| `.vstate` | Resume the same machine in vibeEmu or transfer a state between the two players. |
| `.rtc` | Import clock data from a separate clock file when the battery save has no clock data. |
| Android backup ZIP | Restore selected playthroughs, prints and touch settings in the Android library. |

### Transfer a battery save

**Caution.** Replacing a battery save removes the current progress from that file.
Keep a copy of the destination save before you replace it.

**Desktop**

1. Save in the game.
2. Select **File → Export In-Game Save (.sav)…**.
3. Save a copy under a different name.
4. Open the matching ROM on the destination device.
5. Disconnect any serial device.
6. Select **File → Import In-Game Save (.sav)…** and choose the copy.
7. Confirm the restart. Use the game's Continue command.

To reverse an import, select **File → Restore Previous Save…**.

The player keeps the active save beside the ROM.
For example, `adventure.gbc` uses `adventure.sav`.
The player writes changes during play and before it closes the game.

Each window keeps its own copy in memory.
If two windows use the same file, the last save replaces the file.
Use separate ROM folders to keep both players' progress.
Close the game before you run a save patcher.

If the player cannot write the file, **Unsaved** appears in the status bar.
The player tries again while you play.
If the last write fails on close, choose **Retry** or **Save As…**.
Select **Cancel** to keep the game open.

If an import stops early, keep the file that ends in `.sav.vibeemu-pending`.
It contains the save from before the import.

**Android**

The exported `.sav` contains the data the game reads at startup.
For example, you can save in a town and walk to a cave.
**Resume** takes you to the cave. The exported save still starts in town.
To include the cave, use the game's Save command there before you export.

1. Save in the game on the source device.
2. Tap **Pause → Return to library**.
3. Tap **⋮** beside the game.
4. Select **Export in-game save (.sav)**.
5. Save the file where the other device can read it.
6. On the destination device, open **Game details** for the correct copy.
7. Tap **Import in-game save (.sav)**.
8. Select the file and confirm the import.
9. Tap **Play** and use the game's Continue command.

An import ends the automatic session and backs up the previous in-game save.
Use **Restore previous save** to recover that file.
The app checks the file size and format. Only the game can verify your progress.
Games without a battery hide these controls unless you have an existing save or backup.

### Back up an Android library

1. Open **⋮ → Back up progress…** beside the **Library** heading.
2. Save the ZIP outside the app.
3. Keep a separate copy of each ROM, including the exact version of each patched game.

The backup contains in-game saves, previous saves, clocks, manual states, sessions, box art, prints and touch layouts.
Keep it private.
It excludes ROMs, boot ROMs, cheat lists, account data and network settings.

#### Restore a backup

1. Open **⋮ → Restore progress…** in the library.
2. Select the ZIP.
3. Tap **Locate** for each missing ROM.
4. Select the playthroughs and other items to restore.
5. Review the list before you confirm.

Restored games get new library entries. Existing games and saves stay in place.
Restoring touch settings replaces the current layouts for both orientations.
For a save patcher, [export the individual .sav file](#transfer-a-battery-save).

### Update a ROM and its save

Use these steps on Android if a ROM hack needs a save patch.
Keep the original ROM and an unchanged copy of the exported save.

1. Follow the game's instructions for where to save.
2. [Export the in-game save](#transfer-a-battery-save).
3. Run the game's save patcher on a copy of the `.sav` file.
4. Open **Game details** for the same library entry.
5. Tap **Replace ROM** and select the updated ROM.
6. Tap **Import in-game save (.sav)** and select the patched file.
7. Tap **Play** and use the game's Continue command.

To load an old manual state, use **Replace ROM** to restore its original ROM first.
Loading that state also restores its older in-game save.

### Android sessions

Each library entry has a separate automatic session.
By default, the app saves the session every 30 seconds during play.
It also saves when you leave the app or return to the library.
If Android stops the app abruptly, you can lose progress since the last completed session save.

| Action | Result |
| --- | --- |
| **Resume** | Restores the screen and memory from the last session. The cartridge clock follows your save state setting. |
| **Start from title screen** | Ends the session. Use the game's Continue command to load its in-game save. |
| **Load save state…** | Opens the manual slots. If the session is compatible, **Undo load** returns to it. |

The app checks the in-game save before it resumes.
If that file changed, cancel or start from the title screen.
Replacing a ROM, importing a save or restoring a backup removes the **Resume** choice.

Turn off **Settings → General → Save session automatically** to stop saving sessions.
An active link or serial accessory also prevents session saves.
Save in the game before you disconnect or leave.

If the app cannot save a session, it asks before it closes the game.
If the in-game save fails, the game stays open.
Free some storage and try again.

### Cartridge clocks

MBC3 and MBC30 cartridges of types `$0F` and `$10` use a clock.
vibeEmu stores the clock in the [48-byte footer](https://bgb.bircd.org/rtcsave.html) of the battery file.
Type `$13` stores RAM only.
If the save has a clock footer, the player uses it before a separate `.rtc` file.
The desktop player leaves the separate file intact.

### Save states

**Caution.** Loading a state restores the battery data in that state.
The next battery write can replace later progress.
[Copy the battery save](#transfer-a-battery-save) first.

Disconnect serial accessories and stop pending connections.
On desktop, select **States → Save States**.
On Android, tap **Pause → Save states**.

**Quick save** (F5)
:   Writes the current machine to Quick.

**Quick load** (Shift+F5)
:   Loads Quick and keeps the previous machine in Recovery.

**Undo load** (Ctrl+F5 or Command+F5)
:   Exchanges the current machine and Recovery. Repeat to switch back.

**Save / Load**
:   Writes or reads one of ten numbered slots.

**Export current state**
:   Writes the current machine to a `.vstate` file.

**Import and load**
:   Loads a `.vstate` file and keeps the previous machine in Recovery.

Before a load, the player checks the file and saves the current machine to Recovery.
If either operation fails, the game stays in its current state.
Recovery survives a restart. The next successful load replaces it.

Starting with 1.1.0 Preview 2, loading a state adds the time since capture to a running cartridge clock by default.
This includes **Resume** on Android. The game resumes at the saved frame.
Turn off **Settings → General → Keep clock running on load** to restore the exact saved time, as in earlier versions.

The state does not contain the ROM, host paths, external devices or debugger settings.

When [RetroAchievements](#retroachievements) is active, a state includes progress on unfinished challenges.
**Undo load** also restores the previous counters.
A state without matching progress starts a new attempt.

### State selection

The ROM bytes, hardware revision, boot image and Super Game Boy mode must match.
A different filename alone does not change the desktop slots.
Changing the ROM bytes changes the game identifier.
A slot for another revision still contains a state.

On Android, open **Game details → Load save state…** to choose a manual slot.
The list selects the newest compatible Quick or numbered state.
For equal timestamps, Quick has priority, then the lowest slot number.
**Before last load** selects Recovery.
The [automatic session](#android-sessions) uses separate storage.

### State file format

Version 1 has a 44-byte header followed by a JSON payload.
The entire file can contain up to 16 MiB.

| Offset in bytes | Length | Contents |
| --- | --- | --- |
| 0 | 8 | ASCII signature `VIBESTAT` |
| 8 | 4 | Unsigned version number, least significant byte first |
| 12 | 32 | SHA-256 digest of the payload |
| 44 | Variable | Machine state, identity data and optional player data |

The optional `frontend` field holds up to 1 MiB of bytes before JSON encoding.
Achievement records contain `VRA`, the version byte `01`, a 32-bit game ID in little-endian order and the rcheevos runtime data.
The player keeps sign-in information separate from save states.

The loader checks the checksum, sizes, game identity and device state before it replaces the machine.
See the [state codec](../crates/vibe-emu-core/src/save_state.rs) and [slot storage](../crates/vibe-emu-core/src/state_store.rs).
