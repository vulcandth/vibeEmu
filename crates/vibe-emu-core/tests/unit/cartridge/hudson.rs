use super::*;

fn mode(c: &mut Cartridge, value: u8) {
    c.write(0x1111, value);
}

fn command(c: &mut Cartridge, value: u8) -> u8 {
    mode(c, 0xb);
    c.write(0xa777, value);
    mode(c, 0xd);
    assert_eq!(c.read(0xa020) & 1, 1);
    c.write(0xb000, 0xfe);
    assert_eq!(c.read(0xa000) & 1, 1);
    mode(c, 0xc);
    let response = c.read_with_open_bus(0xbfff, 0x80);
    assert_eq!(response & 0xf0, 0x80 | (value & 0x70));
    response & 15
}

fn seek(c: &mut Cartridge, position: u8) {
    command(c, 0x40 | (position & 15));
    command(c, 0x50 | (position >> 4));
}

fn store(c: &mut Cartridge, position: u8, values: &[u8]) {
    seek(c, position);
    for &n in values {
        command(c, 0x30 | n);
    }
}

#[test]
fn hudson_ports_support_light_in_both_directions_without_changing_ram() {
    for (kind, mapper) in [(0xfe, MapperKind::HuC3), (0xff, MapperKind::HuC1)] {
        let mut gb = GameBoy::new(Model::default());
        // A light sample before insertion must not reach the new cartridge.
        gb.set_cartridge_infrared(true);
        gb.load_cart(load(image(kind, 3, 128)));
        let c = slot(&mut gb);
        assert_eq!(c.mapper_kind(), mapper);
        assert!(c.has_battery());
        assert_eq!(c.has_rtc(), kind == 0xfe);
        assert_eq!(c.infrared_output(), Some(false));
        c.write(0x2000, 0xff);
        assert_eq!(banks(c), [0, if kind == 0xfe { 127 } else { 63 }]);
        c.write(0x2000, 0);
        c.write(0x6000, 1);
        assert_eq!(banks(c), [0, 0]);
        c.write(0x4000, 7);
        mode(c, 0);
        c.write(0xafff, 4);
        assert_eq!(c.read(0xafff), if kind == 0xfe { 255 } else { 4 });
        mode(c, 0x0a);
        c.write(0xafff, 3);
        mode(c, 0x0e);
        assert_eq!(c.read_with_open_bus(0xbfff, 0xff), 0xc0);
        assert!(!c.external_window_locked(true));
        // An unbanked cheat must not target storage behind the IR register.
        c.write_cheat_ram(0xafff, None, 0xff);
        assert_eq!(c.infrared_output(), Some(false));
        c.write(0xbfff, 1);
        assert_eq!(c.infrared_output(), Some(true));
        gb.set_cartridge_infrared(true);
        let c = slot(&mut gb);
        assert_eq!(c.read_with_open_bus(0xa000, 0x80), 0xc1);
        mode(c, 0);
        assert_eq!(c.read(0xafff), 3);
        assert_eq!(c.ram()[0x6fff], 3);
        c.power_cycle();
        assert_eq!(c.infrared_output(), Some(false));
        assert_eq!(c.read(0xafff), 0xff);
    }
}

#[test]
fn huc3_command_requires_semaphore_and_advances_address_modulo_256() {
    let mut c = load(image(0xfe, 3, 8));
    mode(&mut c, 0xf);
    assert_eq!(c.read_with_open_bus(0xa002, 0x25), 0x25);
    assert_eq!(command(&mut c, 0xe2), 1);
    store(&mut c, 0xff, &[4, 9]);
    seek(&mut c, 0xff);
    // Unknown commands leave the selected address alone.
    command(&mut c, 0);
    command(&mut c, 0x6f);
    mode(&mut c, 0xb);
    c.write(0xa000, 0x33);
    mode(&mut c, 0xd);
    c.write(0xbfff, 1);
    assert_eq!(command(&mut c, 0x10), 4);
    assert_eq!(command(&mut c, 0x10), 9);
    assert_eq!(c.read_with_open_bus(0xa000, 0), 0x19);
    let mut gb = GameBoy::with_cartridge(Model::default(), c, None).unwrap();
    store(slot(&mut gb), 0x26, &[3, 1]);
    command(slot(&mut gb), 0x6e);
    assert_eq!(gb.take_cartridge_tone(), None);
    command(slot(&mut gb), 0x6e);
    assert_eq!(gb.take_cartridge_tone(), Some(3));
    assert_eq!(gb.take_cartridge_tone(), None);
}

