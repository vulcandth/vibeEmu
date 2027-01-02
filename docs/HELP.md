# vibeEmu Help

## Playing a game

Choose File > Open ROM or drop a .gb or .gbc file onto the player. To keep a
favorite within reach, open File > Recent ROMs and choose Pin ROM.

### Default controls

Use the arrow keys to move. A and S press the Game Boy’s A and B buttons.
Press Enter for Start and Tab for Select. Hold Space to fast-forward.
Press P to pause or resume and F12 to save a picture.

On Mac, Command+P also pauses or resumes. Command+W closes the front
tool window or closes the ROM in the player. Command+Q quits vibeEmu.

In an ordinary window, Escape opens the game menu unless you assigned
it to Quit. Escape closes an open menu first.

Open Emulation > Controls on Windows or Linux. On Mac, open
vibeEmu > Controls. Choose Keyboard to change keys or check shortcuts.
Select a binding and press a new key. If it’s taken, you can swap the two
keys. Choose Unbind to clear a binding or Escape to cancel. For Quit,
choose Use Escape to quit if you want Escape to close the app.

In Controls, choose Controller. Move the sticks and press buttons
to check the highlighted bindings. Select a Primary or Alternate binding
and press the new button. To assign a stick direction, move the stick
from the center. Swap buttons exchanges two assignments. Move button
transfers an assignment to an empty slot. Escape cancels the change.
Restore defaults affects the selected tab.

On Windows and Linux, F10 opens File. Press Alt with the first letter
of a menu to open it directly. Up and Down follow the commands, including
rows that start outside the window. Right enters a submenu and Left
returns to its parent. Otherwise Left and Right switch menus. Press Enter
to choose a command or Escape to close the menu. On Mac use the system
menu bar.

### Picture size

View > Window Scale picks an integer multiple of the original picture.
In windowed Play, hold Ctrl (Command on Mac) and press + or − to change
the scale by one step.
For a larger picture, try Fit to Screen or Fullscreen. On Mac, use
View > Enter Full Screen or Control+Command+F on the active window.
Press Escape to leave fullscreen, even if Escape is bound to Quit.
Hide the status bar from View.

For a window the size of the picture, choose View > Picture Only or
press Ctrl+3 (Command+3 on Mac). Right-click the picture or press Escape
to bring the bars back. The player remembers your status bar preference.

### Playback speed

In Settings > General, set Normal speed and Fast-forward separately.
Hold Space for fast-forward and release it to return to normal speed.
The default is 200% (twice normal). Choose Unlimited to run as fast as
your computer allows. Clear it to use your previous limit again.

The status bar groups Pause and Mute on the left. The percentage on
the right is the target speed. Max means unlimited speed. Hover over FPS
to see the measured speed, including frames between redraws.

Settings > Audio > Fast-forward applies above 100%. Keep pitch is the
default. Speed up audio raises the pitch with the speed. Mute silences
fast-forward. Speeds below 100% are silent.

### Video & Colors

In Settings > Video & Colors, choose Sampling to control how the player
scales the picture. Use Screen effect to add scanlines or an LCD grid.

The default for CGB colors is Unfiltered. Game Boy Color LCD approximates
the original screen. DMG palette uses the four shades under
Monochrome palette, from light to dark. The SGB border keeps its colors.

### Screenshots

Press F12 or choose Tools > Capture Screenshot to save a PNG at the
original resolution. The picture includes the Super Game Boy border
when shown. Window scaling, filters and menus stay out of the PNG.

By default, pictures go in a screenshots folder next to the ROM.
Hover over Screenshot saved (Saved in a small window) to see the path. Click
it to copy the path. Settings > Capture shows the most recent path for
this game and lets you choose another folder. Picture Only stays clear
while you take a screenshot.

### RetroAchievements

Open a game and choose Emulation > Achievements. Sign in with your
RetroAchievements account. While signed in, vibeEmu sends each game's
ROM hash and your progress to RetroAchievements.

