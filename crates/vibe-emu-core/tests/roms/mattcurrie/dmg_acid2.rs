use crate::common;

#[test]
fn dmg_acid2() {
    for (model, _) in common::models::ALL {
        let image = if model.is_cgb() {
            "dmg-acid2-cgb"
        } else {
            "dmg-acid2-dmg"
        };
        common::check_rom_screen(
            "dmg-acid2/dmg-acid2.gb",
            model,
            &format!("dmg-acid2/{image}.png"),
            120,
        );
    }
}
