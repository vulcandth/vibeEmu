use super::*;
use crate::{GameBoy, debug::Region, gameboy::BankMatch};
use std::{fs, time::UNIX_EPOCH};

const SRAM_SIZE: usize = 0x8000;
const RESET: u8 = 0xf0;
const READY: u8 = 0x80;
const PROTECTED: u8 = 0x82;

/// 1 MiB of ROM with every byte set to its 8 KiB bank number.
fn cart() -> Cartridge {
    let mut rom: Vec<u8> = (0..0x100000).map(|i| (i / 0x2000) as u8).collect();
    rom[0x147] = 0x20;
    Cartridge::try_from_bytes(rom).unwrap()
}

fn writes(c: &mut Cartridge, list: &[(u16, u8)]) {
    for &(addr, value) in list {
        c.write(addr, value);
    }
}

fn map_flash_windows(c: &mut Cartridge) {
    writes(c, &[(0x0c00, 1), (0x2800, 8), (0x3800, 8)]);
}

fn flash_cart() -> Cartridge {
    let mut c = cart();
    map_flash_windows(&mut c);
    c
}

/// Unlock with $5555 in window A and $2AAA in window B, then send each command byte.
fn command(c: &mut Cartridge, bytes: &[u8]) {
    writes(c, &[(0x2000, 2), (0x3000, 1)]);
    for &byte in bytes {
        writes(c, &[(0x5555, 0xaa), (0x6aaa, 0x55), (0x5555, byte)]);
    }
}

fn expect_ready_and_exit(c: &mut Cartridge) {
    assert_eq!(c.read(0x4000) & READY, READY);
    c.write(0x4000, RESET);
}

fn erase_chip(c: &mut Cartridge) {
    command(c, &[0x80, 0x10]);
    expect_ready_and_exit(c);
}

fn set_sector0_protection(c: &mut Cartridge, protect: bool) {
    command(c, &[0x60, if protect { 0x20 } else { 0x40 }]);
    assert_eq!(c.read(0x4000), if protect { PROTECTED } else { READY });
    c.write(0x4000, RESET);
}

/// Program the byte at offset $11 of a flash bank.
fn program(c: &mut Cartridge, bank: u8, byte: u8) {
    command(c, &[0xa0]);
    writes(c, &[(0x2000, bank), (0x4011, byte), (0x4011, 0)]);
    expect_ready_and_exit(c);
}

fn stored<const N: usize>(c: &Cartridge, banks: [usize; N]) -> [u8; N] {
    banks.map(|bank| c.flash()[bank * 0x2000 + 0x11])
}

fn program_hidden(c: &mut Cartridge, byte: u8) {
    command(c, &[0x60, 0xe0]);
    writes(c, &[(0x4082, byte), (0x4082, 0)]);
    expect_ready_and_exit(c);
}

fn read_hidden(c: &mut Cartridge) -> u8 {
    command(c, &[0x77, 0x77]);
    let byte = c.read(0x6182); // The 256 bytes repeat across the array.
    c.write(0x4000, RESET);
    byte
}

#[test]
fn rom_windows_bank_independently_in_8_kib_units() {
    let mut c = cart();
    assert_eq!(c.mbc, MbcType::Mbc6);
    assert!(c.has_battery() && !c.has_rtc());
    assert_eq!([0, 0x3fff, 0x4000, 0x6000].map(|a| c.read(a)), [0, 1, 2, 3]);
    writes(&mut c, &[(0x27ff, 0xff), (0x37ff, 0x80)]);
    assert_eq!([0x5fff, 0x7fff].map(|a| c.read(a)), [127, 0]);

    // Only 0 and 8 change the source. Disabled flash reads FF.
    writes(&mut c, &[(0x2fff, 8), (0x2800, 1)]);
    assert_eq!([0x4000, 0x6000].map(|a| c.read(a)), [0xff, 0]);
    assert_eq!(c.mapped_rom_bank(0x4000), None);
    assert_eq!(c.debug_patch_rom(0x4000, 0x42), None);
    c.write(0x2800, 0);
    assert_eq!(c.debug_patch_rom(0x5fff, 0x42), Some(127));
    assert_eq!(c.rom()[0xfffff], 0x42);
    assert_eq!(c.peek_with_open_bus(0x5fff, 0), 0x42);

    // Bank numbers wrap on a small ROM, including a partial last bank.
    c.power_cycle();
    c.rom.truncate(0x6001);
    c.write(0x2000, 6);
    assert_eq!([0x4000, 0x6000, 0x6001].map(|a| c.read(a)), [2, 3, 0xff]);
    assert_eq!(c.mapped_rom_bank(0x6001), None);
}

