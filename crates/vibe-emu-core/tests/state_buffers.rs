//! Save-state buffers remain usable without filesystem-backed slot storage.
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

fn machine(model: Model) -> GameBoy {
    let mut rom = vec![0; 0x8000];
    rom[0x143] = if model.is_cgb() { 0x80 } else { 0 };
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x50, 0x01]);
    rom[0x150..0x159].copy_from_slice(&[0x3c, 0xea, 0x00, 0xc0, 0x00, 0xc3, 0x50, 0x01, 0]);
    let mut gb = GameBoy::new(model);
    gb.load_cart(Cartridge::from_bytes(rom));
    for (address, value) in [
        (0xff26, 0x80),
        (0xff24, 0x77),
        (0xff25, 0x11),
        (0xff12, 0xf3),
        (0xff13, 0xa5),
        (0xff14, 0x87),
        (0xff07, 5),
    ] {
        gb.mmu.write_byte(address, value);
    }
    gb
}

#[test]
fn buffers_restore_hardware_and_audio_without_a_state_store() {
    for model in [Model::default(), Model::Mgb, Model::Cgb(Default::default())] {
        let mut reference = machine(model);
        let expected_audio = reference.mmu.apu.enable_output(48_000);
        for _ in 0..37 {
            reference.cpu.step(&mut reference.mmu);
        }
        reference.mmu.write_byte(0xff46, 0xc0);
        reference.cpu.step(&mut reference.mmu);
        while expected_audio.pop_stereo().is_some() {}
        let checkpoint = reference.save_state().unwrap();
        let mut restored = machine(model);
        let audio = restored.mmu.apu.enable_output(48_000);
        restored.load_state(&checkpoint).unwrap();
        for iteration in 0..128 {
            let budget = [1, 17, 256, 1024][iteration % 4];
            reference.cpu.run_for_dots(&mut reference.mmu, budget);
            restored.cpu.run_for_dots(&mut restored.mmu, budget);
            assert_eq!(reference.cpu.debug_state(), restored.cpu.debug_state());
            assert_eq!(reference.mmu.if_reg, restored.mmu.if_reg);
            assert_eq!(reference.mmu.dot_div, restored.mmu.dot_div);
            assert_eq!(reference.mmu.wram, restored.mmu.wram);
            assert_eq!(reference.mmu.ppu.oam, restored.mmu.ppu.oam);
            assert_eq!(
                reference.mmu.ppu.framebuffer(),
                restored.mmu.ppu.framebuffer()
            );
            assert_eq!(
                format!("{:?}", reference.mmu.timer),
                format!("{:?}", restored.mmu.timer)
            );
            loop {
                let expected = expected_audio.pop_stereo();
                assert_eq!(audio.pop_stereo(), expected);
                if expected.is_none() {
                    break;
                }
            }
            reference.mmu.ppu.clear_frame_flag();
            restored.mmu.ppu.clear_frame_flag();
        }
        // Save envelopes contain the current wall-clock second (and its
        // checksum). Compare every machine field without depending on both
        // captures happening within the same second.
        let before = serde_json::to_value(&restored).unwrap();
        assert!(
            restored
                .load_state(&checkpoint[..checkpoint.len() / 2])
                .is_err()
        );
        assert_eq!(serde_json::to_value(&restored).unwrap(), before);
    }
}

#[test]
fn states_preserve_the_extra_envelope_trigger_tick() {
    for model in [
        Model::default(),
        Model::Mgb,
        Model::Cgb(Default::default()),
        Model::Agb,
    ] {
        let mut gb = machine(model);
        let audio = gb.mmu.apu.enable_output(48_000);
        while gb.mmu.apu.sequencer_step() != 6 {
            gb.cpu.step(&mut gb.mmu);
            assert!(gb.cpu.cycles < 100_000);
        }
        // Period zero reloads as eight, plus one when triggered immediately
        // before the envelope sequencer step. Nine is a valid live timer.
        for (envelope, trigger) in [(0xff12, 0xff14), (0xff17, 0xff19), (0xff21, 0xff23)] {
            gb.mmu.apu.write_reg(envelope, 0xf0);
            gb.mmu.apu.write_reg(trigger, 0x80);
        }
        assert_eq!(gb.mmu.apu.ch1_envelope_timer(), 9);
        assert_eq!(gb.mmu.apu.ch2_envelope_timer(), 9);
        assert_eq!(gb.mmu.apu.ch4_envelope_timer(), 9);
        while audio.pop_stereo().is_some() {}
        let state = gb.save_state().unwrap();
        let mut restored = machine(model);
        let restored_audio = restored.mmu.apu.enable_output(48_000);
        restored.load_state(&state).unwrap();
        for _ in 0..2000 {
            gb.cpu.step(&mut gb.mmu);
            restored.cpu.step(&mut restored.mmu);
            assert_eq!(
                gb.capture_boot_handoff_snapshot(),
                restored.capture_boot_handoff_snapshot()
            );
            loop {
                let sample = audio.pop_stereo();
                assert_eq!(sample, restored_audio.pop_stereo());
                if sample.is_none() {
                    break;
                }
            }
        }
    }
}
