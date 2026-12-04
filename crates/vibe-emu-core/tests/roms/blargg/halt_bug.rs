#[test]
fn halt_bug_rom() {
    for model in super::DEVICES {
        crate::common::check_rom_screen(
            "blargg/halt_bug.gb",
            model,
            "blargg/halt_bug-dmg-cgb.png",
            120,
        );
    }
}
