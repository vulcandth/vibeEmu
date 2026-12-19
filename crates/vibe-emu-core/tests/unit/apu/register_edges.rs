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
fn raw_audio_follows_the_queue_and_playback_speed() {
    let mut apu = Apu::default();
    apu.push_samples(1, 2);
    assert_eq!((apu.queued_frames(), apu.max_queue_capacity()), (0, 0));
    let consumer = apu.enable_output(48_000);
    assert_eq!(apu.max_queue_capacity(), 1920);
    apu.push_samples(-1, 2);
    apu.set_speed(2.0);
    apu.push_samples(3, 4);
    assert_eq!(apu.queued_frames(), 1);
    apu.disable_output();
    assert_eq!((apu.queued_frames(), apu.max_queue_capacity()), (0, 0));
    assert_eq!(consumer.pop_stereo(), Some((-1, 2)));
    assert_eq!(consumer.pop_stereo(), None);
}

#[test]
fn unmapped_addresses_do_not_alias_sound_registers() {
    let mut apu = powered(Model::Cgb(CgbRevision::RevE));
    apu.write_reg(0xff24, 0x45);
    let before = apu.regs;
    for addr in [0, 0xff0f, 0xff40, 0xffff] {
        apu.write_reg(addr, 0);
        assert_eq!(apu.regs, before);
        assert_eq!(apu.read_reg(addr), 0xff);
        assert_eq!(apu.read_pcm(addr), 0xff);
    }
}

#[test]
fn powered_off_dmg_only_accepts_the_length_bits_of_duty_writes() {
    let mut apu = powered(Model::default());
    apu.write_reg(0xff26, 0);
    for addr in [0xff11, 0xff16] {
        apu.write_reg(addr, 0xff);
        assert_eq!(apu.read_reg(addr), 0x3f);
    }
    assert_eq!((apu.ch1.length, apu.ch2.length), (1, 1));
    assert_eq!(apu.ch2_duty(), 0);
}

#[test]
fn restored_wave_delay_finishes_before_the_next_sample() {
    let mut wave = WaveChannel {
        delay: 2,
        enabled: true,
        dac_enabled: true,
        sample_countdown: -1,
        ..Default::default()
    };
    let ram = [0x5a; 16];
    wave.step(0, &ram);
    assert_eq!((wave.delay, wave.sample_countdown), (2, -1));
    wave.step(1, &ram);
    assert_eq!((wave.delay, wave.timer), (1, 0));
    assert!(wave.wave_ram_locked.get());
    wave.step(2, &ram);
    assert_eq!(
        (
            wave.delay,
            wave.current_sample_index,
            wave.wave_sample_buffer
        ),
        (0, 1, 0xa)
    );
}

#[test]
fn disabled_wave_commits_the_pending_byte_on_read_or_clock() {
    for clock in [false, true] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevE));
        apu.write_reg(0xff30, 0x35);
        apu.write_reg(0xff1a, 0x80);
        apu.write_reg(0xff1e, 0x80);
        apu.write_reg(0xff3f, 0xab);
        assert_eq!(apu.ch3.wave_ram_state, 1);
        assert_eq!(apu.wave_ram[0], 0x35);
        apu.write_reg(0xff1a, 0);
        if clock {
            apu.clock_wave_channel_2mhz(1);
            assert_eq!(apu.ch3.wave_ram_state, 0);
        }
        assert_eq!(apu.read_reg(0xff30), 0xab);
        assert_eq!(apu.ch3.current_sample_byte, 0xab);
        assert_eq!(apu.ch3.wave_ram_state, 0);
    }
}

#[test]
fn frequency_write_one_tick_before_wave_access_finishes_reloads_the_timer() {
    let mut apu = powered(Model::Cgb(CgbRevision::RevC));
    apu.write_reg(0xff1a, 0x80);
    apu.write_reg(0xff1e, 0x87);
    apu.read_reg(0xff30);
    apu.clock_wave_channel_2mhz(1);
    apu.advance_bugged_read(0);
    assert_eq!(apu.ch3.bugged_read_countdown, 1);
    apu.write_reg(0xff1d, 0xfd);
    assert_eq!(apu.ch3.sample_countdown, 2);
    apu.clock_wave_channel_2mhz(1);
    assert_eq!(apu.ch3.bugged_read_countdown, 0);
    assert!(!apu.ch3.sample_suppressed.get());
}

