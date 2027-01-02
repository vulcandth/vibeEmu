# Desktop debugger walkthrough

## Workspace

Open a ROM and choose **View → Develop** to see the [docked workspace](screenshots/develop.png).
**Tools → Event Viewer** and **Tools → Profiler** open those tools directly.
Double-click a tab to give one panel the workspace. **Restore layout**
brings back the other panels. **View → Develop Panels** restores closed panels.

Place an RGBDS `.sym` file beside your ROM with the same base name to
see your labels in the instruction listing, breakpoints and profiler.
With [rgblink -w](https://rgbds.gbdev.io/docs/v1.0.4/rgblink.1), WRAM0 covers
eight KiB. A symbol such as `00:D35D` therefore matches `01:D35D`
in Memory when bank 1 is active. A different upper work RAM bank
has its own labels.
Use `--debug` at launch to pause before the first instruction.
Press **F9** (**Cmd+P** on macOS) to run or pause.

Drag a tab to a tab bar to reorder it, the center of another panel to
group it, or an edge to split the workspace. The highlight previews
the drop. Release over the toolbar to cancel. The tab’s right-click
menu offers the same moves and **Open in Separate Window**.

From Play, these commands open separate windows. Following a link to
Memory or Disassembly leaves the player at its chosen scale. Close a
window to put its tab back, or choose **Dock in Develop** to return to
that tab immediately.

**Tools → Detached Debugger** keeps the instruction listing, registers,
stack and memory together. Double-click a stack value while paused to
see it as code. Right-click a memory byte and choose **Disassemble Here**
to follow it in the same window.

### Running and paused views

Open a tool without interrupting play. The [instruction listing](screenshots/develop-running.png)
keeps its place, including its ROM bank and instruction bytes, until you
pause. If you open it during play, it starts with the first available
sample. Global labels begin at the left edge and local labels are
indented by one character. Use the gutter on an instruction to toggle
its breakpoint.

Choose [**Columns**](screenshots/debugger-columns.png) in the listing
or **Settings → Developer**. Hide just the bank prefix, the entire address,
the instruction bytes or the inline value hints. The remaining columns
move left. Hover over a paused line to see hidden details. These choices
apply to all listings and persist across restarts. **Show All** restores
the default layout.

Registers, the stack and memory keep updating. Video, including the tile
map, VRAM and palettes, can follow every displayed frame. Sound Viewer
and the live Event Viewer have their own freeze controls. Pause the game
to see the stopped CPU and its current instructions together.

In **Registers & Stack**, choose **Reset Counter** to measure LCD dots
from the displayed sample. **Show Total** returns to the machine's total
dot count. Neither button changes the game clock.

To check input while paused, watch **JOYP** at `$FF00` in Memory and
**IF** in Registers. A button in a selected row can request a joypad
interrupt even while the CPU and dot counter stay still.

After a breakpoint, watchpoint, step or automatic recording stop, click
the game picture in Play or **Game Preview** to run again. This includes
the undocked preview, which also accepts game keys when focused. Like
**Resume**, the click lets the stopped instruction execute once and breaks
again on the next visit. Right-click opens the menu.
Manual pauses, link pauses and CPU lockups stay in place when you click.

When a [link partner](DESKTOP.md#network-link-cable) or a player in a
[four-player room](DESKTOP.md#four-player-adapter) pauses, a recording
or a run to the cursor waits for them. **Step Into** and **Step Over**
become available again when the other player resumes and your game is
paused locally. Press **P** to set or clear your own pause while you wait.

Right-click the **Game Preview** tab and choose **Open in Separate Window**
to put the game on a second monitor. The [floating preview](screenshots/game-preview.png)
starts at your Play scale. In either preview, choose **Fit** to use the
available space or **1×** through **16×** for a fixed scale. Scroll or pinch
over the picture to zoom. Drag to pan. Click **Paused** to resume a manual pause.
Fullscreen applies to the focused window. Press **Escape** to return to
the window without changing the player’s scale.

The duration beside **Record** applies to the next recording. The two
tools share the result, so the recorded time can differ from the selected
duration. When space is tight, **Options** holds recording settings and CSV export.
In the Event Viewer, **Sources** also holds the read, write and LCD
switches. Use **Chart** and **Events** to switch views in a
short pane.

### Try the examples

The examples below use the [demo ROM](../examples/cloudrise/). Open
`Cloudrise.gb` with `Cloudrise.sym` beside it, or run this from the
workspace root. Press **B** on the title screen to enter free flight before
recording. The water and timing examples below use that mode.

```sh
cargo run --release -p vibe-emu-ui -- examples/cloudrise/Cloudrise.gb --model cgb
```

## Trace the water effect

1. Open **Event Viewer**. In the live view, compare the sky
   above the balloon with the rippling water below it. Turn **LCD** off
   to see just the timing regions and event markers.
2. With **1 frame** and **Pause at end** selected, press **Record**.
   The frame stays available as you inspect the game. Use the filter
   to find `SCX`, or choose **None** under Sources and enable **SCX**.
3. Select the mark near line 123 or the corresponding row. **Line** and
   **Dot** identify the write within the frame. **Old** and **Value** show
   how the scroll register changed. Hover for the full address and symbol.
4. Double-click the row to visit the instruction. In this build it’s in
   `ScrollLayer.wait`, a few bytes after the label. With that instruction
   selected, press **F2** and resume with **F9** (**Cmd+P** on macOS) to catch the next visit.
   Press **F2** again to disable the breakpoint. The × beside its address
   removes it from the list.

![A selected horizontal scroll write](screenshots/event-scroll.png)

Select the write on line 123 and choose **Set start**. Use **Down** to
move to the next visible SCX write, on line 125. The elapsed time is
**+912 dots**. **Up** moves back. Shift-click an event to set a different
start. Use **Clear start** to remove the marker.

You can measure across retained frames. The display uses the two event
timestamps, even during periods when the LCD is off. To inspect an LCD
point without a nearby event snapping the cursor to it, Alt-click
(Option-click on Mac). A position on the screen alone has no recorded
machine timestamp.

The horizontal axis is time, measured in dots of the display clock. Each
line lasts 456 dots. A normal frame has 154 lines, including the ten lines
of vertical blanking. The picture takes different amounts of time to draw
on different lines. Horizontal gaps can occur while the pixel fetcher
services sprites. Hover over the plot for timing details. **Fit** shows
the full frame. Choose **1×** through **16×** to inspect individual dots.
Scroll or pinch to zoom about the pointer. Drag to pan.

The background bands show the four LCD phases. A marker's color identifies
its source. Match it to the stripe in the event list or the swatch in **Sources**.

In **Live**, the viewer retains the latest two frames. Leave it visible while
stepping to see new events accumulate in the current frame. Selecting an
event freezes the view without pausing the game. Return to **Live** to follow it.
A recording shares data with the Profiler. Choose 1, 10, 60 or 300 frames,
or stop manually. At most eight event frames and 16,384 events per frame
are retained. A breakpoint can leave a partial frame. Narrow windows
use `#1234` for long frame numbers and an asterisk for partial frames.
Hover over the number for the full label. The profile covers the
recording even after earlier event frames have rolled off.

**Include** adds a ROM range to the next recording. Try `0200-023F` and
enable **Reads** to include instruction fetches there. The viewer’s text
filter only searches what was captured. **Export CSV** offers the current
selection of filtered events or all retained frames.

## Stop on one scanline

Select `00:0224` and press **Shift+F2** or choose **Breakpoint Condition**
from the context menu. For the Cloudrise frame shown here, try
`LY = 123 && A & %11 = 1`. Enable the breakpoint if it was disabled,
then resume. The check happens before the instruction runs, so A
holds the proposed value and SCX still contains the previous value.
When comparing with an Event Viewer row, remember that the write takes
place later in the instruction.

![A conditional breakpoint at 00:0224 watching line 123 and register A](screenshots/condition.png)

The first comparison checks for scanline 123. The second checks whether
the low two bits of A are 01. Both must match.

Conditions use [RGBASM integer prefixes](https://rgbds.gbdev.io/docs/v1.0.4/rgbasm.5#Numeric_literals).
`13` is decimal, `$13` is hexadecimal, `%11` is binary and `&17` is octal.
The same rule applies to masks and addresses in brackets. Write
`[$1234]` for a hexadecimal address. The address field outside the
condition still uses hex, including the bank in `00:0224`.

Choose **Condition syntax** in the editor to read the
[full reference](HELP.md#breakpoint-conditions) offline as you type.
The [title](screenshots/condition-syntax.png) includes the RGBDS label at that address if the bank is unambiguous.
RAM breakpoints apply to the CPU address across all banks. Enter a RAM
label or a bank prefix while that bank is mapped. Use the address alone
for a different mapping.
The **if** button in the breakpoint list reopens the editor. Clearing
the field makes the rule unconditional. Editing a disabled breakpoint
keeps it disabled.

## Stop on a write

Open **Tools → Watchpoints** and enter `FF43`, the SCX register. Leave
**Value** empty to catch every write, or enter `01` as in the example to
catch a ripple. Select **Write** and enter a message such as “Water
scroll”. Press **Enter** to add the rule. Resume if paused.

The debugger stops on the next matching write to SCX. Look for
`!` beside the responsible instruction in Disassembly. The `>` marker
tracks the current program counter, which may have advanced. During
interrupt entry, a stack write can have no instruction to mark.

Right-click the stop message and choose **Edit Watchpoint…** to select
the rule that fired. **Disable This Watchpoint** leaves the editor and
other rules alone. Right-click the same message to turn the rule back on.

Double-click the rule to visit its address in Memory. Check or uncheck
the row to enable or disable it. **Update** preserves that choice and
**Add copy** creates a new enabled rule. Disable the rule before you
start a new profile.

![Watching a write and a read in Cloudrise](screenshots/watchpoints.png)

## Break on a hardware exception

Choose **Debug → Exceptions…** or open **Settings → Exceptions** in
Play. Each checkbox is independent. Changes apply across games and
take effect immediately, except when a check needs a fresh write history.

![CPU, memory, sprite and display exception settings](screenshots/exceptions.png)

| Group | When execution stops |
| --- | --- |
| CPU | The program executes `LD B,B` ($40), triggers the HALT bug or decodes an invalid opcode |
| Memory | It reads an unwritten byte, accesses the echo area or locked cartridge RAM, or makes an unusual mapper write |
| Sprite memory | The LCD blocks OAM access, sprite DMA owns the bus, or a 16-bit increment or decrement uses $FE00–$FEFF |
| Display and Super Game Boy | The LCD blocks VRAM access, the game switches off the LCD outside VBlank, or the SGB receiver sees the first data bit of a packet |

Try inserting `ld b,b` in your RGBDS source. Enable just **LD B,B ($40)**,
reload the ROM and run. The marker leaves B unchanged. The debugger opens
on the instruction that fired even when you started in Play. The status
line identifies the check and the original PC. Click the message to
review the rule in Settings. Right-click to disable just that check, copy
the diagnostic or inspect the address in Memory. An attempted write can
have a different value from the byte visible in memory afterward. The
machine still enforces access restrictions and invalid opcodes still
lock the CPU. Use reset or **Jump to Cursor** to recover from a lockup.

**Uninitialized RAM read** tracks work RAM by physical bank, high RAM
and OAM. Enable it before loading the ROM or reset after enabling it.
Loading a state suspends this check until reset. The state contains the
bytes but cannot establish when they were first written.

A break is a prompt to inspect the program. For example, some games use
bank aliases on purpose. The 16-bit check includes stack and HL updates
and can fire even on hardware without the original sprite corruption.
SGB packet checks need an active Super Game Boy receiver.

### Find a stop in the Event Viewer

Leave Live enabled with the viewer visible, or start a recording. At a
watchpoint or exception, right-click the stop message and choose **Show
stop in Event Viewer**. This link appears only if the viewer captured
the stop. A **Break** row marks the end of the CPU step, even with the
LCD off. The diamond on the chart shows its position when the LCD was on.
The original bus access has its own timestamp. To isolate stops, choose
**None**, expand **CPU / interrupts** and check **Break**. The CSV records
the exception key or watchpoint ID in `break_rule`.

![The Water scroll watchpoint fired four dots after the SCX write](screenshots/event-break.png)

## Follow a tile or sprite

1. Choose **Tools → VRAM Viewer**. In **BG Map**, pick the lighthouse at
   column 17, row 8. The cell at `$9911` refers to a tile at `0:$8B90`.
2. Press **Enter** for **Tiles**. Click the reference to return to that
   map cell. References cover both maps and all OAM entries.
3. Open **OAM** and click the center of the basket in the small screen
   preview. Sprite 17 uses palette 1. Its two tiles make up one 8×16
   object. Click the color strip to inspect the palette.
4. Choose **Palettes** to see the other background and sprite colors.
   Try copying a color in hex or the Game Boy Color's RGB555 format.

Enable **Grid** in both **BG Map** and **Tiles** to see 8 × 8 cell
boundaries. Each tab keeps its own grid and zoom settings. Use **Fit**,
choose a scale from **1×** to **16×**, or pinch over the image.
**Colors** applies to all three
views. Choose **Grayscale** to see the pixel indices or **Palette usage**
to see which cells use the same palette.

![The selected tile and map address](screenshots/video-map.png)

![The lighthouse tile in the VRAM grid](screenshots/video-tiles.png)

![Sprite selection from the LCD preview](screenshots/video-sprites.png)

![Background and sprite palette colors](screenshots/video-palettes.png)

## Listen to one sound channel

Choose **Tools → Sound Viewer** while Cloudrise plays. **Solo** Wave
to hear the bass line, then press **Solo** again to return to your mix.
Pulse 2 is routed to the right speaker and Noise to the left. Each graph
shows the channel before mixing, so you can still inspect muted channels.
**Reset mix** or hiding the viewer restores all channels.

![All four channels in Cloudrise](screenshots/sound.png)

Click a graph to freeze all four at one time. Drag the cursor or move it
with the arrow keys. The displayed offset is relative to the end of the
sample buffer. Right-click a graph to inspect its registers in Memory,
prepare a watchpoint, or follow register writes in the Event Viewer.
Choose **Show Wave RAM** on Wave to inspect the instrument data.

## Measure a routine

1. Open **Profiler**. Use the shared recording or capture another frame
   once the game is running. Pick **Routines** and sort by **Self dots**.
2. Find `Ripple`. In a complete frame after startup, it runs 25 times
   at 80 dots per call. That’s 2,000 dots out of 70,224.
3. Select `Ripple` and choose **Inspect routine**. The 11 instructions
   include a return at `00:024A`. In **Callers**, the call from
   `Waterline.shore` accounts for all 25 entries. **Callees** is
   empty because Ripple makes no calls. Select **Back**.
4. Open **Call tree** to see where those calls came from. Use **Callers**
   for individual call sites and **Instructions** for execution counts and
   costs by address. A search in the tree keeps matching paths visible.
5. Open **Timing**. Enter `Scanline` for both endpoints. Choose **Add interval**
   and record several frames. Successive visits during the ripple effect
   can be as close as 912 dots. The gap before the next frame is longer.

![Cloudrise routine profile](screenshots/profiler.png)

![Instructions charged to Ripple](screenshots/routine.png)

**Inspect routine** groups all paths to the selected bank and entry
point. Shared instructions only contribute the hits from that routine.
**Export CSV** includes the selected routine and respects the filter and
sort order. **Back** restores your selection, filter and tree expansion.

### How to read the numbers

- **Self** charges the instructions executed in that routine. **Total**
  includes work done by its callees. Nested totals overlap.
- Elapsed time includes idle dots. The processor can wait in HALT for
  most of a frame. A double-speed CPU still shares the LCD’s dot clock.
- An interval starts immediately before its first instruction and ends
  immediately before the second. The ten instructions before the return
  in `Ripple` cost 64 dots. The return itself costs another 16. An interval
  that ends on the return and a full routine profile therefore differ.
- **IRQ dots** measures time from the start of interrupt entry to dispatch.
  The profiler counts it separately from instructions and idle time.
  Hover over the instruction count to see the three totals. Interrupt
  rows in the Event Viewer show the return address and entry duration.
  Their timestamps mark the end of entry. The CSV includes `irq_entry_dots`.
- An interrupt handler gets a separate root by default. Enable **Nest IRQs**
  before recording to include the handler in the interrupted call path.
- A capture can start or end in a routine. The profiler infers call paths
  from taken calls, returns and interrupts. Like Step out, it recognizes
  a POP HL followed by JP HL at the return slot. Stack switches, jumps into
  functions and other hand-written returns can break that inference. Inspect
  the instruction counts and interval timings alongside the tree.

## Inspect or change the machine

### Find a symbol

After a rebuild, use **Debug → Reload Symbols**. Type the start of a
label in Disassembly, Memory, Breakpoints, Watchpoints or **Profiler →
Timing**. For example, `drawb` lists `DrawBalloon` and its local labels.
Each row shows the bank and address. If there are fewer than six prefix
matches, the list also includes labels that contain your letters in order.
For example, `cpyb` finds `CopyBytes` and `copy_bytes`. Select a suggestion
to use an abbreviation. Pressing Enter on `CB` alone still goes to `$00CB`
unless the file defines a label named `CB`.

![Matching RGBDS names and their addresses](screenshots/symbol-suggestions.png)

- Use **↑** or **↓** to select a row. **Enter** uses it immediately.
- Click a row or press **Tab** to complete the name without submitting it.
- Press **Escape** to close the list and keep the text.

RGBDS distinguishes case. If `UpdateSound` is the only matching name,
you can type `updatesound` and press **Enter**. If the file also defines
`UpdateSOUND`, choose a row or type the exact name. An exact spelling
takes priority over a hex address or I/O name. Use `$CAFE` for the
address when `CAFE` is a label.

### Inspect a different ROM bank

Press **Ctrl+G** (**Cmd+G** on macOS). Enter a bank and address such
as `09:7976`, or a symbol in that bank. Disassembly shows the code in
bank 09. The game keeps its current bank.

- Press **F2** to set a breakpoint, or **F4** to run to the address once.
  Both stop when the CPU reaches `7976` in bank 09.
- **Back** returns to the previous location. **PC** shows the current
  instruction. **Jump to Cursor** and **Call Cursor** require the CPU
  to have the selected bank mapped.
- Choose **View Instruction Bytes** to see the same bank in Memory.
  You can also enter `09:7976` directly in Memory. The preview is
  read-only. Choose **Show mapped bank** to return to the CPU view.

An address without a bank uses the current CPU mapping. A RAM symbol
requires its bank to be mapped.

### MBC6 banks

The controller maps two 8 KiB pages at `$4000` and `$6000`. **Registers & Stack**
shows each page separately. `RO` marks ROM and `FL` marks flash.
A breakpoint with a ROM bank number matches only that ROM page.
Use an address without a bank to stop when code runs from flash.
The SRAM windows at `$A000` and `$B000` each select a 4 KiB bank.

### Edit bytes

Pause the game. Double-click a byte in **Memory** or select a range and
choose **Edit bytes…**. Type or paste hex pairs such as `3E 2A C9`,
`$3E, $2A, $C9` or `3E2AC9`. The first byte goes at the lowest selected
address. The number of bytes you enter sets the end address. Check the
range before you press Enter to apply. Escape cancels the edit.

An invalid byte or a range that crosses `$FFFF` or unusable memory
cancels the entire write. ROM edits last until you reload the game.
Writes to cartridge RAM can change your in-game save. I/O writes can
trigger hardware actions. Consider making a [save state](SAVE_STATES.md)
first. To monitor a range instead, select **Watch** and adjust the range
or access type in Watchpoints.

### Inspect a range

Drag from one byte to another, Shift-click an endpoint, or hold Shift
while moving with the keyboard. **Find** selects the matching bytes.
**Copy Bytes** gives a space-separated hex string in address order.
**Copy as Text** uses a period for each nonprinting byte. **Watch**
prepares a rule covering the whole selection, including both endpoints.

To separate a lookup table from the surrounding code, pause and select
its bytes in a single ROM bank. Right-click and choose **Mark as
data**, then **Disassemble Here**. The marked bytes appear as RGBDS
`db` directives. A partial instruction just before the table also
appears as data if decoding it would consume bytes from the table.
Select the marked range and choose **Clear Data Mark** to undo the
annotation. Marks stay with the physical ROM bank for this session.
Reloading or replacing the ROM clears them. The ROM is never modified.

| Shortcut | Action |
| --- | --- |
| F9 on Windows or Linux, Cmd+P on macOS | Run or pause |
| Shift+F9 | Run Ignoring Breaks |
| F7 / F3 / F8 | Step Into / over / out |
| Shift+F7 | Advance a frame |
| Up / Down, Page Up / Page Down | Navigate the selected list or memory grid |
| Enter | Follow an operand, open the selected result, or edit selected bytes while paused |
| Left / Right in Disassembly | Return to the previous address / follow the operand |
| Shift+arrows, Shift+Home/End or Shift+Page Up/Down in Memory | Extend the selection |
| Ctrl+C in Memory | Copy selected bytes |
| Space in Watchpoints | Toggle the selected rule |
| F2 / Shift+F2 | Toggle the cursor breakpoint / edit its condition |
| F4 / Shift+F4 | Run to Cursor / run to cursor ignoring other breaks |
| F6 / Shift+F6 | Jump to Cursor / call cursor |
| Ctrl+F8 | Jump to the return address on the stack |
| Ctrl+G / Ctrl+F | Pause and go to an address or symbol / search memory |
| Ctrl+Shift+L | Reload Symbols |

Use Command in place of Ctrl on macOS. Enter `02:4005` to refer to
one physical ROM bank or `*:4005` to accept any mapping. Pressing F2
again disables a rule and keeps its condition. Resuming from a
breakpoint lets that instruction execute once and stops on a later visit.

The Pause and Screenshot bindings (P and F12 by default) work in the
workspace and detached inspectors. Finish editing a field before using
them. Lists keep their navigation keys even if you assign one to Pause.
When you step over a call or run to the cursor, the listing regains
keyboard focus at the stop unless you moved to another control.

### What a step does

- **Step Into** completes one instruction, including any interrupt entry
  it triggers. If already asleep, the debugger waits for wake-up for at
  most 70,224 dots. It can stop at the interrupt vector before its first
  instruction. **Next Frame** runs to a display boundary.
- **Step Over** follows a taken CALL or RST to the return address at the
  original stack depth. This avoids stopping on an inner recursive
  return. Other instructions, including untaken calls, take a single step.
- **Step Out** follows stack releases and taken RET or RETI instructions.
  It also recognizes an immediate POP HL followed by JP HL. An unusual
  stack switch or a function that never returns may require a manual pause.
- Both commands respect intermediate breakpoints and watchpoints.
  **Shift+F4** and **Shift+F9** temporarily ignore saved breakpoints,
  watchpoints and exceptions. A CPU lockup still stops the run.
- **Run to Cursor** executes the intervening code. **Jump to Cursor**
  immediately redirects the PC, releasing HALT, STOP or a CPU lockup.
  **Call Cursor** also pushes the current PC. It requires two bytes of
  work or high RAM below SP. **Ctrl+F8** pops a return address. These
  edits advance no device clocks.

### Check the debugger against BGB

The [BGB manual](https://bgb.bircd.org/manual.html) describes the
forward stepping, run and breakpoint shortcuts that inspired these
commands. Some shortcuts differ. For example, Shift+F7 advances a
frame here. Reverse execution is unavailable.

The [command fixture](../crates/vibe-emu-ui/tests/fixtures/commands.asm)
is a small RGBDS program built for this check. With RGBDS 1.0 installed,
`python scripts/check_desktop_roms.py` verifies both ROMs and the
Cloudrise symbols against their sources. To use the checked-in builds,
run this from the workspace root

```sh
cargo test -p vibe-emu-ui visual_tests::commands
```

The tests drive egui keyboard events and the emulation worker. They
compare CPU registers, bank mapping, a work RAM byte and HALT state at
known stops. To repeat the independent checks on Windows with a local
copy of BGB 1.6.6, run

```powershell
python scripts/check_debugger_stops.py --bgb 'C:\path\to\bgb.exe'
```

The optional script runs BGB headlessly with a disposable configuration.
It checks [53 stops](../crates/vibe-emu-ui/tests/fixtures/commands.txt)
and [12 exception origins](../crates/vibe-emu-ui/tests/fixtures/exceptions.txt)
without changing the expected results. It forces DMG except for the SGB
packet case. It tests breakpoints and watchpoints at expected locations,
without operating BGB’s GUI. BGB reports an access before the instruction
completes. vibeEmu preserves its origin and displays the completed effects.
BGB can also stop at a sleeping PC. Here a pre-execution breakpoint waits
for a fetch, so the HALT case checks the state after stepping into HALT.

### Compare the keys by hand

Open [commands.gb](../crates/vibe-emu-ui/tests/fixtures/commands.gb) in
DMG mode and break at `$0161`. Use **F7** for Step Into (Trace in BGB),
**F3** for Step Over and **F8** for Step Out. Try these in order in
either debugger. PC and SP are hexadecimal.

| Keys | PC after each key | Final SP | What to check |
| --- | --- | --- | --- |
| F7, F3 | 0180, 0181 | DFFA | The routine saved HL above its return address. |
| F3, F8 | 0184, 0164 | DFFE | The inner call updated D and the outer call restored HL. |
| F7, F3, F3 | 0165, 0168, 016B | DFFE | The first conditional call fell through. The second ran. |
| F3, F7, F3, F3 | 016C, 016D, 0170, 0171 | DFFE | Both restart handlers returned. HL now contains 0171. |
| F3, F7, F7, F7, F7 | 01A0, 01A2, 01B0, 01B1, 01B2 | DFFC | The routine is about to recurse. |
| F3, F8 | 01B5, 01A5 | DFFE | At 01B5, SP must be DFFC and C must be 01. An earlier visit has SP DFFA. |

Select `$0209` and press **F4** to run to the cursor. **F7** enters
VBlank at `$0040` with `$020A` on the stack. **F8** returns to `$020A`.
Run to `$0213` and step into HALT. The PC reads `$0214` while the CPU
sleeps. In the 64-bit BGB build tested here, another F7 advances idle
time at the same PC. **F3** while asleep reaches `$0040`. In vibeEmu
either step waits for wake-up, up to the limit above.

Finally, run to `$0245`. **F3** should stop at `$0248` with ROM bank 2
selected and DE equal to `$0302`. Set a breakpoint at `$0280` and press
**F9** (**Cmd+P** on macOS) twice. B goes from 01 to 02 on the second visit.

#### SameBoy cross-check

With the same fixture in the SameBoy 1.0.2 debugger, use `step`, `next`
and `finish` for the three stepping commands. Two differences are useful
when comparing traces.

- At `$0170`, `next` reaches `$01A5`. Three individual steps show the
  jump back to `$0171` via `$0010` and `$0011`. The handler uses POP HL
  and JP HL. Both vibeEmu and BGB stop at `$0171` with **F3**.
- At `$0209`, `step` exposes `$020A` before interrupt entry. The next
  step reaches `$0040`. After `finish`, check C to distinguish the two
  visits to `$020A`. The interrupt increments it from 02 to 03.

The [in-app guide](HELP.md) is available in **Help → vibeEmu Help**.
