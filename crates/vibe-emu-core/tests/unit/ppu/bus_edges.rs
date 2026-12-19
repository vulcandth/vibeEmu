//! Bus ownership and register strobes at PPU mode boundaries.
use super::*;

fn double_speed_ppu(started_fast: bool) -> Ppu {
    let mut p = Ppu::new(Model::Cgb(CgbRevision::RevD));
    p.lcdc = 0x91;
    p.skip_startup_for_test();
    p.cgb_double_speed = true;
    p.cgb_lcd_started_double_speed = started_fast;
    p
}

#[test]
fn switching_a_running_lcd_moves_the_vram_and_oam_access_boundaries() {
    for started_fast in [false, true] {
        let mut p = double_speed_ppu(started_fast);
        for remaining in [2, 1] {
            p.mode_clock = MODE2_CYCLES - remaining;
            let open = started_fast || remaining > 1;
            assert_eq!(p.vram_read_accessible_at_speed(true), open);
            assert_eq!(p.vram_write_accessible(), open);
            assert!(!p.oam_read_accessible_at_speed(true));
        }
        p.mode = MODE_TRANSFER;
        for remaining in [2, 1] {
            p.mode_clock = p.mode3_target_cycles - remaining;
            let open = !started_fast && remaining == 1;
            assert_eq!(p.vram_read_accessible_at_speed(true), open);
            assert_eq!(p.vram_write_accessible(), open);
            assert_eq!(p.oam_read_accessible_at_speed(true), open);
        }
    }
}

#[test]
fn late_stat_enable_can_catch_the_line_144_oam_request() {
    for remaining in 1..=5 {
        for held in [false, true] {
            let mut p = double_speed_ppu(false);
            p.ly = 143;
            p.mode = MODE_HBLANK;
            p.mode_clock = p.mode0_target_cycles - remaining;
            p.stat_irq_line = held;
            let mut irq = 0x10;
            p.write_stat(0x20, &mut irq);
            let rising = matches!(remaining, 3 | 4) && !held;
            assert_eq!(
                irq,
                if rising { 0x12 } else { 0x10 },
                "left={remaining} held={held}"
            );
        }
    }
}

#[test]
fn double_speed_stat_reads_see_both_vblank_edges_before_the_internal_mode_changes() {
    let mut p = double_speed_ppu(false);
    p.mode = MODE_HBLANK;
    p.ly = 143;
    p.lyc = 144;
    p.mode_clock = p.mode0_target_cycles - 2;
    assert_eq!(p.read_stat(true) & 7, MODE_HBLANK);
    p.mode_clock += 1;
    assert_eq!(p.read_stat(true) & 7, MODE_VBLANK | 4);
    assert_eq!(p.mode(), MODE_HBLANK);
    p.mode = MODE_VBLANK;
    p.ly = 153;
    p.mode_clock = MODE1_CYCLES - 2;
    assert_eq!(p.read_stat(true) & 3, MODE_OAM);
    assert_eq!(p.mode(), MODE_VBLANK);
    assert_eq!(p.next_visible_ly(), 0);
}

#[test]
fn stat_sources_share_one_edge_when_vblank_ends() {
    let mut p = double_speed_ppu(false);
    p.mode = MODE_VBLANK;
    p.ly = 153;
    p.lyc = 10;
    p.lyc_eq_ly = false;
    p.mode_clock = MODE1_CYCLES - 2;
    p.stat = 0x20;
    let mut irq = 0;
    p.sample_stat_irq(&mut irq, true);
    assert_eq!(irq, 0);
    p.mode_clock += 1;
    p.sample_stat_irq(&mut irq, true);
    assert_eq!(irq, 2);
    for new_lyc in [0, 1] {
        p.stat = 0x50;
        p.stat_irq_line = true;
        p.pending_reg_write_count = 0;
        p.queue_reg_write(0xff45, new_lyc, 1);
        irq = 0;
        p.sample_stat_irq(&mut irq, true);
        assert_eq!(irq, 0);
        assert_eq!(p.stat_irq_line, new_lyc == 0);
    }
}

#[test]
fn blocked_palette_writes_clock_only_the_auto_increment_index() {
    let mut p = double_speed_ppu(false);
    p.mode = MODE_TRANSFER;
    p.mode_clock = 8;
    for index_reg in [0xff68, 0xff6a] {
        for (index, expected) in [(0x03, 0x43), (0x83, 0xc4), (0xbf, 0xc0)] {
            p.write_reg(index_reg, index);
            let before = p.peek_palette_data(index_reg + 1);
            p.write_reg(index_reg + 1, !before);
            assert_eq!(p.read_reg(index_reg), expected);
            p.write_reg(index_reg, index);
            assert_eq!(p.peek_palette_data(index_reg + 1), before);
        }
    }
}

