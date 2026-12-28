use super::*;

fn assert_menu_focus(s: &Desktop, label: &str) {
    let id = s.ctx.memory(|m| m.focused()).expect("menu focus");
    let focus = s.ctx.read_response(id).unwrap();
    let pos = s.label(label);
    assert!(
        focus.interact_rect.contains(pos),
        "{label} at {pos:?} outside focused item {:?} (visible {:?})",
        focus.rect,
        focus.interact_rect
    );
}

#[cfg(not(target_os = "android"))]
#[test]
fn settings_search_opens_the_matching_page_and_allows_switching() {
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(490., 480.);
    s.app.show_options = true;
    s.settle();
    s.click("Search settings");
    s.pass(vec![Event::Text("test gamepad".into())]);
    s.settle();
    s.single_line("Bottom face");
    s.click("Keyboard");
    s.label("Up arrow");
    s.click("Clear");
    s.pass(vec![Event::Text("output device".into())]);
    s.settle();
    s.single_line("System default");
}

#[cfg(not(target_os = "android"))]
#[test]
fn test_a_controller_and_swap_clear_cancel_and_restore_its_bindings() {
    use gamepad::{Input::*, Sample};
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(700., 520.);
    s.app.show_options = true;
    s.app.options_tab = OptionsTab::Controls;
    let pad = &mut s.app.pad_editor;
    pad.test_sample = Some(Sample::preview(&[South]));
    s.settle();
    s.click("Controller");
    s.single_line("Player 1  ·  Gamepad");
    s.single_line("P1 Bottom face");
    s.click("Right face");
    s.label("Press a button or move a stick.");
    s.app.pad_editor.test_sample = Some(Sample::preview(&[]));
    s.settle();
    s.app.pad_editor.test_sample = Some(Sample::preview(&[South]));
    s.settle();
    s.single_line("New button");
    s.click("Swap buttons");
    assert_eq!(s.app.ui_config.controller.binding((4, 0)), East);
    assert_eq!(s.app.ui_config.controller.binding((5, 0)), South);
    s.single_line("D-pad right");
    s.single_line("L stick down");
    s.click("L stick up");
    s.key(egui::Key::Escape);
    assert!(s.app.show_options && !s.app.capturing_control());
    assert_eq!(s.app.ui_config.controller.binding((2, 1)), LeftUp);
    s.click("R trigger");
    s.click("Unbind");
    let saved = ui_config::load_from_file(&s.app.ui_config_path);
    assert_eq!(saved.controller.binding((8, 1)), Unbound);
    assert_eq!(saved.controller.binding((4, 0)), East);
    s.click("Restore defaults");
    assert_eq!(s.app.ui_config.controller, gamepad::Layout::default());
    s.click("Keyboard");
    s.label("Up arrow");
}

#[test]
fn troubleshooting_copies_exactly_the_preview_and_opens_no_links() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    let mut s = Desktop::new();
    assert!(s.app.entries(MainMenu::Help, true).iter().any(|item| {
        matches!(
            item,
            Entry::Item {
                command: Command::Troubleshooting,
                enabled: true,
                ..
            }
        )
    }));
    s.settle();
    s.click("Help");
    s.click("Troubleshooting…");
    let preview = s.app.troubleshooting.clone().unwrap();
    assert!(preview.contains("Renderer: Offscreen"));
    assert!(preview.contains("Model: CGB-"));
    assert!(!preview.contains("Cloudrise"));
    s.view = View::Troubleshooting;
    s.size = vec2(318.0, 176.0);
    s.settle();
    s.label("Report a problem on GitHub");
    s.click("Copy troubleshooting info");
    let copies: Vec<_> = s
        .output
        .platform_output
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            egui::OutputCommand::CopyText(text) => Some(text),
            egui::OutputCommand::OpenUrl(_) => panic!("copy must stay offline"),
            _ => None,
        })
        .collect();
    assert_eq!(copies, [&preview]);
    s.click("Close");
    assert!(s.app.troubleshooting.is_none());
}

