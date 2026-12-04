use super::Case;

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    let model = if cgb { "cgb" } else { "dmg" };
    let mut screen = |rom, png, frames| cases.push(Case::screen(rom, png, cgb, frames));
    screen(
        "mbc3-tester/mbc3-tester.gb".into(),
        format!("mbc3-tester/mbc3-tester-{model}.png"),
        60,
    );
}
