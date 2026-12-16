//! Hardware-verified timing and LCD output from vibe-gb-tests. See rom_inventory.md.
use crate::common::SerialTranscript;
use vibe_emu_core::{Cartridge, GameBoy, Model, hardware::CgbRevision};

const HBLANK_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_sprite_fetch_hblank_verify-v3-cgbBCD-agb.gbc");

const FRAME_START_ROM: &[u8] = include_bytes!(
    "../reference_data/oam_dma_frame_start_and_obj_fetch_pixels_verify-v1-cgbBCD-agb.gbc"
);

const SLOT_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_release_sprite_selection_verify-v1-cgbBCD-agb.gbc");

const TOP_EDGE_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_top_edge_sprite_pixels_verify-v1-cgbBCD-agb.gbc");

const WX_ROM: &[u8] =
    include_bytes!("../reference_data/window_wx_trigger_timing_verify-v1-cgbBCD-agb.gbc");

fn verify(model: Model, rom: &[u8], expected: &[u8], done_address: u16, png: &str) -> GameBoy {
    let mut gb = GameBoy::with_cartridge(model, Cartridge::from_bytes(rom.to_vec()), None).unwrap();
    let serial = SerialTranscript::attach(&mut gb, false);
    // The survey completes in about 400 frames from cartridge entry. Check
    // completed transfers so a ROM that merely writes SB cannot report success.
    let deadline = 500 * 70_224;
    // Some verifiers send the verdict before disabling the LCD to rebuild
    // the display. Start counting displayed frames only after both signals.
    while gb.elapsed_dots() < deadline
        && (!serial.read().ends_with(b"\n") || gb.inspect().peek(done_address) != 0xa5)
    {
        let result = gb.run_until_frame(deadline - gb.elapsed_dots());
        assert!(result.dots > 0 && !gb.inspect().cpu().faulted, "{model:?}");
    }
    assert_eq!(serial.read().as_slice(), expected, "{model:?}");

    assert_eq!(gb.inspect().peek(done_address), 0xa5, "{model:?}");
    crate::common::completed_frames(&mut gb, 3);
    check_screen(&gb, png);
    gb
}

fn check_screen(gb: &GameBoy, png: &str) {
    let model = gb.model();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/reference_screenshots/vibe-gb-tests")
        .join(png);
    let (width, height, reference) = crate::common::load_png_rgb(path);
    assert_eq!((width, height), (160, 144));
    for (i, (&pixel, &[r, g, b])) in gb
        .inspect()
        .lcd_pixels()
        .iter()
        .zip(reference.iter())
        .enumerate()
    {
        assert_eq!(
            pixel,
            u32::from_be_bytes([0, r, g, b]),
            "{model:?} {png} pixel {i}"
        );
    }
}

fn verify_sprite_fetch_hblank(model: Model, expected: &[u8]) {
    let png = if model.is_agb() {
        "verify-pass-gba.png"
    } else {
        "verify-pass-cgb.png"
    };
    verify(model, HBLANK_ROM, expected, 0xc200, png);
}

fn verify_frame_start_and_obj_fetch(model: Model) {
    // Serial covers the two row fingerprints and controls. The live LCD
    // independently exposes the sprite fetch result: ten columns on these
    // CGBs, eight (columns six and ten missing) on the measured GBA.
    let (serial, png): (&[u8], _) = if model.is_agb() {
        (
            b"PASS TIME GBA 4A4A 4A4A 081C 00\n",
            "edge-verify-pass-gba.png",
        )
    } else {
        (
            b"PASS TIME CGB 4A4A 4A4A 081C 00\n",
            "edge-verify-pass-cgb.png",
        )
    };
    verify(model, FRAME_START_ROM, serial, 0xc300, png);
}

#[test]
fn oam_dma_sprite_fetch_hblank_cgb_b() {
    verify_sprite_fetch_hblank(
        Model::Cgb(CgbRevision::RevB),
        b"PASS CGB 07C8 3C53 5659 00\n",
    );
}