#[test]
fn sram_windows_share_eight_4_kib_banks() {
    let mut c = cart();
    writes(&mut c, &[(0xa123, 1), (0x03ff, 0x0a)]);
    assert_eq!(c.read(0xa123), 0xff);
    writes(&mut c, &[(0xa123, 2), (0xb123, 3)]);
    assert_eq!([c.ram()[0x0123], c.ram()[0x1123]], [2, 3]);

    // Map bank 7 into A and bank 0 into B, then bank 7 into both.
    writes(&mut c, &[(0x07ff, 0xff), (0x0bff, 8), (0xa123, 7)]);
    assert_eq!(c.read(0xb123), 2);
    c.write(0x0800, 7);
    assert_eq!(c.read(0xb123), 7);

    // Only $0A enables SRAM. Cheats can't reach the flash that follows it.
    writes(&mut c, &[(0, 0x1a), (0xb123, 5)]);
    assert_eq!((c.read(0xa123), c.ram()[0x7123]), (0xff, 7));
    c.write_cheat_ram(0xb123, Some(4), 0);
    assert!(c.flash().iter().all(|&b| b == 0xff));
}

#[test]
fn unlock_sequence_decodes_physical_addresses_in_either_window() {
    let mut c = flash_cart();
    // $5555 in window A is flash $7555 while bank 3 is mapped, so AA is ignored.
    writes(&mut c, &[(0x2000, 3), (0x5555, 0xaa)]);
    writes(&mut c, &[(0x3000, 1), (0x6aaa, 0x55)]);
    writes(&mut c, &[(0x2000, 2), (0x5555, 0x90)]);
    assert_eq!(c.read(0x4000), 0xff);

    // Window B alone reaches $5555 through bank 2 and $2AAA through bank 1.
    writes(&mut c, &[(0x3000, 2), (0x7555, 0xaa)]);
    writes(&mut c, &[(0x3000, 1), (0x6aaa, 0x55)]);
    writes(&mut c, &[(0x3000, 2), (0x7555, 0x90)]);
    let id = [0x4000, 0x4001, 0x4002, 0x4003].map(|a| c.read(a));
    assert_eq!(id, [0xc2, 0x81, 0xc2, 0xff]);
    c.write(0x3000, 16);
    assert_eq!(c.read(0x6002), 0); // Not sector 0.
    c.write(0x7fff, RESET);
    assert_eq!(c.read(0x4000), 0xff);
}

#[test]
fn repeated_slot_programs_the_addressed_page_or_aborts() {
    let mut c = flash_cart();
    command(&mut c, &[0xa0]);
    assert_eq!(c.read(0x4000), READY);
    for i in 0..128 {
        c.write(0x4000 + i, i as u8);
    }
    assert!(c.flash().iter().all(|&b| b == 0xff));
    writes(&mut c, &[(0x3000, 127), (0x7fff, 0x55)]);
    expect_ready_and_exit(&mut c);
    assert!((0..128).all(|i| c.read(0x7f80 + i) == i as u8));

    // Programming can only clear bits.
    program(&mut c, 16, 0xf0);
    program(&mut c, 16, 0x5f);
    assert_eq!(stored(&c, [16]), [0x50]);

    // F0 is data in a new slot and aborts in a repeated one.
    command(&mut c, &[0xa0]);
    writes(&mut c, &[(0x2000, 16), (0x4011, 0), (0x4011, RESET)]);
    assert_eq!(c.read(0x4011), 0x50);
}