#[test]
fn direct_register_access_obeys_read_only_and_unused_bits() {
    let mut p = Ppu::new(Model::Cgb(CgbRevision::RevD));
    let mut irq = 0;
    p.write_lyc(0x42, false, &mut irq);
    assert_eq!(p.read_reg(0xff45), 0x42);
    assert_eq!(irq, 0);
    for (addr, val, readback) in [
        (0xff44, 1, 0),
        (0xff46, 0xc0, 0xc0),
        (0xff6c, 0x80, 0xfe),
        (0xff6c, 1, 0xff),
        (0xff6d, 0, 0xff),
    ] {
        p.write_reg(addr, val);
        assert_eq!(p.read_reg(addr), readback);
    }
}

#[test]
fn scroll_writes_after_a_speed_switch_preserve_the_line_budget() {
    let mut p = double_speed_ppu(false);
    p.mode = MODE_TRANSFER;
    p.mode_clock = 1;
    // States saved before the separate discard counter only carry the
    // total transfer duration. Infer the old phase on the first SCX write.
    p.mode3_fine_discard = None;
    let line = p.mode0_target_cycles + p.mode3_target_cycles;
    p.write_reg(0xff43, 5);
    assert_eq!(p.mode3_fine_discard, Some(5));
    assert_eq!(p.mode0_target_cycles + p.mode3_target_cycles, line);
    p.write_reg(0xff42, 7);
    assert_eq!(p.mode3_scy_events[0].t, 2);
    assert_eq!(p.mode3_scy_events[0].val, 7);
}

#[test]
fn wy_match_tracks_the_upcoming_line_and_latches_on_the_fetcher_clock() {
    for started_fast in [false, true] {
        let mut p = double_speed_ppu(started_fast);
        p.lcdc |= 0x20;
        p.mode = MODE_HBLANK;
        p.ly = 9;
        p.wy = 10;
        p.mode_clock = p.mode0_target_cycles - 6;
        p.check_window_y();
        assert!(!p.wy_matched);
        p.mode_clock += 1;
        p.check_window_y();
        assert!(p.wy_matched);

        p.wy_matched = false;
        p.step(3, &mut 0);
        assert!(p.wy_matched);
        assert_eq!(p.ly, 9);
        p.wy_matched = false;
        p.mode = MODE_TRANSFER;
        p.ly = 10;
        p.mode_clock = 37;
        p.check_window_y();
        assert_eq!(p.mode3_wy_match_dot, Some(37));
        p.mode_clock += 1;
        p.check_window_y();
        assert_eq!(p.mode3_wy_match_dot, Some(37));
    }
}

#[test]
fn carried_dmg_window_samples_the_enable_bit_through_dot_three() {
    for dot in [3, 4] {
        let mut p = Ppu::new(Model::default());
        p.lcdc = 0x91;
        p.mode = MODE_TRANSFER;
        p.mode3_lcdc_base = p.lcdc;
        p.wx = 166;
        p.dmg_window_start_pending = true;
        p.mode_clock = dot;
        p.write_reg(0xff40, 0xb1);
        assert_eq!(p.win_line_counter, u8::from(dot == 3));
        assert_eq!(p.take_carried_window(), dot == 3);
        assert!(!p.take_carried_window());
    }
}

#[test]
fn compatibility_palette_writes_skip_the_dmg_bus_mix() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevC)] {
        let mut p = Ppu::new(model);
        if p.cgb() {
            p.set_dmg_compat_mode(true);
        }
        p.lcdc = 0x93;
        p.mode = MODE_TRANSFER;
        p.mode_clock = 18;
        p.obp0 = 0x81;
        p.obp1 = 0x42;
        p.write_reg(0xff48, 0x0c);
        p.write_reg(0xff49, 0x30);
        for (events, count, mixed, final_value) in [
            (&p.dmg_obp0_events, p.dmg_obp0_event_count, 0x8d, 0x0c),
            (&p.dmg_obp1_events, p.dmg_obp1_event_count, 0x72, 0x30),
        ] {
            let first = if p.cgb() { final_value } else { mixed };
            assert_eq!(count, if p.cgb() { 1 } else { 2 });
            assert_eq!((events[0].t, events[0].val), (18, first));
            assert_eq!(events[count - 1].val, final_value);
        }
    }
}

