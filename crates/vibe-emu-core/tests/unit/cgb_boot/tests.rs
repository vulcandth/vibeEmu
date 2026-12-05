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
                hash.update(
                    BootColorization::from_header(&rom)
                        .handoff(native, Model::Cgb(CgbRevision::RevE))
                        .div
                        .to_le_bytes(),
                );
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
        let timing =
            BootColorization::from_header(&rom).handoff(native, Model::Cgb(CgbRevision::RevE));
        assert_eq!(
            (timing.div, timing.extra_chime_dots),
            (expected_div, extra_chime_dots)
        );
    }
}

#[test]
fn skipped_boot_reproduces_palette_ram_and_bank_two_at_cartridge_entry() {
    use crate::cartridge::Cartridge;
    use crate::gameboy::GameBoy;
    use sha2::{Digest, Sha256};

    // Captured at the first cartridge instruction ($0100) with SameBoy 1.0.2
    // running each external boot ROM. Hash the entire WRAM bank followed by
    // OBJ0, OBJ1 and BG0 in RGB order with color correction disabled,
    // then the two logo map rows ($9900-$993F) and little-endian DIV.
    let agb = "5331d154bf6aafa035551443e6a88bdaeca02d67e6fda30475259d334c2d1a4f";
    for (model, expected) in [
        (
            Model::Cgb(CgbRevision::Rev0),
            "206fb925c7c66ee44f6203203111f02eb3761433a28be3035b86c60f5345c3fd",
        ),
        (
            Model::Cgb(CgbRevision::RevE),
            "de5ccf6cf56adacea7652314c1a01992b2692215146b2c6ff441f4d52bda7f95",
        ),
        (Model::Agb0, agb),
        (Model::Agb, agb),
    ] {
        let mut hash = Sha256::new();
        // Cover each routing pattern, both license encodings, an unknown
        // checksum, and three different matches in the same letter column.
        for (sum, fourth, licensee) in [
            (0x36u8, 0, 1),
            (0x88, 0, 1),
            (0x8c, 0, 0x33),
            (0x3c, 0, 1),
            (0xf2, 0, 1),
            (0xb3, b'B', 1),
            (0xb3, b'U', 1),
            (0xb3, b'R', 1),
            (0xb3, b'Z', 1),
            (0x58, 0, 1),
            (0x36, 0, 0),
            (7, 0, 1),
        ] {
            let mut rom = vec![0; 0x8000];
            rom[0x134] = sum.wrapping_sub(fourth);
            rom[0x137] = fourth;
            rom[0x144..0x146].copy_from_slice(b"01");
            rom[0x14b] = licensee;
            rom[0x14d] = rom[0x134..0x14d]
                .iter()
                .fold(0u8, |sum, byte| sum.wrapping_sub(*byte).wrapping_sub(1));
            let mut gb = GameBoy::new(model);
            gb.load_cart(Cartridge::from_bytes(rom));
            hash.update(gb.mmu.wram[2]);
            let ppu = &gb.mmu.ppu;
            for palette in [0, 1] {
                for i in 0..4 {
                    hash.update(&ppu.ob_palette_color(palette, i).to_be_bytes()[1..]);
                }
            }
            for i in 0..4 {
                hash.update(&ppu.bg_palette_color(0, i).to_be_bytes()[1..]);
            }
            hash.update(&ppu.vram[0][0x1900..0x1940]);
            hash.update(gb.mmu.timer.div.to_le_bytes());
        }
        let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(actual, expected, "{model:?}");
    }
}