#[test]
fn dmg_wave_corruption_preserves_pending_cpu_writes() {
    for (index, expected) in [(3, [2, 1, 2, 3]), (11, [4, 5, 6, 7])] {
        let mut apu = powered(Model::default());
        for i in 0..16 {
            apu.write_reg(0xff30 + i, i as u8);
        }
        apu.write_reg(0xff1a, 0x80);
        apu.write_reg(0xff1e, 0x80);
        apu.ch3.current_sample_index = index;
        apu.ch3.sample_countdown = 0;
        apu.ch3.wave_shadow[0] = 0xa5;
        apu.ch3.wave_ram_state = 1;
        apu.trigger_wave(true, false, false);
        assert_eq!(apu.wave_ram[..4], expected);
        assert_eq!(apu.ch3.wave_shadow[0], 0xa5);
        assert_eq!(apu.ch3.wave_shadow[1..4], expected[1..]);
        assert!(apu.ch3.sample_suppressed.get());
    }
}

fn set_up_lengths(apu: &mut Apu) {
    for addr in [0xff12, 0xff17, 0xff1a, 0xff21] {
        apu.write_reg(addr, 0x80);
    }
    for addr in [0xff11, 0xff16, 0xff1b, 0xff20] {
        apu.write_reg(addr, 0xff);
    }
}

#[test]
fn enabling_length_on_an_odd_step_expires_all_four_channels() {
    for extra in [false, true] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevD));
        set_up_lengths(&mut apu);
        apu.write_reg(0xff3f, 0x6c);
        for addr in [0xff14, 0xff19, 0xff1e, 0xff23] {
            apu.write_reg(addr, 0x80);
        }
        assert_eq!(apu.read_reg(0xff26) & 15, 15);
        apu.div_divider = u32::from(extra);
        for addr in [0xff14, 0xff19, 0xff1e, 0xff23] {
            apu.write_reg(addr, 0x40);
        }
        if !extra {
            assert_eq!(apu.read_reg(0xff26) & 15, 15);
            apu.clock_frame_sequencer(0);
        }
        assert_eq!(apu.read_reg(0xff26) & 15, 0);
        assert!(!apu.ch3.wave_ram_locked.get());
        assert!(apu.ch3.sample_suppressed.get());
        assert_eq!(apu.read_reg(0xff3f), 0x6c);
    }
}

#[test]
fn dmg_trigger_with_an_empty_enabled_length_counts_the_first_tick() {
    let mut apu = powered(Model::default());
    set_up_lengths(&mut apu);
    for addr in [0xff14, 0xff19, 0xff1e, 0xff23] {
        apu.write_reg(addr, 0xc0);
    }
    apu.clock_frame_sequencer(0);
    for addr in [0xff14, 0xff19, 0xff1e, 0xff23] {
        apu.write_reg(addr, 0);
        apu.write_reg(addr, 0xc0);
    }
    assert_eq!(
        (
            apu.ch1.length,
            apu.ch2.length,
            apu.ch3.length,
            apu.ch4.length
        ),
        (63, 63, 255, 63)
    );
}

#[test]
fn cgb_b_wave_terminal_count_takes_one_more_disabled_length_write() {
    let mut apu = powered(Model::Cgb(CgbRevision::RevB));
    apu.write_reg(0xff1a, 0x80);
    apu.write_reg(0xff1b, 0xff);
    apu.write_reg(0xff1e, 0x80);
    apu.div_divider = 1;
    for expected in [true, false, false] {
        apu.write_reg(0xff1e, 0);
        assert_eq!(apu.ch3.length, 0);
        assert_eq!(apu.ch3.enabled, expected);
    }
}

#[test]
fn active_envelopes_can_wrap_or_lock_on_a_period_write() {
    let mut clock = EnvelopeClock::default();
    assert_eq!(Apu::nrx2_glitch_step(15, 8, 8, &mut clock), 0);
    assert_eq!(Apu::nrx2_glitch_step(0, 1, 0, &mut clock), 15);
    Apu::set_envelope_clock(&mut clock, true, true, 15);
    // A second high level cannot cancel a pending lock.
    Apu::set_envelope_clock(&mut clock, true, false, 15);
    let mut env = Envelope {
        volume: 15,
        ..Default::default()
    };
    let mut count = 3;
    Apu::write_active_envelope(false, &mut env, &mut count, &mut clock, 0xf9, 0xf8);
    assert!(!clock.clock && clock.locked);
    assert_eq!((count, env.volume), (0, 15));
    assert_eq!(Apu::nrx2_glitch_step(15, 8, 8, &mut clock), 15);
}

