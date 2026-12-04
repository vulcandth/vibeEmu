//! Clock phase at handoff from the CGB A–E and AGB boot programs.
//! The title lookup runs before enabling the LCD. Palette installation happens
//! after the last chime, so only the latter advances the pulse oscillator.

// Measured with the external CGB boot ROM on SameBoy v1.0.2 (CGB-E).
// For each title checksum, read DIV at PC=$0100 with licensee $01, first in
// native CGB mode and then in compatibility mode. Preserve the checksum when
// varying the fourth title byte or the CGB flag. Subtract the unlicensed
// baseline in each mode. The native delta measures work before the last chime;
// the additional compatibility delta measures work after it (palette install).
fn title_phase_deltas(sum: u8, fourth: u8) -> (i32, i32) {
    match (sum, fourth) {
        (0x00, _) => (600, 0),
        (0x01, _) => (5040, -416),
        (0x0c, _) => (4344, -320),
        (0x0d, b'E') => (4460, -512),
        (0x0d, b'R') => (6888, -672),
        (0x0d, _) => (4512, 0),
        (0x10, _) => (4080, -416),
        (0x14, _) => (2376, -384),
        (0x15, _) => (3432, -672),
        (0x16, _) => (2136, -320),
        (0x17, _) => (4032, -448),
        (0x18, b'I') => (4268, 0),
        (0x18, b'K') => (5976, -512),
        (0x18, _) => (4320, 0),
        (0x19, _) => (1512, -704),
        (0x1d, _) => (1368, -640),
        (0x27, b'B') => (5880, -640),
        (0x27, b'N') => (5972, -448),
        (0x27, _) => (4224, 0),
        (0x28, b'A') => (5420, -288),
        (0x28, b'F') => (3888, -448),
        (0x28, _) => (4032, 0),
        (0x29, _) => (4752, -416),
        (0x34, _) => (1896, -768),
        (0x35, _) => (3000, -320),
        (0x36, _) => (2544, -800),
        (0x39, _) => (2328, -416),
        (0x3c, _) => (1656, -544),
        (0x3d, _) => (1080, -736),
        (0x3e, _) => (3792, -704),
        (0x3f, _) => (3624, 0),
        (0x43, _) => (2616, 1024),
        (0x46, b'E') => (3840, -576),
        (0x46, b'R') => (5732, -256),
        (0x46, _) => (3984, 0),
        (0x49, _) => (4320, -640),
        (0x4b, _) => (2136, -448),
        (0x4e, _) => (4368, -544),
        (0x52, _) => (4992, -416),
        (0x58, _) => (2616, 1208),
        (0x59, _) => (3216, -896),
        (0x5c, _) => (2928, -640),
        (0x5d, _) => (5280, -416),
        (0x61, b'A') => (6020, -448),
        (0x61, b'E') => (4848, -544),
        (0x61, _) => (4272, 0),
        (0x66, b'E') => (4224, -768),
        (0x66, b'L') => (4316, 0),
        (0x66, _) => (4368, 0),
        (0x67, _) => (5016, -320),
        (0x68, _) => (4464, -416),
        (0x69, _) => (3984, -672),
        (0x6a, b'I') => (4364, -736),
        (0x6a, b'K') => (6072, -512),
        (0x6a, _) => (4416, 0),
        (0x6b, _) => (5472, -512),
        (0x6d, _) => (5328, -416),
        (0x6f, _) => (3384, -32),
        (0x70, _) => (3120, -352),
        (0x71, _) => (4776, -704),
        (0x75, _) => (3192, -320),
        (0x86, _) => (4896, -864),
        (0x88, _) => (2088, -640),
        (0x8b, _) => (4560, -448),
        (0x8c, _) => (1704, -896),
        (0x90, _) => (2184, -448),
        (0x92, _) => (2472, -320),
        (0x95, _) => (4320, -736),
        (0x97, _) => (2088, -416),
        (0x99, _) => (3288, -320),
        (0x9a, _) => (3144, -448),
        (0x9c, _) => (4104, -512),
        (0x9d, _) => (5088, -480),
        (0xa2, _) => (4272, -320),
        (0xa5, b'A') => (5376, -288),
        (0xa5, b'R') => (4028, -320),
        (0xa5, _) => (4080, 0),
        (0xa8, _) => (3408, -864),
        (0xaa, _) => (2424, 0),
        (0xb3, b'B') => (5592, -640),
        (0xb3, b'R') => (6496, -736),
        (0xb3, b'U') => (3884, -896),
        (0xb3, _) => (4028, 0),
        (0xb7, _) => (4488, -320),
        (0xbd, _) => (3432, -448),
        (0xbf, b' ') => (4320, -480),
        (0xbf, b'C') => (6212, -832),
        (0xbf, _) => (4464, 0),
        (0xc6, b' ') => (4076, 0),
        (0xc6, b'A') => (5784, -896),
        (0xc6, _) => (4128, 0),
        (0xc9, _) => (3024, -608),
        (0xce, _) => (4656, -832),
        (0xd1, _) => (2592, -832),
        (0xd3, b'I') => (5924, -224),
        (0xd3, b'R') => (4752, -480),
        (0xd3, _) => (4176, 0),
        (0xdb, _) => (2280, -672),
        (0xe0, _) => (5232, -704),
        (0xe8, _) => (4440, -288),
        (0xf0, _) => (4608, -832),
        (0xf2, _) => (3408, -672),
        (0xf4, b' ') => (4508, -768),
        (0xf4, b'-') => (6216, 0),
        (0xf4, _) => (4560, 0),
        (0xf6, _) => (4224, -416),
        (0xf7, _) => (4176, -320),
        (0xff, _) => (3480, -704),
        _ => (4360, 0),
    }
}