You stay signed in until you quit. Remember me saves a login token in
the system credential store. Sign out removes the saved sign-in.

If access is denied, check your email verification on RetroAchievements.
Use Locked or Unlocked to filter the list. Find an achievement searches
titles and descriptions. New unlocks appear in the status bar for four
seconds. With the bar hidden, look beside the picture or in the window title.

In Casual mode, save states include progress on unfinished challenges.
Loading a state without progress starts a new attempt. Earned achievements
stay unlocked. Wait for pending unlocks to sync before closing the game.

### Finding help

Use the topic list above to browse. Find searches every topic. Press
Ctrl+F (Command+F on Mac) to search, Enter for the next match, Shift+Enter
for the previous one and Escape to dismiss the search bar.

Help > Project Website opens the guides, screenshots and demo ROM.
Help > Troubleshooting shows the app and core versions, platform,
renderer and emulated model. Copy troubleshooting info puts just that
text on the clipboard. Report a problem on GitHub opens the issue list.

Choose Help > Discord Community to open the public vibeEmu invite in your
browser. View Releases opens the project’s GitHub releases.

Choose Help > Check for Updates on Windows or Linux. On macOS, choose
vibeEmu > Check for Updates. The player checks GitHub only when you ask.
Select Include preview builds to see prereleases. View release opens
the download page in your browser.

Help > Third-Party Licenses works offline. Find the package name and use
License text to skip past the list of packages. Copy all copies the entire
report. F3 and Shift+F3 move between matches while Find is open.

## Saving and restoring

Games with battery-backed memory can save their own progress in a .sav
file. A save state captures the entire machine, including the cartridge
RAM and clock. Loading one rewinds both. Back up your .sav file first if
you want to keep later progress in the game.

### Move an in-game save

Use the game's Save command. File > Export In-Game Save (.sav) makes a
copy of the current cartridge save. Choose a different filename.

Open the matching ROM and disconnect any serial device. File > Import
In-Game Save (.sav) restarts the game with that save. File > Restore
Previous Save brings back the one you had before the import.

The player saves changes next to the ROM during play and on close.
If two windows use the same .sav, the last save replaces the file.
Use separate ROM folders to keep both saves.

If you see Unsaved, the player will retry. If the game cannot save on
close, choose Retry, Save As… to write another file, or Cancel to stay.

### Quick save and undo

F5 saves to Quick. Shift+F5 loads it. Use States > Undo Load to return to
the moment before the last load. Repeat to swap between those two moments.
The Recovery slot survives a restart and changes on the next successful load.

### Keeping a copy

Open States > Save States for ten numbered slots. Export writes the current
machine to a .vstate file. Import loads one. Use the same ROM bytes and a
compatible machine configuration. For other emulators, use the game’s .sav
file instead.

Disconnect the serial device in Peripherals before using save states.
Stop listening or cancel a pending connection first. Restoring one side
cannot rewind the other device.

## Cheat codes

Open Emulation > Cheats (Ctrl+K or Command+K). Choose Add cheat.
Put one code on each line or separate codes with a plus sign.
Select Save to keep the codes together under one switch.

### Game Genie

In the demo ROM, 99E-3BE-2AA starts a route with 99 seconds.
Use six or nine hexadecimal digits. Hyphens are optional. A six-digit
code replaces a byte when the game reads a ROM address. A nine-digit
code also checks the original byte. Use a code for your game revision.
Some changes take effect only when you restart the game.

### GameShark

In the demo ROM, 01596DD8 holds the timer at 59 seconds.
Use eight hexadecimal digits. At each vertical blank, the emulator
writes a byte to RAM. Type 01 uses the current bank. Types 80–8F select
cartridge RAM and 90–97 select work RAM. Back up your in-game save
before you use a code that writes to cartridge RAM.

### Duration

