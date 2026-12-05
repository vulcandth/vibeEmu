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

The default `state-store` Cargo feature provides filesystem-backed save slots
and recovery through `state_store`. Consumers that supply their own storage
can use `default-features = false` to omit that module and its `tempfile`
dependency. `GameBoy::save_state`, `prepare_state`, and `load_state` remain
available and preserve the complete machine as validated byte buffers. This
does not change emulation, rendering, audio, or the save-state format, and it
does not make the core `no_std`.

For example, a target with its own filesystem adapter can depend on:

```toml
vibe-emu-core = { version = "0.0.2", default-features = false }
```

Audio output stays connected across software APU power cycles (`NR52`): the
existing consumer receives silence while powered off and resumes on power-on.
The mixer distinguishes a disabled DAC (analog silence) from an enabled DAC
receiving digital zero (a positive DC offset), including the audible transitions
used by sample players. DAC attack and decay are currently instantaneous
approximations; the output high-pass filter removes steady DC offsets.

## Usage

Add `vibe-emu-core` to your `Cargo.toml`:

```toml
[dependencies]
vibe-emu-core = "0.0.3"
```

The main entry point is `GameBoy`, which holds the `cpu` and `mmu` fields.
Run bounded CPU intervals to advance emulation and read the framebuffer from
`mmu.ppu`:

```rust
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

// Load a ROM from bytes
let rom = std::fs::read("game.gb").unwrap();
let cart = Cartridge::from_bytes(rom);

let mut gb = GameBoy::new(Model::default());
gb.load_cart(cart);

// Run one frame
gb.mmu.ppu.clear_frame_flag();
while !gb.mmu.ppu.frame_ready() {
    gb.cpu.run_for_dots(&mut gb.mmu, 4096);
}

// Access the 160×144 ARGB framebuffer
let pixels = gb.mmu.ppu.framebuffer();
```

`run_for_dots` stops at a frame boundary or active serial transfer and finishes
the current instruction even if it exceeds the dot budget. APU and PPU state
are fully synchronized when it returns. DMG and CGB PPU clocks are combined
between register/memory observations, stopping before interrupt and DMA events.
Use `Cpu::step` for debugger/single-instruction execution. Custom `LinkPort` implementations retain instruction-level polling
by default; self-contained endpoints can override `requires_instruction_polling`.

While the CPU is in STOP, keep stepping the machine and delivering input.
A button on a selected JOYP row wakes it even when joypad interrupts are
disabled. DMG delivers blank host frames while its LCD counters are stopped.
On CGB the LCD continues to scan with the bus ownership it had at STOP entry.

For a full integration example, see the
[vibe-emu-ui](https://github.com/vulcandth/vibeEmu/tree/main/crates/vibe-emu-ui)
crate in the workspace.

## Audio queue ownership

Starting in 0.0.3, move the `AudioConsumer` returned by `Apu::enable_output`
into the audio callback. The APU owns the producer. Code using `audio_queue`
directly should likewise move each endpoint to its owner. Both endpoints
implement `Send` and have dropped their previous `Clone` and `Sync` implementations.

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
boot ROM behavior; supply the matching image to `Mmu::load_boot_rom` when
starting with `GameBoy::new_power_on`. Skipping boot initializes their shared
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


For `Model::Sgb` and `Model::Sgb2`, use `ppu.display_dimensions()` and
`ppu.display_framebuffer()` for the 256x224 image with borders. CGB hybrids and
machines with a borrowed border use the same dimensions; unextended models
return their normal 160x144 output. `ppu.framebuffer()`
remains the uncolorized Game Boy LCD image for debugging and ROM comparisons.
Set controllers 1?4 with `mmu.input.set_player_state(player, active_low_buttons)`
using zero-based player indices 0?3;
`ppu.sgb.as_ref().unwrap().player_count()` reports the game's requested count.

The high-level host supports PAL01/23/03/12, PAL_SET/TRN, ATTR_BLK/LIN/DIV/CHR,
ATTR_TRN/SET, CHR_TRN/PCT_TRN, MASK_EN, MLT_REQ, and ICON_EN command disabling.
Transfers reconstruct data from the LCD's palette-mapped shades after three
frames. Screen freeze preserves the shade image while allowing palettes and
borders to change. Commands require the cartridge's SGB flag and licensee marker.
No SNES BIOS is needed. SNES sound, native SNES programs, OBJ_TRN, BIOS menus,
and startup/border animations are not implemented. Unsupported command IDs are
reported by `Sgb::unsupported_commands()` as a bit mask.

Protocol references: [Pan Docs](https://gbdev.io/pandocs/SGB_Command_Summary.html),
[SameBoy's high-level host](https://github.com/LIJI32/SameBoy/blob/master/Core/sgb.c),
and [SameSuite's SGB hardware tests](https://github.com/LIJI32/SameSuite/tree/master/sgb).
