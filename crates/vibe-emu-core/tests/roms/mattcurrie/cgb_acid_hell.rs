use crate::common;
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, Model},
};

#[test]
fn cgb_acid_hell() {
    let rom = "cgb-acid-hell/cgb-acid-hell.gbc";
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        if model == Model::Cgb(CgbRevision::RevD) {
            // The author confirms the different CGB-D image on physical hardware.
            // https://github.com/mattcurrie/cgb-acid-hell/issues/1
            // Digital reference: SameBoy 1.0.2, CGB-D, uncorrected RGB, 120 frames.
            let mut gb = GameBoy::new(model);
            gb.load_cart(Cartridge::from_bytes(
                std::fs::read(common::rom_path(rom)).unwrap(),
            ));
            common::completed_frames(&mut gb, 120);
            assert_eq!(
                common::frame_digest(gb.inspect().lcd_pixels()),
                "c01644c11c0777a2bc2f46fd5a128ca2fbbc6101948af3f96c7a671e7e26868a"
            );
        } else {
            common::check_rom_screen(rom, model, "cgb-acid-hell/cgb-acid-hell.png", 120);
        }
    }
}