Select Once (1 frame) for one GameShark write. A Game Genie code replaces
ROM reads until the next vertical blank. For a longer interval, choose
Set frame count. Turn the entry on again to repeat it.

The count stops while the game is paused or cheats are off. Loading a
state does not rewind it. Timed entries are off when you reopen the game.

### Turn off cheats

Clear Enable cheats to suspend all the codes for this game. This stops
future writes. It cannot undo changes to RAM or to an in-game save.
Loading a state keeps your current cheat settings.

## Settings and peripherals

Open Settings from Tools, or from the vibeEmu menu on a Mac. Use the
search field to narrow the list of settings. General includes the theme
and emulation speed. Controls lists keyboard and controller assignments.

### Audio output

In Settings > Audio, choose System default to follow changes to the
computer’s audio output. Choose a device by name to use it whenever
it’s available. If you unplug it, the player tries the default output
and switches back when the selected device returns.

### Choosing hardware

Use Emulation > System & Boot to choose a model and boot ROM. If a game
is open, save your progress first and choose Apply and reload ROM.
Discard changes returns to the settings the game started with.

A file you choose for a model takes priority. For empty slots, choose
Built-in vibeEmu ROM to see the sunset or Skip boot to start immediately.
Older profiles keep Skip boot. If a save state needs different firmware,
restore the setting you used when you made it.

For a monochrome game on Color or Advance, hold a direction during the
built-in sunset to preview a palette. Add A or B for more colors.

### Printing a picture

Choose Tools > Peripherals > Game Boy Printer and print from the game.
Wait for printing to finish before you reset or close the game.

Open Tools > Print Gallery or click Printer in the status bar. Use the
arrow keys to browse. Choose Favorite to keep a print in Favorites.
Copy image puts it on the clipboard. Export PNG saves a full-size copy.
The gallery remains available after you close the game or disconnect.

### Connecting devices

Open a game on each device. On desktop, choose Tools > Peripherals >
Link Cable (Network). On Android, pause and open Settings > Peripherals.
Use a trusted network. Choose Listen on one device. On the other, enter
the listener’s IP address and port (5000 by default), then choose Connect.
Use 127.0.0.1 only for two copies on the same computer.

Resume both games and choose a multiplayer option in each. If you see
Partner paused, the other player needs to resume. Press P to keep your
own game paused when they resume. Choose Disconnect to end the session.
For compatible games, select Mobile Adapter. Click Mobile or the link
status in the desktop status bar to reopen Peripherals.

### Four Player Adapter

Open a game with Four Player Adapter support on each device. Choose
Four Player Adapter in Peripherals. Use a trusted network.

Choose Host room on one device. Give the other players your local IP
address and TCP port (5001 by default). Use Copy IP Address on desktop.
Each guest enters that address and port and chooses Join room.

Resume all games and select multiplayer in each. Ready means the game
has answered the adapter. Start the match after everyone joins. If play
stops, check the lobby for paused players. Use Leave room to disconnect.
Only the host can close the room.

## The debugger

Choose View > Develop for a docked workspace. Drag a tab onto a tab
bar to reorder it, into the middle of a panel to group them, or to an
edge to split the panel. Release outside the dock to cancel.

Right-click a tab to move, split, group or open it in a separate window.
Double-click to maximize it. Restore layout brings the other panels back.
View > Develop Panels reopens a closed panel.

In Play, Tools opens each inspector in its own window. Following a link
to code or memory keeps the player at its current size. Dock in Develop
switches to the workspace. Closing a floating tool returns it to its
former group if the neighboring panels are still there.

### Inspecting a running game

Opening a tool leaves the game running. The disassembly holds the last
stopped instruction, or the first sample if you opened it during play.
Registers, stack, memory, video and sound keep updating. Event Viewer
follows the game in Live mode. Use F9 (Command+P on Mac) to pause.

To measure time between instructions, choose Reset Counter in Registers
& Stack. Step or run to the next stop. Read the elapsed LCD dots.
Choose Show Total to see the total dot count again.

