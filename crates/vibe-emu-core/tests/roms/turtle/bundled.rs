use super::Case;

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    let mut screen = |rom, png, frames| cases.push(Case::screen(rom, png, cgb, frames));
    for name in ["window_y_trigger", "window_y_trigger_wx_offscreen"] {
        screen(
            format!("turtle-tests/{name}/{name}.gb"),
            format!("turtle-tests/{name}/{name}.png"),
            40,
        );
    }
}
