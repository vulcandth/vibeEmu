use super::{Case, Check};

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    let model = if cgb { "cgb" } else { "dmg" };
    for (menu, (name, seconds)) in [
        ("basic-tests", 15),
        ("range-tests", 10),
        ("sub-second-writes", 28),
    ]
    .into_iter()
    .enumerate()
    {
        cases.push(Case {
            rom: "rtc3test/rtc3test.gb".into(),
            cgb,
            check: Check::Rtc {
                menu: menu as u8,
                seconds,
                png: format!("rtc3test/rtc3test-{name}-{model}.png"),
            },
        });
    }
}