After a breakpoint, watchpoint, step or completed recording, click the
picture in Play or Game Preview to continue. Right-click for the menu.
If you paused the game yourself, click Paused or press P to resume.
A locked CPU needs a reset or jump.

Right-click the Game Preview tab and choose Open in Separate Window.
The preview starts at the player’s scale and accepts game keys when
focused. Use F11 (Control+Command+F on Mac) or double-click the picture
to fill the screen. Escape restores the preview. The main window keeps
its size. In the window or tab, choose Fit or a scale from 1× to 16×.
Scroll or pinch to zoom. Drag to pan.

With automatic pause enabled, moving between vibeEmu windows keeps
the game running. Switching to another app suspends a recording or
run without losing its progress. A manual pause stays in effect.

### Stepping and breakpoints

P and F12 also work from a debugger window. If you change those keys,
use your bindings here too. A text field keeps its typing keys, and a
focused list keeps its navigation keys.

F9 (Command+P on Mac) pauses or resumes. F7 steps one instruction, including any interrupt
entry it triggers. If the CPU is asleep, F7 waits up to one frame for
it to wake. Shift+F7 runs to the next display frame.

F3 steps over CALL and RST, including recursive calls. F8 steps out of
the current routine. Both honor breakpoints. Use Pause to stop
a run if the routine never returns.

Global labels start at the left edge. A small indent marks local labels.
Select an instruction below a label. F2 toggles its breakpoint.
F4 runs to the cursor. Starting on a breakpoint allows that instruction
to run once. Shift+F4 runs to the cursor ignoring other breaks.
Shift+F9 ignores all breakpoints, watchpoints and exception checks
for this run. A CPU lockup still stops.

F6 jumps to the cursor without running the code in between. Shift+F6
also pushes the current PC as a return address. Keep two bytes of work
or high RAM free below SP. Ctrl+F8 (Command+F8 on Mac) pops a return
address and jumps to it. A direct jump releases HALT, STOP or a lockup.

### Conditional breakpoints

Select an instruction and press Shift+F2, or click the if button
in the breakpoint list. Choose Condition syntax for examples.
Clear the field to stop on every visit. Editing a disabled breakpoint
keeps it disabled.

### Exceptions

Choose Debug > Exceptions or Settings > Exceptions to pause on a
hardware event. Enable just the checks you need. The settings apply
across games. Click the stop message to return to these settings.
Right-click the message to disable just the check that fired, inspect
its address or copy the details. Disable all turns off every check.

Try LD B,B ($40) to stop at markers in your source. The debugger shows
the instruction that triggered a check with ! and the current PC with >.
For a blocked access, the reported byte is the value on the bus. A
blocked write can leave the destination unchanged.

The uninitialized RAM check watches individual bytes of work RAM,
high RAM and sprite memory. Enable it before opening the ROM or reset
to start tracking. Reset again after restoring a save state.

An invalid opcode locks the CPU even with its check off. Enabling the
check opens the debugger at the fault. Reset to start over, or correct
the code and jump back to the instruction to try it again.

### Addresses and symbols

With a debugger tool open, press Ctrl+G (Command+G on Mac) to pause
and go to an address or RGBDS symbol. Press Enter to visit it.
Use 02:4005 for a particular ROM bank or *:4005 for any bank.

You can inspect a different ROM bank without switching the game's bank.
Enter 09:7976 or a symbol in that bank. Press F2 to set a breakpoint
in bank 09, or F4 to run there once. Choose PC to return to the current
instruction. In Memory, choose Show mapped bank to leave the read-only
preview. An address without a bank uses the CPU's current mapping.

Type part of a label in Disassembly, Memory, Breakpoints, Watchpoints
or Profiler > Timing. Suggestions ignore case and show the bank and
address. If you type cpyb, look for CopyBytes after the prefix matches.
Use Up or Down to select a label. Click it or press Tab to
complete the name. Enter submits the selection. Escape closes the list.

