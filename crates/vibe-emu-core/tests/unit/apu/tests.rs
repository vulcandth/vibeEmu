use super::*;
use crate::hardware::DmgRevision;

#[test]
fn pcm_conversion_matches_float_rounding_and_saturation() {
    let check = |sample: f32| {
        assert_eq!(
            round_pcm_sample(sample),
            sample.round() as i16,
            "sample={sample:?}, bits={:08x}",
            sample.to_bits()
        );
    };
    // Every output transition, its tie, and the adjacent representable
    // floats on both sides, including the asymmetric saturation endpoints.
    for integer in 0..=32768 {
        let tie = (integer as f32 + 0.5).to_bits();
        for bits in [tie - 1, tie, tie + 1] {
            check(f32::from_bits(bits));
            check(f32::from_bits(bits | 0x8000_0000));
        }
    }
    for bits in [
        0,
        1,
        0x007f_ffff,
        0x0080_0000,
        0x3f00_0000,
        0x46ff_ff00,
        0x4700_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0x7f80_0001,
        0x7fc0_0000,
        0x7fff_ffff,
    ] {
        check(f32::from_bits(bits));
        check(f32::from_bits(bits | 0x8000_0000));
    }
    let mut bits = 0x624f_a839u32;
    for _ in 0..1_000_000 {
        bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
        check(f32::from_bits(bits));
    }
}

fn check_dc_block(apu: &mut Apu, history: &mut [f32; 4], left: i16, right: i16) {
    // Keep the original recurrence and conversion independent of both
    // optimized helpers, and compare the internal f32 state bit for bit.
    let left_in = left as f32;
    let right_in = right as f32;
    let left_out = left_in - history[0] + apu.hp_coef * history[1];
    let right_out = right_in - history[2] + apu.hp_coef * history[3];
    *history = [left_in, left_out, right_in, right_out];
    assert_eq!(
        apu.dc_block(left, right),
        (left_out.round() as i16, right_out.round() as i16)
    );
    assert_eq!(
        [
            apu.hp_prev_input_left,
            apu.hp_prev_output_left,
            apu.hp_prev_input_right,
            apu.hp_prev_output_right,
        ]
        .map(f32::to_bits),
        history.map(f32::to_bits)
    );
}

#[test]
fn high_pass_fixed_points_match_original_recurrence() {
    for rate in [0, 1, 8_000, 44_100, 48_000, 96_000, 192_000, u32::MAX] {
        let mut apu = Apu::new(Model::default());
        apu.set_sample_rate(rate);
        let mut history = [0.0; 4];
        for _ in 0..150_000 {
            check_dc_block(&mut apu, &mut history, 1024, i16::MIN);
        }
        if rate != u32::MAX {
            assert!(apu.hp_steady_left && apu.hp_steady_right, "rate={rate}");
        }
        if (8_000..=192_000).contains(&rate) {
            assert!(history[1].is_subnormal(), "rate={rate}");
            assert!(history[3].is_subnormal(), "rate={rate}");
        }
        // Disturb each channel independently after convergence. The
        // cached state must not suppress the next audible DC-offset edge.
        let mut random = 0x2c49_8301u32;
        for iteration in 0..4096 {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            let left = if iteration < 1024 {
                1024
            } else {
                random as i16
            };
            let right = if iteration >= 2048 {
                0
            } else {
                (random >> 16) as i16
            };
            check_dc_block(&mut apu, &mut history, left, right);
        }
    }
}

#[test]
fn high_pass_fixed_point_cache_is_transient_and_invalidated() {
    let mut apu = Apu::new(Model::default());
    // This tiny decay preserves these subnormal states, while a normal
    // sample rate changes them. Seed a state like one restored from disk.
    apu.set_sample_rate(u32::MAX);
    apu.hp_prev_input_left = 1024.0;
    apu.hp_prev_output_left = f32::from_bits(0x0001_0000);
    apu.hp_prev_input_right = -2048.0;
    apu.hp_prev_output_right = f32::from_bits(0x8001_0000);
    let mut history = [
        apu.hp_prev_input_left,
        apu.hp_prev_output_left,
        apu.hp_prev_input_right,
        apu.hp_prev_output_right,
    ];
    check_dc_block(&mut apu, &mut history, 1024, -2048);
    assert!(apu.hp_steady_left && apu.hp_steady_right);

    let serialized = crate::save_state::test_value(&apu);
    assert!(serialized.get("hp_steady_left").is_none());
    assert!(serialized.get("hp_steady_right").is_none());
    let mut restored: Apu =
        crate::save_state::json::decode(&serde_json::to_vec(&serialized).unwrap()).unwrap();
    assert!(!restored.hp_steady_left && !restored.hp_steady_right);
    let mut restored_history = history;
    check_dc_block(&mut restored, &mut restored_history, 1024, -2048);
    assert!(restored.hp_steady_left && restored.hp_steady_right);

    apu.set_sample_rate(48_000);
    assert!(!apu.hp_steady_left && !apu.hp_steady_right);
    check_dc_block(&mut apu, &mut history, 1024, -2048);
    let output_state = apu.take_output_state();
    apu.set_sample_rate(u32::MAX);
    check_dc_block(&mut apu, &mut history, 1024, -2048);
    assert!(apu.hp_steady_left && apu.hp_steady_right);
    apu.restore_output_state(output_state);
    assert!(!apu.hp_steady_left && !apu.hp_steady_right);
    check_dc_block(&mut apu, &mut history, 1024, -2048);

    for power_off in [false, true] {
        apu.hp_steady_left = true;
        apu.hp_steady_right = true;
        if power_off {
            apu.power_off();
        } else {
            apu.ch1.dac_enabled = false;
            apu.ch2.dac_enabled = false;
            apu.ch3.dac_enabled = false;
            apu.ch4.dac_enabled = false;
            assert_eq!(apu.mix_output(), (0, 0));
        }
        assert!(!apu.hp_steady_left && !apu.hp_steady_right);
        history = [0.0; 4];
        check_dc_block(&mut apu, &mut history, -8192, 8192);
    }
}

