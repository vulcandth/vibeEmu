//! The debugger should flag suspicious inputs before the mapper masks them,
//! while allowing ordinary bank changes and documented peripheral controls.
use super::{Cartridge, make_tpp1_rom, mapping_test_cart};

fn check(cart: &Cartridge, address: u16, allowed: &[u8], unusual: &[u8]) {
    for (values, expected) in [(allowed, false), (unusual, true)] {
        for &value in values {
            assert_eq!(
                cart.unusual_mapper_write(address, value),
                expected,
                "{:?} write ${value:02x} to ${address:04x}",
                cart.mbc
            );
        }
    }
}

fn with_header(kind: u8, ram: u8) -> Cartridge {
    let mut rom = vec![0; 4 * 0x4000];
    rom[0x147..=0x149].copy_from_slice(&[kind, 1, ram]);
    Cartridge::from_bytes(rom)
}

#[test]
fn unbanked_images_allow_the_common_bank_one_startup_write() {
    let plain = with_header(0, 0);
    check(&plain, 0x2000, &[1], &[0, 2]);
    check(&plain, 0x2001, &[], &[1]);
    // No diagnostic should claim to understand an unknown controller.
    let unknown = mapping_test_cart(8, 1);
    check(&unknown, 0x6000, &[0xff], &[]);
    for cart in [plain, unknown] {
        assert!(!cart.external_window_locked(false));
        assert!(!cart.external_window_locked(true));
    }
}

#[test]
fn mbc1_upper_register_can_select_rom_groups_or_ram_banks() {
    let mut standard = mapping_test_cart(1, 64 * 0x4000);
    check(&standard, 0x2000, &[1, 31], &[32]);
    check(&standard, 0x4000, &[0, 1], &[2]);
    check(&standard, 0x7fff, &[0, 1], &[2]);
    standard.ram.resize(4 * 0x2000, 0);
    check(&standard, 0x4000, &[2, 3], &[4]);
    let multi = mapping_test_cart(2, 64 * 0x4000);
    check(&multi, 0x3fff, &[15], &[16]);
    check(&multi, 0x5fff, &[3], &[4]);
}

#[test]
fn mbc2_diagnostics_follow_address_bit_eight_across_both_windows() {
    let mut cart = with_header(5, 0);
    for base in [0x0000, 0x2000] {
        check(&cart, base, &[0, 0x0a], &[1, 0x1a]);
        check(&cart, base | 0x100, &[1, 3], &[4, 0x0a]);
    }
    check(&cart, 0x4000, &[], &[0, 0x0a]);
    assert!(cart.external_window_locked(false));
    cart.write(0x2000, 0x0a);
    assert!(!cart.external_window_locked(true));
}

#[test]
fn mbc3_and_mbc30_distinguish_extra_ram_and_timer_registers() {
    for (ram, last) in [(3, 3), (5, 7)] {
        let clock = with_header(0x10, ram);
        let plain = with_header(0x13, ram);
        check(&clock, 0, &[0, 0x0a], &[1]);
        check(&clock, 0x2000, &[3], &[4]);
        check(&clock, 0x4000, &[last, 8, 12], &[13]);
        check(&plain, 0x4000, &[last], &[last + 1, 8, 12]);
        check(&clock, 0x6000, &[0, 1], &[2]);
        check(&plain, 0x6000, &[], &[0, 1]);
    }
}

#[test]
fn mbc5_high_rom_bit_and_rumble_use_separate_registers() {
    let mut cart = with_header(0x1b, 3);
    check(&cart, 0x1fff, &[0, 10], &[0x1a]);
    check(&cart, 0x2fff, &[0, 3], &[4]);
    check(&cart, 0x3000, &[0], &[1, 2]);
    check(&cart, 0x4000, &[3], &[4, 8]);
    check(&cart, 0x6000, &[], &[0, 1]);
    cart.rom.resize(512 * 0x4000, 0);
    check(&cart, 0x3000, &[1], &[2]);
    let rumble = with_header(0x1e, 3);
    check(&rumble, 0x4000, &[0, 3, 8, 11], &[4, 12, 16]);
}

#[test]
fn tpp1_reads_stay_available_in_read_only_sram_and_control_modes() {
    let mut cart = Cartridge::from_bytes(make_tpp1_rom(3, 0x0f));
    // MR0..MR3 repeat through $3fff. Only two ROM banks are present.
    check(&cart, 0x3ffc, &[0, 1], &[2]);
    check(&cart, 0x3ffd, &[0], &[1]);
    check(&cart, 0x3ffe, &[3], &[4]);
    check(
        &cart,
        0x3fff,
        &[0, 2, 3, 5, 0x11, 0x19, 0x23],
        &[1, 0x12, 0x24],
    );
    check(&cart, 0x4000, &[], &[0]);
    for mode in [3, 2, 5, 0] {
        cart.write(3, mode);
        assert!(!cart.external_window_locked(false));
        assert_eq!(cart.external_window_locked(true), mode == 2);
    }
}

#[test]
fn mbc6_commands_are_ordinary_only_in_enabled_flash_windows() {
    let mut cart = with_header(0x20, 3);
    check(&cart, 0x0400, &[7], &[8]);
    check(&cart, 0x3000, &[127], &[128]);
    check(&cart, 0x2800, &[0, 8], &[1, 9]);
    cart.write(0x2800, 8);
    check(&cart, 0x5555, &[], &[0xaa]);
    cart.write(0x0c00, 1);
    check(&cart, 0x5555, &[0xaa], &[]);
    check(&cart, 0x7555, &[], &[0xaa]);
}
