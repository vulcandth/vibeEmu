use super::*;

fn enabled() -> Cartridge {
    let mut c = load(image(0x22, 0, 16));
    c.write(0, 10);
    c.write(0x4000, 0x40);
    c
}

fn shift(c: &mut Cartridge, value: u16, bits: u8) -> u16 {
    let mut result = 0;
    for n in (0..bits).rev() {
        let pins = 0x80 | (((value >> n) as u8 & 1) << 1);
        c.write(0xa080, pins);
        c.write(0xa080, pins | 0x40);
        let out = c.read(0xa080);
        assert_eq!(out & 0xc2, pins | 0x40);
        c.write(0xa080, pins | 0x40); // no second rising edge
        assert_eq!(c.read(0xa080), out);
        result = result << 1 | u16::from(out & 1);
    }
    result
}

fn command(c: &mut Cartridge, op: u16) {
    c.write(0xa080, 0);
    shift(c, 0x400 | op, 12); // leading zero, start bit, opcode, address
}

fn finish(c: &mut Cartridge) {
    c.write(0xa080, 0);
    c.write(0xa080, 0x80);
    assert_eq!(c.read(0xa080), 0x80);
    c.step_rtc(4000);
    assert_eq!(c.read(0xa080), 0x80); // still busy after about one millisecond
    c.step_rtc(18000);
    assert_eq!(c.read(0xa080), 0x81);
}

#[test]
fn tilt_needs_both_gates_and_a_fresh_erase_each_time() {
    let mut gb = GameBoy::with_cartridge(Model::default(), enabled(), None).unwrap();
    gb.set_cartridge_tilt(1.0, -0.5);
    let c = slot(&mut gb);
    assert_eq!(c.mapper_kind(), MapperKind::Mbc7);
    assert_eq!(c.ram().len(), 256);
    c.write(0xb080, 0xc2);
    assert_eq!(c.read(0xa080), 1);
    c.write(0x4000, 0x41);
    assert_eq!(c.read(0xa020), 0xff);
    c.write(0x4000, 0x40);
    c.write(0x1000, 0);
    assert_eq!(c.read(0xa020), 0xff);
    c.write(0x1000, 0xa);
    c.write(0x2000, 0x80);
    assert_eq!(banks(c), [0, 0]);
    c.write(0x2000, 5);
    assert_eq!(banks(c), [0, 5]);
    assert_eq!([c.read(0xa020), c.read(0xa030)], [0, 0x80]);
    c.write(0xa70f, 0x55);
    c.write(0xab12, 0xaa);
    assert_eq!([c.read(0xa020), c.read(0xa43f)], [0x60, 0x81]);
    assert_eq!([c.read(0xa040), c.read(0xaf50)], [8, 0x82]);
    assert_eq!(
        [c.read(0xa060), c.read(0xa070), c.read(0xb060)],
        [0, 255, 255]
    );
    let snap = gb.save_state().unwrap();
    gb.set_cartridge_tilt(0.0, f32::NAN);
    gb.load_state(&snap).unwrap();
    let c = slot(&mut gb);
    c.write(0xa010, 0xaa);
    assert_eq!(c.read(0xa020), 0x60);
    c.write(0xa000, 0x55);
    c.write(0xa010, 0xaa);
    assert_eq!([c.read(0xa020), c.read(0xa040)], [0xd0, 0xd0]);
    c.write_cheat_ram(0xa000, Some(0), 0);
    assert_eq!(c.ram()[0], 0xff);
}

#[test]
fn eeprom_commands_write_enable_abort_and_sequential_read() {
    let mut c = enabled();
    command(&mut c, 0x100);
    shift(&mut c, 0x1234, 16);
    command(&mut c, 0x0c0); // EWEN
    assert_eq!(&c.ram()[..2], &[0xff; 2]);
    command(&mut c, 0x040); // WRAL
    shift(&mut c, 0xabcd, 16);
    finish(&mut c);
    assert!(c.ram().chunks(2).all(|word| word == [0xcd, 0xab]));
    command(&mut c, 0x17f);
    shift(&mut c, 0, 15);
    command(&mut c, 0x100);
    shift(&mut c, 0x0011, 16);
    finish(&mut c);
    command(&mut c, 0x2ff);
    assert_eq!(c.read(0xa080) & 1, 0);
    assert_eq!(shift(&mut c, 0, 16), 0xabcd);
    assert_eq!(shift(&mut c, 0, 16), 0x0011);
    command(&mut c, 0x380);
    finish(&mut c);
    assert_eq!(&c.ram()[..2], &[255; 2]);
    command(&mut c, 0); // EWDS
    command(&mut c, 0x80); // ERAL ignored
    command(&mut c, 0xc0);
    assert_eq!(c.ram()[2], 0xcd);
    command(&mut c, 0x80);
    finish(&mut c);
    assert!(c.ram().iter().all(|&v| v == 255));
}

#[test]
fn larger_eeprom_keeps_address_bit_seven_and_in_flight_commands() {
    let mut rom = image(0x22, 0, 8);
    rom[0x134..0x13b].copy_from_slice(b"CMASTER");
    let mut gb = GameBoy::with_cartridge(Model::default(), load(rom.clone()), None).unwrap();
    let c = slot(&mut gb);
    c.write(0, 10);
    c.write(0x4000, 0x40);
    command(c, 0xc0);
    command(c, 0x181);
    shift(c, 0x21, 8);
    let state = gb.save_state().unwrap();
    gb.restart_game();
    gb.load_state(&state).unwrap();
    let c = slot(&mut gb);
    shift(c, 0x43, 8);
    finish(c);
    let save = gb.export_sav(UNIX_EPOCH).unwrap();
    assert_eq!(save.len(), 512);
    assert_eq!(&save[258..260], &[0x43, 0x21]);
    assert_eq!(&save[2..4], &[255; 2]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.gbc");
    std::fs::write(&path, rom).unwrap();
    std::fs::write(path.with_extension("sav"), &save).unwrap();
    assert_eq!(Cartridge::from_file(&path).unwrap().ram(), save);
    std::fs::write(path.with_extension("sav"), &save[..511]).unwrap();
    assert!(Cartridge::from_file(&path).is_err());
}

#[test]
fn eeprom_restores_the_current_bit_of_a_command_and_read() {
    let mut gb = GameBoy::with_cartridge(Model::default(), enabled(), None).unwrap();
    let c = slot(&mut gb);
    command(c, 0xc0);
    command(c, 0x105);
    shift(c, 0x3e91, 16);
    finish(c);
    c.write(0xa080, 0);
    shift(c, 0b110, 3); // start + READ, before the address
    let command_state = gb.save_state().unwrap();
    gb.restart_game();
    gb.load_state(&command_state).unwrap();
    let c = slot(&mut gb);
    shift(c, 5, 8);
    assert_eq!(shift(c, 0, 7), 0x3e91 >> 9);
    let read_state = gb.save_state().unwrap();
    gb.restart_game();
    gb.load_state(&read_state).unwrap();
    assert_eq!(shift(slot(&mut gb), 0, 9), 0x3e91 & 0x1ff);
}