// Each entry stores the byte offset and four RGB555 colors observed in the
// CGB boot palette work area. Some windows straddle two source palettes.
// Colors adapted from SameBoy v1.0.2, BootROMs/cgb_boot.asm (Palettes).
// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
type ScratchPalette = (u8, [u16; 4]);

const PAL_00: ScratchPalette = (0x00, [0x7fff, 0x32bf, 0x00d0, 0x0000]);
const PAL_08: ScratchPalette = (0x08, [0x639f, 0x4279, 0x15b0, 0x04cb]);
const PAL_10: ScratchPalette = (0x10, [0x7fff, 0x6e31, 0x454a, 0x0000]);
const PAL_18: ScratchPalette = (0x18, [0x7fff, 0x1bef, 0x0200, 0x0000]);
const PAL_1E: ScratchPalette = (0x1e, [0x0000, 0x7fff, 0x421f, 0x1cf2]);
const PAL_20: ScratchPalette = (0x20, [0x7fff, 0x421f, 0x1cf2, 0x0000]);
const PAL_28: ScratchPalette = (0x28, [0x7fff, 0x5294, 0x294a, 0x0000]);
const PAL_30: ScratchPalette = (0x30, [0x7fff, 0x03ff, 0x012f, 0x0000]);
const PAL_38: ScratchPalette = (0x38, [0x7fff, 0x03ef, 0x01d6, 0x0000]);
const PAL_40: ScratchPalette = (0x40, [0x7fff, 0x42b5, 0x3dc8, 0x0000]);
const PAL_48: ScratchPalette = (0x48, [0x7e74, 0x03ff, 0x0180, 0x0000]);
const PAL_50: ScratchPalette = (0x50, [0x67ff, 0x77ac, 0x1a13, 0x2d6b]);
const PAL_58: ScratchPalette = (0x58, [0x7ed6, 0x4bff, 0x2175, 0x0000]);
const PAL_60: ScratchPalette = (0x60, [0x53ff, 0x4a5f, 0x7e52, 0x0000]);
const PAL_68: ScratchPalette = (0x68, [0x4fff, 0x7ed2, 0x3a4c, 0x1ce0]);
const PAL_70: ScratchPalette = (0x70, [0x03ed, 0x7fff, 0x255f, 0x0000]);
const PAL_78: ScratchPalette = (0x78, [0x036a, 0x021f, 0x03ff, 0x7fff]);
const PAL_80: ScratchPalette = (0x80, [0x7fff, 0x01df, 0x0112, 0x0000]);
const PAL_88: ScratchPalette = (0x88, [0x231f, 0x035f, 0x00f2, 0x0009]);
const PAL_90: ScratchPalette = (0x90, [0x7fff, 0x03ea, 0x011f, 0x0000]);
const PAL_98: ScratchPalette = (0x98, [0x299f, 0x001a, 0x000c, 0x0000]);
const PAL_A0: ScratchPalette = (0xa0, [0x7fff, 0x027f, 0x001f, 0x0000]);
const PAL_A8: ScratchPalette = (0xa8, [0x7fff, 0x03e0, 0x0206, 0x0120]);
const PAL_BF: ScratchPalette = (0xbf, [0xff00, 0xff7f, 0x1f03, 0x0000]);
const PAL_C0: ScratchPalette = (0xc0, [0x7fff, 0x03ff, 0x001f, 0x0000]);
const PAL_C8: ScratchPalette = (0xc8, [0x03ff, 0x001f, 0x000c, 0x0000]);
const PAL_D0: ScratchPalette = (0xd0, [0x7fff, 0x033f, 0x0193, 0x0000]);
const PAL_D8: ScratchPalette = (0xd8, [0x0000, 0x4200, 0x037f, 0x7fff]);
const PAL_DE: ScratchPalette = (0xde, [0x7fff, 0x7fff, 0x7e8c, 0x7c00]);
const PAL_E0: ScratchPalette = (0xe0, [0x7fff, 0x7e8c, 0x7c00, 0x0000]);
const PAL_E8: ScratchPalette = (0xe8, [0x7fff, 0x1bef, 0x6180, 0x0000]);
// The final object selector reads beyond the palette table (WRAM $DCB8).
const PAL_FF: ScratchPalette = (0xff, [0x2120, 0x8022, 0x8281, 0x1110]);

