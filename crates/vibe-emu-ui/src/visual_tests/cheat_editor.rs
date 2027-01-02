//! Exercise the actual forms, file and cartridge with the bundled Air Mail ROM.
use super::*;

fn reload(s: &mut Desktop) {
    s.app.cheats = cheats::Panel::load_in(
        &s._profile.path().join("cheats"),
        &mut s.app.gb.lock().unwrap(),
    );
    s.settle();
}

fn clock_byte(s: &Desktop) -> u8 {
    s.app.gb.lock().unwrap().inspect().peek(0x1e3b)
}

#[test]
fn hardcore_review_ignores_an_enabled_cheat_file_without_modifying_it() {
    use vibe_emu_frontend::cheats::{Change, Entry, Session};
    let mut s = Desktop::new();
    let (mut other, _) = cloudrise(EmulationMode::ForceCgb);
    let dir = s._profile.path().join("cheats");
    Session::open(&dir, &mut other)
        .change(
            &mut other,
            Change::Save {
                index: None,
                entry: Entry::new("Test", "99E-3BE-2AA", true),
            },
        )
        .unwrap();
    assert_eq!(clock_byte(&s), 0x30);
    reload(&mut s);
    assert_eq!(
        clock_byte(&s),
        if vibe_emu_achievements::REVIEW_BUILD {
            0x30
        } else {
            0x99
        }
    );
    let (mut fresh, _) = cloudrise(EmulationMode::ForceCgb);
    assert!(Session::open(&dir, &mut fresh).list().entries[0].enabled);
}

fn check_formats(s: &mut Desktop) {
    let size = s.size;
    s.click("Code formats");
    assert!(s.app.reader.is_some());
    s.view = View::Reader;
    s.size = vec2(712., 536.);
    s.settle();
    for title in ["Cheat codes", "Game Genie", "GameShark"] {
        s.single_line(title);
    }
    s.app.reader = None;
    s.view = View::Cheats;
    s.size = size;
    s.settle();
}

pub(super) fn visit(mut s: Desktop, mut capture: impl FnMut(&mut Desktop, &str)) {
    s.size = cheats::SIZE.into();
    s.view = View::Cheats;
    reload(&mut s);
    s.single_line("No cheats for this game");
    assert_eq!(clock_byte(&s), 0x30);
    s.click("Add cheat…");
    s.pass(vec![Event::Paste("99E-3BE-2AA".into())]);
    s.settle();
    s.single_line("Game Genie · Replace $30 with $99 at $1E3B");
    s.key(egui::Key::Tab);
    s.pass(vec![Event::Text("99 seconds per route".into())]);
    s.settle();
    s.single_line("99 seconds per route");
    s.assert_dialog_order("Save");
    capture(&mut s, "cheat-editor");
    check_formats(&mut s);
    s.single_line("99 seconds per route");
    s.single_line("99E-3BE-2AA");
    s.click("Save");
    assert_eq!(clock_byte(&s), 0x99);
    s.click("99 seconds per route");
    assert_eq!(clock_byte(&s), 0x30);
    s.click("99 seconds per route");
    s.click("Enable cheats");
    reload(&mut s);
    assert_eq!(s.app.cheats.menu_label(), "Cheats…");
    assert_eq!(clock_byte(&s), 0x30);
    s.click("Enable cheats");
    assert_eq!(clock_byte(&s), 0x99);

    s.click("Add cheat…");
    s.pass(vec![Event::Paste("010072D8\n01596DD8".into())]);
    s.settle();
    s.single_line("2 GameShark codes");
    s.key(egui::Key::Tab);
    s.pass(vec![Event::Text("Calm wind and freeze the clock".into())]);
    s.settle();
    s.click("Until turned off");
    s.click("Set frame count");
    s.single_line("60");
    s.click("Save");
    assert_eq!(s.app.cheats.menu_label(), "Cheats (2 Active)…");
    reload(&mut s);
    s.single_line("Calm wind and freeze the clock");
    s.single_line("010072D8  +1 · 60 frames");
    assert_eq!(s.app.cheats.menu_label(), "Cheats (1 Active)…");
    capture(&mut s, "cheats");
    s.click("Edit…");
    s.click("Delete…");
    s.click("Cancel");
    s.key(egui::Key::Escape);
    s.single_line("Enable cheats");
    assert_eq!(clock_byte(&s), 0x99);
    s.click("Edit…");
    s.click("Delete…");
    s.click("Delete");
    assert_eq!(clock_byte(&s), 0x30);
    s.single_line("Calm wind and freeze the clock");
}

#[test]
fn cheat_editor_on_each_platform() {
    for screen in Desktop::platforms() {
        visit(screen, |s, _| s.output.textures_delta.clear());
    }
}

#[test]
fn cheat_duration_expires_in_game_time_without_rearming_an_open_edit() {
    let mut s = Desktop::new();
    s.view = View::Cheats;
    s.size = cheats::SIZE.into();
    reload(&mut s);
    s.click("Add cheat…");
    s.pass(vec![Event::Paste("99E-3BE-2AA".into())]);
    s.settle();
    s.click("Until turned off");
    s.key(egui::Key::Escape);
    s.single_line("Duration:");
    s.click("Until turned off");
    s.click("Once (1 frame)");
    s.click("Save");
    s.single_line("99E-3BE-2AA · 1 frame");
    assert_eq!(clock_byte(&s), 0x99);
    s.click("Edit…");
    s.settle();
    assert_eq!(clock_byte(&s), 0x99);
    s.app.gb.lock().unwrap().run_until_frame(80_000);
    s.app.poll_frames();
    s.settle();
    assert_eq!(clock_byte(&s), 0x30);
    s.click("Save");
    assert_eq!(s.app.cheats.menu_label(), "Cheats…");
    assert_eq!(clock_byte(&s), 0x30);
    s.click("99E-3BE-2AA · 1 frame");
    assert_eq!(clock_byte(&s), 0x99);
    reload(&mut s);
    assert_eq!(clock_byte(&s), 0x30);
}

#[test]
fn cheat_input_and_external_list_conflicts_are_recoverable() {
    use vibe_emu_frontend::cheats::{Change, Entry, Session};

    let mut s = Desktop::new();
    s.size = vec2(332.0, 260.0);
    s.view = View::Cheats;
    reload(&mut s);
    s.click("Add cheat…");
    s.pass(vec![Event::Paste("99E-3BE-2AA + abc!".into())]);
    s.settle();
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::Enter);
    s.single_line("Name (optional)");
    assert_eq!(clock_byte(&s), 0x30);
    check_formats(&mut s);
    s.single_line("99E-3BE-2AA + abc!");
    s.key(egui::Key::Escape);
    s.single_line("No cheats for this game");
    s.click("Add cheat…");
    s.pass(vec![Event::Paste("01596DD8".into())]);
    s.settle();
    let (mut other, _) = cloudrise(EmulationMode::ForceCgb);
    let mut writer = Session::open(&s._profile.path().join("cheats"), &mut other);
    writer
        .change(
            &mut other,
            Change::Save {
                index: None,
                entry: Entry::new("New in another window", "99E-3BE-2AA", true),
            },
        )
        .unwrap();
    s.click("Save");
    assert_eq!(clock_byte(&s), 0x30);
    s.click("Cancel");
    s.click("Reload");
    s.single_line("New in another window");
    assert_eq!(clock_byte(&s), 0x99);
}
