use super::{Case, Check};

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    let model = if cgb { "cgb" } else { "dmg" };
    let mut screen = |rom, png, frames| cases.push(Case::screen(rom, png, cgb, frames));
    for name in ["lycscx", "lycscy", "palettely", "scxly"] {
        let reference_model = if name.starts_with("lyc") {
            "cgb-dmg"
        } else {
            model
        };
        screen(
            format!("scribbltests/{name}/{name}.gb"),
            format!("scribbltests/{name}/{name}-{reference_model}.png"),
            30,
        );
    }
    screen(
        "scribbltests/statcount/statcount-auto.gb".into(),
        "scribbltests/statcount/statcount_auto-cgb-dmg.png".into(),
        300,
    );
    cases.push(Case {
        rom: "scribbltests/statcount/statcount.gb".into(),
        cgb,
        check: Check::Statcount,
    });
    cases.push(Case {
        rom: "scribbltests/winpos/winpos.gb".into(),
        cgb,
        check: Check::WinPos,
    });
    cases.push(Case {
        rom: "scribbltests/fairylake/fairylake.gb".into(),
        cgb,
        check: Check::Fairylake,
    });
}