#[test]
fn huc3_clock_moves_event_only_on_manual_time_changes() {
    let mut c = load(image(0xfe, 3, 8));
    store(&mut c, 0x58, &[5, 0, 0, 0, 0, 0, 0, 1]);
    store(&mut c, 0, &[15, 9, 5, 15, 15, 15, 1]); // day 4095, 23:59
    command(&mut c, 0x61);
    let clock = c.huc3_clock().unwrap();
    assert_eq!((clock.minutes, clock.days), (1439, 4095));
    assert_eq!((clock.event_minutes, clock.event_days), (4, 0));
    command(&mut c, 0x60);
    let hz = Model::Sgb.clock_hz();
    c.step_rtc_dots(60 * hz - 1, hz);
    assert_eq!(c.huc3_clock().unwrap().minutes, 1439);
    c.step_rtc_dots(1, hz);
    let clock = c.huc3_clock().unwrap();
    assert_eq!(
        (clock.minutes, clock.days, clock.subminute_ticks),
        (0, 0, 0)
    );
    assert_eq!(clock.event_minutes, 4);
    assert!(clock.event_enabled);
    seek(&mut c, 0);
    assert_eq!(command(&mut c, 0x10), 15); // latched time is unchanged
    command(&mut c, 0x60);
    seek(&mut c, 0);
    assert_eq!(command(&mut c, 0x10), 0);
}

#[test]
fn huc3_files_preserve_registers_and_advance_offline_time_once() {
    let mut c = load(image(0xfe, 2, 8));
    store(&mut c, 0x58, &[7, 0, 0, 2, 0, 0, 0xf, 1]);
    let when = UNIX_EPOCH + Duration::from_secs(5000);
    c.step_rtc_dots(59 * RTC_CYCLES_PER_SECOND + 1234, RTC_CYCLES_PER_SECOND);
    let before = c.export_battery(when).unwrap();
    let save = c.export_sav(when).unwrap();
    assert_eq!(save.len(), 8192 + 136);
    assert_eq!(save[8192 + 0x2f], 0x1f);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.gb");
    std::fs::write(&path, c.rom()).unwrap();
    let mut fresh = Cartridge::from_file(&path).unwrap();
    fresh
        .import_battery(&before, BatteryClock::Emulated)
        .unwrap();
    assert_eq!(fresh.huc3_clock(), c.huc3_clock());
    fresh.save_ram().unwrap();
    let mut fresh = Cartridge::from_file(&path).unwrap();
    assert_eq!(fresh.huc3_clock().unwrap().event_minutes, 7);
    fresh
        .import_sav(
            &save,
            BatteryClock::CatchUpTo(when + Duration::from_secs(1)),
        )
        .unwrap();
    assert_eq!(fresh.huc3_clock().unwrap().minutes, 1);
    fresh
        .import_battery(
            &before,
            BatteryClock::CatchUpTo(when + Duration::from_secs(1)),
        )
        .unwrap();
    let clock = fresh.huc3_clock().unwrap();
    assert_eq!((clock.minutes, clock.subminute_ticks), (1, 1234));
    let mut invalid = before;
    invalid.ram[0] = 4;
    invalid.rtc.as_mut().unwrap()[5..9]
        .copy_from_slice(&(60 * RTC_CYCLES_PER_SECOND).to_le_bytes());
    assert!(
        fresh
            .import_battery(&invalid, BatteryClock::Emulated)
            .is_err()
    );
    assert_eq!(fresh.huc3_clock(), Some(clock));
    assert_eq!(fresh.ram()[0], 255);
    let mut bad = save;
    bad[0] = 4;
    bad.pop();
    assert!(fresh.import_sav(&bad, BatteryClock::Emulated).is_err());
    assert_eq!(fresh.huc3_clock(), Some(clock));
    assert_eq!(fresh.ram()[0], 255);
    let mut compact = vec![0; 8192 + 17];
    compact[8192 + 8..].copy_from_slice(&[0x80, 2, 3, 0, 0, 1, 9, 0, 1]);
    fresh.import_sav(&compact, BatteryClock::Emulated).unwrap();
    let clock = fresh.huc3_clock().unwrap();
    assert_eq!((clock.minutes, clock.days), (640, 3));
    assert_eq!((clock.event_minutes, clock.event_days), (256, 9));
    assert!(clock.event_enabled);
    *compact.last_mut().unwrap() = 2;
    assert!(fresh.import_sav(&compact, BatteryClock::Emulated).is_err());
}