#[test]
fn help_links_send_each_public_url_to_the_native_browser() {
    // egui still emits these commands when the native backend silently
    // drops them. The offscreen harness cannot open a real browser.
    let manifest = include_str!("../../Cargo.toml")
        .parse::<toml::Table>()
        .unwrap();
    let eframe = &manifest["dependencies"]["eframe"];
    if eframe
        .get("default-features")
        .and_then(toml::Value::as_bool)
        == Some(false)
    {
        let features = eframe["features"].as_array().unwrap();
        for feature in ["links", "clipboard"] {
            assert!(
                features.iter().any(|f| f.as_str() == Some(feature)),
                "eframe {feature}"
            );
        }
    }
    use crate::workspace::menus::{Command, Entry, MainMenu};
    let mut s = Desktop::new();
    for (label, expected) in [
        ("Project website…", "https://vulcandth.github.io/vibeEmu/"),
        (
            "View releases…",
            "https://github.com/vulcandth/vibeEmu/releases",
        ),
        ("Discord community…", "https://discord.gg/nPUXg3PdcX"),
    ] {
        assert!(s.app.entries(MainMenu::Help, true).iter().any(|item| {
            matches!(item, Entry::Item { label: name, command: Command::OpenUrl(url), enabled: true, .. } if name == label && *url == expected)
        }));
        s.settle();
        s.click("Help");
        s.click(label);
        // Desktop accumulates every frame. Consume commands as the native
        // integration would before opening the menu again.
        let urls: Vec<_> = s
            .output
            .platform_output
            .commands
            .drain(..)
            .filter_map(|command| {
                if let egui::OutputCommand::OpenUrl(link) = command {
                    Some(link.url)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(urls, [expected]);
    }
}

#[test]
fn short_menus_follow_the_keyboard_and_wrap_after_pointer_or_key_open() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.size = vec2(320., 168.);
    s.app.ui_config.preferences.show_status = false;
    s.settle();
    s.shortcut(Modifiers::ALT, Key::T);
    assert_menu_focus(&s, "Settings…");
    s.key(Key::ArrowUp);
    assert_menu_focus(&s, "Detached debugger");
    s.key(Key::ArrowDown);
    assert_menu_focus(&s, "Settings…");
    s.key(Key::Escape);
    s.click("Tools");
    s.key(Key::ArrowDown);
    assert_menu_focus(&s, "Settings…");
    s.key(Key::ArrowUp);
    assert_menu_focus(&s, "Detached debugger");
    s.key(Key::ArrowUp);
    assert_menu_focus(&s, "Sound Viewer");
    s.key(Key::ArrowDown);
    s.key(Key::Enter);
    assert!(s.app.show_debugger);
}

#[test]
fn keyboard_switch_ignores_a_resting_pointer_until_it_moves_again() {
    let mut s = Desktop::new();
    s.settle();
    let file = s.label("File");
    let view = s.label("View");
    s.click_at(file);
    s.pass(vec![Event::PointerMoved(file)]);
    // Keep the pointer stationary throughout the new popup's sizing pass.
    for pressed in [true, false] {
        s.pass(vec![Event::Key {
            key: egui::Key::ArrowRight,
            physical_key: None,
            pressed,
            modifiers: Default::default(),
            repeat: false,
        }]);
    }
    for _ in 0..3 {
        s.pass(Vec::new());
    }
    assert_menu_focus(&s, "Pause");
    s.pass(vec![Event::PointerMoved(view)]);
    s.settle();
    s.label("Window scale");
    s.key(egui::Key::Escape);
    assert!(!egui::Popup::is_any_open(&s.ctx));
}

#[test]
fn horizontal_menu_navigation_wraps_and_enters_the_selected_branch() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.settle();
    s.key(Key::F10);
    assert_menu_focus(&s, "Open ROM…");
    s.key(Key::ArrowLeft);
    assert_menu_focus(&s, "vibeEmu Help");
    s.key(Key::ArrowRight);
    assert_menu_focus(&s, "Open ROM…");
    s.key(Key::ArrowRight);
    assert_menu_focus(&s, "Pause");
    s.key(Key::ArrowDown);
    s.key(Key::ArrowDown);
    assert_menu_focus(&s, "Speed");
    s.key(Key::ArrowRight);
    assert_menu_focus(&s, "25%");
    s.key(Key::ArrowLeft);
    assert_menu_focus(&s, "Speed");
    s.shortcut(Modifiers::ALT, Key::V);
    assert_menu_focus(&s, "Play");
    s.key(Key::Escape);
    assert!(!egui::Popup::is_any_open(&s.ctx));
}

#[test]
fn access_the_menu_bar_and_a_submenu_entirely_from_the_keyboard() {
    use egui::{Key, Modifiers, Popup};
    let mut screen = Desktop::new();
    screen.settle();
    screen.key(Key::F10);
    screen.label("Open ROM…");
    screen.key(Key::Escape);
    assert!(!Popup::is_any_open(&screen.ctx));
    screen.shortcut(Modifiers::ALT, Key::E);
    screen.label("Pause");
    screen.key(Key::ArrowDown);
    screen.key(Key::ArrowDown);
    screen.key(Key::ArrowRight);
    screen.label("25%");
    screen.key(Key::ArrowDown);
    screen.key(Key::Enter);
    assert_eq!(screen.app.ui_config.preferences.speed_percent, 50);
    assert!(!Popup::is_any_open(&screen.ctx));
    screen.shortcut(Modifiers::ALT, Key::V);
    screen.label("Window scale");
    screen.key(Key::End);
    screen.key(Key::Escape);
    assert!(!Popup::is_any_open(&screen.ctx));
    screen.shortcut(Modifiers::ALT, Key::H);
    screen.label("vibeEmu Help");
    screen.key(Key::Enter);
    assert_eq!(
        screen.app.reader.as_ref().unwrap().document,
        help::Document::Guide
    );
}

fn check_compact_view_menu(mut screen: Desktop) {
    screen.size = vec2(320.0, 192.0);
    screen.settle();
    screen.click("View");
    screen.click("Window scale");
    screen.check_cascade("Picture only", "1×");
    screen.single_line("Status bar");
    screen.click("Picture only");
    assert!(screen.app.picture_only);
}

#[test]
fn native_fonts_keep_the_menu_and_its_neighboring_items_reachable() {
    Desktop::each_native_font(check_compact_view_menu);
}

#[test]
fn a_fractional_line_height_keeps_the_last_view_command_visible() {
    // The bundled font at this size has an approximately 17.7 pt line box,
    // like Noto Sans at 13 pt on Linux. Both must fit in 19 pt menu rows.
    let screen = Desktop::new();
    screen.ctx.all_styles_mut(|s| desktop::typography(s, 15.4));
    check_compact_view_menu(screen);
}

#[test]
fn a_full_recent_list_leaves_the_parent_and_its_shortcuts_usable() {
    use egui::os::OperatingSystem::{Mac, Nix, Windows};
    for os in [Mac, Nix, Windows] {
        let mut s = Desktop::on_platform(os);
        s.app.ui_config.pinned_roms = vec![PathBuf::from("Demo.gb")];
        s.app.ui_config.recent_roms = (1..=12)
            .map(|n| {
                PathBuf::from(format!(
                    "A very long cartridge name — revision {n:02} (Color).gbc"
                ))
            })
            .collect();
        s.app.ui_config.preferences.show_status = false;
        for points in [13.0, 14.0, 15.0] {
            s.ctx
                .all_styles_mut(|style| desktop::typography(style, points));
            s.size = vec2(320.0, 168.0);
            s.settle();
            s.click("File");
            s.click("Recent ROMs");
            s.check_cascade("Reload ROM", "Demo.gb");
            let shortcut = s.app.shortcut_text(&s.ctx, Action::ReloadRom);
            s.click(&shortcut);
            assert_eq!(s.app.pending_rom_load.take(), s.app.current_rom_path);
            s.click("File");
            s.click("Recent ROMs");
            s.click("Demo.gb");
            assert_eq!(
                s.app.pending_rom_load.take(),
                Some(PathBuf::from("Demo.gb"))
            );
        }
    }
}

#[test]
fn a_submenu_never_blocks_clicks_in_the_parent_menu() {
    let mut screen = Desktop::new();
    screen.app.ui_config.recent_roms = vec![
        "Cloudrise.gb".into(),
        "An exceptionally long name with no convenient breaks (Version 1.0) (Color).gbc".into(),
    ];
    for size in [
        vec2(320.0, 336.0),
        vec2(320.0, 192.0),
        vec2(320.0, 168.0),
        vec2(352.0, 336.0),
        vec2(384.0, 432.0),
        vec2(400.0, 368.0),
        vec2(640.0, 624.0),
    ] {
        screen.size = size;
        screen.app.ui_config.preferences.show_status = size.y > 168.0;
        screen.settle();
        screen.click("Emulation");
        screen.click("Speed");
        screen.check_cascade("Speed", "25%");
        // Click close to the outside edge as well as in the label itself.
        let mute_key = screen.app.shortcut_text(&screen.ctx, Action::ToggleMute);
        screen.click(&mute_key);
        let sound = &screen.app.sound_enabled;
        assert!(!sound.load(Ordering::Relaxed), "Mute blocked at {size:?}");
        screen.app.dispatch_action(&screen.ctx, Action::ToggleMute);
        screen.settle();
        screen.click("File");
        screen.click("Recent ROMs");
        screen.check_cascade("Reload ROM", "Pin ROM");
        screen.click("Reload ROM");
        assert_eq!(
            screen.app.pending_rom_load.take(),
            screen.app.current_rom_path,
            "Reload blocked at {size:?}"
        );
        screen.click("View");
        screen.click("Window scale");
        screen.check_cascade("Fit to screen", "1×");
        screen.single_line("6×");
        let scale = screen.app.ui_config.window_size;
        screen.click("Fit to screen");
        assert_eq!(
            screen.app.ui_config.window_size,
            WindowSize::FullscreenStretched,
            "Fit blocked at {size:?}"
        );
        screen
            .app
            .dispatch_action(&screen.ctx, Action::ToggleFullscreen);
        assert_eq!(screen.app.ui_config.window_size, scale);
    }
}

#[test]
fn exception_search_includes_group_titles_and_the_actual_option_labels() {
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(700.0, 520.0);
    for (query, label) in [
        ("blocked VRAM", "Blocked VRAM access"),
        ("break $40", "LD B,B ($40)"),
        ("sprite conflict", "OAM DMA conflict"),
        ("16-bit inc/dec", "16-bit inc/dec in $FE00–$FEFF"),
    ] {
        s.app.options_tab = OptionsTab::General;
        s.app.settings_search = query.to_owned();
        s.settle();
        assert_eq!(s.app.options_tab, OptionsTab::Exceptions, "{query}");
        s.single_line(label);
    }
}

#[test]
fn boot_slots_align_with_the_system_and_keep_both_actions_visible() {
    Desktop::each_native_font(|mut s| {
        s.view = View::Settings;
        s.app.options_tab = OptionsTab::System;
        s.app.ui_config.boot_fallback = BootFallback::BuiltIn;
        for width in [700.0, 320.0] {
            s.size = vec2(width, 600.0);
            s.settle();
            let model = s.button_rect("Game Boy Color (CGB)");
            let fallback = s.button_rect("Built-in vibeEmu ROM");
            assert_eq!(model.x_range(), fallback.x_range());
            let slot = s.button_rect("Built-in");
            let browse = s.button_rect("Browse…");
            let clear = s.label_in_row("Clear", Some(browse.center().y));
            assert!(clear.x > browse.right());
            assert!((slot.center().y - browse.center().y).abs() <= 1.0);
            assert!(slot.right() < browse.left());
            if width > 600.0 {
                assert!((model.left() - slot.left()).abs() <= 1.0);
            }
        }
    });
}

#[test]
fn dropdown_hit_targets_and_keyboard_preview_work_in_wide_and_narrow_settings() {
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(700.0, 520.0);
    s.settle();
    let trigger = s.button_rect("Dark");
    assert_eq!(trigger.height(), 22.0);
    assert!((s.label("Theme").y - trigger.center().y).abs() <= 1.5);
    s.click("Dark");
    let system = s.label("System");
    let light = s.label("Light");
    assert!((light.y - system.y - desktop::BAR).abs() < 1.6);
    // Row padding belongs to the clickable button. Only the one-point
    // window outline is outside it.
    s.click_at(egui::pos2(trigger.left() + 2.0, light.y));
    assert_eq!(s.app.ui_config.preferences.theme, Theme::Light);
    s.click("Light");
    s.key(egui::Key::ArrowDown);
    assert_eq!(s.app.ui_config.preferences.theme, Theme::Light);
    s.key(egui::Key::Escape);
    assert_eq!(s.app.ui_config.preferences.theme, Theme::Light);
    s.click("Light");
    s.key(egui::Key::ArrowUp);
    s.key(egui::Key::Enter);
    assert_eq!(s.app.ui_config.preferences.theme, Theme::System);
    s.click("System");
    let light = s.label("Light");
    s.click_at(egui::pos2(trigger.right() - 2.0, light.y));
    assert_eq!(s.app.ui_config.preferences.theme, Theme::Light);
    s.size = vec2(320.0, 230.0);
    s.settle();
    s.label("Close");
    s.click("General");
    s.key(egui::Key::End);
    s.label("Exceptions");
    s.key(egui::Key::ArrowUp);
    s.label("Developer");
    s.key(egui::Key::Enter);
    assert_eq!(s.app.options_tab, OptionsTab::Developer);
    s.label("Close");
}

#[test]
fn application_menu_mirrors_action_availability_and_native_menu_placement() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    let mut s = Desktop::new();
    let has = |entries: &[Entry], cmd: Command| {
        entries
            .iter()
            .any(|entry| matches!(entry,Entry::Item{command,enabled:true,..} if *command==cmd))
    };
    for (menu, cmd) in [
        (MainMenu::Help, Command::Action(Action::About)),
        (MainMenu::Help, Command::CheckUpdates),
        (MainMenu::Tools, Command::Action(Action::Settings)),
        (MainMenu::File, Command::Action(Action::Quit)),
    ] {
        assert!(has(&s.app.entries(menu, false), cmd.clone()));
        assert!(!has(&s.app.entries(menu, true), cmd));
    }
    let action = Command::Action(Action::QuickSave);
    for native in [true, false] {
        assert!(has(
            &s.app.entries(MainMenu::States, native),
            action.clone()
        ));
    }
    s.app.dispatch_action(&s.ctx, Action::CloseRom);
    s.flush_rom();
    assert!(s.app.current_rom_path.is_none());
    for native in [true, false] {
        assert!(!has(
            &s.app.entries(MainMenu::States, native),
            action.clone()
        ));
    }
}

