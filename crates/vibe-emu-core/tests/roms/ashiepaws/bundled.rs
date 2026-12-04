use super::{Case, Check};

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    cases.push(Case {
        rom: "bully/bully.gb".into(),
        cgb,
        check: Check::Bully,
    });
}