#[test]
fn pulse_and_noise_envelopes_latch_on_rise_and_change_on_fall() {
    for (reg, expected) in [(0x59, 6), (0x51, 4), (0xf9, 15), (0x11, 0)] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevE));
        for addr in [0xff12, 0xff17, 0xff21] {
            apu.write_reg(addr, reg);
            apu.write_reg(addr + 2, 0x80);
        }
        apu.div_divider = 6;
        apu.handle_div_event();
        assert_eq!(
            (
                apu.ch1_env_countdown,
                apu.ch2_env_countdown,
                apu.ch4.volume_countdown
            ),
            (0, 0, 0)
        );
        apu.handle_div_rising_edge();
        assert!(apu.ch1_env_clock.clock && apu.ch2_env_clock.clock && apu.ch4_env_clock.clock);
        assert_eq!(apu.ch4.current_volume, reg >> 4);
        apu.handle_div_event();
        assert_eq!(
            [
                apu.ch1.envelope.volume,
                apu.ch2.envelope.volume,
                apu.ch4.envelope.volume,
                apu.ch4.current_volume
            ],
            [expected; 4]
        );
        assert_eq!(apu.ch4_env_clock.locked, reg == 0xf9);
    }
}

#[test]
fn pulse_trigger_hold_scales_with_cpu_speed_and_sweep_has_a_longer_window() {
    for fast in [false, true] {
        let hold = 4 << u32::from(fast);
        for distance in [hold, hold + 1, hold * 2, hold * 2 + 1] {
            let mut apu = powered(Model::Cgb(CgbRevision::RevE));
            apu.div_divider = 6;
            let div = (8192 << u32::from(fast)) - distance;
            apu.write_reg(0xff10, 0x20);
            for addr in [0xff14, 0xff19] {
                apu.write_reg(addr - 2, 0x52);
                apu.write_reg_with_div(addr, 0x80, div, fast);
            }
            let expected = 2 + u8::from(distance <= hold);
            assert_eq!(
                [apu.ch1_env_countdown, apu.ch2_env_countdown],
                [expected; 2]
            );
            assert_eq!(apu.sweep_countdown, 5 - u8::from(distance <= hold * 2));
        }
    }
}

#[test]
fn nr52_resolves_only_a_ready_sweep_overflow() {
    for status_read in [false, true] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevD));
        apu.write_reg(0xff10, 0x10);
        apu.write_reg(0xff12, 0x80);
        apu.write_reg(0xff14, 0x87);
        apu.ch1_restart_hold = 0;
        apu.sweep_countdown = 7;
        apu.trigger_sweep_calculation();
        assert!(apu.sweep_instant_calc_done);
        assert_eq!(apu.read_reg(0xff26) & 1, 1);
        if status_read {
            // Restore the instant between timer expiry and the overflow check.
            apu.sweep_calc_reload_timer = 0;
        } else {
            apu.tick_sweep(apu.sweep_calc_reload_timer);
        }
        assert_eq!(apu.read_reg(0xff26) & 1, 0);
        assert!(!apu.sweep_instant_calc_done);
        assert_eq!(apu.sweep_completed_addend, 0x700);
    }
}

#[test]
fn a_sweep_updates_a_just_reloaded_timer_then_checks_the_next_sum() {
    let mut apu = powered(Model::Cgb(CgbRevision::RevD));
    apu.write_reg(0xff10, 0x11);
    apu.write_reg(0xff12, 0x80);
    apu.write_reg(0xff14, 0x84);
    apu.ch1_restart_hold = 0;
    apu.sweep_shadow_freq = 0x400;
    apu.sweep_countdown = 7;
    apu.ch1.just_reloaded = true;
    apu.trigger_sweep_calculation();
    assert_eq!((apu.ch1.frequency, apu.ch1.sample_countdown), (0x600, 1023));
    assert_eq!(apu.sweep_addend, 0x300);
    assert!(apu.ch1.enabled);
    apu.tick_sweep(apu.sweep_calc_reload_timer + 1);
    assert!(!apu.ch1.enabled);
    assert_eq!(apu.sweep_completed_addend, 0x300);
}