An exact RGBDS name takes priority. If only the case differs, a full
name also works when it identifies one label. Use $CAFE to specify a
hex address even if the ROM defines a label called CAFE.

In the listing, use Up and Down to select instructions. Enter or Right follows a code or
data operand. Left returns to the previous address. Home and End jump
to the ends of the listing. Escape releases the keyboard.

Choose Columns above the listing or in Settings > Developer to hide the
address, bank prefix, instruction bytes or value hints. The other columns
move left to use the space. Hover over a paused instruction to check its
address and bytes. Show All restores the defaults in every window.

Keep a .sym file beside the ROM with the same base name. After rebuilding,
use Debug > Reload Symbols. If rgblink uses -w, a bank 00 symbol in
$D000–DFFF refers to the first upper work RAM bank (01).

## Breakpoint conditions

    LY = 123 && A & %11 = 1

Stop before the instruction on scanline 123 if the low two bits of
A are 01. The & operator selects the bits to compare. The && operator
requires both comparisons to be true.

### Numbers

Bare numbers are decimal. Each of these values means 13.

    A = 13
    A = $0D
    A = %1101
    A = &15

Use $ or 0x for hexadecimal, % or 0b for binary and & or 0o
for octal. You can separate digits with underscores.

The same rules apply inside brackets. Use [$1234] for the byte at
hexadecimal address 1234. Outside conditions, address fields such
as 00:0224 still use hexadecimal.

### Comparisons and masks

Compare a source with an unsigned integer. Use = or == for equality,
!= for inequality, or <, <=, > or >= for order.

    F & $80 != 0

This checks the zero flag. A mask goes before the comparison.
Leave a space before an octal mask, as in A & &17 = 1.

Join comparisons with &&. Conditions do not support OR (| or ||),
arithmetic or parentheses.

### Sources

Read a byte from A, F, B, C, D, E, H or L, or a word from AF, BC,
DE, HL, SP or PC. IME is 0 or 1.

    SP < $D000

Use an I/O name such as LY, rLY or SCX. Put an address or a word
register in brackets to read one byte. LY, [LY] and [$FF44] read
the same byte. These reads do not trigger watchpoints.

    [HL] != 0 && [$C000] = 42

### Limits

Names and hexadecimal digits ignore case. Masks and comparison
values must fit the source. The maximum is 255 for a byte, 65535 for
a word and 1 for IME. Conditions can be up to 256 characters long.

## Memory and watchpoints

Open Memory in Develop. Ctrl+F (Command+F on Mac) opens search.

Pause the game. Double-click a byte or select a range and press Enter.
Type or paste hex bytes, for example 3E 2A C9 or 3E2AC9. The first byte
goes at the lowest selected address. Check the destination range, then
press Enter to apply or Escape to cancel.

Click a byte to use the arrow keys. Home and End move within the row.
Page Up and Page Down keep the same column.

Drag across bytes or hold Shift while clicking or navigating to select
a range. Ctrl+C (Command+C on Mac) copies the bytes in address order.
Right-click and choose Copy as Text for printable ASCII. Periods stand
in for nonprinting bytes. Watch uses the whole selection.

### Code and data

Pause and select bytes within a single ROM bank. Right-click and choose
Mark as Data to display them as db directives in Disassembly. Select
the marked bytes and choose Clear Data Mark to decode them again.
Marks follow the bank when it is remapped, last until you reload or
change the ROM, and leave the cartridge untouched.

### Catching a write

Choose Tools > Watchpoints. Enter a hex address, an inclusive range
like C000-C01F or an RGBDS symbol. Addresses match all banks. Select
Read, Write, Execute or Jump. Value can filter a read, write or opcode
by one byte. Leave it empty for Jump. Press Enter or choose Add.

