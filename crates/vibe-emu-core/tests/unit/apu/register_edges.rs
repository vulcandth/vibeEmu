//! Register writes that land on a clock edge or restart a playing channel.
use super::*;

fn powered(model: Model) -> Apu {
    let mut apu = Apu::new(model);
    apu.write_reg(0xff26, 0);
    apu.write_reg(0xff26, 0x80);
    apu
}

#[test]
fn suppressed_pulse_retrigger_uses_the_frequency_before_the_write() {
    // Cross-checked with SameBoy 1.0.2 on both pulse channels. At LF phase
    // one, a change to $7ff during startup takes five ticks on D/E. A
    // retrigger already at $7ff takes three.
    for (model, changed) in [
        (Model::Cgb(CgbRevision::RevC), 3),
        (Model::Cgb(CgbRevision::RevD), 5),
        (Model::Cgb(CgbRevision::RevE), 5),
        (Model::Agb, 3),
    ] {
        for nrx4 in [0xff14, 0xff19] {
            for (old, expected) in [(6, changed), (7, 3)] {
                let mut apu = powered(model);
                apu.lf_div = 1;
                apu.write_reg(nrx4 - 2, 0x81);
                apu.write_reg(nrx4 - 1, 0xff);
                apu.write_reg(nrx4, 0x80 | old);
                apu.write_reg(nrx4, 0x87);
                let ch = if nrx4 == 0xff14 {
                    &mut apu.ch1
                } else {
                    &mut apu.ch2
                };
                assert_eq!(ch.sample_countdown, expected, "{model:?} {nrx4:#x} {old}");
                ch.clock_2mhz(expected);
                assert!(ch.sample_surpressed);
                ch.clock_2mhz(1);
                assert!(!ch.sample_surpressed);
            }
        }
    }
}

#[test]
fn nr43_counter_lines_are_sampled_together_on_each_revision() {
    // Each input line can raise other lines during an NR43 change. Form
    // the union independently so a newly raised line can't feed back.
    use CgbRevision::*;
    for model in [
        Model::default(),
        Model::Cgb(Rev0),
        Model::Cgb(RevA),
        Model::Cgb(RevB),
        Model::Cgb(RevC),
        Model::Cgb(RevD),
        Model::Cgb(RevE),
        Model::Agb,
    ] {
        for narrow in [false, true] {
            let mut apu = powered(model);
            apu.write_reg(0xff22, if narrow { 8 } else { 0 });
            let (six, seven) = if narrow { (0xff, 0) } else { (0, 0xff) };
            let lines = match model {
                Model::Cgb(RevD) => [0, 0, 0, 0, 0, 0, six, seven, 1, 2, 4, 8, 16, 0],
                Model::Cgb(RevE) | Model::Agb => [0, 0, 0, 0, 0, 0, six, seven, 0, 0, 0, 0, 16, 0],
                _ => {
                    let eleven = if narrow || model == Model::Cgb(RevB) {
                        0x408
                    } else {
                        8
                    };
                    [0, 0, 0, 0xe, 0, 0, 0, 0xff, 1, 2, 4, eleven, 16, 32]
                }
            };
            for raw in 0..=0x3fff_u16 {
                apu.ch4.counter = i32::from(raw);
                let mut expected = raw;
                for (bit, raised) in lines.iter().enumerate() {
                    if raw & (1 << bit) != 0 {
                        expected |= raised;
                    }
                }
                assert_eq!(
                    apu.effective_noise_counter(),
                    expected,
                    "{model:?} narrow {narrow} counter {raw:#x}"
                );
            }
        }
    }
}

#[test]
fn noise_trigger_alignment_depends_on_revision_shift_and_cpu_speed() {
    for (rev, fast, polynomial, expected) in [
        (CgbRevision::RevC, false, 0, 3),
        (CgbRevision::RevC, true, 0, 6),
        (CgbRevision::RevC, true, 0x10, 7),
        (CgbRevision::RevC, true, 1, 7),
        (CgbRevision::RevD, true, 0, 7),
        (CgbRevision::RevE, false, 1, 8),
    ] {
        let mut apu = powered(Model::Cgb(rev));
        apu.double_speed = fast;
        apu.lf_div = 0;
        apu.ch4.alignment = 0;
        apu.write_reg(0xff21, 0xf0);
        apu.write_reg(0xff22, polynomial);
        apu.write_reg(0xff23, 0x80);
        assert_eq!(
            apu.ch4.counter_countdown, expected,
            "{rev:?} {fast} {polynomial:#x}"
        );
    }
}

#[test]
fn noise_retrigger_latches_the_old_bit_at_the_new_volume() {
    for model in [
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
        Model::Agb,
    ] {
        for (shifts, sample) in [(14, 0), (15, 10)] {
            let mut apu = powered(model);
            apu.write_reg(0xff21, 0x71);
            apu.write_reg(0xff23, 0x80);
            // After fifteen shifts the first feedback bit reaches bit 0.
            for _ in 0..shifts {
                apu.ch4.advance_lfsr();
            }
            apu.ch4.sample_suppressed = false;
            apu.write_reg(0xff21, 0xa1);
            apu.write_reg(0xff23, 0x80);
            assert_eq!(apu.ch4.lfsr, 0);
            assert!(!apu.ch4.current_lfsr_sample);
            assert_eq!(apu.ch4.current_sample(), sample, "{model:?} {shifts}");
            apu.tick_output_pipelines(2);
            assert_eq!(apu.ch4.current_sample(), sample);
            apu.tick_output_pipelines(1);
            assert_eq!(apu.ch4.current_sample(), 0);
        }
    }
}
