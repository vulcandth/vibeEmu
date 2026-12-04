use crate::common;

#[test]
fn cgb_acid2() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        let image = "cgb-acid2";
        common::check_rom_screen(
            "cgb-acid2/cgb-acid2.gbc",
            model,
            &format!("cgb-acid2/{image}.png"),
            120,
        );
    }
}
