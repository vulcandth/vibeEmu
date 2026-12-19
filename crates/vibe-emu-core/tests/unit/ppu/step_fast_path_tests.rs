use super::*;

#[test]
fn restored_deferred_render_observes_the_release_write_and_stops_batching_in_time() {
    for duration in [3, MODE0_CYCLES] {
        let mut p = Ppu::new(Model::default());
        p.mode0_target_cycles = duration;
        p.mode = MODE_HBLANK;
        p.lcdc = 0x91;
        p.mode3_lcdc_base = p.lcdc;
        p.dmg_hblank_render_pending = true;
        p.stat_irq_dirty = false;
        p.write_reg(0xff47, 0xe4);
        assert_eq!(p.dmg_bgp_events[0].bus_dot, Some(p.mode3_target_cycles));
        let deadline = duration.min(DMG_HBLANK_RENDER_DELAY);
        // Earlier IRQ events can shorten the batch, but cannot defer it.
        assert!(p.idle_dots() < deadline);
        p.step(deadline - 1, &mut 0);
        assert!(p.dmg_hblank_render_pending);
        assert_eq!(p.idle_dots(), 0);
        p.step(1, &mut 0);
        assert!(!p.dmg_hblank_render_pending);
        assert_eq!(p.mode() == MODE_OAM, duration == deadline);
    }
}

#[test]
fn disabled_lcd_keeps_the_frame_phase_across_stop() {
    let mut p = Ppu::new(Model::default());
    p.dmg_final_bg_color = Some(3);
    p.render_scanline();
    assert_eq!(p.dmg_final_bg_color, None);
    p.enter_stop(false);
    p.step_stopped_lcd(u16::MAX);
    p.leave_stop();
    assert!(!p.frame_ready());
    p.step((FRAME_DOT_CYCLES - u32::from(u16::MAX)) as u16, &mut 0);
    assert!(p.frame_ready());
    assert_eq!(p.frames(), 1);
    p.clear_frame_flag();
    p.write_reg(0xff40, 0x91);
    p.step_stopped_lcd(u16::MAX);
    p.step_stopped_lcd((FRAME_DOT_CYCLES - u32::from(u16::MAX)) as u16);
    assert!(p.frame_ready());
    assert_eq!(p.frames(), 2);
    assert_eq!(p.ly(), 0);
}

#[test]
fn restored_mode_delay_is_counted_in_individual_dots() {
    let mut p = Ppu::new(Model::default());
    p.lcdc = 0x91;
    p.mode = MODE_TRANSFER;
    p.stat_mode = MODE_OAM;
    p.stat_mode_delay = 2;
    assert!(p.validate_state(p.model));
    assert_eq!(p.idle_dots(), 0);
    p.step(1, &mut 0);
    assert_eq!(p.read_stat(false) & 3, MODE_OAM);
    p.step(1, &mut 0);
    assert_eq!(p.read_stat(false) & 3, MODE_TRANSFER);
}

#[test]
fn an_invalid_public_mode_cannot_drive_scanout_or_be_restored() {
    let mut p = Ppu::new(Model::default());
    p.lcdc = 0x91;
    p.mode = 4;
    assert!(!p.validate_state(p.model));
    let mut irq = 0;
    assert!(!p.step(4, &mut irq));
    assert_eq!(p.ly(), 0);
    assert_eq!(irq, 0);
    assert_eq!(p.idle_dots(), 0);
}

#[test]
fn oam_fast_path_advances_without_contention() {
    let mut ppu = Ppu::new(Model::default());
    let mut if_reg = 0u8;

    ppu.skip_startup_for_test();
    ppu.lcdc = 0x80;

    assert_eq!(ppu.mode(), MODE_OAM);
    assert_eq!(ppu.mode_clock(), 0);
    assert_eq!(ppu.oam_bug_current_row(), Some(1));

    assert!(!ppu.step(4, &mut if_reg));

    assert_eq!(ppu.mode(), MODE_OAM);
    assert_eq!(ppu.mode_clock(), 4);
    assert_eq!(ppu.oam_bug_current_row(), Some(2));
    assert_eq!(if_reg, 0);
}
