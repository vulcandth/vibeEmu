//! Bus-level fixtures with synthetic, bank-numbered images. Keep fixtures
//! independent of the mapper implementations and of external ROM files.
use super::*;
use crate::{GameBoy, Model, gameboy::BankMatch};
use std::time::UNIX_EPOCH;

#[path = "mbc6.rs"]
mod flash;
#[path = "hudson.rs"]
mod hudson_tests;
#[path = "mbc7.rs"]
mod motion;

fn image(kind: u8, ram: u8, count: usize) -> Vec<u8> {
    let mut data = vec![0; count * 0x4000];
    for (n, page) in data.chunks_mut(0x4000).enumerate() {
        page[..2].copy_from_slice(&(n as u16).to_le_bytes());
    }
    data[0x147] = kind;
    data[0x149] = ram;
    data
}

fn load(data: Vec<u8>) -> Cartridge {
    Cartridge::try_from_bytes(data).unwrap()
}

fn slot(gb: &mut GameBoy) -> &mut Cartridge {
    gb.mmu.cart.as_mut().unwrap()
}

fn banks(c: &mut Cartridge) -> [u16; 2] {
    [0, 0x4000].map(|a| {
        let n = u16::from_le_bytes([c.read(a), c.read(a + 1)]);
        assert_eq!(c.mapped_rom_bank(a), Some(n));
        assert_eq!(c.peek_with_open_bus(a, 0xff), n as u8);
        n
    })
}

fn mani() -> Vec<u8> {
    let mut data = image(0x10, 3, 16);
    data[0x134..0x13e].copy_from_slice(b"TETRIS SET");
    data[0x14d] = 0x3f;
    data
}

fn menu(kind: u8, count: usize) -> Vec<u8> {
    let mut data = image(1, 0, count);
    let header = &mut data[(count - 2) * 0x4000..];
    header[0x134..0x138].copy_from_slice(b"MENU");
    header[0x143] = 0x80;
    header[0x146] = 3;
    header[0x147] = kind;
    header[0x149] = if kind == 0x0b { 0 } else { 4 };
    header[0x14b] = 0x33;
    data
}

#[test]
fn synthetic_ram_size_cannot_replace_fixed_flash_or_eeprom_storage() {
    for (kind, size) in [(0x20, 0x108101), (0x22, 256)] {
        let c = Cartridge::from_bytes_with_ram(image(kind, 0, 2), 8192);
        assert_eq!(c.ram().len(), size);
        assert!(c.ram().iter().all(|&byte| byte == 0xff));
    }
}

#[test]
fn m161_first_rom_write_locks_both_windows_including_selection_zero() {
    let mut gb = GameBoy::with_cartridge(Model::default(), load(mani()), None).unwrap();
    assert_eq!(slot(&mut gb).mapper_kind(), MapperKind::M161);
    assert!(slot(&mut gb).ram().is_empty());
    assert!(gb.export_sav(UNIX_EPOCH).is_none());
    for (address, select) in [(0, 0), (0x7fff, 0xff), (0x4567, 3)] {
        gb.restart_game();
        let c = slot(&mut gb);
        assert_eq!(banks(c), [0, 1]);
        c.write(0xa000, 7);
        assert_eq!(c.unusual_mapper_write(address, select), select > 7);
        c.write(address, select);
        let first = u16::from(select & 7) * 2;
        assert!(c.unusual_mapper_write(0, 1));
        let checkpoint = gb.save_state().unwrap();
        gb.restart_game();
        gb.load_state(&checkpoint).unwrap();
        gb.reset();
        slot(&mut gb).write(0x7fff, select ^ 7);
        assert_eq!(banks(slot(&mut gb)), [first, first + 1]);
    }
    let mut wrong_checksum = mani();
    wrong_checksum[0x14d] ^= 1;
    assert_eq!(load(wrong_checksum).mapper_kind(), MapperKind::Mbc3);
    let mut ordinary = mani();
    ordinary[0x134] = b'X';
    let c = load(ordinary);
    assert_eq!(c.mapper_kind(), MapperKind::Mbc3);
    assert!(c.has_rtc());
}

#[test]
fn cpu_fetches_the_next_instruction_from_the_selected_game() {
    for (mut data, menu_bank, select, target_bank) in
        [(mani(), 0, 3, 6), (menu(0x0d, 16), 14, 0x40, 0)]
    {
        let base = menu_bank * 0x4000;
        // Keep the header and the matching logos of the menu and game intact.
        data[base + 0x100..base + 0x103].copy_from_slice(&[0xc3, 0x50, 1]);
        let entry = base + 0x150;
        // The store switches both windows while PC is still in the menu.
        data[entry..entry + 5].copy_from_slice(&[0x3e, select, 0xea, 0, 0]);
        let next = target_bank * 0x4000 + 0x155;
        // Read the other window's signature and write it into WRAM.
        data[next..next + 6].copy_from_slice(&[0xfa, 0, 0x40, 0xea, 0, 0xc0]);
        let mut gb = GameBoy::with_cartridge(Model::default(), load(data), None).unwrap();
        gb.step();
        gb.step();
        gb.step();
        let state = gb.save_state().unwrap();
        for restore in [false, true] {
            if restore {
                gb.restart_game();
                gb.load_state(&state).unwrap();
            }
            assert_eq!(gb.inspect().cpu().pc, 0x155);
            gb.step();
            gb.step();
            assert_eq!(gb.inspect().peek(0xc000), target_bank as u8 + 1);
        }
    }
}

