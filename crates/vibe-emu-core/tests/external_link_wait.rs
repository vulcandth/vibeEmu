//! External-clock waits have no autonomous serial edge. Compare their bounded
//! execution against individual instructions with the same host-supplied edges.
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model, serial::LinkPort};

struct Reply;
impl LinkPort for Reply {
    fn transfer(&mut self, _: u8) -> u8 {
        0x3c
    }
}
fn machine(model: Model, double: bool, program: &[u8]) -> Box<GameBoy> {
    let mut rom = vec![0; 32768];
    rom[0x143] = if model.is_cgb() { 0x80 } else { 0 };
    rom[0x200..0x200 + program.len()].copy_from_slice(program);
    for vector in [0x40, 0x48, 0x50, 0x58, 0x60] {
        rom[vector] = 0xd9;
    }
    let mut gb = Box::new(GameBoy::new(model));
    gb.load_cart(Cartridge::from_bytes(rom));
    gb.cpu.pc = 0x200;
    gb.cpu.sp = 0xdffe;
    gb.cpu.double_speed = double;
    gb.mmu.key1 = if double { 0x80 } else { 0 };
    gb.mmu.serial.connect(Box::new(Reply));
    gb.mmu.serial.write(0xff01, 0xa5);
    gb.mmu.serial.write(0xff02, 0x80);
    gb.mmu.if_reg = 0;
    gb.mmu.ie_reg = 0x0d;
    gb.cpu.ime = true;
    gb.mmu.write_byte(0xff07, 5);
    gb
}
fn compare(actual: &mut GameBoy, expected: &mut GameBoy) {
    while expected.cpu.cycles < actual.cpu.cycles {
        expected.cpu.step(&mut expected.mmu);
    }
    assert_eq!(actual.cpu.cycles, expected.cpu.cycles);
    assert_eq!(
        actual.capture_boot_handoff_snapshot(),
        expected.capture_boot_handoff_snapshot()
    );
    assert_eq!(
        serde_json::to_value(&actual.mmu.serial).unwrap(),
        serde_json::to_value(&expected.mmu.serial).unwrap()
    );
    assert_eq!(actual.mmu.ppu.framebuffer(), expected.mmu.ppu.framebuffer());
    actual.mmu.ppu.clear_frame_flag();
    expected.mmu.ppu.clear_frame_flag();
}
#[test]
fn external_wait_preserves_interrupts_edges_and_every_audio_sample() {
    for model in [
        Model::default(),
        Model::Mgb,
        Model::from_cgb_flag(true),
        Model::Agb,
    ] {
        for double in [false, true] {
            if double && !model.is_cgb() {
                continue;
            }
            for halted in [false, true] {
                let program = if halted {
                    &[0x76, 0x18, 0xfd][..]
                } else {
                    &[0x04, 0x18, 0xfd][..]
                };
                let (mut a, mut b) = (
                    machine(model, double, program),
                    machine(model, double, program),
                );
                let (audio_a, audio_b) = (
                    a.mmu.apu.enable_output(48000),
                    b.mmu.apu.enable_output(48000),
                );
                let mut batched = false;
                for i in 0..600 {
                    let before = a.cpu.cycles;
                    a.cpu
                        .run_for_dots_external_wait(&mut a.mmu, [1, 7, 31, 256, 4096][i % 5]);
                    batched |= a.cpu.cycles - before > 128;
                    compare(&mut a, &mut b);
                    loop {
                        let sample = audio_a.pop_stereo();
                        assert_eq!(sample, audio_b.pop_stereo());
                        if sample.is_none() {
                            break;
                        }
                    }
                    if i % 17 == 0 {
                        for gb in [&mut a, &mut b] {
                            gb.mmu.serial.external_clock_pulse(1, &mut gb.mmu.if_reg);
                            if !gb.mmu.serial.transfer_active() {
                                assert_eq!(gb.mmu.serial.read(0xff01), 0x3c);
                                assert_ne!(gb.mmu.if_reg & 8, 0);
                                gb.mmu.serial.write(0xff01, 0xa5);
                                gb.mmu.serial.write(0xff02, 0x80);
                            }
                        }
                    }
                    if i == 299 {
                        // Restart halfway through a byte; preserve DIV and IRQs.
                        for gb in [&mut a, &mut b] {
                            gb.mmu.serial.write(0xff02, 0x80);
                            gb.mmu.write_byte(0xff46, 0xc0);
                        }
                    }
                }
                assert!(batched);
            }
        }
    }
}
#[test]
fn external_wait_stops_at_sb_writes_restarts_cancels_and_internal_clock_switches() {
    for sc in [0, 0x80, 0x81, 0x83] {
        let mut program = vec![0; 32];
        program.extend([0x3e, 0x5a, 0xe0, 1, 0x3e, sc, 0xe0, 2, 0x18, 0xfe]);
        let (mut a, mut b) = (
            machine(Model::from_cgb_flag(true), true, &program),
            machine(Model::from_cgb_flag(true), true, &program),
        );
        a.mmu.ie_reg = 0;
        b.mmu.ie_reg = 0;
        a.cpu.run_for_dots_external_wait(&mut a.mmu, 4096);
        assert_eq!(a.cpu.pc, 0x224); // ends on SB write
        compare(&mut a, &mut b);
        a.cpu.run_for_dots_external_wait(&mut a.mmu, 4096);
        assert_eq!(a.cpu.pc, 0x228); // ends on SC write, including same-value restart
        compare(&mut a, &mut b);
        for _ in 0..40 {
            a.cpu.run_for_dots_observed(&mut a.mmu, 64);
            compare(&mut a, &mut b);
        }
    }
}
#[test]
fn disconnected_external_wait_still_batches_without_inventing_clock_edges() {
    let mut a = machine(Model::from_cgb_flag(true), true, &[0x76, 0x18, 0xfd]);
    drop(a.mmu.serial.take_port());
    a.mmu.ie_reg = 0;
    let before = a.cpu.cycles;
    a.cpu.run_for_dots(&mut a.mmu, 4096);
    assert!(a.cpu.cycles - before >= 4096);
    assert_eq!(a.mmu.serial.read(0xff01), 0xa5);
    assert_eq!(a.mmu.serial.read(0xff02), 0xfc);
    assert_eq!(a.mmu.if_reg & 8, 0);
}