#[test]
fn erase_and_program_respect_both_sector_0_locks() {
    let mut c = flash_cart();
    program(&mut c, 0, 1);
    assert_eq!(stored(&c, [0]), [0xff]);
    c.write(0x1000, 1);
    for bank in [0, 15, 16, 31, 32, 127] {
        program(&mut c, bank, bank);
    }

    // A broken unlock cancels. Any address in banks 16 to 31 selects sector 1.
    command(&mut c, &[0x80]);
    writes(&mut c, &[(0x5555, 0xaa), (0x6aab, 0x55), (0x5555, 0x10)]);
    assert_eq!(stored(&c, [16, 32]), [16, 32]);
    command(&mut c, &[0x80]);
    writes(&mut c, &[(0x5555, 0xaa), (0x6aaa, 0x55)]);
    writes(&mut c, &[(0x3000, 31), (0x7fff, 0x30)]);
    expect_ready_and_exit(&mut c);
    assert_eq!(stored(&c, [15, 16, 31, 32]), [15, 0xff, 0xff, 32]);

    // Either lock keeps sector 0. The chip's own lock survives a power cycle.
    set_sector0_protection(&mut c, true);
    c.power_cycle();
    map_flash_windows(&mut c);
    c.write(0x1000, 1);
    erase_chip(&mut c);
    assert_eq!(stored(&c, [15, 32, 127]), [15, 0xff, 0xff]);
    set_sector0_protection(&mut c, false);
    c.write(0x1000, 0);
    erase_chip(&mut c);
    assert_eq!(stored(&c, [15]), [15]);
    c.write(0x1000, 1);
    erase_chip(&mut c);
    assert_eq!(stored(&c, [15]), [0xff]);
}

#[test]
fn write_enable_register_works_while_the_chip_is_disabled() {
    let mut c = cart();
    c.write(0x1000, 1);
    map_flash_windows(&mut c);
    program(&mut c, 0, 0x12);
    writes(&mut c, &[(0x0c00, 0), (0x1000, 0), (0x0c00, 1)]);
    program(&mut c, 0, 0);
    erase_chip(&mut c);
    assert_eq!(stored(&c, [0]), [0x12]);
}

#[test]
fn hidden_bytes_survive_chip_erase_and_need_write_enable() {
    let mut c = flash_cart();
    program_hidden(&mut c, 0);
    assert_eq!(read_hidden(&mut c), 0xff);
    c.write(0x1000, 1);
    program_hidden(&mut c, 42);
    erase_chip(&mut c);
    for (write_enable, expected) in [(0, 42), (1, 0xff)] {
        c.write(0x1000, write_enable);
        command(&mut c, &[0x60, 0x04]);
        c.write(0x4000, RESET);
        assert_eq!(read_hidden(&mut c), expected);
    }
}

#[test]
fn page_buffer_survives_disabled_or_unmapped_flash_but_not_power_loss() {
    for (register, off, on) in [(0x0c00, 0, 1), (0x2800, 0, 8)] {
        let mut c = flash_cart();
        command(&mut c, &[0xa0]);
        writes(&mut c, &[(0x2000, 16), (0x4011, 0x12)]);
        // Neither a commit nor a new slot reaches the chip.
        writes(&mut c, &[(register, off), (0x4011, 0), (0x4012, 0)]);
        assert_eq!(stored(&c, [16]), [0xff]);
        writes(&mut c, &[(register, on), (0x4011, 0)]);
        expect_ready_and_exit(&mut c);
        assert_eq!([c.read(0x4011), c.read(0x4012)], [0x12, 0xff]);

        command(&mut c, &[0xa0]);
        writes(&mut c, &[(0x2000, 16), (0x4011, 0)]);
        c.power_cycle();
        map_flash_windows(&mut c);
        writes(&mut c, &[(0x2000, 16), (0x4011, 0)]);
        assert_eq!(c.read(0x4011), 0x12);
    }
}

#[test]
fn save_import_is_atomic_and_resets_unsaved_flash_state() {
    let clock = BatteryClock::Emulated;
    let mut save = vec![0x34; SRAM_SIZE + FLASH_SIZE];
    save[SRAM_SIZE..].fill(0x56);
    let mut c = flash_cart();
    for portable in [true, false] {
        c.write(0x1000, 1);
        program_hidden(&mut c, 42);
        set_sector0_protection(&mut c, true);
        for len in [SRAM_SIZE, save.len() - 1, save.len() + 1] {
            assert!(c.import_sav(&vec![0; len], clock).is_err());
        }
        assert_eq!(read_hidden(&mut c), 42);

        if portable {
            c.import_sav(&save, clock).unwrap();
        } else {
            let image = c.export_battery(UNIX_EPOCH).unwrap();
            c.import_battery(&image, clock).unwrap();
        }
        assert_eq!(c.export_sav(UNIX_EPOCH).unwrap(), save);
        assert_eq!(read_hidden(&mut c), 0xff);
        command(&mut c, &[0xa0]);
        assert_eq!(c.read(0x4000), READY); // Not PROTECTED.
        writes(&mut c, &[(0x4000, RESET), (0x4000, RESET)]);
    }

    // A file with just SRAM loads like any other short save.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.gb");
    fs::write(&path, c.rom()).unwrap();
    fs::write(path.with_extension("sav"), &save[..SRAM_SIZE]).unwrap();
    let loaded = Cartridge::from_file(&path).unwrap();
    assert_eq!(loaded.ram(), &save[..SRAM_SIZE]);
    assert!(loaded.flash().iter().all(|&b| b == 0xff));
}

