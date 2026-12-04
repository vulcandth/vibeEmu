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

// These are the two palette offsets left by each iteration at $D900 in bank 2
// after a native-color boot. Both sprite slots receive the object offset.
const SCRATCH_PAIRS: [(u8, u8); 30] = [
    (0x80, 0x40),
    (0x88, 0x68),
    (0xde, 0x70),
    (0xde, 0x78),
    (0x20, 0x38),
    (0x20, 0x90),
    (0x20, 0xa0),
    (0xe0, 0xc0),
    (0x98, 0x48),
    (0x80, 0x50),
    (0x1e, 0x58),
    (0x20, 0xe0),
    (0x88, 0x10),
    (0x20, 0x10),
    (0x20, 0x18),
    (0xe0, 0x00),
    (0x18, 0x20),
    (0xa8, 0x20),
    (0x18, 0x00),
    (0x20, 0xd8),
    (0xc8, 0xe0),
    (0x00, 0x40),
    (0x28, 0x28),
    (0x18, 0x60),
    (0x20, 0xe0),
    (0x00, 0x08),
    (0xe0, 0x30),
    (0xd0, 0xd0),
    (0x20, 0xe8),
    (0xff, 0xbf),
];

// RGB555 values adapted from SameBoy v1.0.2, BootROMs/cgb_boot.asm (Palettes).
// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
// Offsets are byte addresses, so some four-color windows straddle palettes.
fn scratch_colors(offset: u8) -> [u16; 4] {
    match offset {
        0x00 => [0x7fff, 0x32bf, 0x00d0, 0x0000],
        0x08 => [0x639f, 0x4279, 0x15b0, 0x04cb],
        0x10 => [0x7fff, 0x6e31, 0x454a, 0x0000],
        0x18 => [0x7fff, 0x1bef, 0x0200, 0x0000],
        0x1e => [0x0000, 0x7fff, 0x421f, 0x1cf2],
        0x20 => [0x7fff, 0x421f, 0x1cf2, 0x0000],
        0x28 => [0x7fff, 0x5294, 0x294a, 0x0000],
        0x30 => [0x7fff, 0x03ff, 0x012f, 0x0000],
        0x38 => [0x7fff, 0x03ef, 0x01d6, 0x0000],
        0x40 => [0x7fff, 0x42b5, 0x3dc8, 0x0000],
        0x48 => [0x7e74, 0x03ff, 0x0180, 0x0000],
        0x50 => [0x67ff, 0x77ac, 0x1a13, 0x2d6b],
        0x58 => [0x7ed6, 0x4bff, 0x2175, 0x0000],
        0x60 => [0x53ff, 0x4a5f, 0x7e52, 0x0000],
        0x68 => [0x4fff, 0x7ed2, 0x3a4c, 0x1ce0],
        0x70 => [0x03ed, 0x7fff, 0x255f, 0x0000],
        0x78 => [0x036a, 0x021f, 0x03ff, 0x7fff],
        0x80 => [0x7fff, 0x01df, 0x0112, 0x0000],
        0x88 => [0x231f, 0x035f, 0x00f2, 0x0009],
        0x90 => [0x7fff, 0x03ea, 0x011f, 0x0000],
        0x98 => [0x299f, 0x001a, 0x000c, 0x0000],
        0xa0 => [0x7fff, 0x027f, 0x001f, 0x0000],
        0xa8 => [0x7fff, 0x03e0, 0x0206, 0x0120],
        0xbf => [0xff00, 0xff7f, 0x1f03, 0x0000],
        0xc0 => [0x7fff, 0x03ff, 0x001f, 0x0000],
        0xc8 => [0x03ff, 0x001f, 0x000c, 0x0000],
        0xd0 => [0x7fff, 0x033f, 0x0193, 0x0000],
        0xd8 => [0x0000, 0x4200, 0x037f, 0x7fff],
        0xde => [0x7fff, 0x7fff, 0x7e8c, 0x7c00],
        0xe0 => [0x7fff, 0x7e8c, 0x7c00, 0x0000],
        0xe8 => [0x7fff, 0x1bef, 0x6180, 0x0000],
        // The final object offset falls past the palette table. These are the
        // four words observed at $DCB8 in the cartridge handoff snapshot.
        0xff => [0x2120, 0x8022, 0x8281, 0x1110],
        _ => unreachable!("unexpected CGB boot palette offset"),
    }
}

/// Populate the palette work area in zero-initialized WRAM bank 2.
pub(super) fn init_palette_scratch(wram: &mut [u8; 0x1000]) {
    let (selectors, colors) = wram[0x900..0xd00].split_at_mut(0x100);
    for (slot, (obj, bg)) in SCRATCH_PAIRS.iter().copied().enumerate() {
        selectors[slot * 3..slot * 3 + 3].copy_from_slice(&[obj, obj, bg]);
    }
    // The last six slots read the zero-filled selectors after the 30 triples.
    for (&offset, slot) in selectors.iter().zip(colors.as_chunks_mut::<8>().0) {
        for (dst, rgb) in slot
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(scratch_colors(offset))
        {
            *dst = rgb.to_le_bytes();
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
mod tests {
    use super::*;

    #[test]
    fn all_title_paths_reproduce_boot_rom_divider_measurements() {
        use sha2::{Digest, Sha256};

        // Oracle from PC=$0100 in SameBoy CGB-E with the external CGB boot
        // ROM: 256 checksums at fourth byte zero and the 29 disambiguated
        // titles. Other fourth bytes use the unmatched measurement for that
        // checksum. Each pair is two little-endian DIVs, native then compat.
        let mut hash = Sha256::new();
        let mut rom = [0; 0x150];
        rom[0x14b] = 1;
        for sum in 0..=u8::MAX {
            for fourth in 0..=u8::MAX {
                rom[0x137] = fourth;
                for native in [true, false] {
                    rom[0x143] = if native { 0x80 } else { 0 };
                    rom[0x134] = sum.wrapping_sub(fourth).wrapping_sub(rom[0x143]);
                    hash.update(handoff(&rom, native, false).0.to_le_bytes());
                }
            }
        }
        let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            actual,
            "5d7a718d505f83098688a5692862b0995c7284a98c180c43fa5a2306eca5ca6d"
        );
    }

    #[test]
    fn title_lookup_changes_divider_before_and_after_the_last_note() {
        // Values at PC=$0100 after executing the CGB boot ROM with the
        // indicated licensee, title checksum, and disambiguation letter.
        for (licensee, sum, letter, native, expected_div, extra_chime_dots) in [
            (0, 0, 0, true, 0x1ea0, 0),
            (0x33, 0, 0, true, 0x2118, 0),
            (1, 0x88, 0, false, 0x2c24, -640),
            (1, 0xb3, b'R', false, 0x3cfc, -736),
            // Same checksum, but no matching fourth letter in any row.
            (1, 0xb3, b'Z', false, 0x3638, 0),
            (1, 0x58, 0, false, 0x356c, 1208),
            (1, 0x43, 0, false, 0x34b4, 1024),
        ] {
            let mut rom = [0; 0x150];
            rom[0x14b] = licensee;
            rom[0x144..0x146].copy_from_slice(b"01");
            rom[0x143] = if native { 0x80 } else { 0 };
            rom[0x137] = letter;
            rom[0x134] = u8::wrapping_sub(sum, letter).wrapping_sub(rom[0x143]);
            assert_eq!(
                handoff(&rom, native, false),
                (expected_div, extra_chime_dots)
            );
        }
    }
}