const SAMPLE_CLOCK_MODELS: [Model; 7] = [
    Model::Dmg(DmgRevision::RevC),
    Model::Cgb(CgbRevision::RevE),
    Model::Mgb,
    Model::Sgb,
    Model::Sgb2,
    Model::Agb0,
    Model::Agb,
];

#[test]
fn silent_sample_clock_matches_exact_remainders_for_both_hardware_clocks() {
    let mut random = 0x8c31_b25du32;
    for model in SAMPLE_CLOCK_MODELS {
        let clock = model.clock_hz();
        let mut apu = Apu::new(model);
        for rate in [
            0,
            1,
            32_768,
            44_100,
            48_000,
            96_000,
            192_000,
            clock - 1,
            clock,
            clock + 1,
            u32::MAX,
        ] {
            apu.set_sample_rate(rate);
            let mut check = |phase: u32, dots: u16| {
                apu.sample_timer_accum = u64::from(phase);
                apu.advance_sample_clock(dots);
                assert_eq!(
                    apu.sample_timer_accum,
                    (u64::from(phase) + u64::from(rate) * u64::from(dots)) % u64::from(clock),
                    "model={model:?} rate={rate} phase={phase} dots={dots}"
                );
            };
            for phase in [0, 1, clock / 2, clock - 2, clock - 1] {
                for dots in [0, 1, 2, 4, 17, 87, 88, 89, 255, 4096, 16_384, u16::MAX] {
                    check(phase, dots);
                }
            }
            for _ in 0..256 {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                let phase = random % clock;
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                check(phase, random as u16);
            }
        }
    }
}

