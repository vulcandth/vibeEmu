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
