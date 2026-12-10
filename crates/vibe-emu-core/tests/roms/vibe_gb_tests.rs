//! OAM DMA sprite fetch and HBlank timing verification ROM v3. Fixture provenance and retail measurements are in rom_inventory.md.
use crate::common::SerialTranscript;
use vibe_emu_core::{Cartridge, GameBoy, Model, hardware::CgbRevision};

const ROM: &[u8] =
    include_bytes!("../reference_data/oam_dma_sprite_fetch_hblank_verify-v3-cgbBCD-agb.gbc");

fn verify_sprite_fetch_hblank(model: Model, expected: &[u8]) {
    let mut gb = GameBoy::with_cartridge(model, Cartridge::from_bytes(ROM.to_vec()), None).unwrap();
    let serial = SerialTranscript::attach(&mut gb, false);
    // The survey completes in about 400 frames from cartridge entry. Check
    // completed transfers so a ROM that merely writes SB cannot report success.
    let deadline = 500 * 70_224;
    while gb.elapsed_dots() < deadline && !serial.read().ends_with(b"\n") {
        let result = gb.run_until_frame(deadline - gb.elapsed_dots());
        assert!(result.dots > 0 && !gb.inspect().cpu().faulted, "{model:?}");
    }
    assert_eq!(serial.read().as_slice(), expected, "{model:?}");

    // The transfer completes before the ROM draws the summary. Wait through
    // the LCD restart and a full frame before comparing the visible result.
    crate::common::completed_frames(&mut gb, 3);
    assert_eq!(gb.inspect().peek(0xc200), 0xa5);
    let png = if model.is_agb() {
        "verify-pass-gba.png"
    } else {
        "verify-pass-cgb.png"
    };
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
            "{model:?} pixel {i}"
        );
    }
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
