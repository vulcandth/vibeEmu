use super::*;

pub(super) fn tour(take: impl FnMut(&mut Desktop, &str)) {
    tour_with(Desktop::new(), take);
}

pub(super) fn tour_with(mut screen: Desktop, mut take: impl FnMut(&mut Desktop, &str)) {
    let demo = screen.app.current_rom_path.take();
    let history = std::mem::take(&mut screen.app.ui_config.recent_roms);
    screen.settle();
    screen.single_line("Open ROM…");
    take(&mut screen, "welcome");
    screen.app.ui_config.recent_roms = history;
    screen.settle();
    screen.single_line("Recent: Cloudrise.gb");
    take(&mut screen, "welcome-recent");
    let size = screen.size;
    screen.size = desktop::DEVELOP;
    screen.app.ui_config.preferences.workspace = Workspace::Develop;
    screen.settle();
    screen.single_line("Open ROM…");
    take(&mut screen, "develop-empty");
    screen.app.ui_config.preferences.workspace = Workspace::Play;
    screen.size = size;
    screen.app.current_rom_path = demo;
    screen.settle();
    screen.image_rect(|r| r.size() == vec2(320.0, 288.0));
    screen.label("Running");
    take(&mut screen, "play");
    screen.pass(vec![session::fast_forward_key(true)]);
    screen.app.current_fps = screen.app.console.fps * 2.;
    screen.settle();
    screen.single_line("Fast");
    take(&mut screen, "play-fast");
    screen.pass(vec![session::fast_forward_key(false)]);
    screen.app.current_fps = screen.app.console.fps;
    use vibe_emu_frontend::palette::CgbColors;
    for (mode, name) in [
        (CgbColors::Lcd, "play-cgb-lcd"),
        (CgbColors::DmgPalette, "play-cgb-palette"),
    ] {
        screen.app.ui_config.cgb_colors = mode;
        screen.settle();
        take(&mut screen, name);
    }
    screen.app.ui_config.cgb_colors = CgbColors::Unfiltered;
    screen.app.achievements.sample_unlock(&screen.ctx, true);
    screen.settle();
    let lcd = screen.image_rect(|r| r.size() == vec2(320., 288.));
    let badge = screen.image_rect(|r| r.size() == vec2(18., 18.));
    assert!(badge.top() >= lcd.bottom());
    screen.single_line("First flight");
    take(&mut screen, "achievement-unlock");
    let normal = screen.size;
    screen.app.picture_only = true;
    for (width, name) in [(640., "achievement-side"), (800., "achievement-wide")] {
        screen.size = vec2(width, 288.);
        screen.settle();
        let picture = screen.image_rect(|r| r.size() == vec2(320., 288.));
        let icon = screen.image_rect(|r| r.size() == vec2(36., 36.));
        assert!(icon.left() > picture.right());
        screen.single_line("First flight");
        screen.single_line("Unlocked · 5 pts");
        if name == "achievement-side" {
            for label in ["First flight", "Unlocked · 5 pts"] {
                assert!(
                    (screen.label(label).x - icon.center().x).abs() <= 2.0,
                    "{label}"
                );
            }
        }
        take(&mut screen, name);
    }
    screen.size = normal;
    screen.app.picture_only = false;
    screen.app.achievements.sample_unlock(&screen.ctx, false);
    let original_size = screen.size;
    for n in 3..=6 {
        screen.size = screen.app.chrome().play_size((160, 144), n);
        screen.settle();
        screen.image_rect(|r| r.size() == vec2(160.0, 144.0) * n as f32);
        take(&mut screen, &format!("play-{n}x"));
    }
    screen.size = original_size;
    screen.settle();
    screen.click("File");
    screen.label("Open ROM…");
    screen.label("Close ROM");
    take(&mut screen, "file-menu");
    assert_eq!(
        screen.app.ui_config.recent_roms.first(),
        screen.app.current_rom_path.as_ref()
    );
    screen.click("Recent ROMs");
    screen.label("Cloudrise.gb");
    take(&mut screen, "recent-menu");
    screen.click("Reload ROM");
    assert_eq!(
        screen.app.pending_rom_load.take(),
        screen.app.current_rom_path
    );
    screen.click("Emulation");
    screen.click("Speed");
    screen.label("400%");
    take(&mut screen, "speed-menu");
    screen.click("Mute");
    assert!(!screen.app.audio_controls.enabled());
    screen.app.dispatch_action(&screen.ctx, Action::ToggleMute);
    screen.click("Help");
    screen.label("Third-Party Licenses…");
    screen.label("vibeEmu Help");
    screen.single_line("Check for Updates…");
    take(&mut screen, "help-menu");
    screen.key(egui::Key::Escape);

    let player = screen.size;
    screen.size = vec2(320.0, 192.0);
    screen.settle();
    screen.click("View");
    screen.click("Window Scale");
    take(&mut screen, "scale-menu");
    screen.check_cascade("Fit to Screen", "1×");
    screen.single_line("Status Bar");
    screen.click("1×");
    assert_eq!(screen.app.ui_config.window_size, WindowSize::X1);
    screen.click("Emulation");
    screen.single_line("Achievements…");
    screen.single_line("Controls…");
    screen.single_line("Cheats…");
    screen.key(egui::Key::Escape);
    screen.click("Tools");
    take(&mut screen, "tools-menu");
    screen.single_line("Capture Screenshot");
    screen.single_line("VRAM Viewer");
    screen.key(egui::Key::Escape);
    screen.click("View");
    screen.click("Picture Only");
    assert!(screen.app.picture_only);
    screen.size = screen.app.chrome().play_size((160, 144), 1);
    assert_eq!(screen.size, vec2(160.0, 144.0));
    screen.settle();
    screen.image_rect(|r| r.size() == vec2(160.0, 144.0));
    take(&mut screen, "picture-only");
    screen.click_button(egui::pos2(80.0, 72.0), egui::PointerButton::Secondary);
    assert!(!screen.app.picture_only && !screen.app.show_game_menu);
    screen.app.ui_config.set_window_size(WindowSize::X2);
    screen.size = player;
    screen.app.show_game_menu = true;
    screen.settle();
    take(&mut screen, "game-menu");
    screen.app.show_game_menu = false;
    screen.stop(DebuggerPauseReason::Manual);
    screen.app.ui_config.preferences.workspace = Workspace::Develop;
    screen.app.show_memory(&screen.ctx, 0xc000);
    screen.size = desktop::DEVELOP;
    screen.settle();
    assert!(
        screen
            .app
            .debugger_state
            .goto_address("Flight", screen.app.debugger_snapshot.as_ref().unwrap())
    );
    screen.settle();
    screen.label("Breakpoints");
    screen.label("Step Over");
    take(&mut screen, "develop");

    // Show both the global routine name and a local branch in the
    // retained listing. The register panel still reports the real PC.
    assert!(
        screen
            .app
            .debugger_state
            .goto_address("01FC", screen.app.debugger_snapshot.as_ref().unwrap())
    );
    screen.settle();
    screen.toggle_pause();
    screen.app.current_fps = GB_FPS;
    screen.app.refresh_inspectors(&screen.ctx);
    screen.settle();
    screen.single_line("Running · Listing frozen");
    take(&mut screen, "develop-running");
    screen.stop(DebuggerPauseReason::Manual);
    screen.settle();
    screen.click("Profiler");
    screen.click("Timing");
    screen.click("Address or symbol");
    for (prefix, key) in [
        ("scanl", egui::Key::Tab),
        ("scrolllayer.d", egui::Key::ArrowDown),
    ] {
        screen.pass(vec![Event::Text(prefix.into())]);
        screen.settle();
        screen.key(key);
        screen.key(egui::Key::Enter);
    }
    screen.label("Next recording");
    screen.click("Restore layout");
    screen.app.develop_layout.focus(Panel::Events);
    screen.settle();
    screen.record();
    screen.label("Export CSV");
    screen.label("Sources");
    take(&mut screen, "event-dock");
    screen.click("Event Viewer");
    screen.label("Restore layout");
    screen.label("Sources");
    screen.label("SCX");
    take(&mut screen, "event-viewer");
    let theme = screen.app.ui_config.preferences.theme;
    screen.app.ui_config.preferences.theme = Theme::Light;
    screen.app.apply_appearance(&screen.ctx);
    screen.settle();
    screen.label("LCD phases:");
    take(&mut screen, "event-light");
    screen.app.ui_config.preferences.theme = theme;
    screen.app.apply_appearance(&screen.ctx);
    screen.settle();
    screen.click("None");
    screen.click("SCX");
    // Select a write in the middle of the water effect by its hardware
    // coordinates. The chart should bring the matching table row into view.
    let chart = screen.image_rect(|bounds| {
        bounds.width() > 900.0 && (bounds.aspect_ratio() - 456.0 / 154.0).abs() < 0.01
    });
    screen.click_at(chart.min + vec2(42.5 / 456.0, 12.5 / 154.0) * chart.size());
    screen.label("Line 12  ·  Dot 42  ·  OAM scan");
    let (_, dot) = screen
        .app
        .analysis
        .latest_trace()
        .unwrap()
        .events
        .iter()
        .filter(|event| {
            event.address == 0xff43 && matches!(event.access, recorder::Access::Write(_))
        })
        .filter_map(|event| event.beam)
        .find(|(line, _)| *line == 123)
        .expect("Cloudrise scroll write on line 123");
    assert!(
        (252..456).contains(&dot),
        "write outside HBlank at dot {dot}"
    );
    screen.click_at(chart.min + vec2((f32::from(dot) + 0.5) / 456.0, 123.5 / 154.0) * chart.size());
    let selected = screen.label("123");
    for label in ["SCX", &dot.to_string(), "ScrollLayer.wait+$7", "00:0224"] {
        screen.label_in_row(label, Some(selected.y));
    }
    take(&mut screen, "event-scroll");
    screen.click("Set start");
    screen.key(egui::Key::ArrowDown);
    screen.label("+912 dots");
    screen.label("125");
    take(&mut screen, "event-interval");
    screen.key(egui::Key::ArrowUp);
    screen.label("+0 dots");
    screen.click("Clear start");
    screen.key(egui::Key::Enter);
    screen.label("123");
    let point = screen.app.debugger_state.cursor().unwrap();
    assert_eq!(point.addr, 0x0224);
    screen.shortcut(egui::Modifiers::SHIFT, egui::Key::F2);
    screen.label("Break if");
    screen.single_line("Breakpoint at 00:0224");
    screen.single_line("Break on every visit");
    screen.single_line("Condition syntax");
    screen.pass(vec![Event::Text("LY = 123 && A & %11 = 1".into())]);
    screen.settle();
    // Exercise both native action orders on every runner. A capture on
    // Windows must not overwrite the reference used on Linux and macOS.
    let original_os = screen.ctx.os();
    // Fit the game preview at 2×. Fractional nearest-neighbor sampling
    // can pick different source pixels on Mesa and native GPUs.
    let original_width = screen.size.x;
    screen.size.x = 1068.0;
    screen.settle();
    screen.image_rect(|r| r.size() == vec2(320.0, 288.0));
    for (os, name) in [
        (egui::os::OperatingSystem::Windows, "condition-windows"),
        (egui::os::OperatingSystem::Nix, "condition"),
    ] {
        screen.ctx.set_os(os);
        screen.settle();
        screen.assert_dialog_order("Apply");
        take(&mut screen, name);
    }
    screen.ctx.set_os(original_os);
    screen.size.x = original_width;
    screen.settle();
    screen.click("Condition syntax");
    screen.single_line("Breakpoint conditions");
    screen.single_line("Hide syntax");
    screen.key(egui::Key::Escape);
    screen.single_line("Condition syntax");
    screen.key(egui::Key::Enter);
    assert_eq!(
        screen.app.debugger_state.condition(&point),
        Some("LY = 123 && A & %11 = 1")
    );
    assert_eq!(screen.app.debugger_state.has_breakpoint(&point), Some(true));
    screen.key(egui::Key::F2);
    assert_eq!(
        screen.app.debugger_state.has_breakpoint(&point),
        Some(false)
    );
    screen.shortcut(egui::Modifiers::SHIFT, egui::Key::F2);
    screen.pass(vec![Event::Text("LY = 256".into())]);
    screen.key(egui::Key::Enter);
    screen.label("This value must fit in one byte.");
    screen.click("Condition syntax");
    screen.click("Hide syntax");
    screen.label("This value must fit in one byte.");
    screen.click("Cancel");
    assert_eq!(
        screen.app.debugger_state.condition(&point),
        Some("LY = 123 && A & %11 = 1")
    );
    screen.key(egui::Key::F2);
    assert_eq!(screen.app.debugger_state.has_breakpoint(&point), Some(true));
    screen.key(egui::Key::F2);
    assert_eq!(
        screen.app.debugger_state.has_breakpoint(&point),
        Some(false)
    );
    screen.app.edit_breakpoint(
        &screen.ctx,
        BreakpointSpec {
            addr: 0x021d,
            ..point
        },
    );
    screen.settle();
    screen.single_line("Breakpoint at 00:021D  ScrollLayer.wait");
    screen.click("Condition syntax");
    take(&mut screen, "condition-syntax");
    screen.click("Cancel");
    screen.click("Profiler");
    screen.settle();
    screen.click("Routines");
    screen.click("60 frames");
    screen.click("1 frame");
    screen.label("Ripple");
    screen.label("DrawBalloon");
    take(&mut screen, "profiler");
    screen.click("Ripple");
    screen.click("Inspect routine");
    screen.label("25 entries  ·  2000 self dots");
    screen.label("00:023C");
    take(&mut screen, "routine");
    screen.click("Callers");
    screen.label("Call site and target");
    screen.label("Waterline.shore to Ripple");
    take(&mut screen, "routine-callers");
    screen.click("Callees");
    screen.label("No routines were called directly.");
    screen.click("Back");
    screen.label("DrawBalloon");
    screen.click("Call tree");
    screen.label("Ripple");
    take(&mut screen, "call-tree");
    screen.click("Collapse all");
    screen.click("Expand all");
    screen.click("Callers");
    take(&mut screen, "callers");
    screen.click("Timing");
    screen.label("27 samples");
    take(&mut screen, "timing");
    screen.click("Restore layout");

    screen.app.develop_layout.focus(Panel::Video);
    screen.settle();
    screen.label("Map cell (0, 0)");
    take(&mut screen, "video-dock");
    screen.app.develop_layout.maximized = Some(Panel::Video);
    screen.settle();
    screen.label("Show tile");
    // Map and Tiles have independent grid toggles. Exercise each control
    // so the references show cell boundaries at the viewer’s Fit scale.
    screen.click("Grid");
    // Pick the lighthouse in the map, move the selection and follow its tile.
    let map = screen
        .image_rect(|bounds| bounds.width() > 400.0 && (bounds.aspect_ratio() - 1.0).abs() < 0.01);
    screen.click_at(map.min + map.size() * vec2(16.5, 8.5) / 32.0);
    screen.label("Map cell (16, 8)");
    screen.key(egui::Key::ArrowRight);
    screen.label("Map cell (17, 8)");
    screen.label("$9911");
    take(&mut screen, "video-map");
    screen.key(egui::Key::Enter);
    screen.label("Go to memory");
    screen.click("Grid");
    // Give the two banks enough room for an exact 3× fit. At 2.5×,
    // nearest-neighbor ties select different pixels on Mesa and Windows.
    let original_size = screen.size;
    screen.size.x = 1232.0;
    screen.settle();
    screen.image_rect(|bounds| bounds.size() == vec2(768.0, 576.0));
    take(&mut screen, "video-tiles");
    screen.size = original_size;
    screen.settle();
    let ppu = &screen.app.debugger_snapshot.as_ref().unwrap().ppu;
    let palette = ppu.vram1[0x1911] & 7;
    screen.click(&format!("$9911  Map (17,  8)  BG {palette}"));
    screen.label("Map cell (17, 8)");
    screen.click("OAM");
    screen.label("Sprite 0");
    let preview = screen.image_rect(|bounds| bounds.size() == vec2(160.0, 144.0));
    let oam = &screen.app.debugger_snapshot.as_ref().unwrap().ppu.oam;
    let center = vec2(oam[17 * 4 + 1] as f32 - 4.0, oam[17 * 4] as f32 - 8.0);
    screen.click_at(preview.min + center);
    screen.label("Sprite 17");
    take(&mut screen, "video-sprites");
    screen.click("OBJ 1");
    screen.label("OBJ 1  ·  Color 0");
    screen.label("Copy RGB555");
    take(&mut screen, "video-palettes");
    screen.click("Restore layout");
    screen.app.inspect_panel(&screen.ctx, Panel::Watchpoints);
    for (addr, write, message) in [
        (0xff43, true, "Water scroll"),
        (0xff44, false, "Check scanline"),
    ] {
        screen.app.watchpoints.prepare(addr..=addr, write);
        screen.settle();
        if write {
            // Ignore the VBlank setup writes. Stop when the wave shifts right.
            screen.click("Any");
            screen.pass(vec![Event::Text("01".into())]);
        }
        screen.click("Optional stop message");
        screen.pass(vec![Event::Text(message.into())]);
        screen.key(egui::Key::Enter);
        screen.label(message);
    }
    screen.click("Disable");
    screen.label("Enable");
    screen.click("Restore layout");
    screen.label("Water scroll");
    screen.label("Check scanline");
    take(&mut screen, "watchpoints");
    screen.click("Event Viewer");
    assert!(matches!(
        screen.capture(),
        DebuggerPauseReason::Watchpoint { addr: 0xff43, .. }
    ));
    let message = screen.app.debugger_status();
    assert!(message.contains("Water scroll"));
    screen.click_button(screen.label(&message), egui::PointerButton::Secondary);
    screen.click("Show Stop in Event Viewer");
    let y = screen.label("Break").y;
    screen.label_in_row("00:0224", Some(y));
    screen.label_in_row("01", Some(y));
    screen.label_in_row(&(dot + 4).to_string(), Some(y));
    screen.label_in_row("123", Some(y));
    screen.single_line("SCX");
    take(&mut screen, "event-break");
    screen.app.ui_config.preferences.theme = Theme::Light;
    screen.app.apply_appearance(&screen.ctx);
    screen.view = View::Settings;
    screen.size = vec2(700.0, 520.0);
    screen.settle();
    screen.label("Close");
    let close = screen.button_rect("Close");
    let restore = screen.button_rect("Restore defaults");
    assert_eq!(close.y_range(), restore.y_range());
    assert_eq!(close.height(), desktop::BAR);
    assert!((screen.size.x - close.right() - 12.0).abs() <= 0.5);
    assert!((screen.size.y - close.bottom() - 12.0).abs() <= 0.5);
    take(&mut screen, "settings");
    screen.click("Light");
    screen.label("System");
    screen.label("Dark");
    take(&mut screen, "settings-dropdown");
    screen.key(egui::Key::Escape);
    assert_eq!(screen.app.ui_config.preferences.theme, Theme::Light);
    screen.app.show_options = true;
    screen.click("Video & Colors");
    screen.single_line("Sampling:");
    screen.single_line("Screen effect:");
    screen.single_line("CGB colors:");
    take(&mut screen, "video-settings");
    screen.click("Audio");
    screen.single_line("Fast-forward:");
    screen.single_line("Keep pitch");
    take(&mut screen, "audio-settings");
    screen.click("System & Boot");
    screen.single_line("Empty slots:");
    screen.click("Skip boot");
    screen.click("Built-in vibeEmu ROM");
    assert_eq!(screen.app.ui_config.boot_fallback, BootFallback::BuiltIn);
    screen.single_line("Apply and reload ROM");
    screen.single_line("Discard changes");
    take(&mut screen, "system-boot");
    screen.click("Discard changes");
    assert_eq!(screen.app.ui_config.boot_fallback, BootFallback::Skip);
    assert!(screen.app.load_config() == screen.app.active_load_config);
    screen.click("Controls");
    screen.label("Pause / resume:");
    screen.label("Up arrow");
    take(&mut screen, "controls");
    #[cfg(not(target_os = "android"))]
    {
        use gamepad::Input::{LeftUp, South};
        screen.app.pad_editor.test_sample = Some(gamepad::Sample::preview(&[South, LeftUp]));
        screen.click("Controller");
        screen.single_line("P1 Bottom face  ·  P1 L stick up");
        take(&mut screen, "controller");
        screen.click("Keyboard");
        screen.app.pad_editor.test_sample = None;
    }
    screen.click("S");
    screen.key(egui::Key::A);
    screen.single_line("New key");
    screen.label("Swap keys");
    take(&mut screen, "key-conflict");
    screen.click("Cancel");
    screen.click("Peripherals");
    screen.label("Serial device:");
    screen.label("None");
    let serial_x = screen.button_rect("None").left();
    take(&mut screen, "peripherals");
    // Render the form without opening a socket, reading a real profile or
    // accidentally publishing an assigned number in a reference screenshot.
    screen.app.serial_peripheral = SerialPeripheral::LinkCable;
    screen.settle();
    for label in [
        "Link Cable (Network)",
        "Link off",
        "Host:",
        "Port:",
        "Listen",
        "Connect",
    ] {
        screen.single_line(label);
    }
    assert_eq!(screen.app.link.status(), &LinkStatus::Disconnected);
    for label in ["Link Cable (Network)", "127.0.0.1", "5000"] {
        assert!(
            (screen.button_rect(label).left() - serial_x).abs() < 1.0,
            "{label} moved"
        );
    }
    screen.single_line("Unencrypted connection. Use a trusted network.");
    take(&mut screen, "link-cable");
    screen.app.serial_peripheral = SerialPeripheral::FourPlayer;
    screen.settle();
    for name in ["Four Player Adapter", "Host room", "Join room", "5001"] {
        screen.single_line(name);
    }
    assert_eq!(screen.app.link.status(), &LinkStatus::Disconnected);
    let host = screen.join_room();
    screen.settle();
    for name in [
        "Player 1",
        "Player 2 (you)",
        "Player 3",
        "Player 4",
        "Lobby",
        "Leave room",
    ] {
        screen.single_line(name);
    }
    take(&mut screen, "four-player");
    screen.click("Leave room");
    assert_eq!(screen.app.link.status(), &LinkStatus::Disconnected);
    drop(host);
    screen.app.serial_peripheral = SerialPeripheral::MobileAdapter;
    screen.settle();
    assert!(screen.app.mobile_adapter.is_none());
    for label in [
        "Mobile Adapter",
        "P2P port:",
        "Primary DNS:",
        "Secondary DNS:",
        "Relay:",
        "Unmetered",
        "Apply and reconnect",
    ] {
        screen.single_line(label);
    }
    for label in ["Mobile Adapter", "Blue", "1027", "IP or IP:port"] {
        assert!(
            (screen.button_rect(label).left() - serial_x).abs() < 1.0,
            "{label} moved"
        );
    }
    take(&mut screen, "mobile-adapter");
    screen.app.serial_peripheral = SerialPeripheral::None;
    screen.click("Exceptions");
    for option in [
        "HALT bug",
        "LD B,B ($40)",
        "Invalid opcode",
        "OAM DMA conflict",
        "16-bit inc/dec in $FE00–$FEFF",
        "LCD off outside VBlank",
        "SGB transfer start",
    ] {
        screen.single_line(option);
        screen.click(option);
    }
    screen.single_line("7 of 13 enabled");
    screen.label_in_row("Sprite memory", Some(screen.label("CPU").y));
    screen.label_in_row("Display and Super Game Boy", Some(screen.label("Memory").y));
    take(&mut screen, "exceptions");
    screen.click("Restore defaults");
    screen.single_line("0 of 13 enabled");
    screen.slots();
    screen.label("Quick");
    screen.single_line("Loading replaces in-game save data.");
    screen.single_line("Undo load");
    take(&mut screen, "save-states");

    screen.postcards();
    screen.single_line("160 × 144 px");
    screen.click("Favorite");
    screen.single_line("Favorite");
    take(&mut screen, "print-gallery");
    screen.click("Older");
    screen.single_line("2 / 3");
    screen.click("Favorites");
    screen.single_line("1 / 1");
    screen.click("Delete…");
    screen.label("Delete this print?");
    screen.click("Cancel");
    screen.label("Favorite");
    screen.click("Delete…");
    screen.click("Delete");
    screen.label("No favorites yet");
    screen.click("All prints");
    screen.label("1 / 2");
    screen.size = vec2(362.0, 334.0);
    screen.settle();
    for name in ["Refresh", "Export PNG…", "Peripherals…", "Close"] {
        screen.single_line(name);
    }
    screen.view = View::Achievements;
    screen.size = vec2(418.0, 218.0);
    screen.settle();
    for name in [
        "RetroAchievements",
        "Username:",
        "Password:",
        "Remember me",
        "Sign in",
        "Create account",
    ] {
        screen.single_line(name);
    }
    take(&mut screen, "achievement-login");
    screen.app.achievements.preview(
        &screen.ctx,
        serde_json::from_str(include_str!(
            "../../../vibe-emu-achievements/tests/fixtures/achievements.json"
        ))
        .unwrap(),
    );
    screen.size = achievements::LIST_SIZE.into();
    screen.settle();
    for name in [
        "Cloudrise (sample set)",
        "Sign out",
        "2 of 6 unlocked",
        "10 / 45 pts",
        "3/5",
    ] {
        screen.single_line(name);
    }
    take(&mut screen, "achievements");
    screen.click("Unlocked");
    screen.single_line("Round trip");
    screen.click("Locked");
    screen.click("Find an achievement");
    screen.pass(vec![Event::Text("lighthouse".into())]);
    screen.settle();
    screen.single_line("Light keeper");
    screen.click("Sign out");
    screen.size = vec2(334.0, 204.0);
    screen.settle();
    screen.single_line("Username:");
    screen.single_line("Create account");
    screen.view = View::Updates;
    screen.size = vec2(368.0, 162.0);
    let current = env!("CARGO_PKG_VERSION");
    screen.app.updates = help::Updates::sample(Some(current), Some(current), None);
    screen.settle();
    screen.single_line("You’re up to date.");
    screen.single_line("Include preview builds");
    take(&mut screen, "updates");
    screen.app.updates = help::Updates::default();
    screen.view = View::About;
    screen.size = vec2(504.0, 390.0);
    screen.app.dispatch_action(&screen.ctx, Action::About);
    screen.settle();
    screen.label("SameBoy by Lior Halphon");
    screen.label("BGB by beware");
    screen.label("MIT license");
    take(&mut screen, "about");
    screen.click("Third-party licenses…");
    screen.view = View::Reader;
    screen.size = vec2(712.0, 536.0);
    screen.settle();
    screen.label("SameBoy");
    take(&mut screen, "third-party");
    screen.click("Find…");
    screen.pass(vec![Event::Text("egui 0.".into())]);
    screen.settle();
    // Keep the gallery valid on dependency updates.
    let egui_label = include_str!("../../THIRD_PARTY_LICENSES.md")
        .lines()
        .find_map(|line| {
            line.strip_prefix("- [egui ")
                .and_then(|v| v.split_once("]("))
        })
        .map(|(version, _)| format!("egui {version}"))
        .unwrap();
    screen.label(&egui_label);
    take(&mut screen, "license-search");
    for width in [712.0, 394.0] {
        screen.size.x = width;
        screen.settle();
        let done = screen.button_rect("Done");
        let license = screen.button_rect("License text");
        assert!(
            (done.left() - license.left()).abs() < 1.0,
            "navigation buttons misaligned {done:?} {license:?}"
        );
        assert!(license.right() <= width - 11.0);
    }
    screen.size.x = 712.0;
    screen.settle();
    screen.click("License text");
    screen.label("1 match");
    take(&mut screen, "license-text");
    screen.key(egui::Key::F3);
    screen.label("1 of 1");
    screen.label(&egui_label);
    screen.click("Copy all");
    assert!(screen.output.platform_output.commands.iter().any(|cmd| {
        matches!(cmd, egui::OutputCommand::CopyText(body)
            if body.as_bytes() == include_bytes!("../../THIRD_PARTY_LICENSES.md"))
    }));
    screen.key(egui::Key::Escape);
    screen.label("Find…");
    screen.app.dispatch_action(&screen.ctx, Action::Help);
    screen.settle();
    screen.label("Playing a game");
    screen.label("Default controls");
    take(&mut screen, "help");
    screen.click("Find…");
    screen.pass(vec![Event::Text("64 dots".into())]);
    screen.settle();
    screen.label("Timing intervals");
    screen.label("1 of 1");
    take(&mut screen, "help-search");
}