/// Populate the palette selectors at $D900 and their RGB555 copies at $DA00.
pub(super) fn init_palette_scratch(wram: &mut [u8; 0x1000]) {
    // Both sprite slots get the object palette. The last six slots use palette zero.
    const PAIRS: [(ScratchPalette, ScratchPalette); 32] = [
        (PAL_80, PAL_40),
        (PAL_88, PAL_68),
        (PAL_DE, PAL_70),
        (PAL_DE, PAL_78),
        (PAL_20, PAL_38),
        (PAL_20, PAL_90),
        (PAL_20, PAL_A0),
        (PAL_E0, PAL_C0),
        (PAL_98, PAL_48),
        (PAL_80, PAL_50),
        (PAL_1E, PAL_58),
        (PAL_20, PAL_E0),
        (PAL_88, PAL_10),
        (PAL_20, PAL_10),
        (PAL_20, PAL_18),
        (PAL_E0, PAL_00),
        (PAL_18, PAL_20),
        (PAL_A8, PAL_20),
        (PAL_18, PAL_00),
        (PAL_20, PAL_D8),
        (PAL_C8, PAL_E0),
        (PAL_00, PAL_40),
        (PAL_28, PAL_28),
        (PAL_18, PAL_60),
        (PAL_20, PAL_E0),
        (PAL_00, PAL_08),
        (PAL_E0, PAL_30),
        (PAL_D0, PAL_D0),
        (PAL_20, PAL_E8),
        (PAL_FF, PAL_BF),
        (PAL_00, PAL_00),
        (PAL_00, PAL_00),
    ];
    let slots = PAIRS.into_iter().flat_map(|(obj, bg)| [obj, obj, bg]);
    for (index, (offset, colors)) in slots.enumerate() {
        wram[0x900 + index] = offset;
        let start = 0xa00 + index * 8;
        for (word, rgb) in wram[start..start + 8]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(colors)
        {
            *word = rgb.to_le_bytes();
        }
    }
}

/// Divider value and extra clocks after the chime relative to the unlicensed
/// default-palette path for the same cartridge mode.
pub(crate) fn handoff(rom: &[u8], native: bool, agb: bool) -> (u16, i32) {
    let old = rom.get(0x14b).copied().unwrap_or(0);
    let new = rom.get(0x144..0x146).unwrap_or(&[]);
    let mut setup = match (old, new.first()) {
        (0x33, Some(b'0')) => 32,
        (0x33, _) => -4,
        _ => 0,
    };
    let mut finish = 0;
    if old == 1 || (old == 0x33 && new == b"01") {
        let title = &rom[0x134..0x144];
        let sum = title.iter().fold(0u8, |sum, &c| sum.wrapping_add(c));
        let (lookup, compat_install) = title_phase_deltas(sum, title[3]);
        setup += lookup;
        if !native {
            finish += compat_install;
        }
    }
    finish += 4 * i32::from(agb);
    let base = if native { 0x1ea0 } else { 0x267c };
    ((base + setup + finish) as u16, finish)
}

#[cfg(test)]
#[path = "../tests/unit/cgb_boot/tests.rs"]
mod tests;
