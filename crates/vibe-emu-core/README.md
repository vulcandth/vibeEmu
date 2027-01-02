# vibe-emu-core

A Game Boy and Game Boy Color emulator for Rust. You supply the ROM, input,
clock pacing, display and audio device. The library runs on stable Rust 1.88
or newer and uses only `std`, including with all features enabled.

[API and examples](https://docs.rs/vibe-emu-core/) · [Project and desktop app](https://github.com/vulcandth/vibeEmu) · [Test results](https://github.com/vulcandth/vibeEmu/blob/main/TEST_STATUS.md)

```toml
[dependencies]
vibe-emu-core = "1"
```

## Run a frame

This example uses a tiny ROM that loops at address `0x100`. Replace it with
`Cartridge::from_file("game.gb")?` to load a game and its battery save.

```rust
use vibe_emu_core::{Cartridge, GameBoy, Model, gameboy::{FrameSource, RunStop}};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rom = vec![0; 32 * 1024];
    rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR to itself
    let cart = Cartridge::try_from_bytes(rom)?;
    let mut gb = GameBoy::with_cartridge(Model::default(), cart, None)?;

    let result = gb.run_until_frame(140_448);
    assert_eq!(result.stop, RunStop::Frame);
    let frame = gb.frame(FrameSource::Display);
    assert_eq!(frame.dimensions(), (160, 144));
    Ok(())
}
```

`Model::default()` selects a DMG-C. Pass `Model::Cgb(CgbRevision::RevE)`
with `vibe_emu_core::hardware::CgbRevision` for a Color. The last argument
to `with_cartridge` selects the boot sequence. `None` starts after boot.
Pass `Some(bytes)` to run a matching boot ROM. Monochrome models take 256
bytes and color models take 2,048 compact or 2,304 mapped bytes.
The core does not bundle firmware. With `None`, VRAM reflects the selected
revision. For example, DMG0 omits the registered symbol at `$8190` and
its tile-map entry at `$9910`.

The [play](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/examples/play.rs)
example adds input and audio. The [debug](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/examples/debug.rs)
example stops in a banked routine, watches a write and replays it from a
checkpoint. Both run as documentation tests.

The [profiling examples](https://github.com/vulcandth/vibeEmu/blob/main/docs/PERFORMANCE_WORKFLOW.md)
measure audio queue throughput and emulator speed. The two that run games
take a path to your own ROM.

## Changes since 0.1.0

To upgrade from 0.1.0, change the dependency to `vibe-emu-core = "1"`.
Cargo keeps `0.1` requirements on the earlier line. Version 1.0.0 retains
the 0.1.0 entry points, the Rust 1.88 minimum and the v1 checkpoint format.
The player, libretro and Rust package versions can change independently.

- [Trace the bus](#inspecting-the-lcd-and-bus), inspect LCD timing and
  audio channels, or break on a hardware exception. Use `Editor::jump` to
  resume at another address and `Editor::write_bytes` to edit a range.
- [Apply Game Genie and GameShark codes](#cheat-codes) with
  `GameBoy::set_cheats`, or use `set_cheats_with_limits` for a fixed
  number of VBlanks. The original ROM stays unchanged.
- [Run standalone games](#driving-a-game) with `run_unlinked`, or attach
  a Game Boy Printer or DMG-07 Four Player Adapter. The new
  `LinkPort::is_disconnected` method defaults to `false`.
- [Restart a game or save frontend data](#checkpoints-and-resets) with
  `restart_game` and `StateStore::with_frontend_data`. Existing `StateStore`
  load methods still return `io::Result<()>`. Snapshots keep the v1 format.

## Inspecting the LCD and bus

Run `cargo run -p vibe-emu-core --example trace` from the workspace to
locate a scroll write and inspect the next available scanline. The
[example](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/examples/trace.rs)
uses a six-byte program and runs as a documentation test.

- `gb.inspect().lcd_position()` returns the internal line and dot, or
  `None` while the LCD is off. The internal line can differ from LY.
- During visible HBlank, `gb.inspect().line_timing()` reports the first
  HBlank dot and the output dot for each of the 160 pixels. Check
  `reconstructed` before relying on individual pixel clocks. Some lines
  use the transfer scheduler’s stall model instead of FIFO timestamps.
- `gb.set_trace_observer(...)` installs a synchronous callback for
  `debug::TraceEvent`. CPU reads and control flow include LCD positions.
  CPU and DMA writes include the mapped byte before the write and the
  driven value. A blocked write or register mask can make the final
  contents differ. The observer excludes debugger peeks and edits.

Keep only the observations you need in caller-owned storage. Pass
`None` to detach. The existing `set_cpu_observer` stream is independent.
The [desktop Event Viewer](https://github.com/vulcandth/vibeEmu/blob/main/docs/DEBUGGER.md#trace-the-water-effect)
uses these observations to match a scroll write with its instruction
and location on a scanline.

### Optional debugger checks and audio

Start with `gb.set_exception_watchpoints([(Exception::BlockedVram, 1)])`
using `vibe_emu_core::watchpoints::Exception`. Give each rule its own ID
across both exception and ordinary watchpoints. Pass `[]` to remove just
the exception checks.

`run_for_dots` and `run_unlinked` can batch peripheral clocks while checking
each instruction. The CPU finishes the matching step and reports the first
hit in `RunStop::Watchpoint` or `step().hit`. Use the hit's `pc` to locate
the instruction. Interrupt entry can change the CPU's current PC during
that step. Accesses during interrupt entry have no instruction PC.

Enable `Exception::UninitializedRam` before running or reset to start
tracking. `gb.inspect().tracking_ram_writes()` is false after loading a
state, which lacks per-byte write history. `gb.edit().jump(address)`
explicitly redirects execution and releases a sleeping or locked CPU.

Call `gb.set_audio_monitor(Some([false; 4]))` to collect up to 4,096
samples of the four channels at the output sample rate. Read
`gb.inspect().audio_monitor()` for the samples, timers and channel levels.
Each sample contains four values from 0 to 15 in pulse 1, pulse 2, wave
and noise order. Capture works without a sound device. Set a flag to
true to mute that channel in the host mix. The captured values and
game registers remain unchanged. Pass `None` to detach.

When comparing recordings with 0.1.0, you may hear a difference during
HALT on monochrome models. In 0.1.0, batched playback sometimes sampled
a different channel level than single-stepping. Version 1.0.0 keeps
the same sample timing with or without a passive debugger attached.

## Migrating from 0.0.2

Version 0.1.0 raises the minimum Rust version from 1.85 to 1.88. `GameBoy`
now owns the CPU and memory bus privately. Import `Cartridge`, `GameBoy` and
`Model` from the crate root and the input and frame types from `gameboy`.

| In 0.0.2 | In 0.1.0 |
| --- | --- |
| `gb.mmu.load_cart(cart)` on a new machine | `GameBoy::with_cartridge(model, cart, None)?` |
| `gb.cpu.step(&mut gb.mmu)` | `gb.step()` |
| `gb.cpu.cycles` | `gb.elapsed_dots()` in LCD dot periods |
| `gb.cpu.a` | `gb.inspect().cpu().a` |
| `gb.mmu.read_byte(addr)` in a debugger | `gb.inspect().peek(addr)` for a passive read |
| `gb.mmu.input.update_state(bits, &mut gb.mmu.if_reg)` | `gb.set_buttons(Player::One, Buttons::from_active_low(bits))` |
| `gb.mmu.apu.enable_output(rate)` | `gb.enable_audio(rate)` |
| `gb.mmu.ppu.framebuffer()` | `gb.frame(FrameSource::Lcd).rows()` |

## Driving a game

- Pace execution with `model.clock_hz()`. A normal frame takes 70,224 LCD
  dots. The final instruction can cross the requested budget. Check
  `RunResult::stop` even if you asked for a frame. On `RunStop::Serial`,
  service the link and resume with the remaining dots. Handle faults and
  watchpoints separately. Keep delivering input and running during STOP.
- `FrameSource::Display` includes any Super Game Boy border. `GameArea`
  keeps the SGB colors and crops the border. Read `0x00RRGGBB` pixels with
  `rows()` or reuse a vector with `copy_to`.
- Send a full button state for each player. Move the consumer returned by
  `enable_audio(rate_hz)` to the audio callback and drain signed 16-bit
  stereo pairs. A full queue drops new samples. Powering off the APU with
  NR52 keeps the queue connected and feeds it silence.
- Implement `serial::LinkPort` for a cable endpoint. Use
  `pending_external_byte` and `clock_link` for an external clock.
- For standalone playback, `run_unlinked(budget)` can batch an existing
  external-clock wait on an open line. The byte stays pending. Check the
  stop reason as usual and resume with the remaining dots after a serial
  stop. Use `run_until_frame` or `run_for_dots` when supplying cable clocks.
- Connect a Game Boy Printer with `replace_link(Box::new(printer::Printer::new(on_sheet)))`.
  The callback receives 160-pixel-wide, palette-mapped sheets as the paper
  advances in emulated time. Keep the callback short and encode images on
  the host. See the [printer example](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/examples/printer.rs).
- Use one `four_player::Adapter` for the Game Boy Four Player Adapter (DMG-07).
  Attach a `four_player::Port` to each of up to four separate consoles.
  Advance each port after every step. See the [packet and timing reference](https://github.com/vulcandth/vibeEmu/blob/main/docs/DMG07.md).
- `inspect()` reads without changing the machine. Use `region` for physical
  banks and `peek` for the current mapping. `edit().write` and `write_bytes`
  honor I/O effects. `write_bytes` checks every mapped address before
  writing and rejects a range past `0xffff`. Use `write_region` to edit a
  physical bank. These edits take no emulated time. `run_until` checks
  breakpoints before execution. Watchpoints report the first matching
  event of the step.

## Cartridge controllers

`Cartridge::try_from_bytes` and `Cartridge::from_file` detect the controller.
Use `Cartridge::mapper_kind()` to identify it. This includes unbanked ROM,
MBC1 and MBC1M, MBC2, MBC3 and MBC30, MBC5, TPP1 and the controllers below.
The original `MapperSnapshot::kind` field reports `MbcType::Unknown` with
the header byte for controllers added after 1.0.

| Controller | Behavior |
| --- | --- |
| [MBC6](https://gbdev.io/pandocs/MBC6.html) | Two independent 8 KiB ROM or flash windows and two 4 KiB SRAM windows. `mbc6_mapping()` gives the current pages. Flash commands report completion immediately. |
| [MBC7](https://gbdev.io/pandocs/MBC7.html) | Two-axis tilt and serial EEPROM. Call `GameBoy::set_cartridge_tilt(x, y)` in units of gravity. Positive values tilt right and down. The game decides when to latch the sample. |
| [MMM01](https://gbdev.io/pandocs/MMM01.html) | The menu selects a game and locks its banking limits. The loader recognizes the menu in the last 32 KiB or at the front of a rearranged dump. |
| [M161](https://gbdev.io/pandocs/M161.html) | The first ROM write selects one 32 KiB game until power-off. The known Mani cartridge uses type `$10`, title `TETRIS SET` and header checksum `$3F`. |
| [HuC1](https://gbdev.io/pandocs/HuC1.html) | Independent ROM and RAM banks. Selecting infrared replaces the RAM window. |
| [HuC-3](https://gbdev.io/pandocs/HuC3.html) | RAM, infrared, clock and speaker. Commands complete on the semaphore write. Inspect the clock and event registers with `Cartridge::huc3_clock()`. |

Use `Cartridge::has_rumble()` to check for a motor. On
[MBC5](https://gbdev.io/pandocs/MBC5.html#rumble) types `$1C` to `$1E`,
bit 3 controls the motor. Only bits 0 to 2 select a RAM bank.
[TPP1](https://github.com/aaaaaa123456789/tpp1/blob/master/specification.md#rumble-control)
can request one or three speeds. Call `GameBoy::take_rumble()` once per
frame to get the average strength from 0 to 65535. This includes pulses
that end before the frame does. Stop the host motor when you pause or unload.

To connect two infrared ports, pass the value of each cartridge's
`infrared_output().unwrap_or(false)` to the other machine's
`set_cartridge_infrared` between steps. The desktop and Android apps
do not pair infrared ports.

HuC-3 speaker requests are separate from APU samples. Read the tone number
with `GameBoy::take_cartridge_tone()`. The included players approximate
the four [reported sounds](https://gbdev.gg8.se/forums/viewtopic.php?id=744).

## Cheat codes

Parse each code into a `cheats::CheatCode`. Pass the complete list of enabled
codes to the machine after you insert a cartridge.

```rust
use vibe_emu_core::{Cartridge, GameBoy, cheats::CheatCode};

let mut gb = GameBoy::default();
gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
let patch = "AA1-00F".parse::<CheatCode>().unwrap();
gb.set_cheats(&[patch]);
assert_eq!(gb.inspect().peek(0x0100), 0xaa);
gb.set_cheats(&[]);
assert_eq!(gb.inspect().peek(0x0100), 0);
```

Game Genie changes what the CPU and debugger read. GameShark writes
to RAM at VBlank. Removing a code stops future writes. Resetting the
machine or loading a state keeps the active codes. Save states include
the contents of RAM. Store your cheat list separately.

Use `GameBoy::set_cheats_with_limits` to stop individual codes after a set
number of in-game VBlanks. For example, write once to work RAM.

```rust
use std::num::NonZeroU32;
use vibe_emu_core::{Cartridge, GameBoy};

let mut gb = GameBoy::with_cartridge(
    Default::default(), Cartridge::from_bytes(vec![0; 0x8000]), None,
).unwrap();
gb.set_cheats_with_limits(&[("015923C1".parse().unwrap(), NonZeroU32::new(1))]);
gb.run_until_frame(80_000);
assert_eq!(gb.inspect().peek(0xc123), 0x59);
assert_eq!(gb.cheat_frames_elapsed(), 1);
```

Pass `None` to leave a code active. Each installation starts the counter
at zero. If you replace a live list, subtract the elapsed frames first
and omit expired codes. A reset or a state load preserves the counter.

## Checkpoints and resets

`save_state()` captures the machine, including cartridge RAM and clock.
Use `save_state::metadata(&bytes)` to read a checkpoint’s format version.
Keep the bytes opaque. The crate version and the file format version are
independent.
`load_state(&bytes)` checks the model, ROM and boot image before replacing
the machine. A later battery flush writes the restored RAM to the current
save path. With the default `state-store` feature, `state_store` also handles
filesystem slots and recovery. Set `default-features = false` to use just
the buffer API for checkpoints.

The buffer API and `StateStore::new` restore the exact saved clock. To
include time since capture, call `.with_clock(BatteryClock::CatchUpTo(now))`
on the store with a fresh timestamp for each load. This advances only
the restored cartridge clock. A missing or future timestamp adds no time.
If the machine stays in memory while paused, call
`GameBoy::advance_cartridge_clock(elapsed)` once for that interval.
Do not count time already covered by a battery or state load.

Use `StateStore::with_frontend_data` to save up to 1 MiB of application
data alongside the machine. The returned `FrontendStates` view saves the
current machine and data to Recovery before a load. Its load methods
return the incoming bytes, or an empty vector for a machine-only state.
Validate imported data before use. Keep secrets out of state files.
The machine-only methods discard application data.

| State | `reset()` | `reset_power_on()` | Successful `load_state()` |
| --- | --- | --- | --- |
| CPU and devices | Model-specific post-boot values | Power-on values, PC zero | Saved boundary and clock |
| Installed boot image | Retained, overlay disabled | Retained, overlay enabled if supplied | Existing image must match saved identity |
| Cartridge and clock | Retains mapper, storage and RTC | Resets mapper controls, retains storage and RTC | Restores mapper, storage and RTC, keeps current file paths |
| Controller input | Released | Released | Restores saved input. Use `restore_buttons` to reconcile physical controllers without a synthetic edge. |
| Link, audio and debugger | Keeps endpoint, audio connection, observers and watchpoint rules | Same as soft reset | Restores the saved portable link stub. Keeps current audio connection, CPU, trace and serial observers and watchpoint rules. External link sessions reject checkpoint operations. |
| SGB display | Preserves command-host mode or borrowed border | Same as soft reset | Validates host mode and restores saved display state |

Use `restart_game()` for a player’s **Restart** command. It resets the
mapper controls and preserves RAM, EEPROM, flash and the RTC. With an installed boot image
it runs the firmware again. Without one it restarts at `$0100`.

A one-shot SGB scanline observation ends on reset or restore. Clocks, frame
numbers and PC can move backward when a checkpoint is installed. Save buffers
include a host creation timestamp. Use `save_state_at` with a fixed timestamp
to compare whole checkpoints when testing deterministic replay.

## Battery saves

`Cartridge::from_file("game.gb")` reads `game.sav` and advances a running
clock by the time spent offline. `GameBoy::flush_battery()` atomically
replaces that file. Keep the save with the matching ROM. Battery files
contain no game identifier.

| Cartridge | `.sav` contents |
| --- | --- |
| MBC3 or MBC30 with a timer | RAM followed by a [BGB/VBA clock](https://bgb.bircd.org/rtcsave.html) with live and latched registers. Reads 44 or 48 bytes and writes 48. |
| MBC6 | 32 KiB SRAM, 1 MiB flash, 256 hidden bytes and a sector 0 protection byte. Imports can omit the flash or just the hidden bytes and protection flag. Omitted data stays intact. |
| MBC7 | 256 bytes of EEPROM (512 for Command Master). Each 16-bit word is little-endian. |
| HuC-3 | RAM and a 136-byte clock footer with packed registers and a timestamp. Also reads the compact 17-byte SameBoy footer. |
| TPP1 with a timer | RAM followed by the [SameBoy 1.0 clock format](https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/gb.c) with 20 bytes of flags, timestamp and live registers. |
| Other battery RAM | RAM only. |

`Cartridge::ram()` includes flash and EEPROM. Use `Cartridge::sram()` for
only the RAM that can appear in the external memory window.

A clock in `.sav` wins over a separate `.rtc`. With raw RAM or no save,
the loader can import a detached footer, an old vibeEmu clock or the
32-byte little-endian [SameBoy 1.0.2 libretro clock](https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/gb.h)
at the nominal clock rate. The next flush stores the clock in `.sav`.
vibeEmu never writes or deletes a `.rtc`. Unknown clock data produces
an error before play.

If you only have BGB's old 12-byte `.rtc` and raw RAM, back up both files.
In [BGB](https://bgb.bircd.org/manual.html), enable **Save RTC in SAV file
(VBA compatible)** under **Misc**, then load and close the game.
The sidecar alone omits the time zone. Hosts that know the original
save time and UTC offset can use `BatteryImage::from_bgb_legacy`.

For storage you manage yourself, `export_sav` and `import_sav` exchange
complete files in memory. Use `BatteryClock::Emulated` for reproducible
playback or `BatteryClock::CatchUpTo(now)` to add elapsed time. The latter
advances only a running clock and leaves the game's latched MBC3 reading
alone. `export_battery` and `import_battery` exchange separate RAM and
clock buffers with subsecond progress. Keep these buffers in private
storage to avoid collisions with other emulators' `.rtc` files.

### Calibrating a cartridge clock

For deterministic playback of a physical MBC3 or MBC30 timer, configure the
cartridge before passing it to `GameBoy::with_cartridge`. For example,
`cart.set_mbc3_rtc_divisor_offset(-69)?` sets one cartridge second to
4,194,235 nominal 4,194,304 Hz ticks. Zero is the default. CPU double speed
does not change this rate. Save states restore the calibration and exact
phase. Portable `.sav` files have whole-second precision. To calibrate
offline catch-up too, load the ROM bytes, set the offset, then import the
battery with `BatteryClock::CatchUpTo`. The convenience file loader applies
its initial catch-up at the nominal rate.

## Other models and Super Game Boy output

`Model::Mgb` selects the Pocket or Light. `Model::Agb0` and `Model::Agb`
run GB and GBC games on the Advance. The Advance models share their
post-boot register values. To observe the boot differences, supply the
corresponding boot ROM. Native GBA games are unsupported.

`Model::Sgb` and `Model::Sgb2` emulate the Game Boy subsystem with a
high-level Super Game Boy host. The first uses the NTSC SNES clock.
Games with the SGB and licensee flags can set palettes, upload a border,
mask the screen and request up to four players. The display is 256×224
with the border and 160×144 without it. `gb.inspect().sgb()` reports the
controller count, active player and unsupported commands. SNES code, sound
and BIOS menus are outside the host's scope.

On a CGB machine, choose one of two extensions for games with SGB features.

- `gb.enable_sgb_extensions()` lets a CGB machine receive live SGB commands.
  CGB pixels keep their original colors. This combination is fictional.
- `gb.borrow_sgb_border(None, 600)` runs a separate SGB for up to 600 frames
  and copies the first complete border. Monochrome games keep the palette
  that the CGB selects at startup. The call returns `false` if the cartridge
  lacks SGB support or no border arrives. The CGB machine keeps its own
  CPU state and RAM, and stays in single-player mode.

## Tracing

Enable the features you need and install a `diagnostics::LogSink`. The
core sends these events at `Level::Trace`.

| Feature | Events |
| --- | --- |
| `cpu-trace` | Changes to the pending interrupts during entry, including a switch to a different handler |
| `apu-trace` | Channel 1 triggers and sweep timing, channel 4 register writes and noise triggers |
| `ppu-trace` | VRAM reads and writes, OAM DMA requests and starts |

For more PPU detail, set the following environment variables before the
first access. The core reads these settings once per process.

| Set to `1` | Additional trace records |
| --- | --- |
| `VIBEEMU_TRACE_OAMBUG` | DMG OAM corruption, including the row selected by the scanner |
| `VIBEEMU_TRACE_LCDC` | CPU writes to LCDC with the program counter |
| `VIBEEMU_TRACE_LCD_REG_WRITES_ALL` | Changes at the PPU to LCDC, SCY, WY and WX |
| `VIBEEMU_TRACE_SCX_WRITES_ALL` | Horizontal scroll changes |
| `VIBEEMU_TRACE_OBJ_DEBUG` | Sprite fetch timing, row addresses and tile bytes |

For a sprite problem on a few scanlines, set `VIBEEMU_TRACE_OBJ_DEBUG_LINES=10-12,20`.
The two register traces accept the same filter with `_LINES` in place of `_ALL`.
`VIBEEMU_TRACE_FRAME_MIN` and `VIBEEMU_TRACE_FRAME_MAX` limit these three traces
to an inclusive frame range.

## License

[MIT](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/LICENSE).
The [third-party notices](https://github.com/vulcandth/vibeEmu/blob/main/crates/vibe-emu-core/THIRD_PARTY_LICENSES.md)
cover code adapted from SameBoy and the bundled test fixtures. The ROM
test harness caches additional suites outside the published package.
