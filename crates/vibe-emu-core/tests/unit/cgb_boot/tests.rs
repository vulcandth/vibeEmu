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
