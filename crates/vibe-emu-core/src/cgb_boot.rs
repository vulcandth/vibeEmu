//! Cartridge-selected colors and palette work RAM at CGB and AGB boot handoff.
//! The same lookup determines the clock phase.
//! The title lookup runs before enabling the LCD. Palette installation happens
//! after the last chime, so only the latter advances the pulse oscillator.

use crate::hardware::{CgbRevision, Model};

// Firmware checksum order and fourth-letter keys are also documented in
// SameBoy v1.0.2, BootROMs/cgb_boot.asm (TitleChecksums, Dups4thLetterArray).
// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
const CHECKSUMS: [u8; 79] = [
    0x00, 0x88, 0x16, 0x36, 0xd1, 0xdb, 0xf2, 0x3c, 0x8c, 0x92, 0x3d, 0x5c, 0x58, 0xc9, 0x3e, 0x70,
    0x1d, 0x59, 0x69, 0x19, 0x35, 0xa8, 0x14, 0xaa, 0x75, 0x95, 0x99, 0x34, 0x6f, 0x15, 0xff, 0x97,
    0x4b, 0x90, 0x17, 0x10, 0x39, 0xf7, 0xf6, 0xa2, 0x49, 0x4e, 0x43, 0x68, 0xe0, 0x8b, 0xf0, 0xce,
    0x0c, 0x29, 0xe8, 0xb7, 0x86, 0x9a, 0x52, 0x01, 0x9d, 0x71, 0x9c, 0xbd, 0x5d, 0x6d, 0x67, 0x3f,
    0x6b, 0xb3, 0x46, 0x28, 0xa5, 0xc6, 0xd3, 0x27, 0x61, 0x18, 0x66, 0x6a, 0xbf, 0x0d, 0xf4,
];
const FIRST_AMBIGUOUS: usize = 65;
const LETTER_COLUMNS: usize = CHECKSUMS.len() - FIRST_AMBIGUOUS;
const FOURTH_LETTERS: &[u8] = b"BEFAARBEKEK R-URAR INAILICE R";

// Read at cartridge handoff from WRAM bank 2 ($D008 and $D00B).
// The low five bits select a triplet, the upper three route its OBJ colors.
const PALETTE_SELECTIONS: [u8; FIRST_AMBIGUOUS + FOURTH_LETTERS.len()] = [
    0x7c, 0x08, 0x12, 0xa3, 0xa2, 0x07, 0x87, 0x4b, 0x20, 0x12, 0x65, 0xa8, 0x16, 0xa9, 0x86, 0xb1,
    0x68, 0xa0, 0x87, 0x66, 0x12, 0xa1, 0x30, 0x3c, 0x12, 0x85, 0x12, 0x64, 0x1b, 0x07, 0x06, 0x6f,
    0x6e, 0x6e, 0xae, 0xaf, 0x6f, 0xb2, 0xaf, 0xb2, 0xa8, 0xab, 0x6f, 0xaf, 0x86, 0xae, 0xa2, 0xa2,
    0x12, 0xaf, 0x13, 0x12, 0xa1, 0x6e, 0xaf, 0xaf, 0xad, 0x06, 0x4c, 0x6e, 0xaf, 0xaf, 0x12, 0x7c,
    0xac, 0xa8, 0x6a, 0x6e, 0x13, 0xa0, 0x2d, 0xa8, 0x2b, 0xac, 0x64, 0xac, 0x6d, 0x87, 0xbc, 0x60,
    0xb4, 0x13, 0x72, 0x7c, 0xb5, 0xae, 0xae, 0x7c, 0x7c, 0x65, 0xa2, 0x6c, 0x64, 0x85,
];

const DEFAULT_TRIPLET: u8 = PALETTE_SELECTIONS[0] & 31;

pub(super) struct BootHandoff {
    pub div: u16,
    pub extra_chime_dots: i32,
    pub lcd_frame_dot: u32,
}

#[derive(Clone, Copy)]
pub(super) struct BootColorization {
    pub(super) checksum: u8,
    triplet: u8,
    routing: u8,
    setup_dots: i32,
}