#[test]
fn save_state_keeps_mappings_page_buffer_and_nonvolatile_flash_state() {
    let mut c = flash_cart();
    c.write(0x1000, 1);
    program_hidden(&mut c, 42);
    set_sector0_protection(&mut c, true);
    command(&mut c, &[0xa0]);
    writes(&mut c, &[(0x2000, 16), (0x4011, 0x34), (0x3800, 0)]);
    let mut gb = GameBoy::default();
    gb.load_cart(c);
    let state = gb.save_state_at(UNIX_EPOCH).unwrap();
    gb.load_cart(cart());
    gb.load_state(&state).unwrap();

    // Flash is no SRAM region, and neither flash nor non-ROM addresses map ROM.
    let view = gb.inspect();
    assert_eq!(view.mapper().unwrap().ram_bytes, SRAM_SIZE);
    assert!(view.region(Region::CartridgeRam(4)).is_none());
    assert_eq!(view.rom_mapping(0x4000), None);
    assert_eq!(view.rom_mapping(0x6000), Some(BankMatch::Rom(1)));
    for addr in [0x8000, 0xc000, 0xffff] {
        assert_eq!(view.rom_mapping(addr), None);
    }
    assert!(gb.edit().write(0x4011, 0).is_err());

    let c = gb.mmu.cart.as_mut().unwrap();
    assert_eq!(c.read(0x4000), PROTECTED);
    writes(c, &[(0x4011, 0), (0x4000, RESET), (0x3800, 8)]);
    assert_eq!(c.read(0x4011), 0x34);
    assert_eq!(read_hidden(c), 42);
}

#[test]
fn sector_0_protection_needs_write_enable() {
    let mut c = flash_cart();
    command(&mut c, &[0x60, 0x20]);
    c.write(0x1000, 1);
    command(&mut c, &[0xa0]);
    assert_eq!(c.read(0x4000), READY); // Not PROTECTED.
}

/// LD A,value and LD (addr),A for each write.
fn guest_writes(list: &[(u16, u8)]) -> Vec<u8> {
    let store = |&(addr, value): &(u16, u8)| [0x3e, value, 0xea, addr as u8, (addr >> 8) as u8];
    list.iter().flat_map(store).collect()
}

#[test]
fn guest_code_programs_flash_and_runs_it() {
    let mut code = guest_writes(&[(0x0c00, 1), (0x2800, 8), (0x3800, 8)]);
    code.extend(guest_writes(&[(0x2000, 2), (0x3000, 1)]));
    code.extend(guest_writes(&[(0x5555, 0xaa), (0x6aaa, 0x55)]));
    // Program INC A and HALT at flash $20000. LD A,($4000), then JP $4000.
    code.extend(guest_writes(&[(0x5555, 0xa0), (0x2000, 16)]));
    code.extend(guest_writes(&[(0x4000, 0x3c), (0x4001, 0x76)]));
    code.extend(guest_writes(&[(0x4001, 0), (0x4000, RESET)]));
    code.extend([0xfa, 0x00, 0x40, 0xc3, 0x00, 0x40]);
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x20;
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x50, 0x01]); // JP $0150.
    rom[0x150..][..code.len()].copy_from_slice(&code);
    let mut gb = GameBoy::default();
    gb.load_cart(Cartridge::try_from_bytes(rom).unwrap());
    for _ in 0..40 {
        gb.step();
    }
    let cpu = gb.inspect().cpu();
    assert_eq!((cpu.a, cpu.pc, cpu.halted), (0x3d, 0x4002, true));
}