#[test]
fn native_fullscreen_follows_the_front_window_independently_of_the_player() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    let s = Desktop::new();
    for (front, title) in [
        (Some(false), "Enter Full Screen"),
        (Some(true), "Exit Full Screen"),
        (None, "Enter Full Screen"),
    ] {
        let mut view = s.app.entries(MainMenu::View, true);
        Entry::native_fullscreen(&mut view, front);
        let commands: Vec<_> = view
            .iter()
            .filter_map(|item| match item {
                Entry::Item {
                    label,
                    command: Command::Action(Action::ToggleFullscreen),
                    enabled,
                    icon,
                } => Some((label.as_str(), *enabled, *icon)),
                _ => None,
            })
            .collect();
        assert_eq!(commands, [(title, front.is_some(), desktop::Icon::Blank)]);
    }
}

#[test]
fn native_key_equivalents_yield_to_text_inputs_and_binding_capture() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    fn enabled(entries: &[Entry], expected: Action) -> bool {
        entries.iter().any(|item|matches!(item,Entry::Item{command:Command::Action(action),enabled:true,..} if *action==expected))
    }
    let mut s = Desktop::new();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    let mut debug = s.app.entries(MainMenu::Debug, true);
    assert!(enabled(&debug, Action::StepOver));
    assert!(enabled(&debug, Action::TogglePause));
    assert!(enabled(&debug, Action::FindMemory));
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    assert!(shortcuts::editing_text(&s.ctx));
    let before = s.app.gb.lock().unwrap().elapsed_dots();
    s.key(egui::Key::F3);
    s.key(egui::Key::F9);
    assert!(s.app.paused);
    assert_eq!(s.app.gb.lock().unwrap().elapsed_dots(), before);
    Entry::restrict_input(&mut debug, false, true);
    for action in [Action::TogglePause, Action::StepOver, Action::FindMemory] {
        assert!(!enabled(&debug, action));
    }
    let mut file = s.app.entries(MainMenu::File, true);
    Entry::restrict_input(&mut file, false, true);
    assert!(enabled(&file, Action::OpenRom));
    Entry::restrict_input(&mut file, true, false);
    fn all_disabled(items: &[Entry]) -> bool {
        items.iter().all(|item| match item {
            Entry::Item { enabled, .. } => !*enabled,
            Entry::Branch(_, children) => all_disabled(children),
            Entry::Separator => true,
        })
    }
    assert!(all_disabled(&file));
}

#[test]
fn update_check_filters_previews_locally_and_links_only_to_the_project_tag() {
    let mut screen = Desktop::new();
    screen.view = View::Updates;
    screen.size = vec2(336.0, 158.0);
    screen.app.updates = help::Updates::sample();
    screen.settle();
    screen.single_line("Latest release  ·  0.0.1-preview.2");
    screen.single_line("View release…");
    screen.single_line("Close");
    screen.click("Include preview builds");
    screen.single_line("No stable release for this platform.");
    screen.single_line("All releases");
    screen.click("Include preview builds");
    screen.click("View release…");
    let urls = screen
        .output
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(url) => Some(url.url.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        urls,
        ["https://github.com/vulcandth/vibeEmu/releases/tag/app-v0.0.1-preview.2"]
    );
}