#[test]
fn oam_dma_sprite_fetch_hblank_cgb_c() {
    verify_sprite_fetch_hblank(
        Model::Cgb(CgbRevision::RevC),
        b"PASS CGB 07C8 3C53 5659 00\n",
    );
}

#[test]
fn oam_dma_sprite_fetch_hblank_cgb_d() {
    verify_sprite_fetch_hblank(
        Model::Cgb(CgbRevision::RevD),
        b"PASS CGB 07C8 3C53 5659 00\n",
    );
}

#[test]
fn oam_dma_sprite_fetch_hblank_gba() {
    verify_sprite_fetch_hblank(Model::Agb, b"PASS GBA 07C8 AAC4 5659 00\n");
}

#[test]
fn oam_dma_frame_start_and_obj_fetch_pixels_cgb_b() {
    verify_frame_start_and_obj_fetch(Model::Cgb(CgbRevision::RevB));
}

#[test]
fn oam_dma_frame_start_and_obj_fetch_pixels_cgb_c() {
    verify_frame_start_and_obj_fetch(Model::Cgb(CgbRevision::RevC));
}

#[test]
fn oam_dma_frame_start_and_obj_fetch_pixels_cgb_d() {
    verify_frame_start_and_obj_fetch(Model::Cgb(CgbRevision::RevD));
}

#[test]
fn oam_dma_frame_start_and_obj_fetch_pixels_gba() {
    verify_frame_start_and_obj_fetch(Model::Agb);
}

fn verify_release_sprite_selection(model: Model) {
    verify(
        model,
        SLOT_ROM,
        b"PASS SLOT\n",
        0xc200,
        "slot-verify-pass.png",
    );
}

#[test]
fn oam_dma_release_sprite_selection_cgb_b() {
    verify_release_sprite_selection(Model::Cgb(CgbRevision::RevB));
}

#[test]
fn oam_dma_release_sprite_selection_cgb_c() {
    verify_release_sprite_selection(Model::Cgb(CgbRevision::RevC));
}

#[test]
fn oam_dma_release_sprite_selection_cgb_d() {
    verify_release_sprite_selection(Model::Cgb(CgbRevision::RevD));
}

#[test]
fn oam_dma_release_sprite_selection_gba() {
    verify_release_sprite_selection(Model::Agb);
}

fn verify_top_edge_sprite_pixels(model: Model) {
    // STAT checks line 1 timing. Only the LCD can show whether the five
    // pixels at X=83..87 survived the transfer, independently of the repeats.
    verify(
        model,
        TOP_EDGE_ROM,
        b"PASS TIME TOP\n",
        0xc200,
        "top-edge-verify-pass.png",
    );
}

#[test]
fn oam_dma_top_edge_sprite_pixels_cgb_b() {
    verify_top_edge_sprite_pixels(Model::Cgb(CgbRevision::RevB));
}

#[test]
fn oam_dma_top_edge_sprite_pixels_cgb_c() {
    verify_top_edge_sprite_pixels(Model::Cgb(CgbRevision::RevC));
}

#[test]
fn oam_dma_top_edge_sprite_pixels_cgb_d() {
    verify_top_edge_sprite_pixels(Model::Cgb(CgbRevision::RevD));
}

#[test]
fn oam_dma_top_edge_sprite_pixels_gba() {
    verify_top_edge_sprite_pixels(Model::Agb);
}