impl Default for BootColorization {
    fn default() -> Self {
        Self {
            checksum: 0,
            triplet: DEFAULT_TRIPLET,
            routing: PALETTE_SELECTIONS[0] >> 5,
            setup_dots: 0,
        }
    }
}

impl BootColorization {
    pub(super) fn from_header(rom: &[u8]) -> Self {
        let old_licensee = rom.get(0x14b).copied();
        let new_licensee = rom.get(0x144..0x146);
        let mut boot = Self::default();
        if old_licensee == Some(0x33) {
            // The second ASCII digit is checked only after a leading '0'.
            boot.setup_dots = if new_licensee.is_some_and(|code| code[0] == b'0') {
                32
            } else {
                -4
            };
            if new_licensee != Some(b"01") {
                return boot;
            }
        } else if old_licensee != Some(1) {
            return boot;
        }
        let title = &rom[0x134..0x144];
        boot.checksum = title.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        let (slot, search_dots) = Self::lookup(boot.checksum, title[3]);
        let selection = PALETTE_SELECTIONS[slot];
        boot.triplet = selection & 31;
        boot.routing = selection >> 5;
        // The firmware shuffles all 30 triplets. Each clear OBJ-select bit
        // takes six additional M-cycles to move and restore the source pointer.
        // Replacing OBJ1 with the second source takes another nine M-cycles.
        let shuffle = 24 * (2 - (boot.routing & 3).count_ones() as i32)
            + 36 * i32::from(boot.routing & 4 != 0);
        boot.setup_dots += search_dots + 30 * shuffle;
        boot
    }

    fn lookup(checksum: u8, fourth: u8) -> (usize, i32) {
        // Dots relative to bypassing the licensed-title branch. A failed
        // comparison in the checksum loop costs 12 M-cycles.
        let Some(mut slot) = CHECKSUMS.iter().position(|&value| value == checksum) else {
            return (0, 4360);
        };
        let mut dots = 600 + 48 * slot as i32;
        if slot < FIRST_AMBIGUOUS {
            return (slot, dots);
        }
        dots += 72; // Set up the fourth-letter column.
        while let Some(&letter) = FOURTH_LETTERS.get(slot - FIRST_AMBIGUOUS) {
            if letter == fourth {
                return (slot, dots);
            }
            slot += LETTER_COLUMNS;
            dots += 92;
        }
        // The last comparison exits to the default palette.
        (0, dots - 40)
    }

    // The compatibility firmware searches this two-entry table before returning.
    pub(super) fn logo_tilemap_entry(self) -> Option<usize> {
        [0x58, 0x43].iter().position(|&sum| sum == self.checksum)
    }

