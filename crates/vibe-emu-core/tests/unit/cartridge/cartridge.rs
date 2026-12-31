use crate::cartridge::{Cartridge, MapperKind};
use std::fs;
use tempfile::tempdir;

#[test]
fn battery_ram_saved_to_disk() {
    let dir = tempdir().unwrap();
    let rom_path = dir.path().join("game.gb");

    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x03; // MBC1 + RAM + Battery
    rom[0x0149] = 0x03; // 32KB RAM
    fs::write(&rom_path, &rom).unwrap();

    let mut cart = Cartridge::from_file(&rom_path).unwrap();
    cart.ram[0] = 0xAA;
    cart.save_ram().unwrap();

    let save_path = rom_path.with_extension("sav");
    let data = fs::read(save_path).unwrap();
    assert_eq!(data[0], 0xAA);
}

#[test]
fn mbc30_header_detection() {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x13; // MBC3 + RAM + Battery
    rom[0x0149] = 0x05; // 64KB RAM -> MBC30

    let cart = Cartridge::from_bytes(rom);
    assert_eq!(cart.mbc, MapperKind::Mbc30);
}

#[test]
fn mbc3_rtc_state_roundtrips_to_disk() {
    let dir = tempdir().unwrap();
    let rom_path = dir.path().join("rtc.gb");

    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x10; // MBC3 + Timer + RAM + Battery
    rom[0x0149] = 0x03; // 32KB RAM
    fs::write(&rom_path, &rom).unwrap();

    let mut cart = Cartridge::from_file(&rom_path).unwrap();
    cart.write(0x0000, 0x0A); // enable RAM/RTC
    cart.write(0x4000, 0x08); // seconds
    cart.write(0xA000, 12);
    cart.write(0x4000, 0x09); // minutes
    cart.write(0xA000, 34);
    cart.write(0x4000, 0x0C); // control
    cart.write(0xA000, 0x40); // halt so it doesn't advance between saves
    cart.save_ram().unwrap();

    let mut cart = Cartridge::from_file(&rom_path).unwrap();
    cart.write(0x0000, 0x0A);
    cart.write(0x6000, 0x00);
    cart.write(0x6000, 0x01); // latch

    cart.write(0x4000, 0x08);
    let seconds = cart.read(0xA000);
    cart.write(0x4000, 0x09);
    let minutes = cart.read(0xA000);
    cart.write(0x4000, 0x0C);
    let control = cart.read(0xA000);

    assert_eq!(seconds, 12);
    assert_eq!(minutes, 34);
    assert_eq!(control & 0x40, 0x40);
}

#[test]
fn only_timer_headers_append_a_clock_to_mbc3_and_mbc30_saves() {
    for ram_code in [3, 5] {
        for kind in 0x0f..=0x13 {
            let dir = tempdir().unwrap();
            let path = dir.path().join("timer.gb");
            let mut rom = vec![0; 0x8000];
            rom[0x147] = kind;
            rom[0x149] = ram_code;
            fs::write(&path, rom).unwrap();
            let mut cart = Cartridge::from_file(&path).unwrap();
            cart.write(0, 0x0a);
            cart.write(0x4000, 8);
            cart.write(0xa000, 37);
            cart.write(0x6000, 1);
            let timer = matches!(kind, 0x0f | 0x10);
            assert_eq!(cart.read(0xa000) == 37, timer);
            cart.save_ram().unwrap();
            assert!(!path.with_extension("rtc").exists());
            let sav = path.with_extension("sav");
            if timer || kind == 0x13 {
                let bytes = fs::read(sav).unwrap();
                assert_eq!(bytes.len(), cart.ram.len() + if timer { 48 } else { 0 });
                assert_eq!(&bytes[..cart.ram.len()], cart.ram);
            } else {
                assert!(!sav.exists());
            }
        }
    }
}

#[test]
fn soft_reset_preserves_banks_and_power_cycle_restores_startup_mapping() {
    use crate::gameboy::GameBoy;
    for (kind, size) in [
        (3, 3),
        (6, 0),
        (0x10, 3),
        (0x10, 5),
        (0x13, 3),
        (0x13, 5),
        (0x1b, 3),
        (0xbc, 1),
    ] {
        let mut gb = GameBoy::default();
        let mut rom = vec![0; 0x10000];
        rom[0x4000] = 1;
        rom[0x8000] = 2;
        rom[0x147] = kind;
        rom[0x149] = size;
        if kind == 0xbc {
            rom[0x149] = 0xc1;
            rom[0x14a] = 0x65;
            rom[0x150..0x154].copy_from_slice(&[1, 0, 1, 0x0c]);
        }
        gb.load_cart(Cartridge::from_bytes(rom));
        let cart = gb.mmu.cart.as_mut().unwrap();
        if kind == 0xbc {
            cart.write(0, 2);
            cart.write(3, 3);
        } else {
            cart.write(0, 0x0a);
            cart.write(0x2100, 2);
        }
        cart.write(0xa000, 7);
        assert_eq!(cart.read(0x4000), 2);
        gb.reset();
        let cart = gb.mmu.cart.as_mut().unwrap();
        assert_eq!(cart.read(0x4000), 2);
        assert!(cart.ram_enabled());
        gb.reset_power_on();
        let cart = gb.mmu.cart.as_mut().unwrap();
        assert_eq!(cart.read(0x4000), 1);
        assert_eq!(cart.current_ram_bank(), 0);
        assert!(!cart.ram_enabled());
        assert_eq!(cart.ram[0] & 15, 7);
    }
}

#[test]
fn saving_and_reopening_a_combined_save_never_opens_the_sidecar() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("game.gb");
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 3;
    fs::write(&path, rom).unwrap();
    let mut cart = Cartridge::from_file(&path).unwrap();
    fs::write(path.with_extension("sav"), &cart.ram).unwrap();
    fs::create_dir(path.with_extension("rtc")).unwrap();
    cart.ram[0] = 7;
    cart.save_ram().unwrap();
    assert_eq!(Cartridge::from_file(&path).unwrap().ram[0], 7);
    assert!(path.with_extension("rtc").is_dir());
}

#[test]
fn missing_save_directory_preserves_battery_files_and_allows_retry() {
    let dir = tempdir().unwrap();
    let saves = dir.path().join("saves");
    let moved = dir.path().join("moved");
    fs::create_dir(&saves).unwrap();
    let path = saves.join("game.gb");
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 3;
    fs::write(&path, rom).unwrap();
    let mut cart = Cartridge::from_file(&path).unwrap();
    cart.save_ram().unwrap();
    let previous = fs::read(path.with_extension("sav")).unwrap();
    assert_eq!(previous.len(), cart.ram.len() + 48);

    fs::rename(&saves, &moved).unwrap();
    cart.ram[0] = 7;
    assert_eq!(
        cart.save_ram().unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(!saves.exists());
    fs::rename(&moved, &saves).unwrap();
    assert_eq!(fs::read(path.with_extension("sav")).unwrap(), previous);
    assert!(!path.with_extension("rtc").exists());
    cart.save_ram().unwrap();
    assert_eq!(Cartridge::from_file(path).unwrap().ram[0], 7);
}