fn verify_wx_trigger(model: Model) {
    use vibe_emu_core::gameboy::{Button, Buttons, Player};

    // Serial only checks the STAT readings. The window row and left edge
    // can both be wrong even when every STAT sample matches hardware.
    let mut gb = verify(
        model,
        WX_ROM,
        b"PASS TIME WX\n",
        0xc200,
        "wx-verify-wx00.png",
    );
    for (button, png) in [
        (Button::Right, "wx-verify-wx01.png"),
        (Button::Right, "wx-verify-wx02.png"),
        (Button::Down, "wx-verify-edge.png"),
    ] {
        gb.set_buttons(Player::One, Buttons::default().with(button, true));
        crate::common::completed_frames(&mut gb, 3);
        gb.set_buttons(Player::One, Buttons::default());
        crate::common::completed_frames(&mut gb, 3);
        check_screen(&gb, png);
    }
}

#[test]
fn window_wx_trigger_timing_cgb_b() {
    verify_wx_trigger(Model::Cgb(CgbRevision::RevB));
}

#[test]
fn window_wx_trigger_timing_cgb_c() {
    verify_wx_trigger(Model::Cgb(CgbRevision::RevC));
}

#[test]
fn window_wx_trigger_timing_cgb_d() {
    verify_wx_trigger(Model::Cgb(CgbRevision::RevD));
}

#[test]
fn window_wx_trigger_timing_gba() {
    verify_wx_trigger(Model::Agb);
}

const BUS_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_obj_tile_fetch_verify-v1-cgbBCD-agb.gbc");

const MAP_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_obj_tile_source_verify-v1-cgbBCD-agb.gbc");
const TAG_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_obj_fetch_latch_verify-v1-cgbBCD-agb.gbc");
const LANE_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_obj_word_update_verify-v1-cgbBCD-agb.gbc");
const SCAN_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_scan_resume_verify-v1-cgbBCD-agb.gbc");
const HOLD_ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_vblank_obj_latch_verify-v1-cgbBCD-agb.gbc");

const RETAIL_MODELS: [Model; 4] = [
    Model::Cgb(CgbRevision::RevB),
    Model::Cgb(CgbRevision::RevC),
    Model::Cgb(CgbRevision::RevD),
    Model::Agb,
];

fn verify_both_pages(rom: &[u8], serial: &[u8], name: &str) {
    use vibe_emu_core::gameboy::{Button, Buttons, Player};

    for model in RETAIL_MODELS {
        let profile = if model.is_agb() { "gba" } else { "cgb" };
        let prefix = format!("{name}-verify-{profile}");
        let mut gb = verify(model, rom, serial, 0xc200, &format!("{prefix}-a.png"));
        gb.set_buttons(Player::One, Buttons::default().with(Button::Right, true));
        crate::common::completed_frames(&mut gb, 3);
        gb.set_buttons(Player::One, Buttons::default());
        crate::common::completed_frames(&mut gb, 3);
        check_screen(&gb, &format!("{prefix}-b.png"));
    }
}

#[test]
fn oam_dma_obj_tile_fetch() {
    verify_both_pages(BUS_ROM, b"PASS TIME BUS\n", "bus");
}

#[test]
fn oam_dma_obj_tile_source() {
    verify_both_pages(MAP_ROM, b"PASS TIME MAP\n", "map");
}

#[test]
fn oam_dma_obj_fetch_latch() {
    verify_both_pages(TAG_ROM, b"PASS TIME TAG\n", "tag");
}

#[test]
fn oam_dma_obj_word_update() {
    for model in RETAIL_MODELS {
        let png = if model.is_agb() {
            "lane-verify-gba.png"
        } else {
            "lane-verify-cgb.png"
        };
        verify(model, LANE_ROM, b"PASS TIME LANE\n", 0xc200, png);
    }
}

#[test]
fn oam_dma_scan_resume() {
    for model in RETAIL_MODELS {
        verify(
            model,
            SCAN_ROM,
            b"PASS TIME SCAN\n",
            0xc200,
            "scan-verify.png",
        );
    }
}

#[test]
fn oam_dma_vblank_obj_latch() {
    for model in RETAIL_MODELS {
        verify(
            model,
            HOLD_ROM,
            b"PASS TIME HOLD\n",
            0xc200,
            "hold-verify.png",
        );
    }
}
