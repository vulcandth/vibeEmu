use crate::common;

#[test]
fn latch_rtc_png() {
    for (model, _) in common::models::ALL {
        common::check_rom_screen(
            "gbeshootout/cpp/latch-rtc-test.gb",
            model,
            "gbeshootout/cpp/latch-rtc-test.png",
            600,
        );
    }
}

#[test]
fn rtc_invalid_banks_png() {
    for (model, _) in common::models::ALL {
        common::check_rom_screen(
            "gbeshootout/cpp/rtc-invalid-banks-test.gb",
            model,
            "gbeshootout/cpp/rtc-invalid-banks-test.png",
            600,
        );
    }
}
