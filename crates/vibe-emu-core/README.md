[![GitHub License](https://img.shields.io/github/license/vulcandth/vibeEmu)](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)

# vibe-emu-core

> **AI is a tool, not a crutch.**  
>
> *vibeEmu* is a personal project to see how far I could get making an emulator
> using **vibe coding** — describing what you want in natural language and
> letting an asynchronous AI agent do most of the heavy lifting. I chose to do
> this out of fun, to get some exposure to Rust, and to better understand what
> AI is good and bad at, as well as how to interact with it effectively. I also
> wanted an emulator of my own that I could use for other projects.
>
> This project is **not** a statement! I am not endorsing the use of AI, and I
> understand many people have differing opinions about it. vibeEmu passes many
> test ROMs, but I will never claim that it is truly "more accurate" or that it
> contains as much love as the emulators created by the individuals who poured
> their hearts into their work, such as the developers of SameBoy, mGBA, BGB,
> and many many more. AI agents have a tendency to brute-force their way into
> passing tests, whereas the aforementioned emulators are written with deeper
> understanding of the underlying hardware thanks to the effort and expertise
> from their developers.
>
> Although I initially limited myself to vibe coding only, I am less strict about
> limiting myself to it now. I encourage others to open PRs and contribute if
> they'd like. You do **_not_** have to vibe code to contribute! You may use
> vibeEmu to play; I just hope you understand the project for what it is, just
> something fun I did with my spare time.
>
> One final note: the AI did derive some bits of code from other emulators, and
> I have attributed where I felt it was necessary. If you notice any code that
> appears to be derived from elsewhere, please kindly bring it to my attention,
> and I will absolutely provide proper attribution without hesitation.
>
> — Vulcandth

`vibe-emu-core` is the platform-agnostic Game Boy and Game Boy Color emulation
library at the heart of [vibeEmu](https://github.com/vulcandth/vibeEmu). It
aims for cycle-accurate emulation of the CPU, MMU, PPU, and APU.
The core requires Rust 1.88 or newer.

## Features

- Cycle-accurate LR35902 CPU emulation
- Memory Management Unit (MMU) with cartridge support for ROM-only, MBC1,
  MBC2, MBC3 (with RTC), MBC30, MBC5, and TPP1
- Pixel Processing Unit (PPU) — DMG and CGB rendering modes
- Audio Processing Unit (APU) with all four channels
- Game Boy Color (CGB) support including double-speed mode and CGB palettes
- SGB/SGB2 color palettes, attribute maps, game borders, masks, and controller multiplexing
- Serial link port emulation
- Timer and interrupt handling
- Optional tracing features behind feature flags (`ppu-trace`, `apu-trace`,
  `cpu-trace`)

The default `state-store` feature provides filesystem slots and recovery.
Applications supplying their own storage can select `default-features = false`.
Buffer-based checkpoints, battery images, and all machine-control and inspection
operations are available in either configuration. The core requires `std`.

### PPU tracing

Enable `ppu-trace` and install a `diagnostics::LogSink` to see VRAM accesses
and OAM DMA timing. Set these environment variables before the first access
to include more detail. The core reads the settings once per process.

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

### Audio output

Audio output stays connected across software APU power cycles (`NR52`): the
existing consumer receives silence while powered off and resumes on power-on.
The mixer distinguishes a disabled DAC (analog silence) from an enabled DAC
receiving digital zero (a positive DC offset), including the audible transitions
used by sample players. DAC attack and decay are currently instantaneous
approximations; the output high-pass filter removes steady DC offsets.

## Embedding the core

```toml
[dependencies]
vibe-emu-core = "0.1"
```

Use `Cartridge::try_from_bytes` for a game image and `GameBoy::with_cartridge`
to select the hardware model and boot policy. The checked loader reports a short
header or unsupported mapper. Header checksums and declared image sizes are
not authenticity checks. The permissive `Cartridge::from_bytes` also accepts
synthetic images, which is convenient for instruction tests.

Two runnable examples use self-contained ROMs. Run
`cargo run -p vibe-emu-core --example play` to present a frame and consume
stereo audio, or `cargo run -p vibe-emu-core --example debug` to stop in a
banked routine, identify a watched write and repeat it from a checkpoint.
Both examples are compiled and exercised by the crate's documentation tests.

| Task | API and observable behavior |
| --- | --- |
| Start a machine | `GameBoy::with_cartridge(model, cart, None)` applies header-dependent post-boot state. Supply a boot ROM to execute from power-on. Monochrome models take 256 bytes. Color models accept 2048-byte compact or 2304-byte mapped images. |
| Run a player | `run_until_frame(max_dots)` returns elapsed dots, completed frames and a stop reason. Service serial yields and subtract elapsed time from the remaining budget. Handle faults and watchpoints explicitly. A CPU step can cross the budget by its final instruction. Use `model.clock_hz()` for pacing. |
| Display and audio | `frame(FrameSource::Display)` borrows row-major `0x00RRGGBB` pixels. `GameArea` retains SGB coloring and crops its border. Use `rows()` for cropped views or `copy_to` to reuse host storage. Move the consumer from `enable_audio(rate_hz)` to the audio callback and drain pairs of signed 16-bit samples. A full queue drops new samples. |
| Input and cable | Deliver a full `Buttons` state to `set_buttons(Player::One, ...)`. Four players are available to an SGB host. Implement `serial::LinkPort` to connect an endpoint. `pending_external_byte` and `clock_link` support an external clock. |
| Inspect or edit | `inspect()` lends a passive view of CPU, timers, DMA, video, audio, serial, cartridge and input. `peek` and `read` follow current mappings. `region` borrows physical storage even when banked out. `edit().write` patches visible memory or applies an I/O register effect. `write_region` addresses a physical bank directly. Both edits leave the emulated clock unchanged. |
| Debug execution | `step()` reports a decoded instruction or idle/DMA interval. `run_until` accepts pre-execution bank-qualified breakpoints. Read, write, execute and taken-branch watchpoints report the first matching event of a step. CPU and serial observers deliver events synchronously to their caller. Tools own transcripts, trace buffers, symbols and analysis. |
| Persist | Use `save_state` and `load_state` for a whole-machine checkpoint. Use `export_sav` and `import_sav` to exchange a game's battery save. Call `flush_battery` to write the save for a file-backed cartridge. |

When the CPU enters STOP, keep advancing the machine and delivering input. A
button on a selected JOYP row wakes it even with joypad interrupts disabled.
DMG delivers blank host frames while its LCD counters are stopped. On CGB the
LCD continues to scan with the bus ownership it had at STOP entry.

### Reset, restore and ownership

| State | `reset()` | `reset_power_on()` | Successful `load_state()` |
| --- | --- | --- | --- |
| CPU and devices | Model-specific post-boot values | Power-on values, PC zero | Saved boundary and clock |
| Installed boot image | Retained, overlay disabled | Retained, overlay enabled if supplied | Existing image must match saved identity |
| Cartridge and clock | Retains mapper, SRAM and RTC | Resets mapper controls, retains SRAM and RTC | Restores saved mapper, SRAM and RTC, keeps current file paths |
| Controller input | Released | Released | Restores saved input. Use `restore_buttons` to reconcile physical controllers without a synthetic edge. |
| Link, audio and debugger | Keeps endpoint, audio connection, observers and watchpoint rules | Same as soft reset | Restores the saved portable link stub. Keeps current audio connection, CPU/serial observers and watchpoint rules. External link sessions reject checkpoint operations. |
| SGB display | Preserves command-host mode or borrowed border | Same as soft reset | Validates host mode and restores saved display state |

A one-shot SGB scanline observation ends on reset or restore. Clocks, frame
numbers and PC can move backward when a checkpoint is installed. Save buffers
include a host creation timestamp. Use `save_state_at` with a fixed timestamp
to compare whole checkpoints when testing deterministic replay.

### Battery saves

`Cartridge::from_file("game.gb")` reads `game.sav` and advances a running
clock by the time spent offline. `GameBoy::flush_battery()` atomically
replaces that file. Keep the save with the matching ROM. Battery files
contain no game identifier.

| Cartridge | After the RAM bytes in `.sav` |
| --- | --- |
| MBC3 or MBC30 with a timer | [BGB/VBA clock](https://bgb.bircd.org/rtcsave.html) with live and latched registers. Reads 44 or 48 bytes and writes 48. |
| TPP1 with a timer | [SameBoy 1.0 clock format](https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/gb.c) with 20 bytes of flags, timestamp and live registers. |
| Battery RAM without a timer | Nothing. The file contains just the RAM. |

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

### Migrating from 0.0.3

Replace `gb.cpu.step(&mut gb.mmu)` with `gb.step()` and `gb.cpu.cycles` with
`gb.elapsed_dots()`. Replace mutable bus reads from debugger windows with
`gb.inspect().peek(address)`. Move register edits to `gb.edit().set_register`.
Use `gb.frame(...)` and each run's frame count in place of clearing a shared
PPU flag. Use `gb.set_serial_observer` to collect SB writes or completed
transmissions into a host-owned buffer. Replace direct machine serialization
with the validated checkpoint API. Existing version-1 checkpoints remain
readable when their ROM, boot image and hardware match.

## Third-party licenses

See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for the dependencies
and the MIT-licensed routines adapted from SameBoy. The integration tests
download ROMs into a local cache outside the crate package. The packaged
Mealybug and Scribbltests reference images carry their upstream MIT notices
in the corresponding screenshot directories.

## License

This crate is licensed under the [MIT License](LICENSE).

## Additional hardware models

`Model::Mgb`, `Model::Sgb`, `Model::Sgb2`, `Model::Agb0`, and `Model::Agb`
select Pocket/Light, Super Game Boy, Super Game Boy 2, and the two Advance
GB-mode boot revisions. Use `GameBoy::load_cart` to apply header-dependent
startup registers as well as memory state. `Model::is_cgb()` includes AGB;
`Model::is_dmg()` includes the monochrome MGB/SGB families. Frontends can use
`Model::clock_hz()` for pacing (SGB1 uses the NTSC SNES-derived clock).

SGB support covers the Game Boy subsystem, including header-dependent boot
timing, plus the high-level graphics and controller host described below.
AGB models run GB/GBC software, not native GBA software. AGB0 and AGB differ in
boot ROM behavior; pass the matching image to `GameBoy::with_cartridge` to execute it. Skipping boot initializes their shared
register state. Power-on phases remain approximations calibrated against ROM
measurements; boot tests cover both real and skipped boot paths.

## Super Game Boy output

Call `GameBoy::enable_sgb_extensions()` on a CGB machine to enable the fictional
CGB + SGB hybrid. The hardware model, boot registers and clock remain CGB;
native CGB pixels retain their colors underneath the SGB border. SGB transfers
use the rendered two-bit color IDs in native CGB mode, and palette-mapped LCD
shades in monochrome mode. Both reset methods preserve this configuration.
Hybrid mode accepts live commands and does not preboot as SGB to obtain borders.

For the separate **GBC + initial SGB border** mode, load the cartridge into a
normal CGB `GameBoy`, then call `gb.borrow_sgb_border(sgb_boot_rom, 600)`.
This runs a temporary SGB machine, copies the first completed border, and
discards the donor. It neither advances the CGB CPU nor changes its RAM,
boot ROM or cartridge save. The donor has no save paths or external devices.
Pass `None` to skip the donor boot ROM. Only cartridges with both CGB and SGB
headers are eligible. False means no border was captured within the bounded
startup window; gameplay continues as normal CGB. Both reset methods retain
the captured border without enabling JOYP commands or SGB multiplayer.


For SGB output, `gb.frame(FrameSource::Display).dimensions()` reports 256×224.
Unextended models return 160×144. `FrameSource::Lcd` selects the 160×144 LCD
image before SGB composition. `gb.inspect().sgb()` reports the requested
controller count and active player.

The high-level host supports PAL01/23/03/12, PAL_SET/TRN, ATTR_BLK/LIN/DIV/CHR,
ATTR_TRN/SET, CHR_TRN/PCT_TRN, MASK_EN, MLT_REQ, and ICON_EN command disabling.
Transfers reconstruct data from the LCD's palette-mapped shades after three
frames. Screen freeze preserves the shade image while allowing palettes and
borders to change. Commands require the cartridge's SGB flag and licensee marker.
No SNES BIOS is needed. SNES sound, native SNES programs, OBJ_TRN, BIOS menus,
and startup/border animations are not implemented. Unsupported command IDs are
reported by the inspector’s `SgbSnapshot::unsupported_commands` as a bit mask.

Protocol references: [Pan Docs](https://gbdev.io/pandocs/SGB_Command_Summary.html),
[SameBoy's high-level host](https://github.com/LIJI32/SameBoy/blob/master/Core/sgb.c),
and [SameSuite's SGB hardware tests](https://github.com/LIJI32/SameSuite/tree/master/sgb).
