use super::*;

#[test]
fn cgb_fetches_attributes_by_x_and_preserves_them_through_hblank() {
    for latch_size in [false, true] {
        for size16 in [false, true] {
            let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
            let mut tuning = ppu.tuning.clone();
            tuning.dmg_obj_size_tuning.use_fetch_latch = latch_size;
            ppu.tuning = Box::leak(Box::new(tuning));
            ppu.lcdc = 0x93 | (u8::from(size16) << 2);
            ppu.mode = MODE_TRANSFER;
            ppu.sprite_count = 3;
            // OAM order is right, left, offscreen. Only the first two fetch.
            for (idx, x) in [48, 16, 168].into_iter().enumerate() {
                ppu.line_sprites[idx] = Sprite {
                    x,
                    oam_index: idx,
                    ..Sprite::default()
                };
                ppu.oam[4 * idx + 2] = 4;
            }
            ppu.begin_mode3_line();
            ppu.mode3_target_cycles = ppu.compute_mode3_cycles_for_line();
            ppu.mode_clock = ppu.next_cgb_transfer_event();
            ppu.mode3_latch_sprite_attributes::<true>();
            assert!(ppu.line_sprites[1].fetched);
            assert!(!ppu.line_sprites[0].fetched);
            let scheduled = ppu.line_sprites[0].fetch_t;
            // Loading an old mid-transfer snapshot must keep the next fetch
            // on its scheduled dot, even when another sprite was already read.
            ppu.line_sprites[0].fetch_t = 0;
            assert!(ppu.validate_state(ppu.model));
            assert_eq!(ppu.line_sprites[0].fetch_t, scheduled);
            // A window restarting between the two sprites adds six fetch dots.
            ppu.set_window_restart(Some((44, 6)));
            assert_eq!(ppu.line_sprites[0].fetch_t, scheduled + 6);
            ppu.oam[6] = 8;
            ppu.mode_clock = ppu.next_cgb_transfer_event();
            ppu.mode3_latch_sprite_attributes::<true>();
            ppu.mode_clock = ppu.mode3_target_cycles - 1;
            ppu.mode3_latch_sprite_attributes::<true>();
            assert_eq!(ppu.mode3_sprite_latch_index, 3);
            for sprite in &ppu.line_sprites[..3] {
                assert_eq!(sprite.tile, 4);
                assert_eq!(sprite.obj_row_valid, latch_size);
                assert_eq!(sprite.obj_size16_low, latch_size && size16);
            }
        }
    }
}

#[test]
fn palette_inspection_only_reads_data_ports_without_changing_indices() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
    ppu.bgpi = 0x85;
    ppu.obpi = 0xbf;
    ppu.bgpd[5] = 0x25;
    ppu.obpd[63] = 0x37;
    for addr in 0xff00..=0xffff {
        let expected = match addr {
            0xff69 => 0x25,
            0xff6b => 0x37,
            _ => 0xff,
        };
        assert_eq!(ppu.peek_palette_data(addr), expected, "{addr:#06x}");
    }
    assert_eq!((ppu.bgpi, ppu.obpi), (0x85, 0xbf));
    assert_eq!((ppu.bgpd[5], ppu.obpd[63]), (0x25, 0x37));
    ppu.dmg_compat = true;
    assert_eq!(ppu.peek_palette_data(0xff69), 0xff);
    assert_eq!(ppu.peek_palette_data(0xff6b), 0xff);
    assert_eq!((ppu.bgpi, ppu.obpi), (0x85, 0xbf));
    let dmg = Ppu::new(Model::default());
    assert_eq!(dmg.peek_palette_data(0xff69), 0xff);
    assert_eq!(dmg.peek_palette_data(0xff6b), 0xff);
}

#[test]
fn lcd_restart_discards_boot_hold() {
    for model in [
        Model::Dmg(DmgRevision::Rev0),
        Model::Dmg(DmgRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
    ] {
        let mut ppu = Ppu::new(model);
        ppu.apply_boot_state(model.dmg_revision());
        ppu.write_reg(0xff40, 0);
        ppu.write_reg(0xff40, 0x91);
        let mut interrupts = 0;
        ppu.step(79, &mut interrupts);
        assert_eq!((ppu.mode, ppu.mode_clock), (MODE_HBLANK, 79));
        ppu.step(1, &mut interrupts);
        assert_eq!((ppu.mode, ppu.mode_clock), (MODE_TRANSFER, 0));
    }
}

#[test]
fn lcd_restart_preserves_all_ten_vblank_lines() {
    let mut ppu = Ppu::default();
    ppu.apply_boot_state(Some(DmgRevision::RevC));
    assert!(ppu.cgb_line153_ly0_triggered);
    ppu.write_reg(0xff40, 0);
    ppu.write_reg(0xff40, 0x91);
    let mut interrupts = 0;
    for _ in 0..456 * 145 {
        ppu.step(1, &mut interrupts);
        if ppu.mode == MODE_VBLANK {
            break;
        }
    }
    assert_eq!((ppu.mode, ppu.ly), (MODE_VBLANK, 144));
    ppu.step(456 * 9, &mut interrupts);
    assert_eq!((ppu.mode, ppu.ly), (MODE_VBLANK, 153));
    ppu.step(456, &mut interrupts);
    assert_eq!((ppu.mode, ppu.ly), (MODE_OAM, 0));
}

#[test]
fn dmg_dma_vram_conflict_uses_the_combined_address() {
    let mut ppu = Ppu {
        lcdc: 0x91,
        mode: MODE_TRANSFER,
        mode_clock: 9,
        mode3_fetcher_state: 1,
        mode3_position_in_line: -8,
        oam_dma_current_dest: 1,
        ..Ppu::default()
    };
    ppu.vram[0][0x1800] = 0x12;
    ppu.vram[0][0x1820] = 0x34;
    ppu.dmg_oam_dma_vram_conflict(0x8020);
    assert_eq!(ppu.oam[0], 0x34);
    ppu.mode_clock = 1; // CPU-locked, but no PPU VRAM read yet.
    ppu.oam[0] = 0x56;
    ppu.dmg_oam_dma_vram_conflict(0x8020);
    assert_eq!(ppu.oam[0], 0x56);
    ppu.mode_clock = 9;
    ppu.mode3_fetcher_state = 6; // PUSH cannot overwrite DMA data.
    ppu.dmg_oam_dma_vram_conflict(0x8020);
    assert_eq!(ppu.oam[0], 0x56);
}

#[test]
fn stat_write_glitch_uses_the_shared_dmg_interrupt_line() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        let mut ppu = Ppu::new(model);
        ppu.lcdc = 0x91;
        ppu.mode = MODE_HBLANK;
        ppu.mode_clock = 10;
        ppu.stat = 0;
        ppu.lyc_eq_ly = false;
        let mut interrupts = 0;
        ppu.write_stat(0, &mut interrupts);
        assert_eq!(interrupts & 2, if model.is_dmg() { 2 } else { 0 });
        ppu.step(1, &mut interrupts);
        assert_eq!(ppu.read_stat(false) & 0x78, 0);

        // A source already holding STAT high blocks the spurious edge.
        ppu.write_stat(8, &mut interrupts);
        ppu.step(1, &mut interrupts);
        interrupts = 0;
        ppu.write_stat(0, &mut interrupts);
        assert_eq!(interrupts & 2, 0);

        // The LCD-enable interval reads as mode 0 but isn't HBlank.
        ppu.cgb_lcd_startup = true;
        ppu.write_stat(0, &mut interrupts);
        assert_eq!(interrupts & 2, 0);

        ppu.step(1, &mut interrupts);

        // Coincidence can still raise the glitch during that interval.
        ppu.lyc_eq_ly = true;
        ppu.write_stat(0, &mut interrupts);
        assert_eq!(interrupts & 2, if model.is_dmg() { 2 } else { 0 });
    }
}

#[test]
fn tuning_environment_is_captured_at_construction() {
    // A subprocess supplies environment before any PPU exists, without
    // mutating the environment of the multithreaded test harness.
    const CHILD: &str = "VIBEEMU_TEST_TUNING_SNAPSHOT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ppu::mode3_timing_tests::tuning_environment_is_captured_at_construction",
            ])
            .env(CHILD, "1")
            .env("VIBEEMU_DMG_MODE3_SCX_EVENT_T_BIAS", " -12 ")
            .env("VIBEEMU_DMG_HBLANK_RENDER_DELAY", "7")
            .env("VIBEEMU_DMG_BGP_USE_EVENT_MAP", "true")
            .env("VIBEEMU_DMG_WX_ACTIVATE_ON_POS6", "false")
            .env("VIBEEMU_DMG_MODE3_OBJECT_MATCH_BIAS", "3")
            .env("VIBEEMU_DMG_MODE3_OBJ_FETCH_SIM_DOTS", "20")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let ppu = Ppu::new(Model::default());
    let other = Ppu::new(Model::Cgb(CgbRevision::RevE));
    assert!(std::ptr::eq(ppu.tuning, other.tuning));
    assert_eq!(ppu.tuning.dmg_mode3_scx_event_t_bias, -12);
    assert_eq!(ppu.tuning.dmg_hblank_render_delay, 7);
    assert!(ppu.tuning.dmg_bgp_use_event_map);
    assert!(!ppu.tuning.dmg_wx_activate_on_pos6);
    assert_eq!(ppu.tuning.dmg_mode3_obj_fetch_sim_dots, 16);
    assert_eq!(ppu.dmg_sprite_match_x(8), 19);
}

fn assert_fifo_timing_equal(a: &Ppu, b: &Ppu) {
    assert_eq!(
        (
            a.mode3_position_in_line,
            a.mode3_lcd_x,
            a.mode3_bg_fifo,
            a.mode3_fetcher_state,
            a.mode3_render_delay,
            a.mode3_last_match_x,
            a.mode3_same_x_toggle
        ),
        (
            b.mode3_position_in_line,
            b.mode3_lcd_x,
            b.mode3_bg_fifo,
            b.mode3_fetcher_state,
            b.mode3_render_delay,
            b.mode3_last_match_x,
            b.mode3_same_x_toggle
        )
    );
    assert_eq!(
        (
            a.mode3_obj_fetch_active,
            a.mode3_obj_fetch_stage,
            a.mode3_obj_fetch_sprite_index
        ),
        (
            b.mode3_obj_fetch_active,
            b.mode3_obj_fetch_stage,
            b.mode3_obj_fetch_sprite_index
        )
    );
    assert_eq!(a.dmg_line_obj_size_16, b.dmg_line_obj_size_16);
    assert_eq!(a.dmg_line_bgp_at_pixel, b.dmg_line_bgp_at_pixel);
    assert_eq!(a.dmg_line_lcdc_at_pixel, b.dmg_line_lcdc_at_pixel);
    assert_eq!(a.dmg_line_mode3_t_at_pixel, b.dmg_line_mode3_t_at_pixel);
    assert_eq!(a.mode3_pop_event_count, b.mode3_pop_event_count);
    for (a, b) in a.mode3_pop_events.iter().zip(&b.mode3_pop_events) {
        assert_eq!((a.t, a.position_in_line), (b.t, b.position_in_line));
    }
}

#[test]
fn dmg_fifo_projection_matches_each_fetcher_phase() {
    let mut actual = Ppu::new(Model::default());
    let mut reference = Ppu::new(Model::default());
    for fifo in 1..=8u8 {
        for phase in 0..=6u8 {
            for scx in 0..8 {
                for requested in [1, 2, 4, 7, 8, 9, 16, 31, 64, 128] {
                    for ppu in [&mut actual, &mut reference] {
                        ppu.lcdc = 0x93;
                        ppu.scx = scx;
                        ppu.bgp = scx * 31;
                        ppu.begin_mode3_line();
                        ppu.dmg_begin_transfer_line();
                        ppu.mode = MODE_TRANSFER;
                        ppu.mode_clock = 24;
                        ppu.mode3_target_cycles = 252;
                        ppu.mode3_position_in_line = 8;
                        ppu.mode3_lcd_x = 9;
                        ppu.mode3_render_delay = 0;
                        ppu.mode3_bg_fifo = fifo;
                        ppu.mode3_fetcher_state = phase;
                    }
                    let dots = requested.min(actual.dmg_fifo_run_limit());
                    assert!(dots != 0);
                    actual.advance_dmg_fifo_run(dots);
                    for _ in 0..dots {
                        reference.mode_clock += 1;
                        reference.mode3_latch_sprite_attributes::<false>();
                    }
                    assert_fifo_timing_equal(&actual, &reference);
                    assert_eq!(actual.mode_clock, reference.mode_clock);
                }
            }
        }
    }
}

