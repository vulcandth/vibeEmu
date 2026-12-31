use super::make_tpp1_rom;
use crate::{Cartridge, GameBoy, Model};

fn machine(kind: u8, code: &[u8]) -> GameBoy {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = kind;
    rom[0x100..0x100 + code.len()].copy_from_slice(code);
    let cart = Cartridge::try_from_bytes(rom).unwrap();
    GameBoy::with_cartridge(Model::default(), cart, None).unwrap()
}

#[test]
fn mbc5_bit_three_only_drives_the_motor_on_rumble_boards() {
    for kind in 0x19..=0x1e {
        let mut rom = vec![0; 0x8000];
        rom[0x147] = kind;
        // Give both variants 16 physical banks so mirroring cannot hide a bug.
        let mut cart = Cartridge::from_bytes_with_ram(rom, 16 * 0x2000);
        let rumble = kind >= 0x1c;
        assert_eq!(cart.has_rumble(), rumble);
        cart.write(0, 0x0a);
        cart.write(0x4000, 7);
        cart.write(0xa000, 0x12);
        cart.write(0x5fff, 0xff);
        assert_eq!(cart.current_ram_bank(), if rumble { 7 } else { 15 });
        cart.write(0xa000, 0x34);
        cart.write(0x4000, 7);
        assert_eq!(cart.read(0xa000), if rumble { 0x34 } else { 0x12 });
        cart.write(0x4000, 8);
        assert_eq!(cart.current_ram_bank(), if rumble { 0 } else { 8 });
        let mut gb = GameBoy::with_cartridge(Model::default(), cart, None).unwrap();
        gb.run_for_dots(16);
        assert_eq!(gb.take_rumble(), if rumble { u16::MAX } else { 0 });
    }
}

#[test]
fn duty_cycle_includes_pulses_that_finish_between_samples_without_ram() {
    // Two writes 24 dots apart, followed by a 12-dot loop. The motor is
    // off at both ends of the 96-dot interval. SRAM is never enabled.
    let mut gb = machine(
        0x1c,
        &[0x3e, 8, 0xea, 0, 0x40, 0x3e, 0, 0xea, 0, 0x40, 0x18, 0xfe],
    );
    gb.run_for_dots(96);
    assert_eq!(gb.take_rumble(), 16384);
    gb.run_for_dots(96);
    assert_eq!(gb.take_rumble(), 0);
    assert_eq!(GameBoy::new(Model::default()).take_rumble(), 0);
    let mut sensor = machine(0x22, &[0x3e, 0x40, 0xea, 0, 0x40, 0x18, 0xfe]);
    sensor.run_for_dots(96);
    assert!(!sensor.cartridge().unwrap().has_rumble());
    assert_eq!(sensor.take_rumble(), 0);
}

#[test]
fn states_keep_the_latch_but_never_replay_pending_feedback() {
    let mut gb = machine(0x1e, &[0x18, 0xfe]);
    gb.mmu.cart.as_mut().unwrap().write(0x4000, 8);
    gb.run_for_dots(120);
    let state = gb.save_state_at(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(gb.take_rumble(), u16::MAX);
    assert_eq!(state, gb.save_state_at(std::time::UNIX_EPOCH).unwrap());
    assert_eq!(gb.take_rumble(), 0);
    gb.run_for_dots(120);
    gb.restart_game();
    assert_eq!(gb.take_rumble(), 0);
    gb.run_for_dots(120);
    assert_eq!(gb.take_rumble(), 0);
    gb.load_state(&state).unwrap();
    assert_eq!(gb.take_rumble(), 0);
    gb.run_for_dots(120);
    assert_eq!(gb.take_rumble(), u16::MAX);
    gb.run_for_dots(120);
    gb.reset(); // warm reset preserves mapper pins
    assert_eq!(gb.take_rumble(), 0);
    gb.run_for_dots(120);
    assert_eq!(gb.take_rumble(), u16::MAX);
}

#[test]
fn tpp1_maps_single_and_variable_speed_motors_to_full_scale() {
    for (features, levels) in [
        (0, [0, 0, 0, 0]),
        (1, [0, 65535, 65535, 65535]),
        (3, [0, 21845, 43690, 65535]),
        (7, [0, 21845, 43690, 65535]),
    ] {
        let cart = Cartridge::from_bytes(make_tpp1_rom(0, features));
        assert_eq!(cart.has_rumble(), features != 0);
        let mut gb = GameBoy::with_cartridge(Model::default(), cart, None).unwrap();
        for cmd in [0x21u8, 0x22, 0x23, 0x20] {
            gb.mmu.cart.as_mut().unwrap().write(3, cmd);
            gb.run_for_dots(32);
            assert_eq!(gb.take_rumble(), levels[usize::from(cmd & 3)]);
        }
    }
}
