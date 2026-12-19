//! Bus ownership and register strobes at PPU mode boundaries.
use super::*;

#[test]
fn oam_corruption_uses_the_scanner_row_regardless_of_the_cpu_address() {
    // Regression vectors for the existing DMG corruption model. Each triple
    // is the first word after a read, a write and a read during INC/DEC.
    // The rest of each row comes unmodified from its predecessor.
    let words: [[u16; 3]; 19] = [
        [0xed1f, 0xcd1f, 0xed1f],
        [0xc597, 0xc597, 0xc59f],
        [0xfdaf, 0xfd2f, 0xfdaf],
        [0xf527, 0xd527, 0xd527],
        [0xed3f, 0x2d3f, 0xed3f],
        [0xe5b7, 0xe5f7, 0xe5b7],
        [0xfdcf, 0xdd4f, 0xfdcf],
        [0x554f, 0x7547, 0x7547],
        [0xad5f, 0x8d5f, 0x0d5f],
        [0x05d7, 0x05d7, 0x05d7],
        [0x7def, 0x3d6f, 0x1def],
        [0xb567, 0x9567, 0x9567],
        [0xed7f, 0xed7f, 0xad7f],
        [0xa577, 0xa537, 0xa577],
        [0xbd0f, 0x9d0f, 0xbd0f],
        [0x158f, 0x3587, 0x3587],
        [0xed9f, 0x4d9f, 0x4d9f],
        [0x4517, 0x4517, 0x4517],
        [0x7daf, 0x7daf, 0x7daf],
    ];
    let initial: [u8; OAM_SIZE] = std::array::from_fn(|i| (i * 73 + 23 + i * i * 13) as u8);
    let mut p = Ppu::new(Model::default());
    p.mode = MODE_OAM;
    for (i, results) in words.iter().enumerate() {
        let row = i + 1;
        for (access, &word) in [
            OamBugAccess::Read,
            OamBugAccess::Write,
            OamBugAccess::ReadDuringIncDec,
        ]
        .into_iter()
        .zip(results)
        {
            let mut expected = initial;
            let mut copy = |dest: usize| {
                expected[dest * 8..dest * 8 + 2].copy_from_slice(&word.to_le_bytes());
                expected[dest * 8 + 2..dest * 8 + 8]
                    .copy_from_slice(&initial[i * 8 + 2..i * 8 + 8]);
            };
            copy(row);
            match access {
                OamBugAccess::Read => {
                    copy(row - 1);
                    if row % 2 == 0 {
                        copy(row - 2);
                    }
                    if row % 4 == 0 {
                        copy(row - 4);
                    }
                    if row == 16 {
                        copy(0);
                    }
                }
                OamBugAccess::ReadDuringIncDec if (4..19).contains(&row) => {
                    copy(row - 1);
                    copy(row - 2);
                }
                _ => {}
            }
            for (offset, addr) in [(0, 0xfe00), (3, 0xfeff)] {
                p.oam = initial;
                p.mode_clock = (4 * i + offset) as u16;
                p.oam_bug_access(addr, access);
                assert_eq!(p.oam, expected, "{access:?} row {row} address {addr:04x}");
            }
        }
    }
    p.oam = initial;
    p.mode_clock = 76;
    p.oam_bug_access(0xfe00, OamBugAccess::Read);
    assert_eq!(p.oam, initial);
}
