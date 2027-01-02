use super::*;

#[test]
fn hardcore_review_keeps_play_and_save_but_closes_all_debugger_entry_points() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    let mut s = Desktop::new();
    let review = vibe_emu_achievements::REVIEW_BUILD;
    s.app.picture_only = true;
    assert_eq!(s.app.chrome().status, review);
    s.app.picture_only = false;
    for action in [
        Action::Cheats,
        Action::QuickLoad,
        Action::UndoLoad,
        Action::Develop,
    ] {
        assert_eq!(s.app.action_enabled(action), !review, "{action:?}");
    }
    for action in [
        Action::TogglePause,
        Action::SaveStates,
        Action::QuickSave,
        Action::Reset,
    ] {
        assert!(s.app.action_enabled(action), "{action:?}");
    }
    for native in [false, true] {
        let tools = s.app.entries(MainMenu::Tools, native);
        assert_eq!(
            tools.iter().any(|e| matches!(
                e,
                Entry::Item {
                    command: Command::Inspect(_) | Command::ToggleDebugger,
                    enabled: true,
                    ..
                }
            )),
            !review
        );
        let menu = s.app.entries(MainMenu::Emulation, native);
        assert_eq!(menu.iter().any(|e| matches!(e, Entry::Branch("Speed", entries) if
            entries.iter().any(|c| matches!(c, Entry::Item { command:Command::Speed(25), enabled:true,.. })))), !review);
    }
    s.app.dispatch_command(&s.ctx, Command::Speed(25));
    assert_eq!(
        s.app.target_speed(),
        Speed::Percent(if review { 100 } else { 25 })
    );
    s.app.ui_config.preferences.speed_percent = 50;
    assert_eq!(
        s.app.target_speed(),
        Speed::Percent(if review { 100 } else { 50 })
    );
    for command in [
        EmuCommand::Run(Default::default(), execution::RunMode::Continue),
        EmuCommand::Run(Default::default(), execution::RunMode::Frame),
        EmuCommand::Inspect {
            memory: true,
            reply: mpsc::channel().0,
        },
        EmuCommand::UpdateBreakpoints(Vec::new()),
        EmuCommand::LiveEvents(None),
    ] {
        assert_eq!(command.allowed(RA_RULES), !review);
    }
    if review {
        s.app.dispatch_command(&s.ctx, Command::ToggleDebugger);
        s.app
            .dispatch_command(&s.ctx, Command::Inspect(Panel::Memory));
        s.app.dispatch_action(&s.ctx, Action::Develop);
        assert!(!s.app.debug_menu_visible());
        assert_eq!(s.app.ui_config.preferences.workspace, Workspace::Play);
        assert!(s.app.develop_layout.floating_panels().is_empty());
        s.app.pause();
        let before = s.app.gb.lock().unwrap().elapsed_dots();
        s.app.step_instruction(Action::StepInto);
        s.app
            .start_run(Default::default(), execution::RunMode::Frame);
        assert_eq!(before, s.app.gb.lock().unwrap().elapsed_dots());
        assert!(s.app.paused);
        s.app.dispatch_action(&s.ctx, Action::TogglePause);
        assert!(!s.app.paused);
        let commands = s.commands.try_iter().collect::<Vec<_>>();
        assert!(
            !commands
                .iter()
                .any(|cmd| matches!(cmd, EmuCommand::Run(..)))
        );
        assert!(
            commands
                .iter()
                .any(|cmd| matches!(cmd, EmuCommand::SetPaused(false)))
        );
    }
}

#[test]
fn tooltip_insets_are_independent_of_menu_rows() {
    let s = Desktop::new();
    for os in [
        egui::os::OperatingSystem::Windows,
        egui::os::OperatingSystem::Mac,
    ] {
        s.ctx
            .all_styles_mut(|style| desktop::platform_typography(style, os));
        for _ in 0..2 {
            viewport_pass(&s.ctx, Default::default(), |ui| {
                let value = ui.monospace("E2");
                let tip = egui::Tooltip::for_widget(&value)
                    .show(|ui| ui.label("IF  %11100010  226").rect)
                    .unwrap();
                let margin = tip.response.rect.size() - tip.inner.size();
                assert!(margin.x >= 14. && margin.y >= 8., "{margin:?}");
                let menu = desktop::menu_frame(ui);
                assert_eq!(menu.inner_margin.left, 0);
                assert_eq!(menu.inner_margin.top, 2);
            });
        }
    }
}

