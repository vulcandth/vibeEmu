## Memory and watchpoints

### Memory editor

The Memory panel shows bytes in the current CPU mapping.
Use **Ctrl+F** on Windows and Linux or **Command+F** on macOS to search.
**Find** selects the matching bytes.

| Control | Action |
| --- | --- |
| Arrow keys | Move by a byte or a row. |
| Home / End | Go to the first or last byte in the row. |
| Page Up / Page Down | Move one page in the current column. |
| Shift with navigation or a click | Extend the selection. |
| Ctrl+C or Command+C | Copy the bytes in address order. |
| **Copy as text** | Copy printable ASCII. A period replaces each nonprinting byte. |
| **Watch** | Prepare a watchpoint for the selected bytes. |

**Caution.** An edit changes the running machine.
Save a state before you change memory or registers.

1. Pause the game.
2. Double-click the byte or register.
3. Enter a hexadecimal value.
4. Press **Enter** to apply the value or **Escape** to cancel.

### Code and data

To display a table in a bank of ROM, pause the game.
Select the bytes in Memory.
Right-click and select **Mark as data**.

Disassembly shows `db` directives for those bytes.
An instruction that would extend into the marked range also appears as data.
The mark stays with the physical bank and does not modify the ROM.
**Clear data mark** removes the annotation. A reload clears all marks.

### Watchpoints

A watchpoint stops execution after a matching access.
Unlike a code breakpoint, it can cover a range of addresses.

1. Select **Tools → Watchpoints**.
2. Enter a hexadecimal address, a range such as `C000-C01F` or a symbol.
3. Select **Read**, **Write**, **Execute** or **Jump**.
4. For a specific byte, enter a hexadecimal **Value**. For **Jump**, leave **Value** empty.
5. Select **Add**.

Both endpoints count. The range applies to every bank.
For **Execute**, **Value** matches the opcode.
For example, address `FF43`, **Write** and value `01` catch a write of 1 to the scroll register.

Select a row and press **Space** to switch the rule on or off.
Press **Enter** to open its address in Memory.
**Update** keeps the enabled state. **Add copy** makes a separate enabled rule.
**New** clears the input fields. **Delete** removes the selected rule.

### Hardware exceptions

Open **Debug → Exceptions** or **Settings → Exceptions**.
Each switch applies across games.

| Group | Checks |
| --- | --- |
| CPU | `LD B,B` (`$40`), a HALT bug or an invalid opcode. |
| Memory | Unwritten RAM, echo RAM, locked cartridge RAM or an unusual cartridge controller write. |
| Sprite memory | Blocked OAM access, a bus conflict during sprite DMA, or a 16-bit increment or decrement in `$FE00–$FEFF`. |
| Display | Blocked video RAM access or LCD shutdown outside vertical blanking. |
| Super Game Boy | Start of a packet while the Super Game Boy receiver is active. |

For a source marker, insert `ld b,b` in the assembly code.
Enable **LD B,B ($40)** and run the rebuilt ROM.
The instruction leaves B unchanged.
Click a stop message to review the check or right-click to disable it.

**Uninitialized RAM read** tracks individual bytes of work RAM, high RAM and OAM.
Enable it before the game starts, or reset the game after you enable it.
Loading a state suspends this check until the next reset.

A blocked write can leave the byte unchanged. The message reports the value on the bus.
Invalid opcodes lock the CPU even when their check is off.
See [Change execution](#change-execution) to recover after you correct the instruction.
