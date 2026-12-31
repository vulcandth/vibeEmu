use super::*;

fn cart() -> Cartridge {
    let mut data = image(0x20, 3, 64);
    for (n, page) in data.chunks_mut(8192).enumerate() {
        page[0] = n as u8;
    }
    load(data)
}

fn enable(c: &mut Cartridge) {
    c.write(0x0c00, 1);
    c.write(0x2800, 8);
    c.write(0x3800, 8);
}

fn sequence(c: &mut Cartridge, command: u8) {
    c.write(0x2000, 2);
    c.write(0x3000, 1);
    c.write(0x5555, 0xaa);
    c.write(0x6aaa, 0x55);
    c.write(0x5555, command);
}

fn reset(c: &mut Cartridge) {
    c.write(0x4000, 0xf0);
}

fn page(c: &mut Cartridge, bank: u8, offset: u16, byte: u8) {
    c.write(0x2000, bank);
    for i in 0..128 {
        c.write(0x4000 + offset + i, byte);
    }
    c.write(0x407f + offset, 0);
    assert_eq!(c.read(0x6000) & 0x80, 0x80);
    reset(c);
}

#[test]
fn independent_pages_preserve_physical_bank_numbers_and_debugger_edits() {
    let mut gb = GameBoy::with_cartridge(Model::default(), cart(), None).unwrap();
    let c = slot(&mut gb);
    assert_eq!(c.mapper_kind(), MapperKind::Mbc6);
    assert_eq!([c.read(0x4000), c.read(0x6000)], [2, 3]);
    c.write(0x27ff, 0xfe);
    c.write(0x37ff, 5);
    assert_eq!([c.read(0x4000), c.read(0x6000)], [126, 5]);
    assert_eq!(c.current_rom_bank(), 126);
    assert_eq!(c.mbc6_mapping().unwrap().pages, [126, 5]);
    assert_eq!(gb.inspect().rom_mapping(0x4000), Some(BankMatch::Rom(126)));
    assert_eq!(gb.inspect().rom_mapping(0x6000), Some(BankMatch::Rom(5)));
    gb.edit().write(0x6000, 0x35).unwrap();
    assert_eq!(gb.cartridge().unwrap().rom()[5 * 8192], 0x35);
    let c = slot(&mut gb);
    c.write(0x2800, 8);
    assert_eq!(c.read(0x4000), 0xff);
    assert_eq!(c.read(0x6000), 0x35);
    assert_eq!(gb.inspect().rom_mapping(0x4000), None);
    assert!(gb.edit().write(0x4000, 1).is_err());
    let c = slot(&mut gb);
    c.write(0x400, 0xfe);
    c.write(0x800, 7);
    let map = c.mbc6_mapping().unwrap();
    assert_eq!((map.flash, map.ram), ([true, false], [6, 7]));
    assert!(!map.flash_enabled);
    assert_eq!(c.current_ram_bank(), 6);
    assert_eq!(c.read(0xa001), 0xff);
    c.write(0xa001, 0x88);
    c.write(0, 0x0a);
    assert_eq!(c.read(0xa001), 0xff);
    c.write(0xa001, 0x44);
    c.write(0xb001, 0x22);
    c.write(0x400, 7);
    c.write(0x800, 6);
    assert_eq!([c.read(0xa001), c.read(0xb001)], [0x22, 0x44]);
    c.write_cheat_ram(0xb001, Some(9), 0x30);
    c.write_cheat_ram(0xa001, None, 0x66);
    assert_eq!(c.read(0xa001), 0x66);
    assert!(c.ram()[32768..].iter().all(|&v| v == 0xff));
}

#[test]
fn flash_unlock_uses_chip_address_and_pages_survive_checkpoint_before_confirm() {
    let mut gb = GameBoy::with_cartridge(Model::default(), cart(), None).unwrap();
    let c = slot(&mut gb);
    enable(c);
    c.write(0x3000, 3); // incorrect $2AAA alias
    c.write(0x5555, 0xaa);
    c.write(0x6aaa, 0x55);
    c.write(0x5555, 0x90);
    assert_eq!(c.read(0x4000), 0xff);
    sequence(c, 0x90);
    assert_eq!([c.read(0x4000), c.read(0x6011)], [0xc2, 0x81]);
    reset(c);
    sequence(c, 0xa0);
    c.write(0x2000, 32);
    for i in 0..128 {
        c.write(0x4080 + i, 0x80 | i as u8);
    }
    assert_eq!(c.read(0x4080), 0xff);
    let checkpoint = gb.save_state().unwrap();
    reset(slot(&mut gb));
    assert_eq!(gb.inspect().peek(0x4080), 0xff);
    gb.load_state(&checkpoint).unwrap();
    let c = slot(&mut gb);
    c.write(0x40ff, 1);
    assert_eq!(c.read(0x4000), 0x80);
    reset(c);
    assert_eq!(c.read(0x4080), 0x80);
    assert_eq!(c.read(0x40f0), 0xf0);
    sequence(c, 0xa0);
    page(c, 32, 128, 0x03);
    assert_eq!(c.read(0x4080), 0);
    assert_eq!(c.read(0x4082), 2);
    sequence(c, 0x80);
    c.write(0x5555, 0xaa);
    c.write(0x6aaa, 0x55);
    c.write(0x3000, 42);
    c.write(0x6bee, 0x30);
    reset(c);
    c.write(0x2000, 32);
    assert_eq!(c.read(0x4080), 0xff);
}

