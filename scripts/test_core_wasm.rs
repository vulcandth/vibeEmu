//! Built by test_core_wasm.sh without the native test harness or dev dependencies.
use std::time::{Duration, UNIX_EPOCH};
use vibe_emu_core::{
    Cartridge, GameBoy, Model, cartridge::BatteryClock, gameboy::RunStop, hardware::CgbRevision,
    save_state,
};

fn main() {
    for mapper in [0x00, 0x10, 0xbc] {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR to itself
        rom[0x143] = 0x80;
        rom[0x147] = mapper;
        if mapper == 0xbc {
            // TPP1 with battery and clock.
            rom[0x149..0x14b].copy_from_slice(&[0xc1, 0x65]);
            rom[0x150..0x154].copy_from_slice(&[1, 0, 1, 0x0c]);
        }
        let cart = Cartridge::try_from_bytes(rom).unwrap();
        assert_eq!(cart.has_rtc(), mapper != 0);
        let mut gb = GameBoy::with_cartridge(Model::Cgb(CgbRevision::RevE), cart, None).unwrap();
        let now = UNIX_EPOCH + Duration::from_secs(123);
        assert_eq!(gb.run_until_frame(140_448).stop, RunStop::Frame);
        if mapper != 0 {
            let battery = gb.export_sav(now).unwrap();
            gb.import_sav(
                &battery,
                BatteryClock::CatchUpTo(now + Duration::from_secs(3)),
            )
            .unwrap();
            if mapper == 0x10 {
                // The live MBC3 clock advances while the latch stays at zero.
                let updated = gb.export_sav(now).unwrap();
                assert_eq!((updated[0], updated[20]), (3, 0));
            }
        }
        let default_save = gb.save_state().unwrap();
        assert_eq!(save_state::metadata(&default_save).unwrap().created_unix, 0);
        let saved = gb.save_state_at(now).unwrap();
        assert_eq!(save_state::metadata(&saved).unwrap().created_unix, 123);
        assert_eq!(gb.run_until_frame(140_448).stop, RunStop::Frame);
        gb.load_state(&saved).unwrap();
        assert_eq!(gb.save_state_at(now).unwrap(), saved);
    }
}