    pub(super) fn handoff(self, native: bool, model: Model) -> BootHandoff {
        let mut finish = 4 * i32::from(model.is_agb());
        if !native {
            // AddPalTripletOffset advances one 24-byte triplet per eight M-cycles.
            finish += (i32::from(self.triplet) - i32::from(DEFAULT_TRIPLET)) * 32;
            // Writing the DMG logo tilemap clobbers the search-loop counter;
            // $43 matches the second entry, one iteration later than $58.
            if let Some(entry) = self.logo_tilemap_entry() {
                finish += 1400 + 40 * entry as i32;
            }
        }
        // CGB0 spends 524 extra dots before the last chime (logo copy,
        // wave setup and WRAM stores differ). It uses the same palette loops.
        let setup = self.setup_dots + 524 * i32::from(model == Model::Cgb(CgbRevision::Rev0));
        let after_lcd = if native { finish } else { 2012 + finish };
        BootHandoff {
            div: (0x1ea0 + setup + after_lcd) as u16,
            extra_chime_dots: finish,
            // Native firmware hands off on line 144. The compatibility
            // path runs after the LCD starts and advances the active raster.
            lcd_frame_dot: (144 * 456 + 166 + after_lcd) as u32,
        }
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
const PAL_7F: ScratchPalette = (0x7f, [0xff7f, 0xdf7f, 0x1201, 0x0001]);
const PAL_80: ScratchPalette = (0x80, [0x7fff, 0x01df, 0x0112, 0x0000]);
const PAL_88: ScratchPalette = (0x88, [0x231f, 0x035f, 0x00f2, 0x0009]);
const PAL_90: ScratchPalette = (0x90, [0x7fff, 0x03ea, 0x011f, 0x0000]);
const PAL_98: ScratchPalette = (0x98, [0x299f, 0x001a, 0x000c, 0x0000]);
const PAL_A0: ScratchPalette = (0xa0, [0x7fff, 0x027f, 0x001f, 0x0000]);
const PAL_A8: ScratchPalette = (0xa8, [0x7fff, 0x03e0, 0x0206, 0x0120]);
const PAL_B0: ScratchPalette = (0xb0, [0x7fff, 0x7eeb, 0x001f, 0x7c00]);
const PAL_B6: ScratchPalette = (0xb6, [0x7c00, 0x7fff, 0x3fff, 0x7e00]);
const PAL_B8: ScratchPalette = (0xb8, [0x7fff, 0x3fff, 0x7e00, 0x001f]);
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

// Boot work RAM contains 30 shuffled triplets followed by six zero selectors.
// With independent OBJ0/OBJ1 routing (flags 5), the work area exposes all
// three source offsets. The final triplet straddles the end of the table.
const TRIPLETS: [[ScratchPalette; 3]; 30] = [
    [PAL_80, PAL_B0, PAL_40],
    [PAL_88, PAL_20, PAL_68],
    [PAL_DE, PAL_00, PAL_70],
    [PAL_DE, PAL_20, PAL_78],
    [PAL_20, PAL_20, PAL_38],
    [PAL_20, PAL_B0, PAL_90],
    [PAL_20, PAL_B0, PAL_A0],
    [PAL_E0, PAL_B0, PAL_C0],
    [PAL_98, PAL_B6, PAL_48],
    [PAL_80, PAL_E0, PAL_50],
    [PAL_1E, PAL_1E, PAL_58],
    [PAL_20, PAL_B8, PAL_E0],
    [PAL_88, PAL_B0, PAL_10],
    [PAL_20, PAL_00, PAL_10],
    [PAL_20, PAL_E0, PAL_18],
    [PAL_E0, PAL_18, PAL_00],
    [PAL_18, PAL_E0, PAL_20],
    [PAL_A8, PAL_E0, PAL_20],
    [PAL_18, PAL_E0, PAL_00],
    [PAL_20, PAL_18, PAL_D8],
    [PAL_C8, PAL_18, PAL_E0],
    [PAL_00, PAL_E0, PAL_40],
    [PAL_28, PAL_28, PAL_28],
    [PAL_18, PAL_E0, PAL_60],
    [PAL_20, PAL_18, PAL_E0],
    [PAL_00, PAL_00, PAL_08],
    [PAL_E0, PAL_18, PAL_30],
    [PAL_D0, PAL_D0, PAL_D0],
    [PAL_20, PAL_E0, PAL_E8],
    [PAL_FF, PAL_7F, PAL_BF],
];

impl BootColorization {
    fn routed_triplet(self, index: usize) -> [ScratchPalette; 3] {
        let [first, second, bg] = TRIPLETS[index];
        let obj0 = if self.routing & 1 != 0 { first } else { bg };
        let obj1 = if self.routing & 4 != 0 {
            second
        } else if self.routing & 2 != 0 {
            first
        } else {
            bg
        };
        [obj0, obj1, bg]
    }

    pub(super) fn colors(self) -> [[u16; 4]; 3] {
        self.routed_triplet(usize::from(self.triplet))
            .map(|(_, colors)| colors)
    }

    pub(super) fn init_scratch(self, wram: &mut [u8; 0x1000], revision_zero: bool) {
        wram[0] = self.checksum;
        wram[8] = self.triplet;
        wram[11] = self.routing;
        if revision_zero {
            wram[6] = self.triplet;
            wram[9] = self.routing;
        }
        let slots = (0..TRIPLETS.len())
            .flat_map(|i| self.routed_triplet(i))
            .chain([PAL_00; 6]);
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
}

#[cfg(test)]
#[path = "../tests/unit/cgb_boot/tests.rs"]
mod tests;