#[test]
fn flash_chip_erase_honors_both_protections_and_excludes_hidden_storage() {
    let mut c = cart();
    enable(&mut c);
    sequence(&mut c, 0xa0);
    page(&mut c, 0, 0, 0x52);
    assert_eq!(c.read(0x4000), 0xff);
    c.write(0x1000, 1);
    sequence(&mut c, 0xa0);
    page(&mut c, 0, 0, 0x52);
    sequence(&mut c, 0xa0);
    page(&mut c, 16, 0, 0x14);
    sequence(&mut c, 0x60);
    sequence(&mut c, 0xe0);
    page(&mut c, 0, 128, 0x37);
    sequence(&mut c, 0x60);
    sequence(&mut c, 0x20);
    assert_eq!(c.read(0x4000), 0x82);
    let save = c.export_sav(UNIX_EPOCH).unwrap();
    let mut c = cart();
    c.import_sav(&save, BatteryClock::Emulated).unwrap();
    c.power_cycle();
    enable(&mut c);
    c.write(0x1000, 1);
    // The saved sector lock blocks a single-sector erase even with /WP high.
    sequence(&mut c, 0x80);
    sequence(&mut c, 0x30); // chip address $5555 is in sector 0
    assert_eq!(c.read(0x4000), 0x82);
    reset(&mut c);
    c.write(0x2000, 0);
    assert_eq!(c.read(0x4000), 0x52);
    sequence(&mut c, 0x80);
    sequence(&mut c, 0x10);
    reset(&mut c);
    c.write(0x2000, 0);
    c.write(0x3000, 16);
    assert_eq!([c.read(0x4000), c.read(0x6000)], [0x52, 0xff]);
    sequence(&mut c, 0x77);
    sequence(&mut c, 0x77);
    assert_eq!(c.read(0x6080), 0x37);
    reset(&mut c);
    sequence(&mut c, 0x60);
    sequence(&mut c, 4);
    reset(&mut c);
    sequence(&mut c, 0x77);
    sequence(&mut c, 0x77);
    assert_eq!(c.read(0x4080), 0xff);
    reset(&mut c);
    sequence(&mut c, 0x60);
    sequence(&mut c, 0x40);
    assert_eq!(c.read(0x4000), 0x80);
    reset(&mut c);
    sequence(&mut c, 0x80);
    sequence(&mut c, 0x10);
    reset(&mut c);
    c.write(0x2000, 0);
    assert_eq!(c.read(0x4000), 0xff);
    for size in [0x8000, 0x108000, 0x108101] {
        c.import_sav(&save[..size], BatteryClock::Emulated).unwrap();
        assert_eq!(&c.ram()[..size], &save[..size]);
    }
    assert!(
        c.import_sav(&save[..0x8001], BatteryClock::Emulated)
            .is_err()
    );
}

#[test]
fn incomplete_flash_commands_cannot_modify_a_page() {
    let mut c = cart();
    enable(&mut c);
    sequence(&mut c, 0x90);
    c.write(0x4001, 0x00);
    assert_eq!([c.read(0x4000), c.read(0x4002)], [0xc2, 0xff]);
    reset(&mut c);

    // Try starting unaligned, skipping a byte, and confirming at the wrong address.
    for (start, count, confirm) in [(1, 128, 128), (0, 126, 127), (0, 128, 128)] {
        sequence(&mut c, 0xa0);
        c.write(0x2000, 16);
        for offset in start..start + count {
            c.write(0x4000 + offset, 0);
        }
        c.write(0x4000 + confirm, 1);
        assert_eq!(c.read(0x4000), 0xff);
        reset(&mut c);
        assert!((0x4000..=0x4080).all(|address| c.read(address) == 0xff));
    }
}