Try FF43 and Write to catch changes to horizontal scrolling. Enter 01 for
Value to stop only when the game writes that byte.
In Disassembly, ! marks the instruction that caused the access and >
follows the current PC. A write during interrupt entry has no instruction
to mark. Double-click a rule to open its address in Memory.

Right-click the stop message or the Watchpoint button in Play to edit
or disable the rule that fired. You can turn it back on in the same
menu while paused.

After selecting a row, use Up and Down to move, Space to enable or
disable the rule and Enter to open Memory.

Select a rule and choose Update to keep its enabled state. Add copy
installs a separate enabled rule. New clears the editor. Delete removes
the selected rule. Editing registers or memory changes the running
machine. Save a state before experimenting.

## Video memory

Open Tools > VRAM Viewer or the Video tab in Develop. Click a cell and
move with the arrow keys. Home and End jump to the first and last cell.
Choose Fit or a scale from 1× to 16×. You can also pinch to zoom.
Inspection leaves the hardware bank alone.

### Maps and tiles

BG Map follows the background, window or a fixed map address. Auto uses
the current LCDC tile addressing mode. Viewport outlines the area at
SCX and SCY, including wraparound. Split scrolling during a frame can
make the finished picture look different.

Double-click a cell or press Enter to see its tile. Tiles shows both
banks on Color hardware. Select a reference to return to its map or sprite.

Colors selects the assigned palette, grayscale or a color for each
palette number. In Tiles, First palette uses the first map or sprite
that refers to the tile. Unused Color tiles appear in grayscale.

Go to memory opens the OAM entry, map cell or tile at the current
selection. Bank 1 shows map attributes. To open a tile, its bank must
be mapped.

### Sprites and palettes

OAM shows all 40 sprite entries. Off-screen sprites are dimmed. Click
the picture to pick a sprite. Click again to cycle through overlapping
bounds. A sprite can be hidden by priority, transparent pixels or the
per-line limit. The inspector still shows its full tile data.

If the grid and preview do not fit together, use Details to inspect the
selected cell. Choose Details again to return to the grid.

Select a palette strip to inspect its colors. Copy hex gives the screen
color. On Color hardware, Copy RGB555 gives the 15-bit value for the
selected color. Sprite color zero is transparent.

## Sound Viewer

Open Tools > Sound Viewer to compare Pulse 1, Pulse 2, Wave and Noise.
The graphs show the four channel values before stereo routing and
volume. A trace can keep moving when its channel is muted or unrouted.

### Listening to a channel

Use Solo to isolate one channel. Click it again to restore your
previous mix. Mute changes only what you hear. Reset mix or hide the
viewer to clear the listening controls.

### Comparing samples

Choose 128 to 4096 samples. Click or drag on any graph to freeze all
four at the same instant. Use Left and Right to move by one sample,
Page Up and Page Down to move by 64, or Home and End to reach the
oldest and newest values. Clear Freeze to follow playback again.

Right-click a graph to see the channel registers in Memory, watch
writes or filter the Event Viewer. Right-click Wave and choose Show
wave RAM to see the 16 bytes holding the 32 four-bit samples.

## Event Viewer

Open Tools > Event Viewer while a game runs. The chart spans 456 dots
across and 154 scanlines down. The frame shows when pixels appeared, so
gaps in a row can reveal a delayed pixel fetch. The background bands show
the LCD phases. Marker colors match the event list and Sources.

Hover to inspect timing. Choose Fit or a scale from 1× to 16×.
Scroll or pinch to zoom about the pointer. Drag to pan.

In a small window, use Chart and Events to switch views. Sources holds
the read, write and display switches. The text filter moves there too
when space is tight. Options holds recording settings and CSV export.

### Tracing a change

Select a source to narrow the marks, then click a mark or table row.
The selection freezes the live view. Double-click an event with a program
counter to visit the instruction. Right-click a row for related tools.
Switch back to Live to follow the running game.

