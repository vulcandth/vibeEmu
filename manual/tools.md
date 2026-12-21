## Event Viewer

The [Emulicious](https://emulicious.net/) Event Viewer inspired this tool.
Select **Tools → Event Viewer** on desktop.
Use **Chart** and **Events** to change views in a narrow window.

### Read the chart

One dot is one tick of the display clock.
A frame contains 154 scanlines of 456 dots each.
A double-speed CPU does not change the duration of a dot.

The horizontal axis gives the dot in the scanline.
The vertical axis gives the scanline.
The picture shows when pixels appeared.
An interruption in a row can indicate a delay in fetching a pixel.

The chart uses the LCD position at the time of each bus access.
Some pixel times come from calculations for scrolling, window and sprite delays.
Point to a pixel to check the timing source.

| Control | Effect |
| --- | --- |
| Wheel / drag | Zoom / move the chart. |
| Click a mark or a row | Select the event and hold the live view. |
| Alt+click or Option+click | Select a dot even when an event is nearby. |
| Double-click / Enter | Open the instruction if the event has a PC. |
| Up / Down | Select the previous or next visible event. |
| Home / End | Select the first or last visible event. |
| **Live** | Return to current events. |

### Trace a register write

1. Select **Live**.
2. Select **Writes**.
3. Enter `SCX` in the register filter.
4. Select a row.
5. Compare the old and new values.
6. Double-click the row to open the instruction.

The stop for a watchpoint or exception occurs at the end of the CPU step.
Right-click its message and select **Show stop in Event Viewer**.
A diamond marks the **Break** row when the LCD is on.
Look before this row for the bus access.
With the LCD off, the row has a time but no chart position.

### Measure an interval

1. Select the first event.
2. Select **Set start** or use **Shift+click** on the event.
3. Select another event.

The signed difference uses display dots and includes time with the LCD off.
**Clear start** removes the reference point.

### Record and export

The Event Viewer and Profiler share one recording.
Starting a new recording replaces the previous one.
Export any results that you need first.

1. Select a duration.
2. For ROM reads, enter a hexadecimal range such as `0200-023F` in **Include**.
3. To stop execution at the end, select **Pause at end**.
4. Select **Record**.

A breakpoint can end the recording early.
**Live** retains two frames. A recording retains up to eight recent event frames.
The profile covers the entire recording.

Enable **Reads** to see the recorded ROM accesses.
A filter cannot recover an event outside the capture range.
**Export CSV** writes the filtered selection or all retained event frames.
The `break_rule` field gives the exception key or watchpoint ID.
The `irq_entry_dots` field gives the duration of interrupt entry.

## Profiler

Select **Tools → Profiler**.
Select the recording length and press **Record**.
Use **Options** in a narrow panel for the recording settings and CSV export.

### Read a profile

| View or column | Meaning |
| --- | --- |
| **Routines** | Execution grouped by entry point. |
| **Self** | Time spent in instructions of the selected routine. |
| **Total** | Time in the routine and the routines it called. Nested totals overlap. |
| **Call tree** | Individual paths from each root through the calls. |
| **Callers** | Call sites and their targets. |
| **IRQ dots** | Interrupt entry time, separate from instruction and idle time. |

Point to the instruction count for the time breakdown.
Time in HALT contributes to elapsed time.
An interrupt handler starts a separate path by default.
Select **Nest IRQs** before recording to include handlers under the interrupted routine.

Select a row and press **Enter** to open the code.
In an unfiltered call tree, use **Right** to expand a branch and **Left** to collapse it.
**Inspect routine** shows instructions, callers and direct callees.
**Back** restores the previous selection and filter.

The profiler infers calls from executed instructions.
A stack switch, a jump between routines or a nonstandard return can change the inferred path.
Use the instruction counts and timing intervals to check it.

### Timing intervals

1. Open **Profiler → Timing**.
2. Enter the start and end addresses or symbols.
3. Select **Add interval**.
4. Select **Record**.

The interval includes the start instruction. It ends before the end instruction.
An interval that ends at a return therefore excludes the return itself.
Use the same address twice to time successive visits to a loop.
A start without a matching end gives no sample.

Compare the minimum, mean and maximum times.
Interrupts and waits can increase the elapsed time.
[Follow a routine in the example recording](../debugger/#measure-a-routine).

## Graphics and sound inspectors

### Video memory

Open **Tools → VRAM viewer** or the **Video** tab.
Use the arrow keys to select a cell.
**Home** and **End** select the first and last cells.
**Details** opens the selected item when the panel cannot show both the grid and preview.

| Tab | Data and controls |
| --- | --- |
| **BG map** | Background, window or fixed tile map. **Auto** follows the LCDC addressing mode. |
| **Tiles** | Pattern data in both video banks on Color hardware. Select a reference to return to a map or sprite. |
| **OAM** | All 40 sprite entries. Click the same point again to select another overlapping sprite. |
| **Palettes** | Color strips. **Copy hex** copies the displayed color. **Copy RGB555** copies the 15-bit Color value. |

**Viewport** outlines the area at SCX and SCY, including wraparound.
If the game changes scrolling within a frame, the map can differ from the final picture.
Double-click a map cell or press **Enter** to select its tile.

The inspector does not switch hardware banks.
**Show in memory** requires a mapped bank.
An OAM entry can exist even when sprite priority, transparency or the scanline limit hides its pixels.
Sprite color zero is transparent.

### Sound Viewer

Open **Tools → Sound Viewer**.
The four graphs show Pulse 1, Pulse 2, Wave and Noise before stereo routing and volume.
A muted channel can still have a waveform.

Select **Solo** to hear one channel. Select it again to restore the mix.
**Mute** changes only the output.
**Reset mix** or closing the viewer clears the listening controls.

| Control | Effect |
| --- | --- |
| Sample count | Selects a window of 128 to 4096 samples. |
| Click or drag on a graph | Freezes all channels at the same time. |
| Left / Right | Moves by one sample. |
| Page Up / Page Down | Moves by 64 samples. |
| Home / End | Selects the oldest or newest sample. |
| Clear **Freeze** | Resumes the live display. |

Right-click a graph to inspect the channel registers, watch writes or filter the Event Viewer.
For Wave, **Show wave RAM** opens the 16 bytes that contain 32 four-bit samples.