#[test]
fn batched_pop_events_preserve_capacity_overwrite() {
    for count in [
        0,
        MODE3_POP_EVENTS_MAX - 6,
        MODE3_POP_EVENTS_MAX - 1,
        MODE3_POP_EVENTS_MAX,
    ] {
        for requested in [1, 2, 7, 8, 16, 64] {
            let mut fast = Ppu::new(Model::default());
            let mut reference = Ppu::new(Model::default());
            for ppu in [&mut fast, &mut reference] {
                ppu.lcdc = 0x93;
                ppu.begin_mode3_line();
                ppu.dmg_begin_transfer_line();
                ppu.mode = MODE_TRANSFER;
                ppu.mode_clock = 24;
                ppu.mode3_target_cycles = 252;
                ppu.mode3_position_in_line = 8;
                ppu.mode3_lcd_x = 9;
                ppu.mode3_render_delay = 0;
                ppu.mode3_bg_fifo = 8;
                ppu.mode3_fetcher_state = 0;
                ppu.mode3_pop_event_count = count;
            }
            let dots = requested.min(fast.dmg_fifo_run_limit());
            fast.advance_dmg_fifo_run(dots);
            for _ in 0..dots {
                reference.mode_clock += 1;
                reference.mode3_latch_sprite_attributes::<false>();
            }
            assert_fifo_timing_equal(&fast, &reference);
            assert_eq!(fast.mode_clock, reference.mode_clock);
        }
    }
}

