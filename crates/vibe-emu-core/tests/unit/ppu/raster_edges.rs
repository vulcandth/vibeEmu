//! Window and object fetches that straddle a register change.
use super::*;

#[test]
fn dmg_window_enable_can_promote_a_match_for_two_dots() {
    // At WX=35 the restart is on dot 40. A later enable cannot
    // retroactively stall the LCD after the two-dot grace period.
    for now in 40..=43 {
        let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
        p.mode = MODE_TRANSFER;
        p.mode_clock = now;
        p.wy_matched = true;
        p.lcdc = 0x91;
        p.wx = 35;
        p.mode3_lcdc_base = p.lcdc;
        p.write_reg(0xff40, 0xb1);
        let cost = if now <= 42 { 6 } else { 0 };
        assert_eq!(p.mode3_target_cycles, MODE3_CYCLES + cost);
        assert_eq!(p.mode0_target_cycles, MODE0_CYCLES - cost);
    }
}

#[test]
fn dmg_wx_166_carries_the_window_request_past_the_last_visible_pixel() {
    let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
    p.lcdc = 0xb1;
    p.wx = 166;
    p.wy_matched = true;
    p.begin_mode3_line();
    p.dmg_begin_transfer_line();
    p.render_scanline();
    assert!(p.dmg_window_start_pending);
    assert_eq!(p.win_line_counter, 1);
    assert!(p.take_carried_window());
    assert!(!p.take_carried_window());
}

#[test]
fn dmg_late_wy_match_repeats_one_lcd_position() {
    let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
    p.lcdc = 0xf1;
    p.wx = 15;
    p.bgp = 0xe4;
    p.set_dmg_palette([0xffffff, 0xcccccc, 0x777777, 0]);
    // A white background and a black window make the boundary visible.
    p.vram[0][BG_MAP_1_BASE..].fill(1);
    p.vram[0][16..32].fill(0xff);
    p.begin_mode3_line();
    p.dmg_begin_transfer_line();
    p.mode3_wy_match_dot = Some(21);
    p.render_scanline_with_dot_fetcher::<false>(&mut |_| {});
    assert_eq!(p.win_line_counter, 1);
    assert_eq!(p.framebuffer[7] & 0xffffff, 0xffffff);
    assert_eq!(p.framebuffer[8] & 0xffffff, 0);
}

#[test]
fn disabled_window_insertion_makes_the_background_transparent_to_objects() {
    let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
    p.lcdc = 0x93;
    p.wx = 15;
    p.wy_matched = true;
    p.sprite_count = 1;
    p.line_sprites[0].x = 20;
    p.bgp = 0xe4;
    p.vram[0][0] = 0xff;
    p.begin_mode3_line();
    p.dmg_begin_transfer_line();
    p.render_scanline();
    assert_eq!(&p.line_color_zero[7..10], &[false, true, false]);
}

#[test]
fn enabling_sprites_during_transfer_respects_the_output_gate() {
    let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
    p.lcdc = 0x91;
    p.mode = MODE_TRANSFER;
    p.sprite_count = 1;
    p.line_sprites[0].x = 72;
    p.begin_mode3_line();
    p.dmg_begin_transfer_line();
    p.mode_clock = 32;
    p.write_reg(0xff40, 0x93);
    p.render_scanline();
    assert!(!p.cgb_line_obj_enabled[0]);
    assert!(p.cgb_line_obj_enabled[72]);
}

#[test]
fn disabling_obj_mid_fetch_preserves_only_an_already_latched_row() {
    for stage in [MODE3_OBJ_FETCH_STAGE_ATTR_0, MODE3_OBJ_FETCH_STAGE_LOW_1] {
        let mut p = Ppu::new(Model::Dmg(DmgRevision::RevC));
        p.lcdc = 0x91;
        p.mode = MODE_TRANSFER;
        p.mode_clock = 23;
        p.sprite_count = 1;
        p.mode3_obj_fetch_active = true;
        p.mode3_obj_fetch_stage = stage;
        let sprite = &mut p.line_sprites[0];
        sprite.fetched = true;
        sprite.obj_row_valid = stage == MODE3_OBJ_FETCH_STAGE_LOW_1;
        sprite.obj_lo = 0x35;
        p.mode3_latch_sprite_attributes();
        assert!(!p.mode3_obj_fetch_active);
        let sprite = &p.line_sprites[0];
        assert_eq!(sprite.obj_data_valid, stage == MODE3_OBJ_FETCH_STAGE_LOW_1);
        assert_eq!(sprite.fetched, sprite.obj_data_valid);
        assert_eq!(sprite.obj_lo, 0x35);
    }
}
