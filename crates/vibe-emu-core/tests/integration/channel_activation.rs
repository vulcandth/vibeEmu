use vibe_emu_core::{apu::Apu, hardware::Model};

fn clock_machine_cycles(apu: &mut Apu, div: &mut u16, cycles: u16) {
    for _ in 0..cycles {
        apu.run_cpu_tick_steps(4, *div, 4, *div, 4, false);
        *div = div.wrapping_add(4);
    }
}

#[test]
fn channel1_triggers_when_dac_on() {
    let mut apu = Apu::new(Model::default());
    apu.write_reg(0xFF26, 0x80); // enable APU
    apu.write_reg(0xFF12, 0xF0); // DAC on
    apu.write_reg(0xFF14, 0x80); // trigger channel 1
    assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x01);
}

#[test]
fn channel1_trigger_ignored_when_dac_off() {
    let mut apu = Apu::new(Model::default());
    apu.write_reg(0xFF26, 0x80); // enable APU
    apu.write_reg(0xFF12, 0x00); // DAC off
    apu.write_reg(0xFF14, 0x80); // attempt trigger
    assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x00);
}

#[test]
fn channel1_disabled_by_length_timer() {
    const FRAME_SEQUENCER_PERIOD: u16 = 8192 / 4; // normal-speed M-cycles
    let mut apu = Apu::new(Model::default());
    apu.write_reg(0xFF26, 0x80);
    apu.write_reg(0xFF11, 0x3F); // length = 1
    apu.write_reg(0xFF12, 0xF0); // DAC on
    apu.write_reg(0xFF14, 0x80); // trigger, length disabled
    assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x01);
    let mut div = 0u16;
    // Keep length disabled across a length clock, then enable it before step 2.
    clock_machine_cycles(&mut apu, &mut div, 2 * FRAME_SEQUENCER_PERIOD);
    apu.write_reg(0xFF14, 0x40);
    clock_machine_cycles(&mut apu, &mut div, FRAME_SEQUENCER_PERIOD - 1);
    assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x01);
    clock_machine_cycles(&mut apu, &mut div, 1);
    assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x00);
}

#[test]
fn sweep_overflow_disables_channel1() {
    // $555 + ($555 >> 1) = $7FF, the largest period that fits.
    // Increasing the starting period by one overflows the 11-bit sweep adder.
    for (period, expected_status) in [(0x555u16, 1), (0x556, 0)] {
        let mut apu = Apu::new(Model::default());
        apu.write_reg(0xFF26, 0x80);
        apu.write_reg(0xFF10, 0x01); // pace zero, shift one, addition
        apu.write_reg(0xFF12, 0xF0);
        apu.write_reg(0xFF13, period as u8);
        apu.write_reg(0xFF14, 0x80 | (period >> 8) as u8);

        // Blargg's 04-sweep reads NR52 after a CALL (6 M-cycles) and LDH (3).
        let mut div = 0;
        clock_machine_cycles(&mut apu, &mut div, 9);
        assert_eq!(
            apu.read_reg(0xFF26) & 1,
            expected_status,
            "period {period:#x}"
        );
    }
}