#[test]
fn changing_frequency_at_double_speed_on_cgb_de_can_undo_a_duty_step() {
    for rev in [CgbRevision::RevD, CgbRevision::RevE] {
        for addr in [0xff14, 0xff19] {
            for (value, ticked, expected) in [(7, true, 0), (6, true, 7), (6, false, 0)] {
                let mut apu = powered(Model::Cgb(rev));
                apu.double_speed = true;
                apu.write_reg(addr - 2, 0x80);
                apu.write_reg(addr - 1, 0xff);
                apu.write_reg(addr, 0x87);
                let ch = if addr == 0xff14 {
                    &mut apu.ch1
                } else {
                    &mut apu.ch2
                };
                ch.did_tick = ticked;
                ch.duty_pos = 0;
                ch.sample_countdown = 1;
                apu.write_reg(addr, value);
                let ch = if addr == 0xff14 { &apu.ch1 } else { &apu.ch2 };
                assert_eq!(ch.duty_pos, expected);
                assert_eq!(ch.sample_surpressed, expected == 0);
            }
        }
    }
}

#[test]
fn early_cgb_frequency_change_masks_only_the_next_pcm12_read() {
    for fast in [false, true] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevC));
        apu.double_speed = fast;
        for addr in [0xff14, 0xff19] {
            apu.write_reg(addr - 3, 0x40);
            apu.write_reg(addr - 2, 0x90);
            apu.write_reg(addr, 0x87);
        }
        for ch in [&mut apu.ch1, &mut apu.ch2] {
            ch.sample_countdown = if fast { 1 } else { 3 };
            ch.sample_surpressed = false;
            ch.duty_pos = 0;
        }
        assert_eq!(apu.read_pcm(0xff76), 0x99);
        apu.write_reg(0xff14, 6);
        assert_eq!(apu.read_pcm(0xff76), 0x90);
        assert_eq!(apu.read_pcm(0xff76), 0x99);
    }
}

#[test]
fn de_retrigger_duty_step_depends_on_the_previous_countdown() {
    for (remaining, advance) in [(2048, 1), (2049, 0)] {
        let mut apu = powered(Model::Cgb(CgbRevision::RevD));
        apu.write_reg(0xff17, 0x88);
        apu.write_reg(0xff19, 0x83);
        apu.ch2.sample_countdown = apu.ch2.delay + remaining;
        let phase = apu.ch2.duty_pos;
        apu.write_reg(0xff19, 0x83);
        assert_eq!(apu.ch2.duty_pos, (phase + advance) & 7);
        assert_eq!(apu.ch2.sample_surpressed, advance == 0);
    }
}

#[test]
fn a_high_envelope_clock_holds_all_three_reloads_at_the_div_fall() {
    let mut apu = powered(Model::Cgb(CgbRevision::RevE));
    for addr in [0xff12, 0xff17, 0xff21] {
        apu.write_reg(addr, 0x50);
        apu.write_reg(addr + 2, 0x80);
        apu.write_reg(addr, 0x53);
    }
    apu.div_divider = 6;
    apu.handle_div_rising_edge();
    assert_eq!(
        [
            apu.ch1_env_countdown,
            apu.ch2_env_countdown,
            apu.ch4.volume_countdown
        ],
        [3; 3]
    );
    apu.handle_div_event();
    assert_eq!(
        [
            apu.ch1_env_countdown,
            apu.ch2_env_countdown,
            apu.ch4.volume_countdown
        ],
        [3; 3]
    );
}

#[test]
fn sweep_during_restart_keeps_the_trigger_addend_with_or_without_legacy_state() {
    for has_legacy_state in [false, true] {
        let model = Model::Cgb(CgbRevision::RevE);
        let mut apu = powered(model);
        if !has_legacy_state {
            apu.ch1.sweep = None;
        }
        assert!(apu.validate_state(model));
        apu.write_reg(0xff10, 0x11);
        apu.write_reg(0xff12, 0x80);
        apu.write_reg(0xff14, 0x84);
        assert!(apu.ch1_restart_hold > 0);
        apu.div_divider = 2;
        apu.handle_div_event();
        assert_eq!((apu.ch1.frequency, apu.sweep_addend), (0x200, 0x200));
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
            assert_eq!(apu.read_pcm(0xff77) >> 4, if shifts == 15 { 7 } else { 0 });
            apu.write_reg(0xff21, 0xa1);
            apu.write_reg(0xff23, 0x80);
            assert_eq!(apu.ch4_lfsr(), 0);
            assert!(!apu.ch4.current_lfsr_sample);
            apu.tick_output_pipelines(0);
            assert_eq!(apu.ch4.current_sample(), sample, "{model:?} {shifts}");
            apu.tick_output_pipelines(2);
            assert_eq!(apu.ch4.current_sample(), sample);
            apu.tick_output_pipelines(1);
            assert_eq!(apu.ch4.current_sample(), 0);
        }
    }
}
