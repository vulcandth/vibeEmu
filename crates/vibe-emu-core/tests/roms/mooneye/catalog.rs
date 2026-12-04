pub fn trials() -> Vec<libtest_mimic::Trial> {
    crate::mooneye_runner::trials(false, include_str!("ignored.txt"))
}
