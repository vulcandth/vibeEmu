use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model, serial::LinkPort};

struct Port;
impl LinkPort for Port {
    fn transfer(&mut self, _: u8) -> u8 {
        0xa5
    }
    fn allows_idle_batching(&self) -> bool {
        true
    }
    fn save_state_stub(&self) -> Option<bool> {
        Some(false)
    }
}

#[test]
fn idle_link_batches_stop_at_start_and_preserve_every_transfer_instruction() {
    for (model, fast, double) in [
        (Model::default(), false, false),
        (Model::Mgb, false, false),
        (Model::from_cgb_flag(true), false, true),
        (Model::from_cgb_flag(true), true, false),
        (Model::from_cgb_flag(true), true, true),
    ] {
        let make = || {
            let mut rom = vec![0; 32768];
            rom[0x143] = 0x80;
            rom[0x218..0x220].copy_from_slice(&[
                0x3e,
                0x55,
                0xe0,
                1,
                0x3e,
                if fast { 0x83 } else { 0x81 },
                0xe0,
                2,
            ]);
            rom[0x220..0x223].copy_from_slice(&[0xc3, 0x20, 2]);
            let mut gb = Box::new(GameBoy::new(model));
            gb.load_cart(Cartridge::from_bytes(rom));
            gb.cpu.pc = 0x150;
            gb.cpu.double_speed = double;
            gb.mmu.key1 = if double { 0x80 } else { 0 };
            gb.mmu.serial.connect(Box::new(Port));
            gb
        };
        let (mut actual, mut reference) = (make(), make());
        let (audio, reference_audio) = (
            actual.mmu.apu.enable_output(48000),
            reference.mmu.apu.enable_output(48000),
        );
        let first = actual.cpu.run_for_dots_observed(&mut actual.mmu, 4096);
        assert!(actual.cpu.cycles > 100);
        assert_eq!(actual.cpu.pc, 0x220);
        assert_eq!(first, if double { 6 } else { 12 });
        for _ in 0..1500 {
            let mut last = 0;
            while reference.cpu.cycles < actual.cpu.cycles {
                let before = reference.cpu.cycles;
                reference.cpu.step(&mut reference.mmu);
                last = (reference.cpu.cycles - before) as u16;
            }
            assert_eq!(
                actual.capture_boot_handoff_snapshot(),
                reference.capture_boot_handoff_snapshot()
            );
            loop {
                let a = audio.pop_stereo();
                assert_eq!(a, reference_audio.pop_stereo());
                if a.is_none() {
                    break;
                }
            }
            actual.mmu.ppu.clear_frame_flag();
            reference.mmu.ppu.clear_frame_flag();
            let active = actual.mmu.serial.transfer_active();
            let before = actual.cpu.cycles;
            let observed = actual.cpu.run_for_dots_observed(&mut actual.mmu, 4096);
            if active {
                assert_eq!(u64::from(observed), actual.cpu.cycles - before);
            }
            assert!(last > 0);
        }
        assert_eq!(actual.mmu.serial.read(0xff01), 0xa5);
    }
}
