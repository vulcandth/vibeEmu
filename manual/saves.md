## Save files

A **battery save** contains the data the cartridge retains when you switch off the console.
A **save state** also captures the CPU, memory, display, sound and other devices at one instant.

| File | Use |
| --- | --- |
| `.sav` | Continue from the game's save command or transfer progress to another emulator. |
| `.vstate` | Resume the same machine in vibeEmu or transfer a state between the two players. |
| `.rtc` | Import clock data from a separate clock file when the battery save has no clock data. |

### Transfer a battery save

**Caution.** Replacing a battery save removes the current progress from that file.
Keep a copy of the destination save before you replace it.

**Desktop**

1. Save in the game.
2. Close the game on both devices.
3. Copy the `.sav` file to the folder of the destination ROM.
4. Give the file the same base name as the ROM.
5. Start the game.

For `adventure.gbc`, use `adventure.sav`.
A separate clock file uses `adventure.rtc`.

**Android**

1. Save in the game.
2. Tap **Pause → Return to library**.
3. Open **⋮ → Game details**.
4. To send a save to another device, tap **Export .sav**.
5. To receive a save, tap **Import .sav**.
6. Select the file.
7. If the app offers a saved state, tap **Start without loading**.

**Restore previous save** recovers the battery file from before the last import.
If a game has no battery data or backup, the save controls can be absent.

### Cartridge clocks

MBC3 and MBC30 cartridges of types `$0F` and `$10` use a clock.
vibeEmu stores the clock in the [48-byte footer](https://bgb.bircd.org/rtcsave.html) of the battery file.
Type `$13` stores RAM only.
If the save has a clock footer, the player uses it before a separate `.rtc` file.
The desktop player leaves the separate file intact.

### Save states

**Caution.** Loading a state restores the battery data and clock in that state.
The next battery write can replace later progress.
[Copy the battery save](#transfer-a-battery-save) first.

Disconnect serial accessories and stop pending connections.
On desktop, select **States → Save states**.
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

Time in storage does not advance the clock in a state.
The state does not contain the ROM, host paths, external devices or debugger settings.

When [RetroAchievements](#retroachievements) is active, a state includes progress on unfinished challenges.
**Undo load** also restores the previous counters.
A state without matching progress starts a new attempt.

### State selection

The ROM bytes, hardware revision, boot image and Super Game Boy mode must match.
A different filename alone does not change the desktop slots.
Changing the ROM bytes changes the game identifier.
A slot for another revision still contains a state.

On Android, each library entry has independent slots.
**Resume saved game** proposes the newest compatible Quick or numbered slot.
For equal timestamps, Quick has priority, then the lowest slot number.
**Before last load** selects Recovery. **Start without loading** uses the current battery save.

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