When a watchpoint or exception stops a live view or recording, a diamond
marks the stop. Right-click the stop message and choose Show Stop in
Event Viewer to find the matching Break row. It marks the end of the CPU
step. Look just before it for the actual bus access. When the LCD is off
the row still has a timestamp, but there is no mark on the chart.

### Measuring time between events

Click a blank dot to inspect its LCD phase. Hold Alt (Option on Mac)
while clicking to ignore nearby marks. To measure elapsed time, select
an event and choose Set start, or Shift-click that event. Select a second
event. The signed difference is measured in machine dots, including time
spent waiting with the LCD off. Clear start removes the marker.

Use Up and Down to step through visible events, Home and End to jump to
the first or last and Enter to open the instruction. A filter can help
you step through just the writes to a single register.

### Recording events

Choose a duration and press Record. The duration sets the length of
the next recording. Event Viewer and Profiler share the results.
To include instruction fetches and other ROM reads, enter a hexadecimal
range such as 0200-023F in Include before recording. Turn on reads in
the viewer to see them.

The live view keeps two frames. Leave the viewer open while stepping to
see events build up in the current frame. A recording retains the last eight event
frames and profiles the full recording. Breakpoints can end it early.
Export CSV can save the filtered events or all retained frames.

### Reading the chart

A dot is one clock of the display. The CPU can run at double speed without
changing that clock. Reads and writes use the LCD position at the bus
access. Some pixel timings are reconstructed from scroll, window and
sprite delays. Check the chart tooltip for the source of those timings.

## Profiler

Open Tools > Profiler. Choose a recording length and press Record. Select
Pause at end to inspect the machine when it finishes. The Profiler and
Event Viewer share one recording. Starting another replaces it.
In a narrow panel, Options holds Pause at end, Nest IRQs and CSV export.
The view selector replaces the tabs. Choose Routines to see the full list.

### Where time went

Routines groups work by entry point. Self counts work in the routine.
Total includes calls made from it. Nested totals overlap, so adding them
double-counts time. Look at the instruction list to locate expensive code.

Hover over the instruction count for a breakdown of elapsed dots.
IRQ dots measure interrupt entry separately from the previous instruction
or time spent waiting in HALT. The handler itself counts as code.
The Event Viewer shows the duration of each entry next to its return address.

Call tree follows the calls down from an entry point. Callers pairs
each call site with its target. Expand a row in Call tree to inspect one
path. Interrupts have their own roots unless you select Nest IRQs before recording.

Click a row, then use Up and Down or Page Up and Page Down to move
through the sorted results. Enter opens the selected code. Left and
Right collapse and expand branches in the unfiltered call tree.

### Inspecting one routine

Select a row in Routines, Call tree or Callers, then choose Inspect routine.
Instructions shows work in that routine across all recorded paths. Even
when two routines use the same instructions, each gets its own counts.
Callers shows each call site. Callees lists the routines called directly.
Back restores the previous view, selection and filter.

Calls are inferred from execution. A program that swaps stacks, jumps
between routines or returns through hand-written code can produce a
surprising tree. Check the instructions and timings as well.

## Timing intervals

In Profiler > Timing, enter start and end addresses or symbols and choose
Add interval. You can also use the disassembly cursor. Configure intervals
before pressing Record.

### Measuring a loop

Use the same address for both endpoints to measure time between successive
visits. For a routine, select its first instruction and the instruction
immediately after the work you want to measure.

The start instruction counts. The end instruction does not. If the end
points at a return instruction, the return itself is excluded. Time spent
waiting for an interrupt counts toward elapsed time. A final visit with
no matching end produces no completed sample.

For example, in the demo ROM, Ripple takes 64 dots to reach its
return instruction. That instruction adds another 16 dots. The profiler
charges the routine 80 dots, while an interval ending at the return
measures 64.

Compare the minimum, mean and maximum. A large spread can indicate code
that runs only on some frames or an interrupt inside the measured range.