#[test]
fn mac_edit_commands_follow_the_selection_in_the_front_window() {
    use desktop::edit::{Edit, Router};
    use egui::{Event, OutputCommand, PointerButton, ViewportId};
    let mut s = Desktop::on_platform(egui::os::OperatingSystem::Mac);
    s.ctx.set_embed_viewports(false);
    s.ctx.add_plugin(Router::default());
    let about = *VIEWPORT_ABOUT;
    let mut about_pass = |events| {
        let mut input = egui::RawInput {
            viewport_id: about,
            focused: true,
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(504.0, 390.0))),
            ..Default::default()
        };
        input.viewports.entry(about).or_default().focused = Some(true);
        viewport_pass(&s.ctx, input, |ui| {
            desktop::window::panel(ui, 12, |ui| s.app.draw_about_content(ui))
        })
    };
    let out = about_pass(vec![]);
    let line = out
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text
                    .galley
                    .text()
                    .starts_with("Game Boy and Game Boy Color") =>
            {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .unwrap();
    let mouse = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let from = line.left_center() + vec2(2., 0.);
    let to = line.right_center() - vec2(2., 0.);
    about_pass(vec![Event::PointerMoved(from), mouse(from, true)]);
    about_pass(vec![Event::PointerMoved(to)]);
    about_pass(vec![mouse(to, false)]);
    about_pass(vec![]);
    let actions = Router::availability(&s.ctx, about);
    assert!(actions.allows(Edit::Copy));
    assert!(!actions.allows(Edit::Cut));
    assert!(!actions.allows(Edit::Paste));
    assert!(!Router::availability(&s.ctx, ViewportId::ROOT).allows(Edit::Copy));
    Router::send(&s.ctx, about, Event::Copy);
    let copied = |out: egui::FullOutput| {
        out.platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, OutputCommand::CopyText(s) if s.contains("Game Boy Color")))
    };
    assert!(copied(about_pass(vec![])));
    assert!(!copied(about_pass(vec![])));
}

#[test]
fn mac_edit_commands_work_in_a_secondary_text_field() {
    use desktop::edit::{Edit, Router};
    let ctx = egui::Context::default();
    ctx.add_plugin(Router::default());
    let target = egui::ViewportId::from_hash_of("editor");
    let mut text = String::new();
    let mut pass = |events| {
        let mut input = egui::RawInput {
            viewport_id: target,
            events,
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(target).or_default().focused = Some(true);
        viewport_pass(&ctx, input, |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        })
    };
    pass(vec![]);
    pass(vec![]);
    assert!(Router::availability(&ctx, target).allows(Edit::Paste));
    assert!(!Router::availability(&ctx, target).allows(Edit::Cut));
    Router::send(&ctx, target, egui::Event::Paste("VBlankUpdateSound".into()));
    pass(vec![]);
    pass(vec![egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    assert!(Router::availability(&ctx, target).allows(Edit::Cut));
    Router::send(&ctx, target, egui::Event::Cut);
    let output = pass(vec![]);
    assert!(output.platform_output.commands.iter().any(|cmd| {
        matches!(cmd, egui::OutputCommand::CopyText(value) if value == "VBlankUpdateSound")
    }));
    assert!(text.is_empty());
}

#[test]
fn command_plus_and_minus_resize_only_the_play_window() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    use egui::{Key, Modifiers, os::OperatingSystem};
    for os in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Nix,
    ] {
        let mut s = Desktop::on_platform(os);
        let command = if os == OperatingSystem::Mac {
            Modifiers::MAC_CMD | Modifiers::COMMAND
        } else {
            Modifiers::CTRL | Modifiers::COMMAND
        };
        s.app.ui_config.set_window_size(WindowSize::X1);
        let zoom = s.ctx.zoom_factor();
        let scale_shortcut = |s: &Desktop, name: &str| {
            let entries = s.app.entries(MainMenu::View, os == OperatingSystem::Mac);
            entries.iter().find_map(|entry| {
                if let Entry::Branch("Window Scale", sizes) = entry {
                    sizes.iter().find_map(|row| match row {
                        Entry::Item {
                            label,
                            command: Command::Action(a),
                            ..
                        } if label == name => Some(*a),
                        _ => None,
                    })
                } else {
                    None
                }
            })
        };
        assert_eq!(scale_shortcut(&s, "2×"), Some(Action::IncreaseScale));
        for (key, shift, scale) in [
            (Key::Minus, false, 1),
            (Key::Plus, true, 2),
            (Key::Equals, false, 3),
            (Key::Equals, true, 4),
            (Key::Plus, false, 5),
            (Key::Plus, false, 6),
            (Key::Plus, false, 6),
            (Key::Minus, false, 5),
        ] {
            let modifiers = Modifiers { shift, ..command };
            s.shortcut(modifiers, key);
            assert_eq!(s.app.ui_config.play_scale(), scale, "{key:?} on {os:?}");
            assert_eq!(s.ctx.zoom_factor(), zoom);
            assert!(!s.ctx.options(|options| options.zoom_with_keyboard));
        }
        assert_eq!(scale_shortcut(&s, "4×"), Some(Action::DecreaseScale));
        s.app.ui_config.set_window_size(WindowSize::Fullscreen);
        s.shortcut(command, Key::Minus);
        assert_eq!(s.app.ui_config.window_size, WindowSize::Fullscreen);
        s.app.ui_config.set_window_size(WindowSize::X3);
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.shortcut(command, Key::Plus);
        assert_eq!(s.app.ui_config.window_size, WindowSize::X3);
        assert_eq!(s.ctx.zoom_factor(), zoom);
    }
}

