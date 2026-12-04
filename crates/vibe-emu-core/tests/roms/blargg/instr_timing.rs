#[test]
fn instr_timing() {
    super::check_serial(
        &crate::common::rom_path("blargg/instr_timing/instr_timing.gb"),
        10_000_000,
    );
}
