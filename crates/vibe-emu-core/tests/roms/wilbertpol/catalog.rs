pub fn trials() -> Vec<libtest_mimic::Trial> {
    crate::mooneye_runner::trials(true, include_str!("ignored.txt"))
}
