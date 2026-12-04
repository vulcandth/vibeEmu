use crate::common;

fn run_individual(rom_name: &str) {
    let path = common::roms_dir()
        .join("blargg/mem_timing/individual")
        .join(rom_name);
    super::check_serial(&path, 10_000_000);
}

#[test]
fn mem_timing_read() {
    run_individual("01-read_timing.gb");
}

#[test]
fn mem_timing_write() {
    run_individual("02-write_timing.gb");
}

#[test]
fn mem_timing_modify() {
    run_individual("03-modify_timing.gb");
}