#[test]
fn mac_close_targets_the_front_tool_or_rom_and_never_quits() {
    use crate::workspace::menus::{Command, Entry, MainMenu};
    use egui::{Key, Modifiers, ViewportId};
    let mut s = Desktop::on_platform(egui::os::OperatingSystem::Mac);
    s.ctx.set_embed_viewports(false);
    let tool = *VIEWPORT_ABOUT;
    for front in [tool, ViewportId::ROOT] {
        let mut file = s.app.entries(MainMenu::File, true);
        Entry::native_close(&mut file, front);
        let close: Vec<_> = file
            .iter()
            .filter_map(|item| match item {
                Entry::Item {
                    label,
                    command,
                    enabled: true,
                    ..
                } if label.starts_with("Close ") => Some((label.as_str(), command.clone())),
                _ => None,
            })
            .collect();
        if front == tool {
            assert_eq!(close, [("Close Window", Command::CloseTool(tool))]);
            let mut input = egui::RawInput::default();
            input.viewports.entry(tool).or_default().focused = Some(true);
            let out = viewport_pass(&s.ctx, input, |ui| {
                ui.ctx()
                    .show_viewport_deferred(tool, Default::default(), |_, _| {});
                s.app.dispatch_command(ui.ctx(), close[0].1.clone())
            });
            assert!(
                out.viewport_output[&tool]
                    .commands
                    .contains(&egui::ViewportCommand::Close)
            );
            assert!(
                !out.viewport_output[&ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::Close)
            );
            assert!(s.app.current_rom_path.is_some());
        } else {
            assert_eq!(close, [("Close ROM", Command::Action(Action::CloseRom))]);
            s.shortcut(Modifiers::COMMAND, Key::P);
            assert!(s.app.paused);
            s.shortcut(Modifiers::COMMAND, Key::P);
            assert!(!s.app.paused);
            s.shortcut(Modifiers::COMMAND, Key::W);
            s.flush_rom();
            assert!(s.app.current_rom_path.is_none());
            assert!(s.app.quit == rom::Quit::Idle);
        }
    }
}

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
    s.click("Cartridge rumble");
    assert!(!ui_config::load_from_file(&s.app.ui_config_path).cartridge_rumble);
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
    assert!(s.app.ui_config.cartridge_rumble);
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
        ("Project Website…", "https://vulcandth.github.io/vibeEmu/"),
        (
            "View Releases…",
            "https://github.com/vulcandth/vibeEmu/releases",
        ),
        ("Discord Community…", "https://discord.gg/nPUXg3PdcX"),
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
    assert_menu_focus(&s, "Detached Debugger");
    s.key(Key::ArrowDown);
    assert_menu_focus(&s, "Settings…");
    s.key(Key::Escape);
    s.click("Tools");
    s.key(Key::ArrowDown);
    assert_menu_focus(&s, "Settings…");
    s.key(Key::ArrowUp);
    assert_menu_focus(&s, "Detached Debugger");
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
    s.label("Window Scale");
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
    screen.label("Window Scale");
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
    screen.click("Window Scale");
    screen.check_cascade("Picture Only", "1×");
    screen.single_line("Status Bar");
    screen.click("Picture Only");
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
    for mut s in Desktop::platforms() {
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
        assert!(
            !screen.app.audio_controls.enabled(),
            "Mute blocked at {size:?}"
        );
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
        screen.click("Window Scale");
        screen.check_cascade("Fit to Screen", "1×");
        screen.single_line("6×");
        let scale = screen.app.ui_config.window_size;
        screen.click("Fit to Screen");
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
    assert!((s.label("Theme:").y - trigger.center().y).abs() <= 1.5);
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
fn controls_opens_preferences_from_emulation_without_a_rom() {
    let mut s = Desktop::new();
    s.app.current_rom_path = None;
    s.settle();
    s.click("Emulation");
    s.click("Controls…");
    assert!(s.app.show_options);
    assert_eq!(s.app.options_tab, OptionsTab::Controls);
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
        (MainMenu::Emulation, Command::Settings(OptionsTab::Controls)),
        (MainMenu::File, Command::Action(Action::Quit)),
    ] {
        assert!(has(&s.app.entries(menu, false), cmd.clone()));
        assert!(!has(&s.app.entries(menu, true), cmd));
    }
    let controls = Entry::application();
    assert!(matches!(
        &controls[3..],
        [
            Entry::Item {
                command: Command::Action(Action::Settings),
                ..
            },
            Entry::Item {
                command: Command::Settings(OptionsTab::Controls),
                ..
            },
        ]
    ));
    for native in [true, false] {
        assert!(!has(
            &s.app.entries(MainMenu::Help, native),
            Command::Settings(OptionsTab::Controls)
        ));
    }
    let game_commands = |app: &VibeEmuApp, enabled: bool| {
        for native in [true, false] {
            for (menu, action) in [
                (MainMenu::States, Action::QuickSave),
                (MainMenu::Emulation, Action::Cheats),
            ] {
                assert_eq!(
                    has(&app.entries(menu, native), Command::Action(action)),
                    enabled,
                    "{action:?} in {menu:?} (native: {native})"
                );
            }
        }
    };
    game_commands(&s.app, true);
    s.app.dispatch_action(&s.ctx, Action::CloseRom);
    s.flush_rom();
    assert!(s.app.current_rom_path.is_none());
    game_commands(&s.app, false);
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
    let mut s = Desktop::on_platform(egui::os::OperatingSystem::Mac);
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
    s.toggle_pause();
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
    screen.app.updates = help::Updates::sample(None, None, Some("0.0.1-preview.2"));
    screen.settle();
    screen.single_line("Latest release  ·  0.0.1-preview.2");
    screen.single_line("View release…");
    screen.single_line("Close");
    screen.click("Include preview builds");
    screen.single_line("No stable release for this platform.");
    screen.single_line("All releases");
    screen.click("Include preview builds");
    check_release_link(&mut screen, "0.0.1-preview.2");
}

#[test]
fn stable_player_opens_the_patch_page_and_only_offers_previews_on_request() {
    let mut screen = Desktop::new();
    screen.view = View::Updates;
    screen.size = vec2(336.0, 158.0);
    screen.app.updates =
        help::Updates::sample(Some("1.0.0"), Some("1.0.1"), Some("1.1.0-preview.2"));
    screen.settle();
    screen.single_line("vibeEmu 1.0.1 is available");
    check_release_link(&mut screen, "1.0.1");
    screen.click("Include preview builds");
    screen.single_line("vibeEmu 1.1.0-preview.2 is available");
    check_release_link(&mut screen, "1.1.0-preview.2");
    screen.click("Include preview builds");
    screen.single_line("vibeEmu 1.0.1 is available");
    check_release_link(&mut screen, "1.0.1");
}

fn check_release_link(screen: &mut Desktop, version: &str) {
    screen.click("View release…");
    // Each frame appends commands until the host consumes them.
    let urls = screen
        .output
        .platform_output
        .commands
        .drain(..)
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(url) => Some(url.url),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        urls,
        [format!(
            "https://github.com/vulcandth/vibeEmu/releases/tag/app-v{version}"
        )]
    );
}
