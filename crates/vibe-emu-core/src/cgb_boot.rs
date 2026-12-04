//! Clock phase at handoff from the CGB A–E and AGB boot programs.
//! The title lookup runs before enabling the LCD. Palette installation happens
//! after the last chime, so only the latter advances the pulse oscillator.

const TITLE_SUMS: [u8; 79] = [
    0x00, 0x88, 0x16, 0x36, 0xd1, 0xdb, 0xf2, 0x3c, 0x8c, 0x92, 0x3d, 0x5c, 0x58, 0xc9, 0x3e, 0x70,
    0x1d, 0x59, 0x69, 0x19, 0x35, 0xa8, 0x14, 0xaa, 0x75, 0x95, 0x99, 0x34, 0x6f, 0x15, 0xff, 0x97,
    0x4b, 0x90, 0x17, 0x10, 0x39, 0xf7, 0xf6, 0xa2, 0x49, 0x4e, 0x43, 0x68, 0xe0, 0x8b, 0xf0, 0xce,
    0x0c, 0x29, 0xe8, 0xb7, 0x86, 0x9a, 0x52, 0x01, 0x9d, 0x71, 0x9c, 0xbd, 0x5d, 0x6d, 0x67, 0x3f,
    0x6b, 0xb3, 0x46, 0x28, 0xa5, 0xc6, 0xd3, 0x27, 0x61, 0x18, 0x66, 0x6a, 0xbf, 0x0d, 0xf4,
];

const FOURTH_LETTERS: &[u8; 29] = b"BEFAARBEKEK R-URAR INAILICE R";
// Upper bits select the palette shuffle, low five bits select its triplet.
const PALETTES: [u8; 94] = [
    0x7c, 0x08, 0x12, 0xa3, 0xa2, 0x07, 0x87, 0x4b, 0x20, 0x12, 0x65, 0xa8, 0x16, 0xa9, 0x86, 0xb1,
    0x68, 0xa0, 0x87, 0x66, 0x12, 0xa1, 0x30, 0x3c, 0x12, 0x85, 0x12, 0x64, 0x1b, 0x07, 0x06, 0x6f,
    0x6e, 0x6e, 0xae, 0xaf, 0x6f, 0xb2, 0xaf, 0xb2, 0xa8, 0xab, 0x6f, 0xaf, 0x86, 0xae, 0xa2, 0xa2,
    0x12, 0xaf, 0x13, 0x12, 0xa1, 0x6e, 0xaf, 0xaf, 0xad, 0x06, 0x4c, 0x6e, 0xaf, 0xaf, 0x12, 0x7c,
    0xac, 0xa8, 0x6a, 0x6e, 0x13, 0xa0, 0x2d, 0xa8, 0x2b, 0xac, 0x64, 0xac, 0x6d, 0x87, 0xbc, 0x60,
    0xb4, 0x13, 0x72, 0x7c, 0xb5, 0xae, 0xae, 0x7c, 0x7c, 0x65, 0xa2, 0x6c, 0x64, 0x85,
];

fn title_lookup(sum: u8, fourth: u8) -> (usize, i32) {
    // Each unsuccessful comparison in the main table takes 48 clocks.
    let Some(mut index) = TITLE_SUMS.iter().position(|&s| s == sum) else {
        return (0, TITLE_SUMS.len() as i32 * 48 + 8);
    };
    let mut clocks = index as i32 * 48 + 40;
    if index >= 65 {
        clocks += 28;
        while let Some(&letter) = FOURTH_LETTERS.get(index - 65) {
            if letter == fourth {
                return (index, clocks + 44);
            }
            index += 14;
            clocks += 92;
        }
        return (0, clocks + 4);
    }
    (index, clocks)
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
        let (index, lookup_clocks) = title_lookup(sum, title[3]);
        let palette = PALETTES[index];
        // Checksum prologue and 16 additions, then three conditional
        // copies for each of the boot program's thirty palette triplets.
        setup += 560 + lookup_clocks;
        setup += 30
            * (24 * i32::from(palette & 0x20 == 0)
                + 24 * i32::from(palette & 0x40 == 0)
                + 36 * i32::from(palette & 0x80 != 0));
        if !native {
            finish += 32 * (i32::from(palette & 31) - 28);
            // Two titles also get the monochrome Nintendo logo tilemap.
            // The copy clobbers C, extending the enclosing search loop.
            finish += match sum {
                0x58 => 1400,
                0x43 => 1440,
                _ => 0,
            };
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