#[test]
fn sgb_palette_write_on_lcd_release_recolors_only_the_last_pixel() {
    let mut p = Ppu::new(Model::Sgb);
    p.lcdc = 0x91;
    p.mode = MODE_HBLANK;
    p.dmg_final_bg_color = Some(1);
    p.set_dmg_palette([0xffffff, 0xcccccc, 0x777777, 0]);
    p.framebuffer.fill(0x123456);
    p.bgp = 0x0c;
    p.write_reg(0xff47, 0x0c);
    assert_eq!(p.framebuffer[SCREEN_WIDTH - 1], 0);
    assert_eq!(p.framebuffer[SCREEN_WIDTH - 2], 0x123456);
    assert_eq!(p.framebuffer[SCREEN_WIDTH], 0x123456);
}

#[test]
fn restored_raster_events_require_a_valid_restart_and_ordered_stop_transitions() {
    let mut p = double_speed_ppu(false);
    p.mode = MODE_TRANSFER;
    p.mode3_window_restart = Some((44, 6));
    p.mode3_obj_data_stable = true;
    p.mode_clock = 10;
    p.set_stop_buses(StopBuses {
        palettes: true,
        ..StopBuses::default()
    });
    assert!(p.mode3_obj_data_stable);
    p.mode_clock = 20;
    p.set_render_vram_blocked(true);
    assert!(!p.mode3_obj_data_stable);
    assert!(p.validate_state(p.model));
    for bad_dot in [9, 10, LINE_CYCLES + 1] {
        p.stop_bus_events[1].0 = bad_dot;
        assert!(!p.validate_state(p.model));
    }
    p.stop_bus_events[1].0 = 20;
    for restart in [(44, 0), (44, 8), (LINE_CYCLES + 1, 6)] {
        p.mode3_window_restart = Some(restart);
        assert!(!p.validate_state(p.model));
    }
}

#[test]
fn oam_corruption_uses_the_scanner_row_regardless_of_the_cpu_address() {
    // Regression vectors for the existing DMG corruption model. Each triple
    // is the first word after a read, a write and a read during INC/DEC.
    // The rest of each row comes unmodified from its predecessor.
    let words: [[u16; 3]; 19] = [
        [0xed1f, 0xcd1f, 0xed1f],
        [0xc597, 0xc597, 0xc59f],
        [0xfdaf, 0xfd2f, 0xfdaf],
        [0xf527, 0xd527, 0xd527],
        [0xed3f, 0x2d3f, 0xed3f],
        [0xe5b7, 0xe5f7, 0xe5b7],
        [0xfdcf, 0xdd4f, 0xfdcf],
        [0x554f, 0x7547, 0x7547],
        [0xad5f, 0x8d5f, 0x0d5f],
        [0x05d7, 0x05d7, 0x05d7],
        [0x7def, 0x3d6f, 0x1def],
        [0xb567, 0x9567, 0x9567],
        [0xed7f, 0xed7f, 0xad7f],
        [0xa577, 0xa537, 0xa577],
        [0xbd0f, 0x9d0f, 0xbd0f],
        [0x158f, 0x3587, 0x3587],
        [0xed9f, 0x4d9f, 0x4d9f],
        [0x4517, 0x4517, 0x4517],
        [0x7daf, 0x7daf, 0x7daf],
    ];
    let initial: [u8; OAM_SIZE] = std::array::from_fn(|i| (i * 73 + 23 + i * i * 13) as u8);
    let mut p = Ppu::new(Model::default());
    p.mode = MODE_OAM;
    for (i, results) in words.iter().enumerate() {
        let row = i + 1;
        for (access, &word) in [
            OamBugAccess::Read,
            OamBugAccess::Write,
            OamBugAccess::ReadDuringIncDec,
        ]
        .into_iter()
        .zip(results)
        {
            let mut expected = initial;
            let mut copy = |dest: usize| {
                expected[dest * 8..dest * 8 + 2].copy_from_slice(&word.to_le_bytes());
                expected[dest * 8 + 2..dest * 8 + 8]
                    .copy_from_slice(&initial[i * 8 + 2..i * 8 + 8]);
            };
            copy(row);
            match access {
                OamBugAccess::Read => {
                    copy(row - 1);
                    if row % 2 == 0 {
                        copy(row - 2);
                    }
                    if row % 4 == 0 {
                        copy(row - 4);
                    }
                    if row == 16 {
                        copy(0);
                    }
                }
                OamBugAccess::ReadDuringIncDec if (4..19).contains(&row) => {
                    copy(row - 1);
                    copy(row - 2);
                }
                _ => {}
            }
            for (offset, addr) in [(0, 0xfe00), (3, 0xfeff)] {
                p.oam = initial;
                p.mode_clock = (4 * i + offset) as u16;
                p.oam_bug_access(addr, access);
                assert_eq!(p.oam, expected, "{access:?} row {row} address {addr:04x}");
            }
        }
    }
    p.oam = initial;
    p.mode_clock = 76;
    p.oam_bug_access(0xfe00, OamBugAccess::Read);
    assert_eq!(p.oam, initial);
}