pub(super) fn compact(take: impl FnMut(&mut Desktop, &str)) {
    compact_with(Desktop::new(), take);
}

pub(super) fn compact_with(mut s: Desktop, mut take: impl FnMut(&mut Desktop, &str)) {
    s.stop(DebuggerPauseReason::Manual);
    s.size = vec2(320.0, 240.0);
    s.view = View::Tool(Panel::Events);
    s.settle();
    s.record();
    s.click("Options");
    s.label("Pause at end");
    s.label("Include:");
    take(&mut s, "event-options");
    s.settle();
    s.key(egui::Key::Escape);
    s.click("Sources");
    for item in ["Reads", "Writes", "LCD", "Register or address", "None"] {
        s.label(item);
    }
    take(&mut s, "event-sources");
    s.key(egui::Key::Escape);
    s.click("Chart");
    take(&mut s, "event-compact");
    s.settle();
    s.click("Events");
    for heading in ["Line", "Dot", "Event", "Op", "Addr", "Old", "Value"] {
        s.single_line(heading);
    }
    take(&mut s, "event-list-compact");
    s.settle();
    s.view = View::Tool(Panel::Profiler);
    s.settle();
    s.label("Filter profile");
    s.label("Self dots");
    // The STAT wrapper varies with the scene. The 25 calls to Ripple
    // always cost 80 dots each, as checked against the CPU bus.
    s.label_in_row("2000", Some(s.label("Ripple").y));
    take(&mut s, "profiler-compact");
    s.settle();
    s.click("Options");
    s.label("Nest IRQs");
    take(&mut s, "profiler-options");
    s.settle();
    s.key(egui::Key::Escape);
    s.click("Routines");
    s.click("Timing");
    s.label("Add interval");
    take(&mut s, "timing-compact");
    s.view = View::Tool(Panel::Video);
    s.settle();
    let y = s.label("Background").y;
    s.label_in_row("Map:", Some(y));
    s.label_in_row("Tiles:", Some(s.label("Auto").y));
    take(&mut s, "video-compact");
    s.settle();
    s.click("OAM");
    take(&mut s, "video-oam-compact");
    s.settle();
    s.click("Details");
    s.label("Sprite 0");
    take(&mut s, "video-details-compact");
    s.settle();
    s.label_in_row("Details", Some(s.label("OAM").y));
    s.click("Details");
    s.settle();
    s.view = View::Tool(Panel::Watchpoints);
    s.settle();
    take(&mut s, "watchpoints-compact");
    s.app.show_debugger = true;
    s.view = View::Debugger;
    for (name, size) in [
        ("debugger", vec2(920.0, 650.0)),
        ("debugger-compact", vec2(580.0, 430.0)),
    ] {
        s.size = size;
        s.settle();
        for label in [
            "Back",
            "PC",
            "Run",
            "Debug",
            "Find…",
            "Edit bytes…",
            "LCDC",
            "Reset Counter",
            "Show Total",
            "Add",
        ] {
            s.single_line(label);
        }
        assert!(!s.has_label("Byte colors"));
        s.single_line("Columns");
        s.single_line("Recorded 1 frame");
        take(&mut s, name);
        if name == "debugger" {
            s.click("Columns");
            s.click("Address");
            s.click("Instruction Bytes");
            s.single_line("Value Hints");
            take(&mut s, "debugger-columns");
            s.click("Show All");
            s.key(egui::Key::Escape);
        }
    }
    s.size = vec2(920.0, 650.0);
    s.settle();
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    s.pass(vec![Event::Text("drawb".into())]);
    s.settle();
    s.key(egui::Key::ArrowDown);
    s.key(egui::Key::ArrowDown);
    s.single_line("DrawBalloon.column");
    s.single_line("00:02A2");
    take(&mut s, "symbol-suggestions");
    s.key(egui::Key::Tab);
    assert_eq!(s.app.goto_disasm_input, "DrawBalloon.column");
    s.key(egui::Key::Enter);
    s.app.show_debugger = false;
    s.view = View::Tool(Panel::Sound);
    s.size = vec2(760.0, 510.0);
    s.sound_samples();
    for name in [
        "Pulse 1",
        "Pulse 2",
        "Wave",
        "Noise",
        "Freeze",
        "1024 samples",
        "Reset mix",
    ] {
        s.single_line(name);
    }
    let row = s.label("Pulse 1").y;
    for name in ["Pulse 2", "Mute", "Solo"] {
        s.label_in_row(name, Some(row));
    }
    take(&mut s, "sound");
    s.size = vec2(320.0, 240.0);
    s.settle();
    for name in [
        "Freeze",
        "1024 samples",
        "Reset mix",
        "Pulse 1",
        "Pulse 2",
        "Wave",
        "Noise",
        "Mute",
        "Solo",
    ] {
        s.single_line(name);
    }
    take(&mut s, "sound-compact");
    s.size = vec2(760.0, 510.0);
    s.app.ui_config.preferences.theme = Theme::Light;
    s.app.apply_appearance(&s.ctx);
    s.settle();
    s.click("Solo");
    let point = s.label("Wave") + vec2(156.0, 69.0);
    s.click_at(point);
    s.key(egui::Key::Home);
    s.key(egui::Key::ArrowRight);
    s.label("Sample 1   23.17 ms from end");
    s.click_at(point);
    take(&mut s, "sound-frozen");

    s.view = View::Tool(Panel::Game);
    s.size = desktop::Chrome::PREVIEW.play_size(s.app.frame_dimensions(), 2);
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    s.single_line("Paused");
    s.single_line("Dock in Develop");
    s.image_rect(|r| r.size() == vec2(320.0, 288.0));
    take(&mut s, "game-preview");
}
