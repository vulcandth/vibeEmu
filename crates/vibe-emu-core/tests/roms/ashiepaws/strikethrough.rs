use crate::common;
use vibe_emu_core::hardware::Model;

#[test]
fn strikethrough_dmg() {
    common::check_rom_screen(
        "strikethrough/strikethrough.gb",
        Model::default(),
        "strikethrough/strikethrough-dmg.png",
        120,
    );
}

#[test]
fn strikethrough_cgb() {
    use vibe_emu_core::hardware::CgbRevision;
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        common::check_rom_screen(
            "strikethrough/strikethrough.gb",
            Model::Cgb(revision),
            "strikethrough/strikethrough-cgb.png",
            120,
        );
    }
}