#[test]
fn sample_clock_preserves_audio_and_phase_across_output_boundaries() {
    for model in SAMPLE_CLOCK_MODELS {
        let clock = u64::from(model.clock_hz());
        for rate in [0, 1, 32_768, 44_100, 48_000, 96_000, 192_000] {
            for capacity in [1, 3, 128] {
                let make = || {
                    let mut apu = Apu::new(model);
                    apu.set_sample_rate(rate);
                    let (producer, consumer) = audio_queue(capacity);
                    apu.audio_out = Some(producer);
                    apu.sample_timer_accum = clock - 1;
                    apu.nr50 = 0x65;
                    apu.nr51 = 0xa5;
                    apu.ch1.dac_enabled = true;
                    apu.ch2.dac_enabled = true;
                    apu.ch3.dac_enabled = true;
                    apu.ch4.dac_enabled = true;
                    (apu, consumer)
                };
                let (mut actual, audio) = make();
                let (mut expected, reference_audio) = make();
                for (iteration, dots) in [0, 1, 2, 4, 17, 87, 88, 89, 255, 4096, 16_384, u16::MAX]
                    .into_iter()
                    .enumerate()
                {
                    for apu in [&mut actual, &mut expected] {
                        apu.ch1.output_pipeline.fill((iteration % 16) as u8);
                        apu.ch2.output_pipeline.fill(((iteration * 3) % 16) as u8);
                        apu.ch3.output_pipeline.fill(((iteration * 7) % 16) as u8);
                        apu.ch4.output_pipeline.fill(((iteration * 11) % 16) as u8);
                        apu.set_speed(if iteration % 5 == 4 { 2.0 } else { 1.0 });
                    }
                    // Save-state restoration can temporarily detach an
                    // existing queue without resetting the sample phase.
                    let detached = (iteration % 4 == 2)
                        .then(|| (actual.take_output_state(), expected.take_output_state()));
                    actual.advance_sample_clock(dots);

                    // Reference the clock's exact quotient/remainder, then
                    // emit every elapsed sample even when the queue is full.
                    let total = expected.sample_timer_accum + u64::from(rate) * u64::from(dots);
                    expected.sample_timer_accum = total % clock;
                    if expected.audio_out.is_some() {
                        for _ in 0..total / clock {
                            let (left, right) = expected.mix_output();
                            expected.push_samples(left, right);
                        }
                    }
                    if let Some((actual_state, expected_state)) = detached {
                        actual.restore_output_state(actual_state);
                        expected.restore_output_state(expected_state);
                    }
                    assert_same_apu_state(&actual, &expected);
                    // Retain samples across some calls to exercise the
                    // queue's drop-newest behavior as well as empty queues.
                    if iteration % 3 == 2 {
                        loop {
                            let sample = audio.pop_stereo();
                            assert_eq!(sample, reference_audio.pop_stereo());
                            if sample.is_none() {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn speed_switch_alternates_delayed_frame_sequencer_edges() {
    let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
    apu.write_reg(0xFF26, 0);
    apu.on_div_reset(0x1000, false);
    assert_eq!(
        apu.sequencer_step(),
        0,
        "DIV cannot clock a powered-off APU"
    );
    apu.write_reg(0xFF26, 0x80);
    for delayed in [true, false, true] {
        apu.on_speed_switch(true);
        let before = apu.sequencer_step();
        apu.tick_frame_sequencer_steps(0x3FFC, 4, true);
        assert_eq!(apu.sequencer_step(), (before + u8::from(!delayed)) & 7);
        apu.tick_frame_sequencer_steps(0x4000, 3, true);
        assert_eq!(apu.sequencer_step(), (before + u8::from(!delayed)) & 7);
        apu.tick_frame_sequencer_steps(0x4003, 1, true);
        assert_eq!(apu.sequencer_step(), (before + 1) & 7);
        apu.on_speed_switch(false);
    }
    apu.write_reg(0xFF26, 0);
    apu.on_speed_switch(true);
    apu.write_reg(0xFF26, 0x80);
    apu.tick_frame_sequencer_steps(0x3FFC, 4, true);
    assert_eq!(apu.sequencer_step(), 1, "power cycling clears the phase");
}

#[test]
fn stop_div_reset_omits_only_the_first_machine_cycle_of_the_high_phase() {
    for double_speed in [false, true] {
        let high = 1 << if double_speed { 13 } else { 12 };
        for offset in [0, 3, 4, 8] {
            let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
            apu.write_reg(0xFF26, 0);
            apu.write_reg(0xFF26, 0x80);
            apu.on_speed_switch_div_reset(high + offset, double_speed);
            assert_eq!(apu.sequencer_step(), u8::from(offset >= 4));
            apu.on_div_reset(high, double_speed);
            assert_eq!(apu.sequencer_step(), 1 + u8::from(offset >= 4));
        }
    }
}

#[test]
fn cpu_batches_do_not_skip_a_pending_frame_sequencer_edge() {
    for batched in [false, true] {
        let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
        apu.write_reg(0xFF26, 0);
        apu.write_reg(0xFF26, 0x80);
        apu.on_speed_switch(true);
        let mut div = 0x3FF0u16;
        for (cycles, expected_step) in [(4, 0), (16, 1)] {
            if batched {
                apu.begin_cpu_batch();
            }
            for _ in 0..cycles {
                apu.run_cpu_tick_steps(2, div, 4, div / 2, 2, true);
                div = div.wrapping_add(4);
            }
            apu.end_cpu_batch();
            assert_eq!(apu.sequencer_step(), expected_step, "batched={batched}");
        }
    }
}

#[test]
fn noise_reciprocals_match_every_prescaler() {
    for (code, reciprocal) in NOISE_PERIOD_RECIPROCALS.iter().enumerate() {
        let channel = NoiseChannel {
            divisor: code as u8,
            ..Default::default()
        };
        let period = channel.base_divisor();
        for numerator in (0..=65535).chain([i32::MAX - 1, i32::MAX]) {
            assert_eq!(
                reciprocal.div_rem(numerator, period),
                (numerator / period, numerator % period)
            );
        }
    }
}

#[test]
fn waveform_reciprocals_match_integer_division() {
    let mut square = SquareChannel::new(false);
    let mut wave = WaveChannel::default();
    assert_eq!(square.sample_period_reciprocal.div_rem(8193, 4096), (2, 1));
    assert_eq!(wave.sample_period_reciprocal.div_rem(8193, 2048), (4, 1));
    let mut seed = 0x937A_65C1u32;
    for length in 0..=0x7FF {
        square.set_sample_length(length);
        wave.set_sample_length(length);
        let wave_period = WaveChannel::period_from_sample_length(length);
        let square_period = SquareChannel::sample_countdown_from_length(length) + 1;
        for n in (0..=1024).chain([
            wave_period - 1,
            wave_period,
            wave_period + 1,
            square_period - 1,
            square_period,
            square_period + 1,
            65535,
            i32::MAX - 1,
            i32::MAX,
        ]) {
            assert_eq!(
                wave.sample_period_reciprocal.div_rem(n, wave_period),
                (n / wave_period, n % wave_period)
            );
            assert_eq!(
                square.sample_period_reciprocal.div_rem(n, square_period),
                (n / square_period, n % square_period)
            );
        }
        for _ in 0..64 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = (seed & i32::MAX as u32) as i32;
            assert_eq!(
                wave.sample_period_reciprocal.div_rem(n, wave_period),
                (n / wave_period, n % wave_period)
            );
            assert_eq!(
                square.sample_period_reciprocal.div_rem(n, square_period),
                (n / square_period, n % square_period)
            );
        }
    }
}

#[test]
fn reciprocal_sample_deadlines_match_integer_division() {
    let mut apu = Apu::new(Model::default());
    // Every accumulator phase at common rates, including rates that do
    // not divide the emulated clock, must keep the exact same boundary.
    for rate in [44_100, 48_000, 96_000] {
        apu.set_sample_rate(rate);
        for phase in 0..CPU_CLOCK_HZ {
            apu.sample_timer_accum = u64::from(phase);
            assert_eq!(apu.dots_before_sample(), (CPU_CLOCK_HZ - 1 - phase) / rate);
        }
    }
    let mut random = 0x1234_5678u32;
    for rate in (0..1024).chain([
        32_768,
        192_000,
        CPU_CLOCK_HZ - 1,
        CPU_CLOCK_HZ,
        CPU_CLOCK_HZ + 1,
        u32::MAX,
    ]) {
        apu.set_sample_rate(rate);
        // Output restoration may change the rate without resetting phase.
        let state = apu.take_output_state();
        apu.set_sample_rate(123);
        apu.restore_output_state(state);
        for phase in [0, 1, CPU_CLOCK_HZ - 2, CPU_CLOCK_HZ - 1]
            .into_iter()
            .chain((0..64).map(|_| {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                random % CPU_CLOCK_HZ
            }))
        {
            apu.sample_timer_accum = u64::from(phase);
            let expected = (CPU_CLOCK_HZ - 1 - phase)
                .checked_div(rate)
                .unwrap_or(u32::MAX);
            assert_eq!(
                apu.dots_before_sample(),
                expected,
                "rate={rate} phase={phase}"
            );
        }
    }
}

#[test]
fn projected_pipeline_tail_matches_each_machine_cycle() {
    let mut projections = 0;
    for model in [
        Model::default(),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for double_speed in [false, true] {
            if double_speed && !model.is_cgb() {
                continue;
            }
            let m_dots = if double_speed { 2 } else { 4 };
            for freq in [0u16, 2040, 2047] {
                for noise in [0, 8, 0x37, 0xe7] {
                    let make = || {
                        let mut apu = Apu::new(model);
                        let audio = apu.enable_output(48_000);
                        apu.write_reg(0xff26, 0);
                        apu.write_reg(0xff26, 0x80);
                        for (addr, val) in [
                            (0xff24, 0x77),
                            (0xff25, 0xff),
                            (0xff11, 0x80),
                            (0xff12, 0xf0),
                            (0xff13, freq as u8),
                            (0xff14, 0x80 | (freq >> 8) as u8),
                            (0xff16, 0x40),
                            (0xff17, 0xa0),
                            (0xff18, freq as u8),
                            (0xff19, 0x80 | (freq >> 8) as u8),
                            (0xff1a, 0x80),
                            (0xff1c, 0x20),
                            (0xff1d, freq as u8),
                            (0xff1e, 0x80 | (freq >> 8) as u8),
                            (0xff21, 0xf0),
                            (0xff22, noise),
                            (0xff23, 0x80),
                        ] {
                            apu.write_reg(addr, val);
                        }
                        for i in 0..16 {
                            apu.write_reg(0xff30 + i, (i * 17) as u8);
                        }
                        apu.cpu_cycles = u64::MAX - 127;
                        apu.lf_div_counter = u64::MAX - 127;
                        (apu, audio)
                    };
                    let (mut actual, audio) = make();
                    let (mut expected, reference_audio) = make();
                    let mut cpu_div = 0xff80u16;
                    let mut dot_div = 0xff80u16;
                    for iteration in 0..256 {
                        let available = actual.unobserved_dots(cpu_div, double_speed);
                        let dots =
                            available.min([4, 5, 16, 31][iteration % 4] * m_dots) / m_dots * m_dots;
                        let dots = if dots >= 4 * m_dots {
                            if double_speed {
                                actual.advance_unobserved::<2>(dots);
                            } else {
                                actual.advance_unobserved::<4>(dots);
                            }
                            projections += 1;
                            dots
                        } else {
                            actual.run_cpu_tick_steps_now(
                                m_dots,
                                cpu_div,
                                4,
                                dot_div,
                                m_dots,
                                double_speed,
                            );
                            m_dots
                        };
                        for _ in 0..dots / m_dots {
                            expected.step(m_dots);
                            expected.tick_frame_sequencer_steps(cpu_div, 4, double_speed);
                            expected.tick_steps(dot_div, m_dots, double_speed);
                            cpu_div = cpu_div.wrapping_add(4);
                            dot_div = dot_div.wrapping_add(m_dots);
                        }
                        assert_same_apu_state(&actual, &expected);
                        loop {
                            let sample = audio.pop_stereo();
                            assert_eq!(sample, reference_audio.pop_stereo());
                            if sample.is_none() {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        projections > 1_000,
        "only {projections} projections exercised"
    );
}

fn assert_same_apu_state(actual: &Apu, expected: &Apu) {
    // Project the deferred representation without flushing the real APU:
    // subsequent ticks must exercise accumulation across multiple calls.
    let mut ch1 = actual.ch1.clone();
    let mut ch2 = actual.ch2.clone();
    let mut ch3 = actual.ch3.clone();
    if actual.deferred_waveform_ticks != 0 {
        ch1.clock_2mhz(i32::from(actual.deferred_waveform_ticks));
        ch2.clock_2mhz(i32::from(actual.deferred_waveform_ticks));
        ch3.step(u32::from(actual.deferred_waveform_ticks), &actual.wave_ram);
    }
    assert_eq!(ch1, expected.ch1);
    assert_eq!(ch2, expected.ch2);
    assert_eq!(ch3, expected.ch3);
    assert_eq!(actual.ch3_timer(), expected.ch3_timer());
    macro_rules! check {
        ($($field:ident),* $(,)?) => { $(
            assert_eq!(actual.$field, expected.$field, stringify!($field));
        )* };
    }
    check!(
        ch4,
        wave_ram,
        nr50,
        nr51,
        nr52,
        sequencer,
        sample_rate,
        sample_timer_accum,
        pcm_samples,
        pcm_active,
        pcm_mask,
        speed_factor,
        hp_coef,
        hp_prev_input_left,
        hp_prev_output_left,
        hp_prev_input_right,
        hp_prev_output_right,
        pcm12,
        pcm34,
        pcm_dirty,
        pcm12_ch1_glitch_once,
        regs,
        cpu_cycles,
        lf_div_counter,
        ch1_env_clock,
        ch2_env_clock,
        ch4_env_clock,
        div_divider,
        ch1_env_countdown,
        ch2_env_countdown,
        lf_div,
        double_speed,
        ch1_last_env_write_cycle,
        apu_enable_tick,
        mhz2_residual,
        wave_prestep_deficit,
        model,
        skip_div_event,
        sweep_countdown,
        sweep_dot_countdown,
        sweep_calc_countdown,
        sweep_calc_reload_timer,
        sweep_shadow_freq,
        sweep_addend,
        sweep_completed_addend,
        sweep_unshifted,
        sweep_instant_calc_done,
        ch1_restart_hold,
        ch1_restart_hold_skip,
        sweep_neg_used
    );
}

#[test]
fn speed_switch_resumes_batching_after_the_short_first_tick() {
    let mut actual = Apu::new(Model::Cgb(CgbRevision::RevE));
    let mut expected = Apu::new(Model::Cgb(CgbRevision::RevE));
    let audio = actual.enable_output(48_000);
    let reference_audio = expected.enable_output(48_000);
    for apu in [&mut actual, &mut expected] {
        apu.write_reg(0xff26, 0x80);
        apu.write_reg(0xff24, 0x77);
        apu.write_reg(0xff25, 0x22);
        apu.write_reg(0xff16, 0x80);
        apu.write_reg(0xff17, 0xf0);
        apu.write_reg(0xff18, 0xf8);
        apu.write_reg(0xff19, 0x87);
        apu.on_speed_switch(true);
    }
    assert_eq!(actual.mhz2_residual, -1);
    let mut cpu_div = 0u16;
    let mut dot_div = 0u16;
    let mut saw_quiet = false;
    let mut saw_projection = false;
    // First repay the one-dot STOP adjustment, then cross sample, waveform,
    // delayed frame-sequencer and divider-wrap boundaries at the new phase.
    for calls in [1, 17, 3, 127, 32].into_iter().cycle().take(500) {
        actual.run_cpu_mcycles(calls * 2, cpu_div, dot_div, true);
        for _ in 0..calls {
            expected.step(2);
            expected.tick_frame_sequencer_steps(cpu_div, 4, true);
            expected.tick_steps(dot_div, 2, true);
            cpu_div = cpu_div.wrapping_add(4);
            dot_div = dot_div.wrapping_add(2);
        }
        assert_eq!(actual.mhz2_residual, 1);
        saw_quiet |= actual.quiet_dots >= 2;
        saw_projection |= actual.unobserved_dots(cpu_div, true) >= 8;
        assert_same_apu_state(&actual, &expected);
        loop {
            let sample = audio.pop_stereo();
            assert_eq!(sample, reference_audio.pop_stereo());
            if sample.is_none() {
                break;
            }
        }
    }
    assert!(saw_quiet && saw_projection);
}

#[test]
fn deferred_waveforms_survive_frozen_divider_and_counter_wrap() {
    let mut actual = Apu::new(Model::Cgb(CgbRevision::RevE));
    let mut expected = Apu::new(Model::Cgb(CgbRevision::RevE));
    for apu in [&mut actual, &mut expected] {
        apu.cpu_cycles = u64::MAX - 7;
        apu.lf_div_counter = u64::MAX - 7;
    }
    let mut max_deferred = 0;
    // A frozen CPU divider permits a full u16-sized quiet interval. The
    // wave timer getter must project state without flushing that interval.
    for _ in 0..40_000 {
        actual.run_cpu_tick_steps(2, 0, 0, 0, 2, false);
        expected.step(2);
        expected.tick_steps(0, 2, false);
        max_deferred = max_deferred.max(actual.deferred_waveform_ticks);
        assert_same_apu_state(&actual, &expected);
    }
    assert_eq!(max_deferred, u16::MAX / 2);
    actual.write_reg(0xff26, 0);
    expected.write_reg(0xff26, 0);
    assert_eq!(actual.deferred_waveform_ticks, 0);
    assert_same_apu_state(&actual, &expected);
}

#[test]
fn parallel_lfsr_matches_every_state_and_width() {
    for narrow in [false, true] {
        for state in 0..=0x7fff {
            let mut expected = NoiseChannel {
                lfsr: state,
                narrow,
                ..Default::default()
            };
            for steps in 0..=64 {
                let mut actual = NoiseChannel {
                    lfsr: state,
                    narrow,
                    ..Default::default()
                };
                actual.advance_lfsr_by(steps);
                assert_eq!(
                    actual.lfsr, expected.lfsr,
                    "state={state} narrow={narrow} steps={steps}"
                );
                assert_eq!(actual.current_lfsr_sample, expected.current_lfsr_sample);
                expected.advance_lfsr();
            }
        }
    }
}

#[test]
fn deferred_cpu_clocks_match_eager_mmio_observations() {
    for model in [
        Model::Dmg(DmgRevision::RevB),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for rate in [0, 48_000, 192_000] {
            let mut actual = Apu::new(model);
            let mut expected = Apu::new(model);
            let audio = actual.enable_output(rate);
            let reference_audio = expected.enable_output(rate);
            for apu in [&mut actual, &mut expected] {
                apu.cpu_cycles = u64::MAX - 17;
                apu.lf_div_counter = u64::MAX - 17;
                for (addr, val) in [
                    (0xff26, 0x80),
                    (0xff24, 0x77),
                    (0xff25, 0xff),
                    (0xff12, 0xf3),
                    (0xff14, 0x87),
                    (0xff17, 0xa2),
                    (0xff19, 0x87),
                    (0xff1a, 0x80),
                    (0xff1c, 0x20),
                    (0xff1e, 0x87),
                    (0xff21, 0xf1),
                    (0xff22, 0x08),
                    (0xff23, 0x80),
                ] {
                    apu.write_reg(addr, val);
                }
            }
            let mut cpu_div = 0xfff0u16;
            let mut dot_div = 0xfff0u16;
            actual.begin_cpu_batch();
            for i in 0..20_000 {
                let speed = model.is_cgb() && i / 997 % 2 != 0;
                let m_dots = if speed { 2 } else { 4 };
                let cycles = if i % 31 == 0 { 3 } else { 1 };
                let dots = m_dots * cycles;
                let cpu_steps = if i % 257 == 0 { 0 } else { 4 * cycles };
                actual.run_cpu_tick_steps(dots, cpu_div, cpu_steps, dot_div, dots, speed);
                expected.step(dots);
                expected.tick_frame_sequencer_steps(cpu_div, cpu_steps, speed);
                expected.tick_steps(dot_div, dots, speed);
                cpu_div = cpu_div.wrapping_add(cpu_steps);
                dot_div = dot_div.wrapping_add(dots);
                if i % 61 == 0 {
                    let addr = [0xff26, 0xff76, 0xff77, 0xff30, 0xff3f][i / 61 % 5];
                    if addr >= 0xff76 {
                        assert_eq!(actual.read_pcm(addr), expected.read_pcm(addr));
                    } else {
                        assert_eq!(actual.read_reg(addr), expected.read_reg(addr));
                    }
                }
                if i % 67 == 0 {
                    let addr = [
                        0xff10, 0xff12, 0xff13, 0xff14, 0xff1a, 0xff1e, 0xff22, 0xff23, 0xff26,
                        0xff30,
                    ][i / 67 % 10];
                    let value = (i as u8).wrapping_mul(29);
                    actual.write_reg_with_div(addr, value, cpu_div, speed);
                    expected.write_reg_with_div(addr, value, cpu_div, speed);
                }
                if i % 521 == 0 {
                    actual.on_div_reset(cpu_div, speed);
                    expected.on_div_reset(cpu_div, speed);
                    cpu_div = 0;
                }
                if i % 113 == 0 {
                    actual.end_cpu_batch();
                    assert_same_apu_state(&actual, &expected);
                    assert_eq!(actual.pending_cpu_dots, 0);
                    loop {
                        let sample = audio.pop_stereo();
                        assert_eq!(sample, reference_audio.pop_stereo());
                        if sample.is_none() {
                            break;
                        }
                    }
                    actual.begin_cpu_batch();
                }
            }
            actual.end_cpu_batch();
            assert_same_apu_state(&actual, &expected);
        }
    }
}

#[test]
fn noise_fast_ticks_match_event_loop() {
    for model in [Model::Dmg(DmgRevision::RevB), Model::Cgb(CgbRevision::RevE)] {
        let mut actual = Apu::new(model);
        let mut expected = Apu::new(model);
        for nr43 in 0..=255u8 {
            for phase in 0..32u16 {
                for cycles in [0, 1, 2, 3, 4, 7, 16, 61, 257, 1024, 32767] {
                    let bit = 1u16 << (nr43 >> 4);
                    actual.regs[NR43_IDX] = nr43;
                    actual.ch4 = NoiseChannel {
                        enabled: phase & 1 != 0,
                        dac_enabled: phase & 2 != 0,
                        divisor: nr43 & 7,
                        clock_shift: nr43 >> 4,
                        narrow: nr43 & 8 != 0,
                        // Include selected-bit rises, falls, and counter wrap.
                        counter: i32::from(bit.wrapping_sub(phase / 4) & 0x3fff),
                        counter_countdown: i32::from(phase / 4) - 1,
                        delta: if phase & 4 != 0 {
                            0
                        } else {
                            i32::from(phase % 5) - 2
                        },
                        alignment: i32::MAX - 3,
                        lfsr: phase.wrapping_mul(997) & 0x7fff,
                        pending_disable: phase % 7 == 0,
                        dmg_delayed_start: if phase % 11 == 0 { 3 } else { 0 },
                        sample_suppressed: phase & 8 != 0,
                        current_volume: 11,
                        ..NoiseChannel::default()
                    };
                    expected.regs[NR43_IDX] = nr43;
                    expected.ch4 = actual.ch4.clone();
                    actual.clock_noise_channel_2mhz(cycles);
                    expected.clock_noise_channel_2mhz_slow(cycles);
                    assert_eq!(
                        actual.ch4, expected.ch4,
                        "{model:?} NR43={nr43:02x} phase={phase} cycles={cycles}"
                    );
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interval {
    Single,
    Quiet,
    MachineCycles,
    Halt,
}

#[test]
fn quiet_intervals_match_full_stepping() {
    compare_quiet_intervals(Interval::Single);
}

#[test]
fn halt_batches_match_machine_cycle_stepping() {
    compare_quiet_intervals(Interval::Quiet);
}

#[test]
fn cpu_scheduler_matches_machine_cycle_stepping() {
    compare_quiet_intervals(Interval::MachineCycles);
}

#[test]
fn halt_scheduler_matches_interrupt_sampling_boundaries() {
    compare_quiet_intervals(Interval::Halt);
}

fn compare_quiet_intervals(mode: Interval) {
    let scheduled = matches!(mode, Interval::MachineCycles | Interval::Halt);
    for model in [
        Model::Dmg(DmgRevision::Rev0),
        Model::Dmg(DmgRevision::RevA),
        Model::Dmg(DmgRevision::RevB),
        Model::Dmg(DmgRevision::RevC),
        Model::Cgb(CgbRevision::Rev0),
        Model::Cgb(CgbRevision::RevA),
        Model::Cgb(CgbRevision::RevB),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevD),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for rate in [0, 48_000, 96_000] {
            let mut actual = Apu::new(model);
            let mut expected = Apu::new(model);
            let consumers = if rate == 0 {
                actual.set_sample_rate(0);
                expected.set_sample_rate(0);
                None
            } else {
                Some((actual.enable_output(rate), expected.enable_output(rate)))
            };
            let mut cpu_div = 0xfff0u16;
            let mut dot_div = 0xfff0u16;
            let mut random = 0x12345678u32;
            let mut quiet_steps = 0;
            let mut max_deferred = 0;
            let mut batched_calls = 0;
            let mut projected_calls = 0;
            for iteration in 0..if scheduled { 4_000 } else { 30_000 } {
                let double_speed = model.is_cgb() && iteration / 997 % 2 != 0;
                if iteration % 4096 == 0 {
                    for apu in [&mut actual, &mut expected] {
                        apu.write_reg(0xff26, 0);
                        apu.write_reg_with_div(0xff26, 0x80, cpu_div, double_speed);
                        for (addr, value) in [
                            (0xff24, 0x77),
                            (0xff25, 0xff),
                            (0xff10, 0x21),
                            (0xff11, 0x80),
                            (0xff12, 0xa3),
                            (0xff13, 0x32),
                            (0xff14, 0x83),
                            (0xff16, 0x40),
                            (0xff17, 0x59),
                            (0xff18, 0x51),
                            (0xff19, 0x85),
                            (0xff1a, 0x80),
                            (0xff1c, 0x20),
                            (0xff1d, 0x23),
                            (0xff1e, 0x86),
                            (0xff21, 0x93),
                            (0xff22, 0x37),
                            (0xff23, 0x80),
                        ] {
                            apu.write_reg(addr, value);
                        }
                        for index in 0..16 {
                            apu.write_reg(0xff30 + index, (index * 17) as u8);
                        }
                    }
                }
                if iteration % 4096 == 3840 {
                    actual.write_reg(0xff26, 0);
                    expected.write_reg(0xff26, 0);
                }
                if iteration % 257 == 256 {
                    // Deterministic writes exercise sweep/envelope changes,
                    // retriggers, wave RAM collisions, and DAC/power gating.
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    let addr = 0xff10 + (random % 0x30) as u16;
                    let value = (random >> 16) as u8;
                    actual.write_reg_with_div(addr, value, cpu_div, double_speed);
                    expected.write_reg_with_div(addr, value, cpu_div, double_speed);
                }
                if iteration % 521 == 520 {
                    actual.on_div_reset(cpu_div, double_speed);
                    expected.on_div_reset(cpu_div, double_speed);
                    cpu_div = 0;
                }
                if iteration % 127 == 126 {
                    let addr = 0xff30 + (iteration % 16) as u16;
                    assert_eq!(actual.read_reg(addr), expected.read_reg(addr));
                    assert_eq!(actual.read_reg(0xff26), expected.read_reg(0xff26));
                }
                if iteration % 701 == 700 {
                    // The standalone clocks used during speed-switch stalls
                    // must invalidate predictions made by the combined API.
                    actual.step(1);
                    expected.step(1);
                    actual.tick_steps(dot_div, 1, double_speed);
                    expected.tick_steps(dot_div, 1, double_speed);
                    actual.tick_frame_sequencer_steps(cpu_div, 8192, double_speed);
                    expected.tick_frame_sequencer_steps(cpu_div, 8192, double_speed);
                }
                if iteration % 1597 == 1596 {
                    let next_rate = if iteration & 1 == 0 { rate } else { 32_768 };
                    actual.set_sample_rate(next_rate);
                    expected.set_sample_rate(next_rate);
                }
                let m_dots = if double_speed { 2 } else { 4 };
                let idle = actual.halt_idle_dots(cpu_div, double_speed).min(1024) / m_dots * m_dots;
                let batch = scheduled || (mode == Interval::Quiet && idle >= 2 * m_dots);
                let dots = if scheduled {
                    [2, 3, 16, 127, 256][iteration % 5] * m_dots
                } else if batch {
                    idle
                } else if iteration % 101 == 100 {
                    [0, 1, 3, 255, 8192][iteration / 101 % 5]
                } else {
                    [2, 4, 4, 8, 2, 6, 12, 16][iteration % 8]
                };
                // Include independently frozen dividers, as during STOP,
                // and unequal clock-domain increments in the public API.
                let cpu_steps = if !batch && iteration % 73 == 72 {
                    0
                } else {
                    dots * if double_speed { 2 } else { 1 }
                };
                let dot_steps = if !batch && iteration % 79 == 78 {
                    dots / 2
                } else {
                    dots
                };
                let before = actual.quiet_dots;
                if batch {
                    let first = iteration % 3 == 0;
                    if scheduled {
                        if actual.unobserved_dots(cpu_div, double_speed).min(dots) >= 4 * m_dots {
                            projected_calls += 1;
                        }
                        if mode == Interval::Halt {
                            actual.run_halt_steps(dots, cpu_div, dot_div, double_speed, first);
                        } else {
                            actual.run_cpu_mcycles(dots, cpu_div, dot_div, double_speed);
                        }
                    } else {
                        actual.advance_halt_idle(dots, m_dots);
                    }
                    let mut elapsed = 0;
                    while elapsed < dots {
                        // Mirror the CPU's interrupt polls without using
                        // either of the APU's optimized stepping paths.
                        let split =
                            mode == Interval::Halt && !model.is_cgb() && !(first && elapsed == 0);
                        let step = if split { 2 } else { m_dots };
                        let cpu_elapsed = elapsed << u32::from(double_speed);
                        expected.step(step);
                        expected.tick_frame_sequencer_steps(
                            cpu_div.wrapping_add(cpu_elapsed),
                            step << u32::from(double_speed),
                            double_speed,
                        );
                        expected.tick_steps(dot_div.wrapping_add(elapsed), step, double_speed);
                        elapsed += step;
                    }
                    batched_calls += 1;
                } else {
                    actual.run_cpu_tick_steps(
                        dots,
                        cpu_div,
                        cpu_steps,
                        dot_div,
                        dot_steps,
                        double_speed,
                    );
                    expected.step(dots);
                    expected.tick_frame_sequencer_steps(cpu_div, cpu_steps, double_speed);
                    expected.tick_steps(dot_div, dot_steps, double_speed);
                }
                if dots != 0 && before.checked_sub(dots) == Some(actual.quiet_dots) {
                    quiet_steps += 1;
                }
                max_deferred = max_deferred.max(actual.deferred_waveform_ticks);
                cpu_div = cpu_div.wrapping_add(cpu_steps);
                dot_div = dot_div.wrapping_add(dot_steps);
                assert_same_apu_state(&actual, &expected);
                assert_eq!(actual.read_pcm(0xff76), expected.read_pcm(0xff76));
                assert_eq!(actual.read_pcm(0xff77), expected.read_pcm(0xff77));
                assert_same_apu_state(&actual, &expected);
                if let Some((actual_audio, expected_audio)) = &consumers {
                    loop {
                        let sample = actual_audio.pop_stereo();
                        assert_eq!(sample, expected_audio.pop_stereo());
                        if sample.is_none() {
                            break;
                        }
                    }
                }
            }
            if mode != Interval::Single {
                assert!(
                    batched_calls > 100,
                    "HALT path not exercised: {model:?}, {rate}"
                );
            }
            if scheduled {
                assert!(
                    projected_calls > 100,
                    "projection not exercised: {model:?}, {rate}"
                );
            } else {
                assert!(
                    max_deferred > 16,
                    "multiple ticks were not deferred: {model:?}, {rate}"
                );
                assert!(
                    quiet_steps > 100,
                    "deadline path not exercised: {model:?}, {rate}"
                );
            }
        }
    }
}

#[test]
fn packed_pipeline_matches_individual_latches() {
    // Exhaust every valid starting combination of the three 4-bit DAC
    // samples, including transitions to silence and partial flushes.
    for latched in 0..16u32 {
        for stage1 in 0..16u32 {
            for stage2 in 0..16u32 {
                for sample in 0..16u8 {
                    for ticks in [0, 1, 2, 3, 4, 255, u16::MAX] {
                        let mut reference = [latched as u8, stage1 as u8, stage2 as u8];
                        let mut packed = OutputPipeline(latched | stage1 << 8 | stage2 << 16);
                        for _ in 0..ticks.min(3) {
                            reference = [sample, reference[0], reference[1]];
                        }
                        packed.advance(sample, ticks);
                        assert_eq!(packed.0.to_le_bytes()[..3], reference);
                        assert_eq!(packed.sample(), reference[2]);
                    }
                }
            }
        }
    }
}

#[test]
fn dc_filter_reduces_constant_input() {
    let mut apu = Apu::new(Model::default());
    let first = apu.dc_block(1000, 1000);
    let second = apu.dc_block(1000, 1000);
    assert!(second.0 < first.0);
    assert!(second.1 < first.1);
}

#[test]
fn dc_filter_converges_to_zero() {
    let mut apu = Apu::new(Model::default());
    let mut out = (0i16, 0i16);
    for _ in 0..8192 {
        out = apu.dc_block(1000, 1000);
    }
    assert!(out.0.abs() < 10);
    assert!(out.1.abs() < 10);
}

#[test]
fn dc_filter_channels_independent() {
    let mut apu = Apu::new(Model::default());
    let mut last_left = 0i16;
    let mut last_right = 0i16;
    for _ in 0..8 {
        let (l, r) = apu.dc_block(1000, 0);
        last_left = l;
        last_right = r;
    }
    assert!(last_left > 0);
    assert_eq!(last_right, 0);
}

#[test]
fn dc_filter_reset_when_all_dacs_off() {
    let mut apu = Apu::new(Model::default());
    apu.nr50 = 0x00;
    apu.nr51 = 0x11;
    apu.ch1.enabled = true;
    apu.ch1.dac_enabled = true;
    apu.ch1.output_pipeline.0 = 15;
    let _ = apu.mix_output();

    apu.ch1.dac_enabled = false;
    apu.ch2.dac_enabled = false;
    apu.ch3.dac_enabled = false;
    apu.ch4.dac_enabled = false;
    let (l, r) = apu.mix_output();
    assert_eq!(l, 0);
    assert_eq!(r, 0);
}

#[test]
fn dc_filter_active_when_dac_on() {
    let mut apu = Apu::new(Model::default());
    apu.nr50 = 0x00;
    apu.nr51 = 0x11;
    apu.ch1.enabled = true;
    apu.ch1.dac_enabled = true;
    apu.ch1.output_pipeline.0 = 15;
    let (first, _) = apu.mix_output();
    apu.ch1.output_pipeline.0 = 15;
    let (second, _) = apu.mix_output();
    assert!(second.abs() < first.abs());
}

#[test]
fn square_clock_2mhz_batches_multiple_edges() {
    let mut square = SquareChannel::new(false);
    square.enabled = true;
    square.dac_enabled = true;
    square.frequency = 2046;
    square.set_sample_length(2046);
    square.sample_countdown = 1;
    square.duty = 1;
    square.duty_next = 2;
    square.duty_pos = 7;
    square.pending_reset = true;
    square.sample_surpressed = true;

    square.clock_2mhz(10);

    assert_eq!(square.timer, square.period());
    assert_eq!(
        square.sample_countdown,
        SquareChannel::sample_countdown_from_length(square.sample_length)
    );
    assert_eq!(square.duty_pos, 2);
    assert_eq!(square.duty, 2);
    assert!(!square.sample_surpressed);
    assert!(!square.pending_reset);
    assert!(square.did_tick);
    assert!(square.just_reloaded);
}

#[test]
fn square_clock_2mhz_consumes_remainder_after_batch() {
    let mut square = SquareChannel::new(false);
    square.enabled = true;
    square.dac_enabled = true;
    square.frequency = 2046;
    square.set_sample_length(2046);
    square.sample_countdown = 1;

    square.clock_2mhz(11);

    assert_eq!(square.sample_countdown, 2);
    assert!(!square.just_reloaded);
}

#[test]
fn wave_step_batches_to_exact_boundary() {
    let mut wave = WaveChannel::default();
    let mut wave_ram = [0u8; 0x10];
    wave_ram[0] = 0xAB;
    wave.enabled = true;
    wave.dac_enabled = true;
    wave.set_sample_length(2046);
    wave.sample_countdown = 0;
    wave.current_sample_index = 30;
    wave.pending_reset = true;
    wave.sample_suppressed.set(true);

    wave.step(5, &wave_ram);

    assert_eq!(wave.sample_countdown, 1);
    assert_eq!(wave.timer, 1);
    assert_eq!(wave.current_sample_index, 1);
    assert_eq!(wave.wave_position.get(), 1);
    assert_eq!(wave.wave_ram_access_index.get(), 0);
    assert_eq!(wave.current_sample_byte, 0xAB);
    assert_eq!(wave.wave_sample_buffer, 0x0B);
    assert!(wave.wave_form_just_read.get());
    assert!(!wave.sample_suppressed.get());
    assert!(!wave.pending_reset);
    assert!(wave.did_tick);
    assert_eq!(wave.tick_count, 3);
}

#[test]
fn wave_step_clears_just_read_after_remainder() {
    let mut wave = WaveChannel::default();
    let mut wave_ram = [0u8; 0x10];
    wave_ram[0] = 0xAB;
    wave.enabled = true;
    wave.dac_enabled = true;
    wave.set_sample_length(2046);
    wave.sample_countdown = 0;
    wave.current_sample_index = 29;

    wave.step(6, &wave_ram);

    assert_eq!(wave.sample_countdown, 0);
    assert_eq!(wave.timer, 0);
    assert_eq!(wave.current_sample_index, 0);
    assert_eq!(wave.wave_sample_buffer, 0x0A);
    assert!(!wave.wave_form_just_read.get());
}
