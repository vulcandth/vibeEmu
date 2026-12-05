# GBMicrotest probe audit

None of the 31 ROMs formerly called "visual/interactive probes" requires user
input. Their assembly does not read the joypad or wait for a button. Most simply
use an older result channel or run a continuous visual/audio experiment. Absence
of the `$FF82` completion store is not evidence of interactivity.

Sources: [GBMicrotest at 463eb6b](https://github.com/aappleby/gbmicrotest/tree/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests),
including `header.inc` and `macros.inc`. The ROMs are from the pinned c-sp v7.0
bundle. `roms/gbmicrotest/probes.rs` automates the observations below on DMG revisions B and C.

## Observations

Names omit `.gb`. "Result loop" means the ROM actually executes its endless
`LD [$8000],A` / `JR` display loop with the expected accumulator, not merely that
a byte happens to exist in memory. Screenshots compare every pixel of the sixth
completed frame, with the palette white / `$AA` / `$55` / black. Other continuous
probes are also observed after six frames. Faults, STOP and missed observation
points fail; reaching a timeout alone never passes a probe.

| ROM | Source behavior and automated check |
| --- | --- |
| `000-oam_lock` | OAM lock timing, result loop `$FF` (black at the assembled delay). |
| `000-write_to_x8000` | Repeated constant VRAM write, result loop `$55`; its loop also reloads A. |
| `001-vram_unlocked` | OAM ISR writes `$55` to VRAM `$8000`; check that write succeeded. |
| `002-vram_locked` | Samples STAT near VRAM lock, result loop `$84`. |
| `004-tima_boot_phase` | Timer phase assertion, result loop `$55`. |
| `004-tima_cycle_timer` | Timer assertion, result loop `$55`. |
| `007-lcd_on_stat` | Despite its name/comments, the active instruction reads **LY**, not STAT. Check A/VRAM `$00` and the ISR's final loop at `$004D`. |
| `400-dma` | Copies ROM `$0200..$029F` to OAM. Compare all 160 bytes against the loaded ROM. |
| `500-scx-timing` | Adds four TIMA reads after the OAM-to-HBlank wait; result loop `$49`. |
| `800-ppu-latch-scx` | Fixed SCX latch experiment; exact screenshot. |
| `801-ppu-latch-scy` | Fixed SCY latch experiment; exact screenshot. |
| `802-ppu-latch-tileselect` | LCDC tile-data selection changes; exact screenshot. |
| `803-ppu-latch-bgdisplay` | Disables/re-enables BG within each line; exact screenshot. |
| `audio_testbench` | Configures and triggers continuous channel-4 noise, then loops. Check DAC/channel enabled, length disabled, NR42/43/50/51 = `$F0/$5F/$77/$FF`, and both PCM amplitudes 0 and 15. This checks the programmed experiment, not an entire audio waveform. |
| `cpu_bus_1` | Constant HRAM write loop; `$FF80 = $55`. |
| `dma_basic` | VRAM-to-OAM DMA during rendering. Compare all OAM bytes, including PPU/VRAM bus contention. |
| `flood_vram` | Writes through VRAM during rendering; compare all 8192 bytes, including blocked writes. |
| `lcdon_write_timing` | OAM write after LCD restart is blocked; result loop `$00`. |
| `ly_while_lcd_off` | Samples LY with LCD off; result loop `$00`. |
| `minimal` | Same assembled timing experiment as `500-scx-timing`; result loop `$49`. |
| `mode2_stat_int_to_oam_unlock` | OAM unlock timing, result loop `$FF` at the assembled delay. |
| `oam_sprite_trashing` | Repeated OAM/LCD experiment; exact screenshot. |
| `poweron` | Reads NR10 and fills the first 256 VRAM bytes with the result; all `$80`. |
| `ppu_scx_vs_bgp` | Sweeps SCX and clears it early in mode 3; exact screenshot. |
| `ppu_sprite_testbench` | Fixed sprite setup with offscreen sprites and white BG; exact screenshot. |
| `ppu_spritex_vs_scx` | **Self-checking** sprite/scroll sweep with distinct `$55` success and `$FF` failure VRAM loops. Check `$55`. |
| `ppu_win_vs_wx` | Sweeps WX while toggling window enable; exact screenshot. |
| `ppu_wx_early` | Fixed early-WX experiment; exact screenshot. |
| `toggle_lcdc` | Finite LCD toggle sequence, then loop at `$01A0`; check LCDC/LY/mode all zero. |
| `wave_write_to_0xC003` | Despite the name, active code repeatedly writes `$55` to WRAM `$C003`; check that byte. |
| `temp` | **Unfinished**, not interactive: one NOP followed by empty ROM. It has no assertion, useful output, or success condition and eventually faults in both emulators. Remains ignored. |

The `$49` timing result is the sum produced by the four active TIMA loads in
`500-scx-timing`/`minimal`, also reproduced independently below. The source's
"DMG overhead 65" note describes exploratory measurements and is not an assertion
in the assembled program.

## Reference provenance and limits

### Window enable at the WX comparison

For `ppu_win_vs_wx`, the ROM sets WX to LY minus one and writes LCDC
twice per scanline. A falling WIN_EN selects the background map on the next
tile-name fetch. Pixels already queued for the LCD retain their color.

The DMG-B reference comes from the ROM author's independent gate simulation.
With [MetroBoy 36797ad](https://github.com/aappleby/MetroBoy/tree/36797ad4cf77b3e04ffe45716218a79b5280076a)
and [MetroLib 617e42f](https://github.com/aappleby/MetroLib/tree/617e42fe6e7f2ae929c75c200ebe750842a244b1),
build GateBoy in CONFIG_RELEASE, call `GateBoy::reset()`, and run the ROM for
six frame periods with `run_phases(rom, 6 * 140448)`. Map each byte of
`mem.framebuffer` to a grey level with `255 - 85 * shade`, then hash the
big-endian 0x00RRGGBB pixels. Fourteen periods produce the same frame.
The old SameBoy 1.0.2 digest differs by one eight-pixel tile on ten lines.

GateBoy also reproduces all 23,040 pixels of the
[Mealybug DMG-B reference](https://github.com/mattcurrie/mealybug-tearoom-tests/tree/master/expected)
for `m3_lcdc_win_en_change_multiple_wx`. On lines 16 and 44, WIN_EN rises
one dot after the WX match. The DMG-blob reference starts the window one
LCD pixel later on both lines. The DMG-C GBMicrotest expectation applies
that observed difference to the equivalent rising edge on line 97.
Starting from the GateBoy capture, pixel (89, 97) retains the white
background. This revision-C expectation is a prediction from the Mealybug
images. A physical capture of this GBMicrotest ROM would test it directly.

### Background enable at the output mux

The Mealybug DMG-B and DMG-blob images for `m3_lcdc_bg_en_change` show
a one-dot revision difference on the rising BG_EN edge. The reference for
`803-ppu-latch-bgdisplay` previously used the DMG-B result for both boards.
Unmodified GateBoy reproduces the existing DMG-B digest. To reproduce the
DMG-C prediction, delay only rising BGEN at the two pixel output gates
RAJY and TADE. On each GateBoy half-dot, supply the AND of the current
VYXE value and its value two half-dots earlier to both gates. Keep all
other circuit connections as in the DMG-B capture above. That single change
reproduces the exact set of 228 pixels differing between the two Mealybug
revision images, including their old and new colors. In GBMicrotest it changes 108
pixels at LCD column 1, where the ROM's box pattern is opaque. A write to
BG_EN affects both background bitplanes together, independently of OAM.

### Other probes

The remaining seven frame digests and the digests of the 160-byte OAM and 8192-byte VRAM
captures come from the original reference files generated independently with
[SameBoy 1.0.2](https://github.com/LIJI32/SameBoy/tree/v1.0.2), using its DMG-B model,
a real DMG boot ROM, the GREY palette and six normal VBlank callbacks after boot.
OAM is zeroed once at boot handoff to match vibeEmu's deterministic initial RAM;
these probes do not all initialize OAM themselves. There is no input injection.
The harness runs vibeEmu's normal skipped-boot DMG-B and DMG-C profiles.

These are **emulator reference outputs, not hardware captures**. Their expected
patterns were checked against the ROM assembly, and the memory/result probes
were also run independently. They provide reproducible regression coverage;
a hardware capture can further validate revision-sensitive pixels. They must
not be regenerated from vibeEmu output just to accept a mismatch.

`roms/gbmicrotest/reference.c` is the independent capture runner. Compile it with the
SameBoy 1.0.2 Core sources (excluding standalone test programs), `-std=gnu11`,
`-DGB_INTERNAL`, `-D_GNU_SOURCE`, `-DGB_VERSION=\"1.0.2\"`, and the
`GB_DISABLE_TIMEKEEPING`, `GB_DISABLE_DEBUGGER`, `GB_DISABLE_CHEATS`,
`GB_DISABLE_CHEAT_SEARCH`, `GB_DISABLE_REWIND` defines. Add the SameBoy root as an
include path and link `-lm`. Run:

```text
reference <rom.gb> <dmg_boot.bin> <output-prefix>
```

It writes `.gray` (160x144 row-major 8-bit grayscale), `.vram` and `.oam` files.
For frame digests, expand each grayscale byte G to four bytes (0, G, G, G)
and hash the resulting stream with SHA-256. For `dma_basic` and `flood_vram`,
hash the raw OAM and VRAM files respectively. These probes can leave the
boot logo visible or present in memory, so only the digests are distributed.

## Remaining suspected test defects

* The entire body of `temp` is one NOP. Execution falls through into ROM
  padding without publishing a result. [Upstream assembly](https://github.com/aappleby/gbmicrotest/blob/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests/temp.s).
* `halt_op_dupe_delay` resets DIV with a STAT interrupt already pending and
  enabled. With IME clear, HALT duplicates the following NOP. The ROM then
  executes 58 NOPs and reads DIV. Its expected `$55` would take 21,760 dots
  since reset. vibeEmu, SameBoy and Cartouche read `$01`. The upstream issue
  remains open for hardware confirmation. [ROM source](https://github.com/aappleby/gbmicrotest/blob/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests/halt_op_dupe_delay.s),
  [DIV register](https://gbdev.io/pandocs/Timer_and_Divider_Registers.html#ff04--div-divider-register),
  [GBMicrotest issue 3](https://github.com/aappleby/gbmicrotest/issues/3).
* `stat_write_glitch_l154_d` disables interrupts, clears IF, turns on the
  LCD and waits 154 scanlines. VBlank sets IF bit 0 at line 144. The passing
  sibling `l154_c` explicitly clears IF after this wait. Case D omits that
  write, clears STAT and expects the same IF value, `$E0`. Both vibeEmu and
  SameBoy read `$E1`. [Case C](https://github.com/aappleby/gbmicrotest/blob/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests/stat_write_glitch_l154_c.s),
  [case D](https://github.com/aappleby/gbmicrotest/blob/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests/stat_write_glitch_l154_d.s),
  [upstream macros](https://github.com/aappleby/gbmicrotest/blob/463eb6bc0fe31d61781ef63060ad6d74090c0255/tests/macros.inc),
  [interrupt request behavior](https://gbdev.io/pandocs/Interrupts.html#ff0f--if-interrupt-flag).

[GBMicrotest PR #2](https://github.com/aappleby/gbmicrotest/pull/2) correctly fixes
the assembled delays in `line_153_lyc_a/b/c`. The cached and freshly downloaded
c-sp v7.0 ROMs already match its corrected binaries byte for byte. The existing
version guard verifies the corrected delay sequence before running these tests.
