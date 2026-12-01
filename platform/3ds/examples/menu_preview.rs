//! Render real menu code for visual review without console hardware.
use vibe_emu_3ds::menu::{Icon, Layout, Row, View};
fn main() -> std::io::Result<()> {
    let mut view = View {
        layout: Layout::List,
        title: "Paused".into(),
        subtitle: "Polished Crystal".into(),
        rows: vec![
            Row::new("Resume game", "", Icon::Play),
            Row::new("Save states", "Slot 1", Icon::Save),
            Row::new("Settings", "", Icon::Settings),
            Row::new("Take screenshot", "", Icon::Camera),
            Row::new("Game library", "4 games", Icon::Game),
            Row::new("Reset game", "", Icon::Reset),
        ],
        selected: 1,
        notice: "Your game is paused".into(),
        error: false,
        footer: "A Select    B Resume    Touch to select".into(),
    };
    if std::env::args().any(|a| a == "--playing") {
        view.layout = Layout::Playing;
        view.title = "Now playing".into();
    }
    let image = view.render();
    let mut ppm = b"P6\n320 240\n255\n".to_vec();
    for p in image.pixels {
        ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    std::fs::write(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/tmp/vibe-menu.ppm".into()),
        ppm,
    )
}
