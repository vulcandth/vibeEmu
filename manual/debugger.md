## Desktop debugger

The desktop debugger takes its main commands from [BGB](https://bgb.bircd.org/).
Use the [debugger walkthrough](../debugger/) to try the commands with the demo ROM.

### Develop

Select **View → Develop** for the full workspace.
In Play, use **Tools** to open one inspector in a separate window.
Opening an inspector lets the game continue.

Drag a tab to an edge to split the workspace.
Drag it onto a tab bar to change groups.
Double-click a tab to maximize its panel.
Right-click for layout commands, including **Open in separate window**.
Use **View → Develop Panels** to reopen a panel.

| While the game runs | Display |
| --- | --- |
| Disassembly | Last stopped instruction, or the first sample if you opened the panel during play. |
| Registers, stack and memory | Current values. |
| Video and Sound Viewer | Current picture data and audio samples. |
| Event Viewer | Recent frames when **Live** is on. |

Press **F9** on Windows or Linux or **Command+P** on macOS to pause and update the instruction list.
After a step, breakpoint, watchpoint or recording, click the game picture to resume.
This also works in a separate **Game preview** window.
After a manual pause, press **P** to resume.
A locked CPU needs a reset or a jump.

In **Registers & Stack**, select **Reset Counter** to measure display dots from the current sample.
Select **Show Total** to see the total again.

### Execution commands

Select an instruction in Disassembly first for commands that use the cursor.
Use **Command** in place of **Ctrl** on macOS.

**Run or pause** (F9 on Windows and Linux, Command+P on macOS)
:   Continues from the current PC or stops a run.

**Run ignoring breaks** (Shift+F9)
:   Skips breakpoints, watchpoints and exceptions for this run.

**Step into** (F7)
:   Completes one instruction and any interrupt entry it triggers.

**Step over** (F3)
:   Runs a taken `CALL` or `RST` through its return at the original stack depth. Otherwise it steps once.

**Step out** (F8)
:   Runs until the current routine returns.

**Next frame** (Shift+F7)
:   Runs to the next display frame boundary.

**Run to cursor** (F4)
:   Executes the intervening code until the selected address or an earlier stop.

**Run to cursor ignoring breaks** (Shift+F4)
:   Skips other break conditions until the target. A CPU lockup still stops execution.

**Breakpoint** (F2)
:   Adds a breakpoint or switches its enabled state.

**Breakpoint condition** (Shift+F2)
:   Opens the [condition editor](#breakpoint-conditions).

**Go to** (Ctrl+G)
:   Pauses and selects an address or symbol.

**Find** (Ctrl+F)
:   Opens memory search.

**Reload symbols** (Ctrl+Shift+L)
:   Reads the symbol file again.

If the CPU sleeps, **Step into** waits up to 70,224 display dots for it to wake.
It can stop at an interrupt vector before the first instruction there.
**Step over** and **Step out** honor intermediate breakpoints and watchpoints.

**Step out** follows stack releases, `RET`, `RETI` and an immediate `POP HL` followed by `JP HL`.
A stack change or a routine without a return can prevent a stop.
Press **F9** or, on macOS, **Command+P** to interrupt the run.

### Change execution

**Caution.** These commands change the running machine without executing the intervening code.
[Save a state](#save-states) before you edit the machine.

**Jump to cursor** (F6)
:   Sets PC to the cursor address. Releases HALT, STOP or a CPU lockup.

**Call cursor** (Shift+F6)
:   Pushes PC as a return address and jumps to the cursor. Requires two bytes of work or high RAM below SP.

**Return** (Ctrl+F8)
:   Takes a return address from the stack and jumps there.

These commands do not advance the device clocks.

### Addresses and symbols

Address fields use hexadecimal.
The part before the colon selects the mapping.

| Input | Meaning |
| --- | --- |
| `0224` | Address `$0224` in the current mapping. |
| `02:4005` | Address `$4005` in ROM bank `$02`. |
| `*:4005` | Address `$4005` in any mapping. |
| `BOOT:0000` | Address zero in the boot ROM. |
| `rSCX` or `SCX` | Horizontal scroll register at `$FF43`. |

Put an [RGBDS](https://rgbds.gbdev.io/docs/v1.0.4) symbol file next to the ROM.
Use the same base name, such as `game.sym` and `game.gb`.
The following linker command creates both files from `game.o`.

```sh
rgblink -n game.sym -o game.gb game.o
```

After a rebuild, select **Debug → Reload symbols**.

Type the start of a label in Disassembly, Memory, Breakpoints, Watchpoints or **Profiler → Timing**.
[Symbol suggestions](../debugger/#find-a-symbol) show the bank and address of each match.
For example, `drawb` finds `DrawBalloon` and `DrawBalloon.column` in the demo ROM.

| Key or action | Result |
| --- | --- |
| Up or Down | Select a label. |
| Tab or click a label | Insert the label with its original spelling. |
| Enter | Use the selected label or submit the text in the field. |
| Escape | Close the list and keep the text. |

RGBDS distinguishes upper and lower case.
The debugger accepts a different case for a complete name if only one label matches.
If two names differ only in case, select one from the list or type its exact spelling.
An exact label takes priority over an address or register name.
Use `$CAFE` for the address if the file contains a label named `CAFE`.

The debugger can set a breakpoint in an inactive ROM bank.
Memory and Disassembly show only the active mapping.

[RGBLINK with `-w`](https://rgbds.gbdev.io/docs/v1.0.4/rgblink.1) places all 8 KiB of work RAM in WRAM0.
For addresses `$D000` through `$DFFF`, vibeEmu accepts bank `00` symbols when physical bank `01` is active.
A matching symbol for bank `01` has priority.

### Disassembly

Global labels start at the left edge.
Local labels have a small indent. Select the instruction below a label to set a breakpoint.
The `>` marker shows the program counter.
After an access, `!` marks the instruction that caused it when that instruction is known.

| Keys | Action |
| --- | --- |
| Up / Down | Select an instruction. |
| Enter / Right | Follow a code or data operand. |
| Left | Return to the previous address. |
| Home / End | Select the first or last row. |
| Escape | Release keyboard focus. |

**Columns** controls the address, bank prefix, instruction bytes and value hints.
Hidden columns release space for the remaining text.
Point to an instruction while paused to see its address and bytes.
**Show all** restores the defaults.