#[test]
fn mmm01_boot_uses_the_menu_header_and_preserves_both_dump_orders() {
    for (kind, has_ram, battery) in [
        (0x0b, false, false),
        (0x0c, true, false),
        (0x0d, true, true),
    ] {
        let data = menu(kind, 16);
        let mut c = load(data.clone());
        assert_eq!(c.mapper_kind(), MapperKind::Mmm01);
        assert_eq!(c.title(), "MENU");
        assert!(c.supports_sgb() && c.supports_cgb());
        assert_eq!(c.has_battery(), battery);
        assert_eq!(!c.ram().is_empty(), has_ram);
        assert_eq!(banks(&mut c), [14, 15]);
        c.write(0, 0x40);
        assert_eq!(banks(&mut c), [0, 1]);
        c.power_cycle();
        assert_eq!(banks(&mut c), [14, 15]);
        let mut rotated = data;
        rotated.rotate_right(0x8000);
        let mut c = load(rotated.clone());
        assert_eq!(c.rom(), rotated);
        assert_eq!(c.read(0), 14);
        assert_eq!(c.read(0x4000), 15);
        c.write(0, 0x40);
        assert_eq!(c.read(0), 0);
        assert_eq!(c.read(0x4000), 1);
        assert_eq!(c.mapped_rom_bank(0), Some(2));
    }
}

#[test]
fn mmm01_header_detection_ignores_stray_type_bytes_and_recognizes_mani() {
    assert!(!multicart::is_mmm01(&image(0x0b, 3, 2)[..0x149]));
    let mut data = menu(0x0b, 16);
    let end = data.len() - 0x8000;
    data[end + 0x104] = 0x99;
    assert_eq!(load(data.clone()).mapper_kind(), MapperKind::Mbc1);
    data[end + 0x104] = 0;
    data[end + 0x147] = 0x11;
    assert_eq!(load(data.clone()).mapper_kind(), MapperKind::Mbc1);
    data[end + 0x134..end + 0x144].copy_from_slice(b"BUBBLEBOBBLE SET");
    data[end + 0x14d] = 0xc6;
    assert_eq!(load(data).mapper_kind(), MapperKind::Mmm01);
}

#[test]
fn mmm01_locks_each_game_while_retaining_unmasked_bank_bits() {
    let mut c = load(menu(0x0d, 512));
    c.write(0x2000, 0x58); // mid 2, low 24
    c.write(0x6000, 0x32); // lock bits 3–4, bit 0 cannot lock
    c.write(0x2000, 0x40); // masked writes ignored even in menu
    c.write(0x4000, 0x26); // ROM high 2, RAM high 1, low 2
    c.write(0, 0x20); // lock RAM bit 1
    c.write(0x4000, 0x24);
    assert_eq!(banks(&mut c), [510, 511]);
    c.write(0, 0x60);
    assert_eq!(banks(&mut c), [344, 345]);
    assert_eq!(c.read_with_open_bus(0xa000, 0x53), 0x53);
    c.write(0, 0x0a);
    c.write(0x2000, 3);
    c.write(0x4000, 1);
    assert_eq!(banks(&mut c), [344, 347]);
    c.write(0xa007, 1);
    c.write(0x6000, 1);
    c.write(0xa007, 2);
    assert_eq!(c.ram()[6 * 8192 + 7], 1);
    assert_eq!(c.ram()[7 * 8192 + 7], 2);
    c.write(0x6000, 0x40);
    assert_eq!(c.read(0xa007), 1);
    assert_eq!(banks(&mut c), [344, 347]);
}

#[test]
fn mmm01_multiplex_swaps_middle_bank_lines_and_obeys_mode_lock() {
    let mut c = load(menu(0x0d, 128));
    c.write(0x2000, 0x40);
    c.write(0x6000, 0x40);
    c.write(0x4000, 0x0b);
    c.write(0, 0x6a);
    assert_eq!(banks(&mut c), [64, 97]);
    assert_eq!(c.current_ram_bank(), 10);
    c.write(0x6000, 1);
    assert_eq!(banks(&mut c), [96, 97]);
    c.write(0x4000, 0);
    c.write(0x2000, 3);
    assert_eq!(banks(&mut c), [64, 67]);
    assert_eq!(c.current_ram_bank(), 10);
    c.power_cycle();
    c.write(0x4000, 0x41);
    c.write(0x6000, 1);
    c.write(0, 0x40);
    c.write(0x6000, 1);
    assert_eq!(c.current_ram_bank(), 0);
}