#[test]
fn stable_obj_size_captures_match_original_with_nondefault_tuning() {
    for capture_use_position in [false, true] {
        for (capture_bias, capture_phase_weight) in [(-5, 11), (5, -11)] {
            let mut tuning = PpuTuning::process_default().clone();
            tuning.dmg_obj_size_tuning.capture_use_position = capture_use_position;
            tuning.dmg_obj_size_tuning.capture_bias = capture_bias;
            tuning.dmg_obj_size_tuning.capture_phase_weight = capture_phase_weight;
            let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
            for (model, compat) in [
                (Model::Dmg(DmgRevision::RevC), false),
                (Model::Cgb(CgbRevision::RevB), false),
                (Model::Cgb(CgbRevision::RevB), true),
                (Model::Cgb(CgbRevision::RevE), true),
            ] {
                for line in [0, 1] {
                    for lcdc in [0x93, 0x97] {
                        let make_ppu = || {
                            let mut ppu = Ppu::new(model);
                            ppu.tuning = tuning;
                            ppu.set_dmg_compat_mode(compat);
                            ppu.write_reg(0xff40, 0);
                            for (sprite, x) in ppu
                                .oam
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .zip([0, 16, 88, 168])
                            {
                                sprite.copy_from_slice(&[16, x, x, 0]);
                            }
                            ppu.write_reg(0xff40, lcdc);
                            let mut interrupts = 0;
                            ppu.step_inner::<false>(454 * line + 80, &mut interrupts);
                            assert_eq!(
                                (ppu.ly, ppu.mode, ppu.mode_clock),
                                (line as u8, MODE_TRANSFER, 0)
                            );
                            ppu
                        };
                        let mut fast = make_ppu();
                        let mut reference = make_ppu();
                        for dot in 1..=fast.mode3_target_cycles {
                            // Start with the initialized captures, switch
                            // native/compat rendering while still stable,
                            // then exercise actual LCDC.2 transitions.
                            if model.is_cgb() && matches!(dot, 24 | 96) {
                                let compatible = if dot == 24 { !compat } else { compat };
                                fast.set_dmg_compat_mode(compatible);
                                reference.set_dmg_compat_mode(compatible);
                            }
                            if matches!(dot, 8 | 16 | 32 | 64) {
                                fast.write_reg(0xff40, fast.lcdc ^ 8);
                                reference.write_reg(0xff40, reference.lcdc ^ 8);
                            }
                            if dot == 20 {
                                assert!(fast.mode3_obj_size_stable);
                                let saved = serde_json::to_vec(&fast).unwrap();
                                fast = serde_json::from_slice(&saved).unwrap();
                                // Keep the same injected process tuning.
                                fast.tuning = tuning;
                                assert!(!fast.mode3_obj_size_stable);
                            }
                            if matches!(dot, 48 | 112) {
                                fast.write_reg(0xff40, fast.lcdc ^ 4);
                                reference.write_reg(0xff40, reference.lcdc ^ 4);
                            }
                            fast.mode_clock += 1;
                            reference.mode_clock += 1;
                            fast.mode3_latch_sprite_attributes::<true>();
                            reference.mode3_latch_sprite_attributes::<false>();
                            assert_fifo_timing_equal(&fast, &reference);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn stationary_obj_captures_match_every_phase_and_clamped_position() {
    for capture_use_position in [false, true] {
        for (capture_bias, capture_phase_weight) in [(2, 0), (-5, 11), (5, -11)] {
            let mut tuning = PpuTuning::process_default().clone();
            tuning.dmg_obj_size_tuning.capture_use_position = capture_use_position;
            tuning.dmg_obj_size_tuning.capture_bias = capture_bias;
            tuning.dmg_obj_size_tuning.capture_phase_weight = capture_phase_weight;
            let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
            let mut fast = Ppu::new(Model::Cgb(CgbRevision::RevE));
            let mut reference = Ppu::new(Model::Cgb(CgbRevision::RevE));
            for clock in 24..32 {
                for base in [-1, 0, 1, 7, 151, 158, 159, 160] {
                    for dots in [0, 1, 2, 3, 4, 7, 8, 9, 31, 255] {
                        for size in [false, true] {
                            for ppu in [&mut fast, &mut reference] {
                                ppu.tuning = tuning;
                                ppu.lcdc = 0x91 | (u8::from(size) << 2);
                                ppu.mode_clock = clock;
                                ppu.mode3_position_in_line = base - 8;
                                ppu.mode3_lcd_x = base as u16;
                                for (x, value) in ppu.dmg_line_obj_size_16.iter_mut().enumerate() {
                                    *value = x & 1 != 0;
                                }
                            }
                            fast.capture_obj_sizes_for_run::<false>(dots);
                            for _ in 0..dots {
                                reference.mode_clock += 1;
                                reference.mode3_latch_sprite_attributes::<false>();
                            }
                            assert_eq!(
                                fast.dmg_line_obj_size_16, reference.dmg_line_obj_size_16,
                                "position={capture_use_position}, bias={capture_bias}, weight={capture_phase_weight}, clock={clock}, base={base}, dots={dots}, size={size}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn raster_transfer_runs_preserve_tuned_captures_and_pixel_events() {
    for capture_use_position in [false, true] {
        for (capture_bias, capture_phase_weight) in [(2, 0), (-5, 11), (5, -11)] {
            let mut tuning = PpuTuning::process_default().clone();
            tuning.dmg_obj_size_tuning.capture_use_position = capture_use_position;
            tuning.dmg_obj_size_tuning.capture_bias = capture_bias;
            tuning.dmg_obj_size_tuning.capture_phase_weight = capture_phase_weight;
            let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
            for (model, compat) in [
                (Model::Dmg(DmgRevision::RevC), false),
                (Model::Cgb(CgbRevision::RevE), false),
                (Model::Cgb(CgbRevision::RevB), true),
            ] {
                let mut fast = Ppu::new(model);
                let mut reference = Ppu::new(model);
                for clock in 24..32 {
                    for position in [0, 7, 143, 151, 158] {
                        for requested in [1, 2, 4, 7, 13, 64] {
                            for ppu in [&mut fast, &mut reference] {
                                ppu.tuning = tuning;
                                ppu.set_dmg_compat_mode(compat);
                                ppu.lcdc = 0x91;
                                ppu.begin_mode3_line();
                                ppu.dmg_begin_transfer_line();
                                ppu.mode = MODE_TRANSFER;
                                ppu.stat_mode = MODE_TRANSFER;
                                ppu.stat_mode_delay = 0;
                                ppu.clock_hold_cycles = 0;
                                ppu.dmg_startup_cycle = None;
                                ppu.mode_clock = clock;
                                ppu.mode3_target_cycles = 400;
                                ppu.mode3_position_in_line = position;
                                ppu.mode3_lcd_x = (position + 1) as u16;
                                ppu.mode3_render_delay = 0;
                                ppu.mode3_bg_fifo = 8;
                                ppu.mode3_fetcher_state = 0;
                                // Leave distinct previous captures so an
                                // over-wide fill cannot pass unnoticed.
                                for (x, size) in ppu.dmg_line_obj_size_16.iter_mut().enumerate() {
                                    *size = x & 1 != 0;
                                }
                                ppu.write_reg(0xff40, 0x95);
                                ppu.stat_irq_dirty = false;
                            }
                            let dots = requested.min(fast.idle_dots());
                            assert_ne!(dots, 0, "raster runs must be certified");
                            let mut fast_if = 0;
                            let mut reference_if = 0;
                            assert!(!fast.step(dots, &mut fast_if));
                            assert!(!reference.step_inner::<false>(dots, &mut reference_if));
                            assert_eq!(fast_if, reference_if);
                            assert_eq!(fast.mode_clock, reference.mode_clock);
                            assert_fifo_timing_equal(&fast, &reference);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn nonvisible_transfer_runs_match_dot_state_and_event_capacity() {
    for capture_use_position in [false, true] {
        let mut tuning = PpuTuning::process_default().clone();
        tuning.dmg_obj_size_tuning.capture_use_position = capture_use_position;
        tuning.dmg_obj_size_tuning.capture_bias = -3;
        tuning.dmg_obj_size_tuning.capture_phase_weight = 9;
        let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
        for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevB)] {
            let mut fast = Ppu::new(model);
            let mut reference = Ppu::new(model);
            for position in [-16, -8, -7, -2, -1, 159] {
                for fifo in [0, 1, 4, 8] {
                    for phase in 0..=6 {
                        for delay in [0, 1, 4, 7] {
                            for count in [0, MODE3_POP_EVENTS_MAX - 1, MODE3_POP_EVENTS_MAX] {
                                for ppu in [&mut fast, &mut reference] {
                                    ppu.tuning = tuning;
                                    ppu.dmg_compat = model.is_cgb();
                                    ppu.lcdc = 0x91;
                                    ppu.begin_mode3_line();
                                    ppu.dmg_begin_transfer_line();
                                    ppu.mode = MODE_TRANSFER;
                                    ppu.stat_mode = MODE_TRANSFER;
                                    ppu.stat_mode_delay = 0;
                                    ppu.clock_hold_cycles = 0;
                                    ppu.dmg_startup_cycle = None;
                                    ppu.mode_clock = 24 + phase as u16;
                                    ppu.mode3_target_cycles = 400;
                                    ppu.mode3_position_in_line = position;
                                    ppu.mode3_lcd_x = if position < 0 { 0 } else { 160 };
                                    ppu.mode3_render_delay = delay;
                                    ppu.mode3_bg_fifo = fifo;
                                    ppu.mode3_fetcher_state = phase;
                                    ppu.mode3_pop_event_count = count;
                                    ppu.mode3_last_match_x = 255;
                                    for (x, size) in ppu.dmg_line_obj_size_16.iter_mut().enumerate()
                                    {
                                        *size = x & 1 != 0;
                                    }
                                    ppu.write_reg(0xff40, 0x95);
                                    ppu.stat_irq_dirty = false;
                                }
                                let dots = fast.dmg_nonvisible_run_limit().min(31);
                                if dots == 0 {
                                    continue;
                                }
                                let mut fast_if = 0;
                                let mut reference_if = 0;
                                assert!(!fast.step(dots, &mut fast_if));
                                assert!(!reference.step_inner::<false>(dots, &mut reference_if));
                                assert_eq!(fast_if, reference_if);
                                assert_eq!(fast.mode_clock, reference.mode_clock);
                                assert_fifo_timing_equal(&fast, &reference);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn obj_fetch_runs_preserve_each_partial_stage_and_bus_observation() {
    for model in [
        Model::Dmg(DmgRevision::RevC),
        Model::Mgb,
        Model::Cgb(CgbRevision::RevB),
        Model::Agb,
    ] {
        for live_lcdc in [false, true] {
            let mut tuning = PpuTuning::process_default().clone();
            tuning.dmg_obj_size_tuning.fetch_use_live_lcdc = live_lcdc;
            tuning.dmg_obj_size_tuning.fetch_t_bias = -11;
            tuning.dmg_obj_size_tuning.fetch_hi_t_delta = 19;
            tuning.dmg_obj_size_tuning.object_match_bias = 2;
            let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
            let mut fast = Ppu::new(model);
            let mut reference = Ppu::new(model);
            for lcdc in [0x93, 0x97] {
                for fine in 0..8 {
                    for stage in MODE3_OBJ_FETCH_STAGE_ATTR_0..=MODE3_OBJ_FETCH_STAGE_HIGH {
                        for requested in [1, 2, 5] {
                            for phase in [0, 4, 6] {
                                for fifo in [0, 1, 8] {
                                    for ppu in [&mut fast, &mut reference] {
                                        ppu.tuning = tuning;
                                        ppu.dmg_compat = model.is_cgb();
                                        ppu.lcdc = lcdc;
                                        ppu.scx = fine;
                                        ppu.ly = 9;
                                        ppu.begin_mode3_line();
                                        ppu.dmg_begin_transfer_line();
                                        ppu.mode = MODE_TRANSFER;
                                        ppu.mode_clock = 48;
                                        ppu.mode3_target_cycles = 300;
                                        ppu.mode3_position_in_line = 8;
                                        ppu.mode3_lcd_x = 9;
                                        ppu.mode3_obj_fetch_active = true;
                                        ppu.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_ATTR_0;
                                        ppu.mode3_obj_fetch_sprite_index = 1;
                                        ppu.line_sprites[1] = Sprite {
                                            x: 8,
                                            y: 0,
                                            oam_index: 1,
                                            ..Sprite::default()
                                        };
                                        ppu.oam[6] = 3;
                                        ppu.oam[7] = 0x40;
                                        ppu.render_vram_blocked = false;
                                        ppu.mgb_halted_dma_bus = None;
                                        ppu.vram[0].fill(0x5a);
                                        for _ in MODE3_OBJ_FETCH_STAGE_ATTR_0..stage {
                                            ppu.mode_clock += 1;
                                            ppu.mode3_latch_sprite_attributes::<false>();
                                        }
                                        // Observe between stages, then change each bus
                                        // before resuming. Earlier reads must remain latched.
                                        ppu.oam[6] = 5;
                                        ppu.oam[7] = 0;
                                        ppu.vram[0].fill(0xa5);
                                        ppu.set_render_vram_blocked(fine == 7);
                                        if model == Model::Mgb && fine == 3 {
                                            ppu.mgb_halted_dma_bus = Some([9, 0x40]);
                                        }
                                        ppu.mode3_bg_fifo = fifo;
                                        ppu.mode3_fetcher_state = phase;
                                        ppu.mode3_render_delay = u16::from(fine);
                                    }
                                    let dots = fast.advance_dmg_obj_fetch_run(requested);
                                    assert_eq!(dots, requested.min(u16::from(6 - stage)));
                                    for _ in 0..dots {
                                        reference.mode_clock += 1;
                                        reference.mode3_latch_sprite_attributes::<false>();
                                    }
                                    assert_fifo_timing_equal(&fast, &reference);
                                    assert_eq!(fast.line_sprites, reference.line_sprites);
                                    assert_eq!(fast.mode_clock, reference.mode_clock);
                                    assert_eq!(
                                        fast.mode3_obj_fetch_event_count,
                                        reference.mode3_obj_fetch_event_count
                                    );
                                    for (a, b) in fast
                                        .mode3_obj_fetch_events
                                        .iter()
                                        .zip(&reference.mode3_obj_fetch_events)
                                    {
                                        assert_eq!((a.t, a.val), (b.t, b.val));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn transfer_observation_deadlines_preserve_complete_state() {
    fn assert_complete_state(fast: &Ppu, reference: &Ppu) {
        let fast = serde_json::to_value(fast).unwrap();
        let reference = serde_json::to_value(reference).unwrap();
        for (field, expected) in reference.as_object().unwrap() {
            assert!(fast.get(field) == Some(expected), "PPU field {field}");
        }
    }

    for custom_tuning in [false, true] {
        let mut tuning = PpuTuning::process_default().clone();
        if custom_tuning {
            tuning.dmg_obj_size_tuning.capture_use_position = true;
            tuning.dmg_obj_size_tuning.capture_bias = -5;
            tuning.dmg_obj_size_tuning.capture_phase_weight = 11;
            tuning.dmg_obj_size_tuning.object_match_bias = 1;
            tuning.dmg_mode3_scx_start_delay_bias = 2;
        }
        let tuning: &'static PpuTuning = Box::leak(Box::new(tuning));
        for (model, compat) in [
            (Model::Dmg(DmgRevision::Rev0), false),
            (Model::Dmg(DmgRevision::RevC), false),
            (Model::Mgb, false),
            (Model::Sgb, false),
            (Model::Sgb2, false),
            (Model::Cgb(CgbRevision::Rev0), false),
            (Model::Cgb(CgbRevision::RevB), false),
            (Model::Cgb(CgbRevision::RevE), false),
            (Model::Cgb(CgbRevision::RevB), true),
            (Model::Cgb(CgbRevision::RevE), true),
            (Model::Agb0, false),
            (Model::Agb, true),
        ] {
            for line in [0, 1] {
                for fine_scroll in [0, 7] {
                    let make_ppu = || {
                        let mut ppu = Ppu::new(model);
                        ppu.tuning = tuning;
                        ppu.set_dmg_compat_mode(compat);
                        ppu.write_reg(0xff40, 0);
                        ppu.write_reg(0xff43, fine_scroll);
                        ppu.write_reg(0xff4a, 0);
                        ppu.write_reg(0xff4b, 79);
                        ppu.write_reg(0xff41, 0x78);
                        for (i, sprite) in ppu.oam.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            sprite.copy_from_slice(&[
                                16 + (i / 10) as u8 * 8,
                                [0, 8, 8, 24, 79, 80, 128, 160, 167, 255][i % 10],
                                i as u8,
                                (i as u8).wrapping_mul(37),
                            ]);
                        }
                        for (i, byte) in ppu.vram.iter_mut().flatten().enumerate() {
                            *byte = (i as u8).wrapping_mul(19).wrapping_add((i >> 8) as u8);
                        }
                        ppu.write_reg(0xff40, 0xf7);
                        ppu.step_inner::<false>(454 * line + 84, &mut 0);
                        if custom_tuning {
                            ppu.write_reg(0xff40, 0xf3);
                        }
                        ppu
                    };
                    let mut fast = make_ppu();
                    let mut reference = make_ppu();
                    let mut fast_if = 0;
                    let mut reference_if = 0;
                    for observation in 0..8 {
                        match observation {
                            1 => {
                                let value = fast.ly.wrapping_add(1);
                                fast.write_lyc(value, custom_tuning, &mut fast_if);
                                reference.write_lyc(value, custom_tuning, &mut reference_if);
                                assert_eq!(fast.idle_dots(), 0);
                            }
                            2 => {
                                fast.write_stat(0x78, &mut fast_if);
                                reference.write_stat(0x78, &mut reference_if);
                            }
                            3 => {
                                fast.queue_lcdc_write(fast.lcdc ^ 4, 2);
                                reference.queue_lcdc_write(reference.lcdc ^ 4, 2);
                                fast.write_reg(0xff43, 3);
                                reference.write_reg(0xff43, 3);
                                assert_eq!(fast.idle_dots(), 0);
                            }
                            4 => {
                                fast.write_reg(0xff4b, 0);
                                reference.write_reg(0xff4b, 0);
                            }
                            5 => {
                                fast.oam_dma_current_dest = 1;
                                reference.oam_dma_current_dest = 1;
                                fast.oam[2] = 0x77;
                                reference.oam[2] = 0x77;
                            }
                            6 => {
                                fast.oam_dma_current_dest = 0xa1;
                                reference.oam_dma_current_dest = 0xa1;
                                if model.is_cgb() {
                                    fast.set_dmg_compat_mode(!compat);
                                    reference.set_dmg_compat_mode(!compat);
                                }
                            }
                            _ => {}
                        }
                        let cycles = if observation == 0 {
                            let available = fast.idle_dots();
                            // A right-edge sprite can hold VRAM after the
                            // HBlank STAT edge. Batching stops before either
                            // the IRQ observation or transfer finalization.
                            let next_edge = reference
                                .hblank_irq_dot()
                                .min(reference.mode3_target_cycles - 1);
                            assert_eq!(fast.mode_clock + available + 1, next_edge);
                            assert!(available >= 8);
                            available
                        } else {
                            [0, 4, 7, 128, 257, 7, 456, 511][observation]
                        };
                        let hblank = fast.step(cycles, &mut fast_if);
                        let reference_hblank =
                            reference.step_inner::<false>(cycles, &mut reference_if);
                        assert_eq!(hblank, reference_hblank);
                        assert_eq!(fast_if, reference_if);
                        assert_complete_state(&fast, &reference);
                        #[cfg(feature = "ppu-trace")]
                        assert_eq!(
                            fast.debug_lcd_enable_timer,
                            reference.debug_lcd_enable_timer
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn transfer_batches_match_single_dots_across_lines() {
    for model in [
        Model::default(),
        Model::Cgb(CgbRevision::Rev0),
        Model::Cgb(CgbRevision::RevE),
    ] {
        let make_ppu = || {
            let mut ppu = Ppu::new(model);
            ppu.write_reg(0xFF40, 0xF7);
            ppu.write_reg(0xFF41, 0x78);
            ppu.write_reg(0xFF45, 2);
            ppu.write_reg(0xFF4B, 79);
            for (i, sprite) in ppu.oam.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                sprite.copy_from_slice(&[
                    16 + (i / 10) as u8 * 8,
                    [0, 1, 8, 8, 31, 72, 80, 160, 167, 255][i % 10],
                    i as u8,
                    (i as u8).wrapping_mul(37),
                ]);
            }
            for (i, byte) in ppu.vram.iter_mut().flatten().enumerate() {
                *byte = (i as u8).wrapping_mul(19).wrapping_add((i >> 8) as u8);
            }
            ppu.skip_startup_for_test();
            ppu
        };
        let mut fast = make_ppu();
        let mut reference = make_ppu();
        let mut fast_if = 0;
        let mut reference_if = 0;
        for cycles in [79, 2, 170, 2, 456, 1000, 60000, 10000, 65535] {
            let hblank = fast.step(cycles, &mut fast_if);
            let mut reference_hblank = false;
            for _ in 0..cycles {
                reference_hblank |= reference.step_inner::<false>(1, &mut reference_if);
            }
            assert_eq!(hblank, reference_hblank);
            assert_eq!(fast_if, reference_if);
            assert_eq!(fast.mode_clock, reference.mode_clock);
            assert_eq!(fast.frame_counter, reference.frame_counter);
            assert_eq!(fast.frame_ready(), reference.frame_ready());
            assert_eq!(fast.framebuffer(), reference.framebuffer());
            assert_fifo_timing_equal(&fast, &reference);
            for addr in [0xFF40, 0xFF41, 0xFF44, 0xFF45] {
                assert_eq!(fast.read_reg(addr), reference.read_reg(addr));
            }
        }
    }
}

#[test]
fn shared_pixel_fifo_matches_deque_through_wraps() {
    use std::collections::VecDeque;
    let mut actual = PixelFifo::<u32>::new();
    let mut reference = VecDeque::new();
    for i in 0..10_000 {
        match i % 113 {
            0 => {
                actual.clear();
                reference.clear();
            }
            1..=64 => {
                actual.push_back(i);
                if reference.len() < 32 {
                    reference.push_back(i);
                }
            }
            65..=88 => assert_eq!(actual.pop_front(), reference.pop_front()),
            _ => {
                actual.push_front(i);
                if reference.len() < 32 {
                    reference.push_front(i);
                }
            }
        }
        assert_eq!(actual.len(), reference.len());
        assert_eq!(actual.is_empty(), reference.is_empty());
    }
    while !reference.is_empty() {
        assert_eq!(actual.pop_front(), reference.pop_front());
    }
    assert_eq!(actual.pop_front(), None);
}

#[test]
fn shared_tile_rows_preserve_dmg_palettes_and_cgb_tags() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
    for compat in [false, true] {
        ppu.set_dmg_compat_mode(compat);
        for bgp in 0..=255u8 {
            for data in 0..256u16 {
                let lo = data as u8;
                let hi = lo.wrapping_mul(53).wrapping_add(bgp);
                // Alternate the two tag formats, including overlapping
                // palette bits, then change underlying palette colors.
                let cgb_key = u32::from(lo) | (u32::from(hi) << 8) | (u32::from(bgp & 7) << 16);
                ppu.copy_cached_tile_row::<true>(cgb_key, 0, 0, 0, 8);
                let key = u32::from(lo) | (u32::from(hi) << 8) | (u32::from(bgp) << 16) | (1 << 24);
                if data % 47 == 0 {
                    ppu.set_dmg_palette([u32::from(bgp), 0xabcdef, u32::from(data), 0x123456]);
                    ppu.write_reg(0xff68, 0x80);
                    ppu.write_reg(0xff69, bgp);
                    ppu.write_reg(0xff69, data as u8);
                }
                let first = usize::from(bgp & 7);
                ppu.copy_cached_tile_row::<true>(key, 0, 0, first, 8 - first);
                for x in 0..8 - first {
                    let bit = 7 - first - x;
                    let id = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
                    assert_eq!(
                        ppu.framebuffer[x],
                        ppu.dmg_bg_color_table[usize::from(bgp) * 4 + usize::from(id)]
                    );
                    assert_eq!(ppu.line_color_zero[x], id == 0);
                }
            }
        }
    }
}

#[test]
fn cached_rows_follow_palette_and_direct_vram_changes() {
    let mut actual = Ppu::new(Model::Cgb(CgbRevision::RevE));
    let mut reference = Ppu::new(Model::Cgb(CgbRevision::RevE));
    for iteration in 0..2048usize {
        for ppu in [&mut actual, &mut reference] {
            ppu.lcdc = 0xf3;
            ppu.mode3_lcdc_base = 0xf3;
            ppu.ly = (iteration % 144) as u8;
            ppu.scx = iteration as u8;
            ppu.scy = (iteration >> 3) as u8;
            ppu.wx = (iteration % 168) as u8;
            ppu.wy = 0;
            ppu.wy_matched = true;
            ppu.win_line_counter = (iteration >> 1) as u8;
            ppu.sprite_count = iteration % 2;
            ppu.line_sprites[0].x = 40;
            ppu.render_vram_blocked = iteration % 17 == 0;
            // Direct writes deliberately bypass any dirty-address tracking.
            // Repeated plane patterns exercise cache hits; palette updates
            // and colliding tags must never retain old pixels or zero flags.
            for (i, byte) in ppu.vram.iter_mut().flatten().enumerate() {
                *byte = (i as u8)
                    .wrapping_mul(13)
                    .wrapping_add((iteration / 8) as u8);
            }
            if iteration % 5 == 0 {
                ppu.write_reg(0xff68, 0x80 | (iteration as u8 & 0x3f));
                ppu.write_reg(0xff69, iteration as u8);
                ppu.write_reg(0xff69, (iteration >> 3) as u8);
            }
        }
        actual.render_cgb_bg_window_scanline_with_mode3_lcdc();
        reference.render_bg_window_scanline_lcdc_fetcher_dots();
        assert_eq!(
            actual.framebuffer, reference.framebuffer,
            "iteration={iteration}"
        );
        assert_eq!(actual.line_color_zero, reference.line_color_zero);
        assert_eq!(actual.line_priority, reference.line_priority);
        assert_eq!(actual.cgb_line_obj_enabled, reference.cgb_line_obj_enabled);
        assert_eq!(actual.win_line_counter, reference.win_line_counter);
    }
}

#[test]
fn paired_oam_scan_matches_dot_phases() {
    for model in [
        Model::Dmg(DmgRevision::Rev0),
        Model::default(),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for seed in 0..512usize {
            let make = || {
                let mut ppu = Ppu::new(model);
                ppu.ly = (seed % 154) as u8;
                ppu.lcdc = 0x80 | (seed as u8 & 4);
                for (i, byte) in ppu.oam.iter_mut().enumerate() {
                    *byte = (i as u8).wrapping_mul(29).wrapping_add(seed as u8);
                }
                if seed % 4 == 0 {
                    // Saturate the ten-OBJ limit while retaining the final
                    // bus/scan state for the remaining invisible selections.
                    for sprite in ppu.oam.as_chunks_mut::<4>().0 {
                        sprite[0] = ppu.ly + 16;
                    }
                }
                ppu
            };
            let mut actual = make();
            let mut reference = make();
            let mut clock = 0;
            let mut iteration = 0;
            while clock < 80 {
                clock = (clock + [1, 2, 4, 7, 16, 33][(iteration + seed) % 6]).min(80);
                for ppu in [&mut actual, &mut reference] {
                    ppu.mode_clock = clock;
                    ppu.oam_dma_current_dest = if (iteration + seed) % 7 == 0 {
                        (clock % 160 + 1) as u8
                    } else {
                        0xa1
                    };
                    if (iteration + seed) % 3 == 0 {
                        ppu.lcdc ^= 4;
                    }
                    ppu.oam[iteration % OAM_SIZE] = iteration as u8;
                }
                actual.oam_scan_advance();
                reference.oam_scan_advance_dots();
                assert_eq!(
                    (
                        actual.oam_scan_dot,
                        actual.oam_scan_index,
                        actual.oam_scan_phase
                    ),
                    (
                        reference.oam_scan_dot,
                        reference.oam_scan_index,
                        reference.oam_scan_phase
                    )
                );
                assert_eq!(
                    (
                        actual.mode2_y_bus,
                        actual.mode2_x_bus,
                        actual.oam_scan_entry_y,
                        actual.oam_scan_entry_visible
                    ),
                    (
                        reference.mode2_y_bus,
                        reference.mode2_x_bus,
                        reference.oam_scan_entry_y,
                        reference.oam_scan_entry_visible
                    )
                );
                assert_eq!(actual.sprite_count, reference.sprite_count);
                for (a, b) in actual.line_sprites.iter().zip(&reference.line_sprites) {
                    assert_eq!((a.x, a.y, a.oam_index), (b.x, b.y, b.oam_index));
                }
                iteration += 1;
            }
        }
    }
}

#[test]
fn dmg_palette_write_sampling_affects_only_the_transition_pixel() {
    for fine_scroll in 0..8 {
        let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
        ppu.lcdc = 0x91;
        ppu.mode3_lcdc_base = 0x91;
        ppu.mode = MODE_TRANSFER;
        ppu.mode3_target_cycles = MODE3_CYCLES + fine_scroll;
        ppu.scx = fine_scroll as u8;
        ppu.dmg_line_bgp_base = 0xe4;
        ppu.bgp = 0xe4;
        // Renderer dots 30 and 15 under the regular-line fetch origin,
        // which leads the bus-visible mode-3 origin by two dots.
        ppu.mode_clock = 28 + fine_scroll;
        ppu.write_reg(0xff47, 0x1b);
        assert_eq!(ppu.dmg_bgp_for_pixel(14), 0xe4);
        assert_eq!(ppu.dmg_bgp_for_pixel(15), 0xff);
        assert_eq!(ppu.dmg_bgp_for_pixel(16), 0x1b);
        for (sample, expected) in [
            (DmgBgpWriteSample::Previous, 0xe4),
            (DmgBgpWriteSample::Written, 0x1b),
        ] {
            ppu.set_dmg_bgp_write_sample(sample);
            assert_eq!(ppu.dmg_bgp_for_pixel(14), 0xe4);
            assert_eq!(ppu.dmg_bgp_for_pixel(15), expected);
            assert_eq!(ppu.dmg_bgp_for_pixel(16), 0x1b);
        }
        ppu.set_dmg_bgp_write_sample(DmgBgpWriteSample::BitwiseOr);

        ppu.dmg_bgp_event_count = 0;
        ppu.mode_clock = 13 + fine_scroll;
        ppu.write_reg(0xff47, 0x1b);
        assert_eq!(ppu.dmg_bgp_for_pixel(0), 0x1b);
    }
}

#[test]
fn dmg_last_pixel_retains_its_fetched_color_through_the_palette_write_dot() {
    let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
    ppu.write_reg(0xff40, 0x91);
    ppu.skip_startup_for_test();
    ppu.write_reg(0xff47, 0);
    ppu.vram[0][0x1800 + 19] = 1;
    ppu.vram[0][16] = 1;
    let mut interrupts = 0;
    ppu.step(MODE2_CYCLES + MODE3_CYCLES, &mut interrupts);
    assert_eq!((ppu.mode, ppu.mode_clock), (MODE_HBLANK, 0));
    // The last pixel is color 1. Later VRAM writes cannot alter the
    // color index that the palette sees on the boundary dot.
    ppu.vram[0][16] = 0;
    let white = ppu.dmg_palette[0];
    let black = ppu.dmg_palette[3];
    ppu.write_reg(0xff47, 0x0c);
    assert_eq!(&ppu.framebuffer[158..160], &[white, black]);
    ppu.step(1, &mut interrupts);
    ppu.write_reg(0xff47, 0);
    assert_eq!(ppu.framebuffer[159], black);
}

#[test]
fn lcd_enable_uses_a_short_first_line_without_oam_scan() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        for fine_scroll in 0..8 {
            let mut ppu = Ppu::new(model);
            ppu.write_reg(0xff40, 0);
            ppu.write_reg(0xff43, fine_scroll);
            ppu.oam[..4].copy_from_slice(&[16, 8, 0, 0]);
            ppu.write_reg(0xff40, 0x91);
            let mut interrupts = 0;
            ppu.step(79, &mut interrupts);
            assert_eq!((ppu.ly, ppu.mode), (0, MODE_HBLANK));
            ppu.step(1, &mut interrupts);
            assert_eq!((ppu.ly, ppu.mode), (0, MODE_TRANSFER));
            assert_eq!(ppu.sprite_count, 0);
            ppu.step(172 + u16::from(fine_scroll), &mut interrupts);
            assert_eq!(ppu.mode, MODE_HBLANK);
            ppu.step(202 - u16::from(fine_scroll), &mut interrupts);
            assert_eq!((ppu.ly, ppu.mode, ppu.mode_clock), (1, MODE_OAM, 0));
            ppu.step(456, &mut interrupts);
            assert_eq!((ppu.ly, ppu.mode, ppu.mode_clock), (2, MODE_OAM, 0));
        }
    }
}

#[test]
fn dmg_bus_locks_and_stat_change_on_different_dots() {
    let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
    ppu.lcdc = 0x91;
    ppu.skip_startup_for_test();
    let mut interrupts = 0;
    ppu.step(77, &mut interrupts);
    assert!(ppu.vram_read_accessible());
    assert!(!ppu.oam_write_accessible());
    ppu.step(1, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 3, MODE_OAM);
    assert!(!ppu.vram_read_accessible());
    assert!(!ppu.oam_read_accessible());
    assert!(ppu.oam_write_accessible());
    ppu.step(2 + 170, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 3, MODE_TRANSFER);
    assert!(!ppu.vram_read_accessible());
    assert!(!ppu.oam_read_accessible());
    ppu.step(1, &mut interrupts);
    assert_eq!(ppu.mode, MODE_TRANSFER);
    assert_eq!(ppu.read_stat(false) & 3, MODE_HBLANK);
    assert!(ppu.vram_read_accessible());
    assert!(ppu.oam_read_accessible());
}

#[test]
fn accessible_oam_write_at_scan_entry_corrupts_row_zero() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        for mode in [MODE_HBLANK, MODE_VBLANK] {
            for lead in [1, 2, 3] {
                let mut ppu = Ppu::new(model);
                ppu.lcdc = 0x91;
                ppu.mode = mode;
                ppu.ly = if mode == MODE_VBLANK { 153 } else { 10 };
                ppu.mode0_target_cycles = 204;
                ppu.mode_clock = if mode == MODE_VBLANK { 456 } else { 204 } - lead;
                let first = [0x0f, 0xf0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
                ppu.oam[..8].copy_from_slice(&first);
                ppu.oam[8..16].copy_from_slice(&[0x3c, 0xc3, 0x56, 0x65, 0x78, 0x87, 0x9a, 0xa9]);
                ppu.write_oam_byte(0xfe0a, 0x96);
                assert_eq!(ppu.oam[10], 0x96);
                let expected = if model.is_dmg() && lead <= 2 {
                    [0x1e, 0xe1, 0x96, 0x65, 0x78, 0x87, 0x9a, 0xa9]
                } else {
                    first
                };
                assert_eq!(
                    &ppu.oam[..8],
                    &expected,
                    "{model:?}, mode {mode}, lead {lead}"
                );
            }
        }
    }
}

#[test]
fn accessible_oam_write_at_scan_end_uses_last_row() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        let mut ppu = Ppu::new(model);
        ppu.lcdc = 0x91;
        ppu.mode = MODE_OAM;
        ppu.mode_clock = 78;
        ppu.oam[8..16].fill(0xff);
        ppu.oam[0x98..0xa0].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
        ppu.write_oam_byte(0xfe0a, 0xab);
        let expected = if model.is_dmg() {
            [0x11, 0x22, 0xab, 0x55, 0x55, 0x66, 0x77, 0x88]
        } else {
            [0xff, 0xff, 0xab, 0xff, 0xff, 0xff, 0xff, 0xff]
        };
        assert_eq!(&ppu.oam[8..16], &expected);
    }
}

#[test]
fn vblank_ly_reads_advance_before_each_physical_scanline() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        let mut ppu = Ppu::new(model);
        ppu.lcdc = 0x91;
        ppu.mode = MODE_VBLANK;
        let lead = if model.is_cgb() { 2 } else { 4 };
        for line in 144..153 {
            ppu.ly = line;
            ppu.mode_clock = MODE1_CYCLES - lead - 2;
            assert_eq!(ppu.read_ly(false), line);
            ppu.mode_clock += 1;
            let transition = if model.is_cgb() {
                line & (line + 1)
            } else {
                line
            };
            assert_eq!(ppu.read_ly(false), transition);
            ppu.mode_clock += 1;
            assert_eq!(ppu.read_ly(false), line + 1);
            assert_eq!(ppu.ly, line, "read phase must not advance the physical PPU");
        }
    }
}

#[test]
fn dmg_line_comparator_blanks_before_the_mode2_interrupt() {
    let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
    ppu.lcdc = 0x91;
    ppu.mode = MODE_HBLANK;
    ppu.mode_clock = 199;
    ppu.mode0_target_cycles = 204;
    ppu.ly = 5;
    ppu.ly_for_comparison = 5;
    ppu.lyc = 5;
    ppu.stat = 0x20;
    ppu.update_lyc_compare();
    assert_ne!(ppu.read_stat(false) & 4, 0);
    let mut interrupts = 0;
    ppu.step(1, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 0);
    ppu.write_reg(0xff45, 6);
    assert_eq!(ppu.read_stat(false) & 4, 0);
    assert_eq!(interrupts & 2, 0);
    ppu.step(2, &mut interrupts);
    assert_eq!(ppu.mode, MODE_HBLANK);
    assert_eq!(interrupts & 2, 2);
    ppu.step(2, &mut interrupts);
    assert_eq!((ppu.mode, ppu.ly), (MODE_OAM, 6));
    assert_ne!(ppu.read_stat(false) & 4, 0);

    ppu.set_mode(MODE_VBLANK);
    ppu.ly = 153;
    ppu.mode_clock = 452;
    assert_eq!(ppu.read_stat(false) & 3, MODE_VBLANK);
    ppu.step(2, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 3, MODE_HBLANK);
}

#[test]
fn restarted_dmg_fetcher_batches_match_single_dots() {
    for model in [
        Model::Dmg(DmgRevision::RevC),
        Model::Cgb(CgbRevision::RevB),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for fine_scroll in 0..8 {
            let make_ppu = || {
                let mut ppu = Ppu::new(model);
                if model.is_cgb() {
                    ppu.apply_dmg_compatibility_palettes();
                }
                ppu.write_reg(0xff40, 0);
                ppu.write_reg(0xff43, fine_scroll);
                ppu.write_reg(0xff40, 0x91);
                ppu
            };
            let mut fast = make_ppu();
            let mut reference = make_ppu();
            let mut fast_if = 0;
            let mut reference_if = 0;
            // Cross both first-line and ordinary fetcher origins, and
            // write SCY in the two-dot window preceding STAT mode 3.
            for cycles in [454 + 78, 2, 170, 2, 456, 2048] {
                let hblank = fast.step(cycles, &mut fast_if);
                let mut reference_hblank = false;
                for _ in 0..cycles {
                    reference_hblank |= reference.step_inner::<false>(1, &mut reference_if);
                }
                assert_eq!(hblank, reference_hblank);
                assert_eq!(fast_if, reference_if);
                assert_eq!(
                    (fast.mode, fast.mode_clock),
                    (reference.mode, reference.mode_clock)
                );
                assert_fifo_timing_equal(&fast, &reference);
                assert_eq!(fast.framebuffer(), reference.framebuffer());
                if cycles == 454 + 78 {
                    fast.write_reg(0xff42, 8);
                    reference.write_reg(0xff42, 8);
                }
            }
        }
    }
}

#[test]
fn dmg_line_153_blanks_coincidence_between_matches() {
    let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
    ppu.skip_startup_for_test();
    ppu.lcdc = 0x91;
    ppu.mode = MODE_VBLANK;
    ppu.ly = 153;
    ppu.ly_for_comparison = 153;
    ppu.lyc = 153;
    ppu.stat = 0x40;
    ppu.update_lyc_compare();
    let mut interrupts = 0;
    ppu.step(3, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 4);
    interrupts = 0;
    ppu.step(1, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 0);
    ppu.write_lyc(153, false, &mut interrupts);
    assert_eq!(interrupts & 2, 0, "LYC=153 cannot retrigger in the gap");
    ppu.write_lyc(0, false, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 0);
    assert_eq!(interrupts & 2, 0, "LYC=0 must wait for the comparator");
    ppu.step(3, &mut interrupts);
    assert_eq!(interrupts & 2, 0);
    ppu.step(1, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 4);
    assert_eq!(
        interrupts & 2,
        0,
        "matching on both sides holds the IRQ line high"
    );
    ppu.write_lyc(1, false, &mut interrupts);
    ppu.write_lyc(0, false, &mut interrupts);
    assert_eq!(interrupts & 2, 2, "a valid mismatch releases the IRQ line");
}

#[test]
fn lyc_write_latches_an_edge_before_hblank_comparison_ends() {
    let mut ppu = Ppu::new(Model::Dmg(DmgRevision::RevC));
    ppu.skip_startup_for_test();
    ppu.lcdc = 0x91;
    ppu.mode = MODE_HBLANK;
    ppu.ly = 1;
    ppu.ly_for_comparison = 1;
    ppu.lyc = 255;
    ppu.stat = 0x40;
    ppu.mode0_target_cycles = 204;
    ppu.mode_clock = 198;
    ppu.update_lyc_compare();
    let mut interrupts = 0;
    ppu.write_lyc(1, false, &mut interrupts);
    assert_eq!(interrupts & 2, 2, "write asserts IRQ before the next dot");
    ppu.step(2, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 0);
    assert_eq!(interrupts & 2, 2, "blanking must not erase a latched IRQ");
    interrupts = 0;
    ppu.write_lyc(1, false, &mut interrupts);
    assert_eq!(interrupts & 2, 0);
    ppu.write_lyc(2, false, &mut interrupts);
    assert_eq!(interrupts & 2, 0);
    ppu.step(4, &mut interrupts);
    assert_eq!(ppu.read_stat(false) & 4, 4);
    assert_eq!(
        interrupts & 2,
        0,
        "the closed comparator retained the previous match"
    );
}

#[test]
fn cgb_lyc_write_conflicts_match_in_batched_and_single_dot_steps() {
    // These are the three boundary cases in Wilbertpol's ly_lyc_write-C:
    // establish a match before the latch closes, write during the closed
    // interval, and remove a match while the new line is being latched.
    for (clock, old_lyc, new_lyc, expected_irq) in
        [(194, 240, 1, 2), (198, 240, 1, 0), (202, 2, 240, 2)]
    {
        for batched in [false, true] {
            let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
            ppu.skip_startup_for_test();
            ppu.lcdc = 0x91;
            ppu.mode = MODE_HBLANK;
            ppu.mode_clock = clock;
            ppu.mode0_target_cycles = 204;
            ppu.ly = 1;
            ppu.ly_for_comparison = 1;
            ppu.lyc = old_lyc;
            ppu.stat = 0x40;
            ppu.update_lyc_compare();
            let mut interrupts = 0;
            ppu.write_lyc(new_lyc, false, &mut interrupts);
            assert_eq!(interrupts & 2, 0, "the write has not settled yet");
            if batched {
                ppu.step(12, &mut interrupts);
            } else {
                for _ in 0..12 {
                    ppu.step(1, &mut interrupts);
                }
            }
            assert_eq!(ppu.lyc, new_lyc);
            assert_eq!(interrupts & 2, expected_irq, "write at HBlank dot {clock}");
        }
    }
}

#[test]
fn transfer_comparator_matches_dot_reference_with_pending_writes() {
    for model in [
        Model::Dmg(DmgRevision::Rev0),
        Model::Dmg(DmgRevision::RevA),
        Model::Dmg(DmgRevision::RevB),
        Model::Dmg(DmgRevision::RevC),
        Model::Mgb,
        Model::Sgb,
        Model::Sgb2,
        Model::Cgb(CgbRevision::Rev0),
        Model::Cgb(CgbRevision::RevA),
        Model::Cgb(CgbRevision::RevB),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevD),
        Model::Cgb(CgbRevision::RevE),
        Model::Agb0,
        Model::Agb,
    ] {
        for (compat, double_speed) in [(false, false), (false, true), (true, false), (true, true)] {
            if !model.is_cgb() && (compat || double_speed) {
                continue;
            }
            let make_ppu = || {
                let mut ppu = Ppu::new(model);
                ppu.set_dmg_compat_mode(compat);
                ppu.write_reg(0xff40, 0);
                ppu.write_reg(0xff40, 0x91);
                // Start on the first ordinary line, after LCD-enable timing.
                ppu.on_lcd_enable(double_speed);
                ppu.step_inner::<false>(454 + 80, &mut 0);
                assert_eq!((ppu.ly, ppu.mode, ppu.mode_clock), (1, MODE_TRANSFER, 0));
                // A harmless OBJ-enable event forces transfer onto the dot
                // fallback, where the comparator optimization is exercised.
                ppu.write_reg(0xff40, 0x93);
                ppu.write_reg(0xff45, 255);
                ppu.write_reg(0xff41, 0x40);
                ppu
            };
            let mut fast = make_ppu();
            let mut reference = make_ppu();
            let mut fast_if = 0;
            let mut reference_if = 0;
            fast.write_lyc(1, double_speed, &mut fast_if);
            reference.write_lyc(1, double_speed, &mut reference_if);
            let write_delay = if model.is_cgb() {
                if double_speed { 2 } else { 3 }
            } else {
                0
            };
            // Check the externally observable write latency explicitly, so
            // this test is not only a comparison of shared implementation.
            assert_eq!(fast.read_stat(double_speed) & 4 != 0, write_delay == 0);
            assert_eq!(fast_if & 2 != 0, write_delay == 0);
            let irq_delay = if model.is_cgb() && !double_speed {
                5
            } else {
                write_delay
            };
            for dot in 1..=5 {
                fast.step(1, &mut fast_if);
                reference.step_inner::<false>(1, &mut reference_if);
                assert_eq!(fast.read_stat(double_speed) & 4 != 0, dot >= write_delay);
                assert_eq!(
                    fast_if & 2 != 0,
                    dot >= irq_delay,
                    "{model:?} double_speed={double_speed} dot={dot}"
                );
                assert_eq!(fast_if, reference_if);
            }
            // Cross transfer/HBlank and HBlank/OAM with writes on adjacent
            // dots, including overlapping queued writes and STAT changes.
            for dot in 0..456 {
                fast_if = 0;
                reference_if = 0;
                if matches!(dot, 0..=8 | 163..=177 | 366..=378) {
                    let lyc = match dot % 3 {
                        0 => fast.ly,
                        1 => fast.ly.wrapping_add(1),
                        _ => 255,
                    };
                    fast.write_lyc(lyc, double_speed, &mut fast_if);
                    reference.write_lyc(lyc, double_speed, &mut reference_if);
                }
                if matches!(dot, 16..=19 | 168..=171 | 368..=371) {
                    let stat = if dot & 1 == 0 { 0 } else { 0x78 };
                    fast.write_stat(stat, &mut fast_if);
                    reference.write_stat(stat, &mut reference_if);
                }
                let fast_hblank = fast.step(1, &mut fast_if);
                let reference_hblank = reference.step_inner::<false>(1, &mut reference_if);
                assert_eq!(fast_hblank, reference_hblank);
                assert_eq!(fast_if, reference_if, "{model:?}, dot={dot}");
                assert_eq!(
                    (
                        fast.mode,
                        fast.mode_clock,
                        fast.ly,
                        fast.ly_for_comparison,
                        fast.lyc,
                        fast.lyc_eq_ly,
                        fast.stat_irq_line,
                        fast.stat_irq_dirty,
                        fast.pending_reg_write_count,
                        fast.read_stat(double_speed),
                    ),
                    (
                        reference.mode,
                        reference.mode_clock,
                        reference.ly,
                        reference.ly_for_comparison,
                        reference.lyc,
                        reference.lyc_eq_ly,
                        reference.stat_irq_line,
                        reference.stat_irq_dirty,
                        reference.pending_reg_write_count,
                        reference.read_stat(double_speed),
                    ),
                    "{model:?}, compat={compat}, double_speed={double_speed}, dot={dot}"
                );
            }
        }
    }
}

#[test]
fn line_153_zero_comparison_uses_model_timing() {
    for model in [Model::Dmg(DmgRevision::RevC), Model::Cgb(CgbRevision::RevE)] {
        for batched in [false, true] {
            let mut ppu = Ppu::new(model);
            ppu.skip_startup_for_test();
            ppu.lcdc = 0x91;
            ppu.mode = MODE_VBLANK;
            ppu.ly = 153;
            ppu.ly_for_comparison = 153;
            ppu.lyc = 0;
            ppu.stat = 0x40;
            ppu.update_lyc_compare();
            let mut interrupts = 0;
            let compare_at = 8;
            if batched {
                ppu.step(compare_at - 1, &mut interrupts);
            } else {
                for _ in 0..compare_at - 1 {
                    ppu.step(1, &mut interrupts);
                }
            }
            assert_eq!(ppu.read_ly(false), 0);
            assert_eq!(ppu.read_stat(false) & 4, 0);
            assert_eq!(interrupts & 2, 0);
            ppu.step(1, &mut interrupts);
            assert_eq!(ppu.read_stat(false) & 4, 4);
            assert_eq!(interrupts & 2, 2);
            interrupts = 0;
            ppu.step(MODE1_CYCLES - compare_at, &mut interrupts);
            assert_eq!(ppu.ly, 0);
            assert_eq!(
                interrupts & 2,
                0,
                "line zero must not trigger a second edge"
            );
        }
    }
}

#[test]
fn native_lcdc_tile_select_corrupts_only_the_bitplane_being_read() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        for double_speed in [false, true] {
            // First tile: name at dot 5, low plane at 7, high plane at 9.
            // Unsigned data is blank; signed data is solid color 3. The
            // tile number 0x55 makes a corrupted plane alternate its bits.
            for (fetch_dot, expected) in [
                (5, [3; 8]),
                (6, [3; 8]),
                (7, [2, 3, 2, 3, 2, 3, 2, 3]),
                (8, [2; 8]),
                (9, [0, 2, 0, 2, 0, 2, 0, 2]),
                (10, [0; 8]),
            ] {
                let mut ppu = Ppu::new(Model::Cgb(revision));
                ppu.lcdc = 0x91;
                ppu.mode3_lcdc_base = 0x91;
                ppu.mode = MODE_TRANSFER;
                ppu.scx = 0;
                ppu.scy = 0;
                ppu.ly = 0;
                ppu.vram[0][BG_MAP_0_BASE..BG_MAP_1_BASE].fill(0x55);
                ppu.vram[0][0x1550..0x1560].fill(0xff);
                ppu.cgb_bg_color_table[..4].copy_from_slice(&[0, 1, 2, 3]);
                ppu.on_lcd_enable(false);
                // Change CPU speed after LCD enable to ensure write phase
                // follows the current speed, not the LCD's startup phase.
                ppu.on_speed_switch(double_speed);
                ppu.mode_clock = fetch_dot - u16::from(!double_speed);
                ppu.write_reg(0xff40, 0x81);
                ppu.render_bg_window_scanline_lcdc_fetcher();
                assert_eq!(
                    ppu.framebuffer[..8],
                    expected,
                    "{revision:?}, double_speed={double_speed}, fetch_dot={fetch_dot}"
                );
            }
        }
    }
}

#[test]
fn cgb_static_spans_match_dot_fetcher() {
    let mut actual = Ppu::new(Model::Cgb(CgbRevision::RevE));
    let mut expected = Ppu::new(Model::Cgb(CgbRevision::RevE));
    let mut random = 0x12345678u32;
    for byte in actual.vram.iter_mut().flatten() {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        *byte = random as u8;
    }
    expected.vram = actual.vram;
    for ppu in [&mut actual, &mut expected] {
        for (i, color) in ppu.cgb_bg_color_table.iter_mut().enumerate() {
            *color = (i as u32 + 1) * 0x010203;
        }
    }
    // Every SCX/WX combination, both tile addressing modes and maps,
    // all palette/flip/priority attributes, VRAM banks, and blocked VRAM.
    for lcdc in [0x83, 0xb3, 0xe7, 0xff] {
        for window_visible in [false, true] {
            for scx in 0..=255u8 {
                for wx in 0..=255u8 {
                    for ppu in [&mut actual, &mut expected] {
                        ppu.mode3_lcdc_base = lcdc;
                        ppu.lcdc = lcdc;
                        ppu.scx = scx;
                        ppu.scy = scx.wrapping_mul(17).wrapping_add(wx);
                        ppu.wx = wx;
                        ppu.ly = scx % 144;
                        ppu.wy_matched = window_visible;
                        ppu.wy = if window_visible { ppu.ly } else { ppu.ly + 1 };
                        ppu.win_line_counter = wx.wrapping_add(scx);
                        ppu.sprite_count = usize::from(scx & 1);
                        ppu.line_sprites[0].x = -4;
                        ppu.render_vram_blocked = scx % 17 == 0;
                        ppu.mode3_target_cycles = MODE3_CYCLES;
                        ppu.line_priority.fill(true);
                        ppu.line_color_zero.fill(false);
                        ppu.cgb_line_obj_enabled.fill(false);
                        let row = usize::from(ppu.ly) * SCREEN_WIDTH;
                        ppu.framebuffer[row..row + SCREEN_WIDTH].fill(0xdeadbeef);
                    }
                    actual.render_cgb_bg_window_scanline_with_mode3_lcdc();
                    expected.render_bg_window_scanline_lcdc_fetcher_dots();
                    let row = usize::from(actual.ly) * SCREEN_WIDTH;
                    assert_eq!(
                        actual.framebuffer[row..row + SCREEN_WIDTH],
                        expected.framebuffer[row..row + SCREEN_WIDTH],
                        "LCDC={lcdc:02x} SCX={scx} WX={wx}"
                    );
                    assert_eq!(actual.line_priority, expected.line_priority);
                    assert_eq!(actual.line_color_zero, expected.line_color_zero);
                    assert_eq!(actual.cgb_line_obj_enabled, expected.cgb_line_obj_enabled);
                    assert_eq!(actual.win_line_counter, expected.win_line_counter);
                }
            }
        }
    }
}

#[test]
fn cgb_raster_transactions_match_dot_fetcher() {
    let mut actual = Ppu::new(Model::Cgb(CgbRevision::RevE));
    let mut expected = Ppu::new(Model::Cgb(CgbRevision::RevE));
    let mut random = 0x9a367fe1u32;
    for byte in actual.vram.iter_mut().flatten() {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        *byte = random as u8;
    }
    expected.vram = actual.vram;
    for ppu in [&mut actual, &mut expected] {
        for (i, color) in ppu.cgb_bg_color_table.iter_mut().enumerate() {
            *color = (i as u32 + 1) * 0x020103;
        }
    }
    // Sweep every event dot through both bitplane reads and pixel output,
    // including duplicate-time edges, map/OBJ changes, SCX tile-address
    // changes, offscreen windows, flips, both banks and blocked VRAM.
    for scx in 0..8u8 {
        for sprites in 0..3 {
            for first_event in 0..224u16 {
                for pattern in 0..8 {
                    for ppu in [&mut actual, &mut expected] {
                        let lcdc = if matches!(pattern, 3 | 4 | 6 | 7) {
                            0xb3
                        } else {
                            0x93
                        };
                        ppu.lcdc = lcdc;
                        ppu.mode3_lcdc_base = lcdc;
                        ppu.mode3_lcdc_event_count = if pattern == 2 { 64 } else { 4 };
                        for (i, event) in ppu.mode3_lcdc_events[..ppu.mode3_lcdc_event_count]
                            .iter_mut()
                            .enumerate()
                        {
                            event.t = first_event + i as u16 * if pattern == 1 { 0 } else { 3 };
                            event.val = lcdc
                                ^ if pattern >= 4 {
                                    [0x30, 0x48, 0x7a, 0][i & 3]
                                } else {
                                    [0x10, 0x08, 0x1a, 0][i & 3]
                                };
                        }
                        ppu.scx = scx;
                        ppu.mode3_scx_base = scx;
                        ppu.mode3_scx_event_count = 2;
                        ppu.mode3_scx_events[0] = Mode3RegEvent {
                            bus_dot: None,
                            t: first_event,
                            val: scx.wrapping_add(117),
                        };
                        ppu.mode3_scx_events[1] = Mode3RegEvent {
                            bus_dot: None,
                            t: first_event + 5,
                            val: 255 - scx,
                        };
                        ppu.scy = first_event as u8;
                        ppu.ly = scx * 17;
                        ppu.wx = if pattern >= 4 {
                            [0, 1, 6, 7, 8, 15, 87, 166, 167, 255][usize::from(first_event) % 10]
                        } else if pattern == 3 {
                            255
                        } else {
                            0
                        };
                        ppu.wy = if pattern == 7 { ppu.ly + 1 } else { 0 };
                        ppu.win_line_counter = 37;
                        ppu.wy_matched = pattern != 7;
                        ppu.sprite_count = sprites;
                        ppu.line_sprites[0].x = if sprites == 1 { -4 } else { 40 };
                        ppu.line_sprites[1].x = 100;
                        ppu.render_vram_blocked = first_event % 31 == 0;
                        ppu.mode3_target_cycles = 172 + first_event;
                        ppu.line_priority.fill(true);
                        ppu.line_color_zero.fill(false);
                        ppu.cgb_line_obj_enabled.fill(false);
                        let row = usize::from(ppu.ly) * SCREEN_WIDTH;
                        ppu.framebuffer[row..row + SCREEN_WIDTH].fill(0xdeadbeef);
                    }
                    actual.render_bg_window_scanline_lcdc_fetcher();
                    expected.render_bg_window_scanline_lcdc_fetcher_dots();
                    let row = usize::from(actual.ly) * SCREEN_WIDTH;
                    assert_eq!(
                        actual.framebuffer[row..row + SCREEN_WIDTH],
                        expected.framebuffer[row..row + SCREEN_WIDTH],
                        "SCX={scx} sprites={sprites} event={first_event} pattern={pattern}"
                    );
                    assert_eq!(actual.line_priority, expected.line_priority);
                    assert_eq!(actual.line_color_zero, expected.line_color_zero);
                    assert_eq!(actual.cgb_line_obj_enabled, expected.cgb_line_obj_enabled);
                    assert_eq!(actual.win_line_counter, expected.win_line_counter);
                    assert_eq!(actual.wy_matched, expected.wy_matched);
                }
            }
        }
    }
}

#[test]
fn raster_cache_state_restores_and_continues_exactly() {
    // Match the save-state decoder's stack: PPU deserialization constructs
    // its fixed framebuffer and cache arrays by value before boxing them.
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let model = Model::Cgb(CgbRevision::RevE);
            let mut initial = Ppu::new(model);
            initial.lcdc = 0x93;
            initial.ly = 12;
            initial.scx = 3;
            initial.scy = 29;
            initial.begin_mode3_line();
            initial.sprite_count = 1;
            initial.line_sprites[0].x = 0;
            initial.mode3_lcdc_event_count = 4;
            for (event, (t, val)) in initial.mode3_lcdc_events.iter_mut().zip([
                (7, 0x83),
                (9, 0x9b),
                (23, 0x81),
                (97, 0x93),
            ]) {
                *event = Mode3LcdcEvent {
                    t,
                    val,
                    ..Mode3LcdcEvent::default()
                };
            }
            for (i, byte) in initial.vram.iter_mut().flatten().enumerate() {
                *byte = (i as u8).wrapping_mul(19).wrapping_add((i >> 8) as u8);
            }
            for (i, color) in initial.cgb_bg_color_table.iter_mut().enumerate() {
                *color = (i as u32 + 1) * 0x020103;
            }
            initial.render_bg_window_scanline_lcdc_fetcher();
            assert!(initial.tile_row_cache.iter().any(|row| row.key != u32::MAX));
            let bytes = serde_json::to_vec(&initial).unwrap();
            let mut restored: Box<Ppu> = serde_json::from_slice(&bytes).unwrap();
            let mut reference: Box<Ppu> = serde_json::from_slice(&bytes).unwrap();
            assert!(restored.validate_state(model));
            assert_eq!(serde_json::to_vec(&restored).unwrap(), bytes);

            for observation in 0..8 {
                for ppu in [&mut restored, &mut reference] {
                    match observation {
                        1 => ppu.vram[0][..0x1800].fill(0x69),
                        2 => {
                            ppu.write_reg(0xff68, 0x80);
                            ppu.write_reg(0xff69, 0xff);
                            ppu.write_reg(0xff69, 0x1f);
                        }
                        3 => ppu.vram[1][0x1800..].fill(0xe9),
                        4 => ppu.set_render_vram_blocked(true),
                        5 => ppu.set_render_vram_blocked(false),
                        6 => {
                            ppu.set_dmg_compat_mode(true);
                            ppu.dmg_line_bgp_base = 0xe4;
                        }
                        7 => ppu.set_dmg_compat_mode(false),
                        _ => {}
                    }
                }
                restored.render_bg_window_scanline_lcdc_fetcher();
                reference.render_bg_window_scanline_lcdc_fetcher_dots();
                let actual = serde_json::to_value(&restored).unwrap();
                let expected = serde_json::to_value(&reference).unwrap();
                for (field, value) in expected.as_object().unwrap() {
                    // Cache entries describe host work already performed;
                    // every emulated/observable field must remain exact.
                    if field != "tile_row_cache" {
                        assert!(
                            actual.get(field) == Some(value),
                            "observation={observation} field={field}"
                        );
                    }
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn lcd_off_idle_batches_preserve_frames_registers_and_restart() {
    for model in [
        Model::default(),
        Model::Mgb,
        Model::Sgb,
        Model::Sgb2,
        Model::Cgb(CgbRevision::Rev0),
        Model::Cgb(CgbRevision::RevE),
    ] {
        for m_dots in [2u16, 4] {
            let mut fast = Ppu::new(model);
            let mut reference = Ppu::new(model);
            let (mut fast_if, mut reference_if) = (0, 0);
            for ppu in [&mut fast, &mut reference] {
                ppu.write_reg(0xff40, 0);
            }
            // Include pending STAT state, frame crossings, IRQ-register
            // writes and re-enabling LCD after a partial off frame.
            for iteration in 0..24 {
                if iteration % 5 == 0 {
                    for ppu in [&mut fast, &mut reference] {
                        ppu.write_reg(0xff41, 0x78);
                        ppu.write_reg(0xff45, iteration as u8);
                    }
                }
                let limit = fast.idle_dots();
                if limit > 0 {
                    assert!(u32::from(limit) < FRAME_DOT_CYCLES - fast.lcd_off_frame_cycle_accum);
                }
                let dots = (limit.min(16384) / m_dots * m_dots).max(m_dots);
                assert!(!fast.step(dots, &mut fast_if));
                for _ in (0..dots).step_by(usize::from(m_dots)) {
                    assert!(!reference.step_inner::<false>(m_dots, &mut reference_if));
                }
                assert_eq!(fast_if, reference_if);
                assert_eq!(
                    serde_json::to_value(&fast).unwrap(),
                    serde_json::to_value(&reference).unwrap()
                );
                assert_eq!(fast.frame_ready(), reference.frame_ready());
                fast.clear_frame_flag();
                reference.clear_frame_flag();
            }
            for ppu in [&mut fast, &mut reference] {
                ppu.write_reg(0xff40, 0x91);
            }
            for _ in 0..1024 {
                assert_eq!(
                    fast.step(m_dots, &mut fast_if),
                    reference.step(m_dots, &mut reference_if)
                );
            }
            assert_eq!(fast_if, reference_if);
            assert_eq!(
                serde_json::to_value(&fast).unwrap(),
                serde_json::to_value(&reference).unwrap()
            );
        }
    }
}

#[test]
fn transfer_batches_match_original_dot_path() {
    compare_transfer_batches(false, PpuTuning::process_default());
}

#[test]
fn idle_batches_match_machine_cycles() {
    compare_transfer_batches(true, PpuTuning::process_default());
}

#[test]
fn nondefault_tuning_batches_match_original_dot_path() {
    let mut tuning = PpuTuning::process_default().clone();
    tuning.dmg_obj_size_tuning.object_match_bias = 1;
    tuning.dmg_mode3_scx_event_t_bias = -5;
    tuning.dmg_hblank_render_delay = 3;
    let tuning = Box::leak(Box::new(tuning));
    compare_transfer_batches(false, tuning);
    compare_transfer_batches(true, tuning);
}

fn compare_transfer_batches(idle_batch: bool, tuning: &'static PpuTuning) {
    for (model, compat) in [
        (Model::Cgb(CgbRevision::Rev0), false),
        (Model::Cgb(CgbRevision::RevA), false),
        (Model::Cgb(CgbRevision::RevB), false),
        (Model::Cgb(CgbRevision::RevC), false),
        (Model::Cgb(CgbRevision::RevD), false),
        (Model::Cgb(CgbRevision::RevE), false),
        (Model::Cgb(CgbRevision::Rev0), true),
        (Model::Cgb(CgbRevision::RevC), true),
        (Model::Cgb(CgbRevision::RevE), true),
        (Model::Dmg(DmgRevision::Rev0), false),
        (Model::Dmg(DmgRevision::RevA), false),
        (Model::Dmg(DmgRevision::RevB), false),
        (Model::Dmg(DmgRevision::RevC), false),
    ] {
        for opri in [0, 1] {
            let make_ppu = || {
                let mut ppu = Ppu::new(model);
                ppu.tuning = tuning;
                if compat {
                    ppu.apply_dmg_compatibility_palettes();
                }
                ppu.write_reg(0xFF40, 0xF7);
                ppu.write_reg(0xFF6C, opri);
                // Include offscreen OBJs and deliberately unsorted X values.
                for (i, sprite) in ppu.oam.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    sprite.copy_from_slice(&[
                        16 + (i / 10) as u8 * 8,
                        [167, 0, 8, 80, 16, 255, 1, 80, 160, 32][i % 10],
                        i as u8,
                        (i as u8).wrapping_mul(37),
                    ]);
                }
                for (i, byte) in ppu.vram.iter_mut().flatten().enumerate() {
                    *byte = (i as u8).wrapping_mul(19).wrapping_add((i >> 8) as u8);
                }
                ppu.skip_startup_for_test();
                ppu
            };
            let mut fast = make_ppu();
            let mut reference = make_ppu();
            let mut fast_if = 0;
            let mut reference_if = 0;
            let mut dots = 0u32;
            let mut iteration = 0usize;
            while dots < 70_224 * 3 {
                // Stable periods exercise batching; bursts of writes and
                // DMA overlap exercise its guards, at varying dot phases.
                if iteration.is_multiple_of(113) {
                    let addr = [0xFF41, 0xFF45, 0xFF43, 0xFF42, 0xFF4A, 0xFF4B, 0xFF40]
                        [(iteration / 113) % 7];
                    let value = if addr == 0xFF40 {
                        0x80 | (iteration as u8 & 0x7F)
                    } else {
                        iteration as u8
                    };
                    fast.write_reg(addr, value);
                    reference.write_reg(addr, value);
                }
                if model.is_cgb() && iteration.is_multiple_of(307) {
                    let compatible = (iteration / 307).is_multiple_of(2);
                    fast.set_dmg_compat_mode(compatible);
                    reference.set_dmg_compat_mode(compatible);
                }
                let dma = iteration % 251 < 40;
                let dest = if dma {
                    (iteration % 160 + 1) as u8
                } else {
                    0xA1
                };
                fast.oam_dma_current_dest = dest;
                reference.oam_dma_current_dest = dest;
                if dma {
                    let index = iteration % 160;
                    fast.oam[index] = iteration as u8;
                    reference.oam[index] = iteration as u8;
                }
                let m_dots = if iteration.is_multiple_of(2) { 2 } else { 4 };
                let cycles = if idle_batch {
                    (fast.idle_dots().min(512) / m_dots * m_dots).max(m_dots)
                } else {
                    [1, 2, 4, 3, 8, 7, 16, 80, 255, 456][iteration % 10]
                };
                let fast_hblank = fast.step(cycles, &mut fast_if);
                let reference_hblank = if idle_batch {
                    let mut hblank = false;
                    for _ in (0..cycles).step_by(usize::from(m_dots)) {
                        hblank |= reference.step(m_dots, &mut reference_if);
                    }
                    hblank
                } else {
                    reference.step_inner::<false>(cycles, &mut reference_if)
                };
                assert_eq!(fast_hblank, reference_hblank);
                assert_eq!(fast_if, reference_if);
                assert_eq!(fast.mode_clock, reference.mode_clock);
                assert_fifo_timing_equal(&fast, &reference);
                assert_eq!(fast.frame_ready(), reference.frame_ready());
                assert_eq!(fast.frame_counter, reference.frame_counter);
                assert_eq!(fast.dmg_line_obj_size_16, reference.dmg_line_obj_size_16);
                assert_eq!(
                    fast.mode3_sprite_latch_index,
                    reference.mode3_sprite_latch_index
                );
                for addr in [0xFF40, 0xFF41, 0xFF44, 0xFF45] {
                    assert_eq!(fast.read_reg(addr), reference.read_reg(addr));
                }
                for (a, b) in fast.line_sprites.iter().zip(&reference.line_sprites) {
                    assert_eq!(
                        (
                            a.tile,
                            a.flags,
                            a.fetched,
                            a.obj_row_addr,
                            a.obj_lo,
                            a.obj_hi
                        ),
                        (
                            b.tile,
                            b.flags,
                            b.fetched,
                            b.obj_row_addr,
                            b.obj_lo,
                            b.obj_hi
                        )
                    );
                }
                if fast_hblank {
                    assert_eq!(fast.framebuffer(), reference.framebuffer());
                }
                dots += u32::from(cycles);
                iteration += 1;
            }
        }
    }
}

#[test]
fn stable_obj_rows_leave_dynamic_fetches_untouched() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        for change in 0..5 {
            let mut ppu = Ppu::new(model);
            if model.is_cgb() {
                ppu.apply_dmg_compatibility_palettes();
            }
            ppu.write_reg(0xFF40, 0);
            ppu.write_reg(0xFF40, 0x93);
            ppu.oam[..4].copy_from_slice(&[16, 167, 1, 0]);
            ppu.vram[0][16] = 0xFF;
            ppu.skip_startup_for_test();
            let mut interrupts = 0;
            ppu.step(80, &mut interrupts);
            assert_eq!(ppu.mode(), MODE_TRANSFER);
            match change {
                0 => {} // Stable row can be decoded even before a timed fetch.
                1 => {
                    ppu.oam_dma_current_dest = 1;
                    ppu.step(1, &mut interrupts);
                    ppu.oam_dma_current_dest = 0xA1;
                }
                2 => {
                    ppu.set_render_vram_blocked(true);
                    ppu.set_render_vram_blocked(false);
                }
                3 => ppu.write_reg(0xFF40, 0x97), // OBJ size changed.
                4 => ppu.write_reg(0xFF40, 0x91), // OBJ disabled.
                _ => unreachable!(),
            }
            ppu.complete_stable_obj_rows();
            assert_eq!(
                ppu.line_sprites[0].obj_data_valid,
                change == 0,
                "{model:?}, change={change}"
            );
        }
    }
}

fn dmg_mode3_cycles_with_single_sprite_at_oam_x(oam_x: u8) -> u16 {
    let mut ppu = Ppu::new(Model::default());
    ppu.scx = 0;
    ppu.lcdc = 0x80 | 0x01 | 0x02;

    // `dmg_compute_mode3_cycles_for_line` treats `s.x + 8` as the raw OAM X.
    ppu.line_sprites[0] = Sprite {
        x: oam_x as i16 - 8,
        y: 0,
        tile: 0,
        flags: 0,
        oam_index: 0,
        fetched: false,
        obj_row_addr: 0,
        obj_row_valid: false,
        obj_size16_low: false,
        obj_lo: 0,
        obj_hi: 0,
        obj_data_valid: false,
        fetch_t: 0,
        fetch_t_valid: false,
    };
    ppu.sprite_count = 1;

    ppu.dmg_compute_mode3_cycles_for_line()
}

fn dmg_mode3_cycles_with_sprites_at_oam_x(xs: &[u8]) -> u16 {
    let mut ppu = Ppu::new(Model::default());
    ppu.scx = 0;
    ppu.lcdc = 0x80 | 0x01 | 0x02;

    for (i, &oam_x) in xs.iter().enumerate() {
        ppu.line_sprites[i] = Sprite {
            x: oam_x as i16 - 8,
            y: 0,
            tile: 0,
            flags: 0,
            oam_index: i,
            fetched: false,
            obj_row_addr: 0,
            obj_row_valid: false,
            obj_size16_low: false,
            obj_lo: 0,
            obj_hi: 0,
            obj_data_valid: false,
            fetch_t: 0,
            fetch_t_valid: false,
        };
    }
    ppu.sprite_count = xs.len();

    ppu.dmg_compute_mode3_cycles_for_line()
}

#[test]
fn dmg_mode3_cycles_mooneye_intr2_patterns() {
    let mut failures: Vec<String> = Vec::new();
    let mut check = |label: String, got: u16, expected: u16| {
        if got != expected {
            failures.push(format!("{label}: got={got} expected={expected}"));
        }
    };

    // 1..=10 sprites at X=0.
    let expected_m: [u16; 10] = [2, 4, 5, 7, 8, 10, 11, 13, 14, 16];
    for (i, &m) in expected_m.iter().enumerate() {
        let count = i + 1;
        let xs: Vec<u8> = vec![0; count];
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("x0_count={count}"), got, expected);
    }

    // 10 sprites at X=N.
    let ten_at_x: &[(u8, u16)] = &[
        (1, 16),
        (2, 15),
        (3, 15),
        (4, 15),
        (5, 15),
        (6, 15),
        (7, 15),
        (8, 16),
        (9, 16),
        (10, 15),
        (11, 15),
        (12, 15),
        (13, 15),
        (14, 15),
        (15, 15),
        (16, 16),
        (17, 16),
        (32, 16),
        (33, 16),
        (160, 16),
        (161, 16),
        (162, 15),
        (167, 15),
        (168, 0),
        (169, 0),
    ];
    for &(x, m) in ten_at_x {
        let xs: Vec<u8> = vec![x; 10];
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("ten_at_x={x}"), got, expected);
    }

    // 10 sprites split to two groups (5 + 5).
    for n in 0u8..=7u8 {
        let m: u16 = match n {
            0 | 1 => 17,
            2 | 3 => 16,
            _ => 15,
        };
        let mut xs: Vec<u8> = vec![n; 5];
        xs.extend(std::iter::repeat_n(n + 160, 5));
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("split_5_5_a={n}_b={}", n + 160), got, expected);
    }
    for n in 64u8..=71u8 {
        let m: u16 = match n {
            64 | 65 => 17,
            66 | 67 => 16,
            _ => 15,
        };
        let mut xs: Vec<u8> = vec![n; 5];
        xs.extend(std::iter::repeat_n(n + 96, 5));
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("split_5_5_a={n}_b={}", n + 96), got, expected);
    }

    // 1 sprite at X=N.
    for x in 0u8..=17u8 {
        let m: u16 = if (4..=7).contains(&x) || (12..=15).contains(&x) {
            1
        } else {
            2
        };
        let got = dmg_mode3_cycles_with_single_sprite_at_oam_x(x);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("single_x={x}"), got, expected);
    }
    for x in 160u8..=167u8 {
        let m: u16 = if (164..=167).contains(&x) { 1 } else { 2 };
        let got = dmg_mode3_cycles_with_single_sprite_at_oam_x(x);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("single_x={x}"), got, expected);
    }

    // 2 sprites 8 pixels apart starting from X0=N.
    for n in 0u8..=16u8 {
        let m: u16 = match n {
            0 | 1 | 8 | 9 | 16 => 5,
            2 | 3 | 10 | 11 => 4,
            _ => 3,
        };
        let xs: [u8; 2] = [n, n + 8];
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("two_8_apart_start={n}"), got, expected);
    }

    // 10 sprites 8 pixels apart starting from X0=N.
    let expected_m: [u16; 8] = [27, 25, 22, 20, 17, 15, 15, 15];
    for (n, &m) in (0u8..=7u8).zip(expected_m.iter()) {
        let mut xs: Vec<u8> = Vec::with_capacity(10);
        for i in 0u8..10u8 {
            xs.push(n + i * 8);
        }
        let got = dmg_mode3_cycles_with_sprites_at_oam_x(&xs);
        let expected = MODE3_CYCLES + (m * 4);
        check(format!("ten_8_apart_start={n}"), got, expected);
    }

    // Reverse order cases (order should not affect cycles).
    let xs0: Vec<u8> = (0u8..10u8).map(|i| 72u8.saturating_sub(i * 8)).collect();
    check(
        "ten_8_apart_reverse_start=72".to_string(),
        dmg_mode3_cycles_with_sprites_at_oam_x(&xs0),
        MODE3_CYCLES + (27 * 4),
    );
    let xs1: Vec<u8> = (0u8..10u8).map(|i| 73u8.saturating_sub(i * 8)).collect();
    check(
        "ten_8_apart_reverse_start=73".to_string(),
        dmg_mode3_cycles_with_sprites_at_oam_x(&xs1),
        MODE3_CYCLES + (25 * 4),
    );

    if !failures.is_empty() {
        panic!("mode3 timing mismatches:\n{}", failures.join("\n"));
    }
}

#[test]
fn dmg_mode3_cycles_single_sprite_x0() {
    // Mooneye expects +2 M-cycles (8 T-cycles) for a single sprite at X=0.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(0),
        MODE3_CYCLES + 8
    );
}

#[test]
fn dmg_mode3_cycles_single_sprite_x4() {
    // Mooneye expects +1 M-cycle (4 T-cycles) for a single sprite at X=4.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(4),
        MODE3_CYCLES + 4
    );
}

#[test]
fn dmg_mode3_cycles_single_sprite_x8() {
    // Mooneye expects +2 M-cycles (8 T-cycles) for a single sprite at X=8.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(8),
        MODE3_CYCLES + 8
    );
}

#[test]
fn dmg_mode3_cycles_single_sprite_x1() {
    // Mooneye expects +2 M-cycles (8 T-cycles) for a single sprite at X=1.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(1),
        MODE3_CYCLES + 8
    );
}

#[test]
fn dmg_mode3_cycles_single_sprite_x2() {
    // Mooneye expects +2 M-cycles (8 T-cycles) for a single sprite at X=2.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(2),
        MODE3_CYCLES + 8
    );
}

#[test]
fn dmg_mode3_cycles_single_sprite_x3() {
    // Mooneye expects +2 M-cycles (8 T-cycles) for a single sprite at X=3.
    assert_eq!(
        dmg_mode3_cycles_with_single_sprite_at_oam_x(3),
        MODE3_CYCLES + 8
    );
}

#[test]
fn dmg_mode3_cycles_two_sprites_x0() {
    // Mooneye expects +4 M-cycles (16 T-cycles) for two sprites at X=0.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[0, 0]),
        MODE3_CYCLES + 16
    );
}

#[test]
fn dmg_mode3_cycles_three_sprites_x0() {
    // Mooneye expects +5 M-cycles (20 T-cycles) for three sprites at X=0.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[0, 0, 0]),
        MODE3_CYCLES + 20
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x1() {
    // Mooneye expects +16 M-cycles (64 T-cycles) for 10 sprites at X=1.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
        MODE3_CYCLES + 64
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x2() {
    // Mooneye expects +15 M-cycles (60 T-cycles) for 10 sprites at X=2.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]),
        MODE3_CYCLES + 60
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x4() {
    // Mooneye expects +15 M-cycles (60 T-cycles) for 10 sprites at X=4.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[4, 4, 4, 4, 4, 4, 4, 4, 4, 4]),
        MODE3_CYCLES + 60
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x6() {
    // Mooneye expects +15 M-cycles (60 T-cycles) for 10 sprites at X=6.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[6, 6, 6, 6, 6, 6, 6, 6, 6, 6]),
        MODE3_CYCLES + 60
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x7() {
    // Mooneye expects +15 M-cycles (60 T-cycles) for 10 sprites at X=7.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[7, 7, 7, 7, 7, 7, 7, 7, 7, 7]),
        MODE3_CYCLES + 60
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x8() {
    // Mooneye expects +16 M-cycles (64 T-cycles) for 10 sprites at X=8.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[8, 8, 8, 8, 8, 8, 8, 8, 8, 8]),
        MODE3_CYCLES + 64
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x167() {
    // Mooneye expects +15 M-cycles (60 T-cycles) for 10 sprites at X=167.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[167, 167, 167, 167, 167, 167, 167, 167, 167, 167]),
        MODE3_CYCLES + 60
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x160() {
    // Mooneye expects +16 M-cycles (64 T-cycles) for 10 sprites at X=160.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[160, 160, 160, 160, 160, 160, 160, 160, 160, 160]),
        MODE3_CYCLES + 64
    );
}

#[test]
fn dmg_mode3_cycles_ten_sprites_x168() {
    // Mooneye expects +0 M-cycles for 10 sprites at X=168 (off-screen / non-matching).
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[168, 168, 168, 168, 168, 168, 168, 168, 168, 168]),
        MODE3_CYCLES
    );
}

#[test]
fn dmg_mode3_cycles_split_0_and_160() {
    // Mooneye expects +17 M-cycles (68 T-cycles) for 5 sprites at X=0 and 5 at X=160.
    assert_eq!(
        dmg_mode3_cycles_with_sprites_at_oam_x(&[0, 0, 0, 0, 0, 160, 160, 160, 160, 160]),
        MODE3_CYCLES + 68
    );
}
