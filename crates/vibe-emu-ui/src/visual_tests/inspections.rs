use super::*;

#[test]
fn sound_viewer_listening_mix_is_reversible_and_never_follows_a_hidden_tab() {
    let mut s = Desktop::new();
    s.size = desktop::DEVELOP;
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    let mix = |s: &Desktop| {
        s.commands
            .try_iter()
            .filter_map(|cmd| match cmd {
                EmuCommand::AudioMonitor(value) => Some(value),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(mix(&s).is_empty());
    s.app.inspect_panel(&s.ctx, Panel::Sound);
    s.settle();
    assert_eq!(mix(&s), [Some([false; 4])]);
    s.sound_samples();
    s.click("Mute");
    assert_eq!(mix(&s), [Some([true, false, false, false])]);
    s.click("Solo");
    assert_eq!(mix(&s), [Some([false, true, true, true])]);
    s.click("Solo");
    assert_eq!(mix(&s), [Some([true, false, false, false])]);
    s.click("Reset mix");
    assert_eq!(mix(&s), [Some([false; 4])]);
    s.click("1024 samples");
    s.click("4096 samples");
    s.click("Freeze");
    s.click("Solo");
    s.click("Restore layout");
    s.settle();
    s.click("Memory");
    assert_eq!(mix(&s), [Some([false, true, true, true]), None]);
    s.app.inspect_panel(&s.ctx, Panel::Sound);
    s.settle();
    assert_eq!(mix(&s), [Some([false; 4])]);
    s.label("4096 samples");
}

#[test]
fn sound_links_select_complete_ranges_and_reuse_the_existing_recording() {
    let mut s = Desktop::new();
    s.size = desktop::DEVELOP;
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.stop(DebuggerPauseReason::Manual);
    s.app.inspect_panel(&s.ctx, Panel::Events);
    s.settle();
    s.record();
    s.sound_samples();
    let open = |s: &mut Desktop, channel: &str| {
        s.app.inspect_panel(&s.ctx, Panel::Sound);
        s.settle();
        let point = s.label(channel) + vec2(100.0, 58.0);
        s.click_button(point, egui::PointerButton::Secondary);
    };
    open(&mut s, "Wave");
    s.click("Show Wave RAM");
    assert_eq!(s.app.memory.selection.bounds(), (0xff30, 0xff3f));
    open(&mut s, "Pulse 2");
    s.click("Show Registers in Memory");
    assert_eq!(s.app.memory.selection.bounds(), (0xff16, 0xff19));
    open(&mut s, "Noise");
    s.click("Watch Writes…");
    s.label("FF20-FF23");
    assert!(s.app.watchpoints.points().is_empty());
    open(&mut s, "Pulse 1");
    s.click("Filter Writes in Event Viewer");
    s.label("FF10-FF14");
    s.label("Clear filter");
}

#[test]
fn a_watchpoint_installed_in_the_editor_stops_at_the_responsible_instruction() {
    let mut s = Desktop::new();
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.watchpoints.prepare(0xff43..=0xff43, true);
    s.app.inspect_panel(&s.ctx, Panel::Watchpoints);
    s.settle();
    s.click("Add");
    s.click("Disable");
    s.click("Read");
    s.click("Update");
    let points = s.app.watchpoints.points();
    assert_eq!(points.len(), 1);
    assert!(points[0].on_read && points[0].on_write && !points[0].enabled);
    s.click("Read");
    s.click("Update");
    s.click("Enable");
    let hit = {
        let mut gb = s.app.gb.lock().unwrap();
        (0..3)
            .find_map(|_| {
                if let RunStop::Watchpoint(hit) = gb.run_until_frame(140_448).stop {
                    Some(hit)
                } else {
                    None
                }
            })
            .expect("Cloudrise writes to SCX")
    };
    assert_eq!(hit.addr, 0xff43);
    assert_eq!(hit.id, points[0].id);
    s.stop((&hit).into());
    let snap = s.app.debugger_snapshot.as_ref().unwrap();
    assert_ne!(hit.pc, Some(snap.cpu.pc));
    assert_eq!(s.app.debugger_state.take_pending_scroll(snap), hit.pc);

    // The last selected rule can differ from the one that caused a stop.
    // Disable the actual hit without disturbing the other rule or editor.
    s.app.watchpoints.prepare(0xff44..=0xff44, true);
    s.settle();
    s.click("Add");
    let status = s.app.debugger_status();
    let menu = |s: &mut Desktop| s.click_button(s.label(&status), egui::PointerButton::Secondary);
    menu(&mut s);
    s.click("Disable This Watchpoint");
    let points = s.app.watchpoints.points();
    assert!(!points[0].enabled && points[1].enabled);
    assert!(s.app.paused);
    s.label("Disable");
    let run_frame = || s.app.gb.lock().unwrap().run_until_frame(140_448).stop;
    assert_eq!(run_frame(), RunStop::Frame);
    menu(&mut s);
    s.click("Enable This Watchpoint");
    assert!(s.app.watchpoints.get(hit.id).unwrap().enabled);
    s.app.inspect_panel(&s.ctx, Panel::Memory);
    s.settle();
    menu(&mut s);
    s.click("Edit Watchpoint…");
    assert_eq!(s.app.develop_layout.maximized, Some(Panel::Watchpoints));
    s.click("Delete");
    let remaining = s.app.watchpoints.points();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].range, 0xff44..=0xff44);
    assert!(!s.app.watchpoints.reveal(hit.id));
    assert!(!s.app.watchpoints.set_enabled(hit.id, true));
}

#[test]
fn video_sheet_controls_stay_put_across_tabs() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.view = View::Tool(Panel::Video);
    for size in [
        vec2(320., 270.),
        vec2(540., 370.),
        vec2(740., 480.),
        vec2(1100., 600.),
    ] {
        s.size = size;
        s.settle();
        s.click("BG Map");
        let grid = s.label("Grid");
        let colors = s.label("Colors:");
        let zoom = s.label("Fit");
        let stable = |s: &Desktop| {
            assert_eq!(colors, s.label("Colors:"), "Colors at {size:?}");
            assert_eq!(zoom, s.label("Fit"), "Zoom at {size:?}");
        };
        s.click("Tiles");
        assert_eq!(grid, s.label("Grid"), "Grid at {size:?}");
        stable(&s);
        s.click("First palette");
        s.click("Grayscale");
        s.click("OAM");
        stable(&s);
        s.click("Grayscale");
        s.click("Palette usage");
        s.click("BG Map");
        stable(&s);
        s.click("Palette usage");
        s.click("Palette");
        s.click("Palettes");
        for label in ["Colors:", "Fit", "Grid", "Color"] {
            assert!(!s.has_label(label), "{label} on Palettes");
        }
    }
}

#[test]
fn square_palette_swatches_fit_both_tables_in_a_narrow_window() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.view = View::Tool(Panel::Video);
    s.size = vec2(320., 560.);
    s.settle();
    s.click("Palettes");
    let heading = s.label("Background");
    s.label_in_row("Sprites", Some(heading.y));
    let swatches: Vec<_> = s
        .output
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::Shape::Rect(r) = &shape.shape
                && r.rect.top() > heading.y
                && r.fill != egui::Color32::TRANSPARENT
                && r.rect.size() == vec2(24., 24.)
            {
                assert!(shape.clip_rect.contains_rect(r.rect));
                Some(r.rect)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(swatches.len(), 64);
    let last = swatches[63];
    s.click_at(last.center());
    let selected = "OBJ 7  ·  Color 3";
    assert!(s.label(selected).y > last.bottom());
    s.size = vec2(520., 370.);
    s.settle();
    s.label_in_row(selected, Some(s.label("Sprites").y));
}

#[test]
fn palette_values_and_copy_actions_have_separate_rows() {
    for mut s in Desktop::platforms().chain([Desktop::with_model(EmulationMode::ForceDmg)]) {
        s.stop(DebuggerPauseReason::Manual);
        s.view = View::Tool(Panel::Video);
        s.size = vec2(320., 560.);
        s.settle();
        s.click("Palettes");
        let hex = s.label("Hex");
        let rgb = s.label("RGB");
        let copy = s.button_rect("Copy hex");
        assert!(hex.y < rgb.y && rgb.y < copy.top());
        if s.app.debugger_snapshot.as_ref().unwrap().ppu.cgb {
            let word = s.label("RGB555");
            assert!(rgb.y < word.y && word.y < copy.top());
            let other = s.button_rect("Copy RGB555");
            assert_eq!(copy.y_range(), other.y_range());
            assert!(copy.right() < other.left());
        } else {
            assert!(s.label("Shade").y < copy.top());
            assert!(!s.has_label("Copy RGB555"));
        }
    }
}

#[test]
fn video_memory_jump_from_a_map_or_sprite_goes_to_the_entry_not_the_tile() {
    for (tab, address) in [("BG Map", 0x9800), ("OAM", 0xfe00)] {
        let mut s = Desktop::new();
        s.size = desktop::DEVELOP;
        s.stop(DebuggerPauseReason::Manual);
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.app.inspect_panel(&s.ctx, Panel::Video);
        s.settle();
        s.click(tab);
        s.click("Go to memory");
        assert_eq!(s.app.memory.selection.cursor, address);
    }
}

#[test]
fn video_memory_jump_keeps_the_selected_address_and_the_hardware_bank() {
    let mut s = Desktop::new();
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.inspect_panel(&s.ctx, Panel::Video);
    s.settle();
    let bank = s.app.gb.lock().unwrap().inspect().video().bank;
    s.click("Show tile");
    s.label("0:$8800");
    s.click("Go to memory");
    assert_eq!(s.app.memory.selection.cursor, 0x8800);
    assert_eq!(s.app.develop_layout.compact_panel, Panel::Memory);
    assert_eq!(s.app.gb.lock().unwrap().inspect().video().bank, bank);
}

#[test]
fn tool_links_keep_play_compact_until_the_user_explicitly_docks() {
    let mut s = Desktop::new();
    let app = &mut s.app;
    for panel in Panel::INSPECTORS {
        app.inspect_panel(&s.ctx, panel);
        app.inspect_panel(&s.ctx, panel);
        assert!(app.develop_layout.is_detached(panel));
        assert!(app.develop_layout.dock.find_tab(&panel).is_none());
    }
    assert_eq!(app.develop_layout.floating_panels(), Panel::INSPECTORS);
    app.show_memory(&s.ctx, 0x9800);
    app.apply_panel_window_changes(&s.ctx);
    assert!(app.develop_layout.is_detached(Panel::Memory));
    assert_eq!(app.ui_config.preferences.workspace, Workspace::Play);
    app.develop_layout.pending_float = Some(Panel::Memory);
    app.develop_layout.pending_focus = Some(Panel::Memory);
    app.apply_panel_window_changes(&s.ctx);
    assert_eq!(app.ui_config.preferences.workspace, Workspace::Develop);
    assert!(!app.develop_layout.is_detached(Panel::Memory));
    assert_eq!(app.develop_layout.compact_panel, Panel::Memory);
    app.develop_layout.set_detached(Panel::Video, false);
    app.inspect_panel(&s.ctx, Panel::Video);
    assert_eq!(app.develop_layout.maximized, Some(Panel::Video));
    app.show_memory(&s.ctx, 0x8000);
    app.apply_panel_window_changes(&s.ctx);
    assert_eq!(app.develop_layout.maximized, None);
    assert_eq!(app.develop_layout.compact_panel, Panel::Memory);
}

#[test]
fn dragging_a_tool_rearranges_the_workspace_and_survives_restoration() {
    let mut screen = Desktop::new();
    screen.app.ui_config.preferences.workspace = Workspace::Develop;
    screen.size = desktop::DEVELOP;
    screen.stop(DebuggerPauseReason::Manual);
    screen.settle();
    let start = screen.label("Video");
    let target = screen.label("Game Preview");
    screen.drag(start, target, 24);
    let layout = &mut screen.app.develop_layout;
    let video = layout.dock.find_tab(&Panel::Video).unwrap();
    assert_eq!(
        video.node_path(),
        layout.dock.find_tab(&Panel::Game).unwrap().node_path()
    );
    assert_ne!(
        video.node_path(),
        layout.dock.find_tab(&Panel::Memory).unwrap().node_path()
    );
    layout.save(true).unwrap();
    let restored = develop_layout::DevelopLayout::load(
        screen.app.ui_config_path.with_file_name("workspace.json"),
    );
    assert_eq!(restored.dock.find_tab(&Panel::Video), Some(video));
}

#[test]
fn a_running_listing_holds_its_instruction_image_while_graphics_and_registers_advance() {
    for view in [
        View::Desktop,
        View::Debugger,
        View::Tool(Panel::Disassembly),
    ] {
        let mut s = Desktop::new();
        s.view = view;
        s.size = desktop::DEVELOP;
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.stop(DebuggerPauseReason::Manual);
        s.settle();
        let frozen = s.app.debugger_snapshot.clone().unwrap();
        s.toggle_pause();
        s.single_line("Running · Listing frozen");
        s.single_line("Pause");
        let viewer = s.view;
        s.view = View::Tool(Panel::Video);
        s.settle();
        {
            let mut gb = s.app.gb.lock().unwrap();
            run_headless_frame(&mut gb).unwrap();
            gb.edit().write(0xc000, 0xa5).unwrap();
            gb.edit().set_register(RegisterId::PC, 0xc000);
        }
        s.app.refresh_inspectors(&s.ctx);
        let live = s.app.debugger_snapshot.as_ref().unwrap();
        assert!(live.ppu.frame_counter > frozen.ppu.frame_counter);
        assert_eq!(live.cpu.pc, 0xc000);
        assert!(!live.debugger.paused);
        s.view = viewer;
        s.settle();
        assert!(Arc::ptr_eq(
            s.app.inspection.listing.as_ref().unwrap(),
            &frozen
        ));
        assert!(!s.app.action_enabled(Action::StepInto));
        s.toggle_pause();
        s.app.refresh_inspectors(&s.ctx);
        s.settle();
        assert!(s.app.paused);
        assert!(s.app.action_enabled(Action::StepInto));
        let latest = s.app.inspection.listing.as_ref().unwrap();
        assert_eq!(latest.cpu.pc, 0xc000);
        assert_eq!(latest.debugger.mem_image.as_ref().unwrap()[0xc000], 0xa5);
    }
}

fn paused_with_directions_selected() -> Desktop {
    let mut s = Desktop::new();
    s.size = desktop::DEVELOP;
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    {
        let mut gb = s.app.gb.lock().unwrap();
        gb.edit().write(0xff00, 0x20).unwrap();
        gb.edit().write(0xff0f, 0).unwrap();
    }
    s.stop(DebuggerPauseReason::Manual);
    s
}

fn observe_paused_worker(
    s: &mut Desktop,
) -> (thread::JoinHandle<()>, mpsc::Receiver<egui::ViewportId>) {
    s.app.frames.connect(&s.ctx);
    let (wake, repaints) = mpsc::channel();
    s.ctx.set_repaint_observer(move |info| {
        let _ = wake.send(info.viewport_id);
    });
    (s.spawn_worker(), repaints)
}

#[test]
fn paused_inspectors_notice_a_tap_even_when_joyp_returns_to_its_original_value() {
    let mut s = paused_with_directions_selected();
    let before = s.app.debugger_snapshot.clone().unwrap();
    let right = |pressed| Event::Key {
        key: egui::Key::ArrowRight,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    // Enqueue both edges before the worker starts. It will apply them in
    // one batch, so the interrupt is the only observable change.
    s.pass(vec![right(true), right(false)]);
    let (worker, repaints) = observe_paused_worker(&mut s);
    repaints.recv_timeout(Duration::from_secs(5)).unwrap();
    s.app.emu_tx.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
    s.app.refresh_inspectors(&s.ctx);
    let after = s.app.debugger_snapshot.clone().unwrap();
    assert_eq!(before.cpu, after.cpu);
    let image = after.debugger.mem_image.as_ref().unwrap();
    assert_eq!(
        image[0xff00],
        before.debugger.mem_image.as_ref().unwrap()[0xff00]
    );
    assert_eq!(after.debugger.if_reg & 0x10, 0x10);
    assert_eq!(image[0xff0f] & 0x10, 0x10);
    s.app.refresh_inspectors(&s.ctx);
    assert!(Arc::ptr_eq(
        &after,
        s.app.debugger_snapshot.as_ref().unwrap()
    ));
}

#[test]
fn paused_worker_wakes_inspectors_without_running_the_cpu() {
    let mut s = paused_with_directions_selected();
    let cpu = s.app.debugger_snapshot.as_ref().unwrap().cpu;
    let (worker, repaints) = observe_paused_worker(&mut s);
    let refresh = |s: &mut Desktop| {
        // No frame will arrive while paused. The worker must wake the UI
        // after applying the change even if it missed the input pass.
        assert_eq!(
            repaints.recv_timeout(Duration::from_secs(5)).unwrap(),
            egui::ViewportId::ROOT
        );
        assert_eq!(s.app.poll_frames(), 0);
        s.app.refresh_inspectors(&s.ctx);
        let sample = s.app.debugger_snapshot.clone().unwrap();
        assert_eq!(sample.cpu, cpu);
        assert_eq!(
            s.app.debugger_state.pause_reason(),
            Some(DebuggerPauseReason::Manual)
        );
        sample
    };
    for state in [0xfe, 0xff] {
        s.app
            .set_gameplay_input(0xff, [state, 0xff, 0xff, 0xff], false);
        let sample = refresh(&mut s);
        assert_eq!(
            sample.debugger.mem_image.as_ref().unwrap()[0xff00] & 15,
            state & 15
        );
        assert_eq!(sample.debugger.if_reg & 0x10, 0x10);
    }
    // Additional controllers bypass the timestamped first-player queue.
    let buttons = |s: &Desktop| {
        let gb = s.app.gb.lock().unwrap();
        [Player::Two, Player::Three, Player::Four].map(|p| gb.inspect().buttons(p).active_low())
    };
    s.app
        .set_gameplay_input(0xff, [0xff, 0xef, 0xdc, 0x7f], false);
    refresh(&mut s);
    assert_eq!(buttons(&s), [0xef, 0xdf, 0x7f]); // left + right cancel
    s.app.release_gameplay_input();
    refresh(&mut s);
    assert_eq!(buttons(&s), [0xff; 3]);

    for mix in [Some([false; 4]), None] {
        s.app.emu_tx.send(EmuCommand::AudioMonitor(mix)).unwrap();
        assert_eq!(refresh(&mut s).sound.is_some(), mix.is_some());
    }
    s.app.emu_tx.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
}

#[test]
fn settings_can_repaint_during_a_frame_and_palette_edits_refresh_a_paused_viewer() {
    let mut s = Desktop::with_model(EmulationMode::ForceDmg);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.stop(DebuggerPauseReason::Manual);
    let before = s.app.debugger_snapshot.clone().unwrap();
    s.view = View::Settings;
    s.size = vec2(760., 600.);
    s.app.options_tab = OptionsTab::Video;
    s.settle();
    s.click("LCD green");
    s.app.refresh_inspectors(&s.ctx);
    let snapshot = s.app.debugger_snapshot.as_ref().unwrap();
    assert_eq!(snapshot.cpu, before.cpu);
    assert_ne!(snapshot.ppu.dmg_colors, before.ppu.dmg_colors);
    assert_eq!(snapshot.ppu.dmg_colors, s.app.console.dmg_palette);
    assert_eq!(
        snapshot.ppu.dmg_colors,
        vibe_emu_frontend::palette::LCD_GREEN
    );
    for (name, expected) in vibe_emu_frontend::palette::PRESETS {
        s.click(name);
        assert_eq!(s.app.console.dmg_palette, expected);
    }
    s.app.options_tab = OptionsTab::Exceptions;
    s.settle();
    s.click("Enable all");

    // A settings redraw must finish while another thread owns the machine.
    // The timeout keeps a regression from deadlocking the entire suite.
    let gb = s.app.gb.clone();
    let (acquired, ready) = mpsc::channel();
    let (done, release) = mpsc::channel();
    let worker = thread::spawn(move || {
        let _guard = gb.lock().unwrap();
        acquired.send(()).unwrap();
        release.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    ready.recv().unwrap();
    s.settle();
    s.label("Disable all");
    s.app.options_tab = OptionsTab::Video;
    s.settle();
    s.label("LCD green");
    done.send(()).unwrap();
    worker.join().unwrap();
}

#[test]
fn graphics_and_audio_only_inspection_skips_the_address_space_and_waits_without_blocking() {
    let mut s = Desktop::new();
    s.view = View::Tool(Panel::Video);
    s.app.develop_layout.set_detached(Panel::Video, true);
    s.size = vec2(860., 500.);
    s.settle();
    let machine = s.app.gb.clone();
    let gb = machine.lock().unwrap();
    s.app.refresh_inspectors(&s.ctx);
    let mut requests = s.commands.try_iter().filter_map(|cmd| match cmd {
        EmuCommand::Inspect { memory, reply } => Some((memory, reply)),
        _ => None,
    });
    let (memory, reply) = requests.next().unwrap();
    assert!(!memory);
    s.app.refresh_inspectors(&s.ctx);
    assert!(
        requests.next().is_none(),
        "only one worker sample may be outstanding"
    );
    reply.send(UiSnapshot::capture(&gb, false, memory)).unwrap();
    drop(gb);
    s.app.refresh_inspectors(&s.ctx);
    let live = s.app.debugger_snapshot.as_ref().unwrap();
    assert!(live.debugger.mem_image.is_none());
    assert_eq!(live.ppu.vram0.len(), 8192);
    s.settle();
    s.app.develop_layout.set_detached(Panel::Memory, true);
    s.view = View::Tool(Panel::Memory);
    s.settle();
    s.app.refresh_inspectors(&s.ctx);
    assert!(
        s.app
            .debugger_snapshot
            .as_ref()
            .unwrap()
            .debugger
            .mem_image
            .is_some()
    );
}

#[test]
fn address_shortcut_pauses_a_live_disassembly_and_focuses_the_field() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app
        .start_run(Default::default(), execution::RunMode::Continue);
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    assert!(!s.app.paused, "Play without debug tools stays in Play");
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    assert!(s.app.action_enabled(Action::GoToAddress));
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    assert!(s.app.paused);
    s.pass(vec![Event::Text("0224".to_owned())]);
    assert_eq!(s.app.goto_disasm_input, "0224");
    s.key(egui::Key::Enter);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x0224);
    assert!(s.app.goto_disasm_input.is_empty());
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::F);
    s.pass(vec![Event::Text("3E".to_owned())]);
    assert_eq!(s.app.memory.search.as_deref(), Some("3E"));
}

#[test]
fn inactive_bank_links_keep_their_bytes_symbols_and_history() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    let mut rom = vec![0; 16 * 0x4000];
    rom[0x147] = 0x19; // MBC5 starts with bank 1 selected.
    rom[0x7976] = 0x76;
    let bank = &mut rom[9 * 0x4000..];
    bank[0x3976..0x3979].copy_from_slice(&[0xcd, 0x80, 0x79]); // call Target
    bank[0x3980..0x3983].copy_from_slice(&[0xfa, 0x84, 0x79]); // ld a, [Table]
    bank[0x3984] = 0xa5;
    let path = s._profile.path().join("banks.sym");
    std::fs::write(
        &path,
        "01:7976 LiveCode\n09:7976 Caller\n09:7980 Target\n09:7984 Table\n",
    )
    .unwrap();
    **s.app.gb.lock().unwrap() = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.show_debugger = true;
    s.view = View::Debugger;
    s.size = vec2(1100., 760.);
    s.settle();
    let caller = BreakpointSpec {
        bank: BankMatch::Rom(9),
        addr: 0x7976,
    };
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("09:7976".into())]);
    let machine = s.app.gb.clone();
    let busy = machine.lock().unwrap();
    s.key(Key::Enter);
    assert!(s.app.debugger_state.has_pending_target());
    drop(busy);
    s.settle();
    assert!(!s.app.debugger_state.has_pending_target());
    assert_eq!(s.app.debugger_state.cursor(), Some(caller));
    s.label("Caller:");
    assert!(!s.has_label("LiveCode:"));
    s.key(Key::ArrowRight);
    assert_eq!(
        s.app.debugger_state.cursor(),
        Some(BreakpointSpec {
            addr: 0x7980,
            ..caller
        })
    );
    s.key(Key::ArrowRight);
    s.label("RO09:7980");
    s.label("$7984 = $A5");
    s.click("Back");
    assert_eq!(s.app.debugger_state.cursor(), Some(caller));
    s.click("PC");
    s.click("Back");
    s.label("Caller:");
    s.click("Show mapped bank");
    s.label("RO01:7980");
    s.label("$7984 = $00");
    s.label("Caller:"); // Switching the hex grid back leaves the listing alone.
    s.view = View::Tool(Panel::Memory);
    s.settle();
    s.click("Address or symbol");
    s.pass(vec![Event::Text("caller".into())]);
    s.key(Key::Enter);
    s.label("RO09:7970");
    s.label("$7976 = $CD");
    s.key(Key::Enter);
    s.click("Edit bytes…");
    assert!(s.app.value_editor.is_none());
    s.click("Show mapped bank");
    s.label("$7976 = $76");
    let gb = s.app.gb.lock().unwrap();
    assert_eq!(gb.inspect().rom_mapping(0x7976), Some(BankMatch::Rom(1)));
    assert_eq!(gb.inspect().peek(0x7976), 0x76);
}

#[test]
fn debugger_links_keep_the_combined_window_and_select_invalid_input() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.show_debugger = true;
    s.view = View::Debugger;
    s.size = vec2(580.0, 430.0);
    s.settle();
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    s.pass(vec![Event::Text("missing".to_owned())]);
    s.key(egui::Key::Enter);
    s.label("Unknown symbol or address: missing");
    s.pass(vec![Event::Text("Flight".to_owned())]);
    s.key(egui::Key::Enter);
    assert!(s.app.goto_disasm_input.is_empty());
    let snapshot = s.app.debugger_snapshot.clone().unwrap();
    let point = s
        .app
        .debugger_state
        .parse_breakpoint_input("Flight", &snapshot)
        .unwrap();
    assert_eq!(s.app.debugger_state.cursor(), Some(point));

    let mut input = egui::RawInput {
        viewport_id: *VIEWPORT_DEBUGGER,
        ..Default::default()
    };
    input.viewports.entry(input.viewport_id).or_default();
    s.output.append(s.ctx.run_ui(input, |ui| {
        s.app.show_memory(ui.ctx(), 0xff43);
        s.app.show_code(ui.ctx(), point, &snapshot);
    }));
    assert_eq!(s.app.memory.selection.cursor, 0xff43);
    assert_eq!(s.app.develop_layout.pending_focus, None);
    assert!(s.app.develop_layout.floating_panels().is_empty());

    s.app
        .start_run(Default::default(), execution::RunMode::Continue);
    let unmapped = BreakpointSpec {
        bank: BankMatch::Rom(9),
        addr: 0x4000,
    };
    s.app.show_code(&s.ctx, unmapped, &snapshot);
    assert!(!s.app.paused);
    assert!(s.app.debugger_status().contains("No ROM data at 09:4000"));
    s.app.show_code(&s.ctx, point, &snapshot);
    assert!(s.app.paused);
    assert_eq!(s.app.develop_layout.pending_focus, Some(Panel::Disassembly));
}

#[test]
fn resetting_the_dot_counter_leaves_both_buttons_in_place() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.view = View::Tool(Panel::Registers);
    s.size = vec2(242., 480.);
    s.settle();
    let reset = s.label("Reset Counter");
    let total = s.label("Show Total");
    for label in ["Reset Counter", "Show Total"] {
        assert_eq!(s.button_rect(label).height(), s.button_rect("Add").height());
    }
    let before = s.app.debugger_snapshot.as_ref().unwrap().cpu.dots;
    s.single_line(&format!("Total {before} dots"));
    s.click_at(reset);
    s.single_line("Elapsed 0 dots");
    assert_eq!(s.label("Reset Counter"), reset);
    assert_eq!(s.label("Show Total"), total);
    s.click_at(total);
    s.single_line(&format!("Total {before} dots"));
    assert_eq!(s.label("Reset Counter"), reset);
}

#[test]
fn hiding_disassembly_columns_compacts_each_row_without_changing_its_address() {
    use egui::Key;
    let mut s = Desktop::new();
    s.view = View::Debugger;
    s.app.show_debugger = true;
    s.size = vec2(920., 650.);
    // Show the VBlank jump regardless of which instruction happens to
    // finish on the last warm-up frame of the current demo.
    s.app
        .gb
        .lock()
        .unwrap()
        .edit()
        .set_register(RegisterId::PC, 0x0040);
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    let complete = "> 00:0040  C3 CE 01  jp NewFrame";
    s.single_line(complete);
    let cursor = s.app.debugger_state.cursor().unwrap();
    s.click("Columns");
    s.click("Bank Prefix");
    s.single_line("> 0040  C3 CE 01  jp NewFrame");
    s.click("Address");
    s.single_line("> C3 CE 01  jp NewFrame");
    s.click("Instruction Bytes");
    s.single_line("> jp NewFrame");
    s.key(Key::Escape);
    let saved = ui_config::load_from_file(&s.app.ui_config_path);
    assert_eq!(
        saved.disassembly_columns,
        s.app.ui_config.disassembly_columns
    );
    assert_ne!(saved.disassembly_columns, Default::default());
    assert_eq!(s.app.debugger_state.cursor(), Some(cursor));
    s.click("> jp NewFrame");
    s.key(Key::F2);
    assert_eq!(s.app.debugger_state.has_breakpoint(&cursor), Some(true));
    s.key(Key::ArrowRight);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x01ce);
    s.key(Key::ArrowLeft);

    // A different viewport can change the same preferences during play.
    s.toggle_pause();
    s.view = View::Tool(Panel::Disassembly);
    s.settle();
    s.single_line("> jp NewFrame");
    s.click("Columns");
    s.click("Address");
    s.single_line("> 0040  jp NewFrame");
    s.click("Show All");
    s.key(Key::Escape);
    s.single_line(complete);
    assert_eq!(s.app.ui_config.disassembly_columns, Default::default());
    assert!(!s.app.paused);
}

#[test]
fn value_hints_and_developer_defaults_apply_to_every_listing() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    assert!(
        s.app
            .debugger_state
            .goto_address("Flight", s.app.debugger_snapshot.as_ref().unwrap())
    );
    s.settle();
    let hints = |s: &Desktop| {
        s.output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("; $FF40="))
    })
    };
    assert!(hints(&s));
    s.click("Columns");
    s.click("Value Hints");
    s.key(egui::Key::Escape);
    assert!(!hints(&s));
    s.app.options_tab = OptionsTab::Developer;
    s.view = View::Settings;
    s.size = vec2(700., 520.);
    s.settle();
    s.single_line("Columns");
    s.click("Restore defaults");
    s.view = View::Desktop;
    s.size = desktop::DEVELOP;
    s.settle();
    assert!(hints(&s));
}

#[test]
fn disassembly_columns_fit_the_compact_toolbar() {
    let check = |mut s: Desktop| {
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.stop(DebuggerPauseReason::Manual);
        for (view, size) in [
            (View::Debugger, vec2(580., 430.)),
            (View::Tool(Panel::Disassembly), vec2(320., 240.)),
        ] {
            s.view = view;
            s.size = size;
            s.settle();
            s.label_in_row("Columns", Some(s.label("Back").y));
            s.click("Columns");
            for item in [
                "Address",
                "Bank Prefix",
                "Instruction Bytes",
                "Value Hints",
                "Show All",
            ] {
                s.single_line(item);
            }
            s.key(egui::Key::Escape);
        }
    };
    check(Desktop::new());
    Desktop::each_native_font(check);
    check(Desktop::on_platform(egui::os::OperatingSystem::Mac));
}

#[test]
fn global_labels_use_the_gutter_and_locals_indent_one_cell() {
    for view in [
        View::Desktop,
        View::Debugger,
        View::Tool(Panel::Disassembly),
    ] {
        let mut s = Desktop::new();
        s.view = view;
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.size = desktop::DEVELOP;
        s.stop(DebuggerPauseReason::Manual);
        s.settle();
        assert!(
            s.app
                .debugger_state
                .goto_address("01FC", s.app.debugger_snapshot.as_ref().unwrap())
        );
        s.settle();
        let edge = s.button_rect("Back").left();
        let label_x = |name: &str| {
            s.output
                .shapes
                .iter()
                .find_map(|shape| {
                    if let egui::Shape::Text(text) = &shape.shape
                        && text.galley.text() == name
                    {
                        Some(text.pos.x)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        let global = label_x("ScrollLayer:");
        let local = label_x(".horizon:");
        assert!((edge - global).abs() <= 1., "edge {edge}, global {global}");
        assert!(
            (6.0..=12.0).contains(&(local - global)),
            "global {global}, local {local}"
        );
        let before = s.app.debugger_state.cursor();
        s.click_at(s.label("ScrollLayer:"));
        assert_eq!(s.app.debugger_state.cursor(), before);
    }
}

#[test]
fn keys_walk_instructions_skip_labels_and_follow_operands() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    let address = |s: &Desktop| s.app.debugger_state.cursor().unwrap().addr;
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("VBlank".into())]);
    s.key(Key::Enter);
    assert_eq!(
        address(&s),
        0x0040,
        "one Enter must only submit the address"
    );
    s.key(Key::ArrowRight);
    assert_eq!(address(&s), 0x01ce);
    s.key(Key::ArrowLeft);
    assert_eq!(address(&s), 0x0040);
    s.key(Key::ArrowDown);
    assert_eq!(address(&s), 0x0043);
    s.key(Key::ArrowUp);
    assert_eq!(address(&s), 0x0040);
    s.key(Key::ArrowUp);
    assert_eq!(address(&s), 0x003f);
    s.key(Key::ArrowDown);
    assert_eq!(address(&s), 0x0040);
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("01b9".into())]);
    s.key(Key::Enter);
    s.key(Key::Enter);
    let (_, ready) = s.app.debugger_state.lookup_symbol("wReady").unwrap();
    assert_eq!(s.app.memory.selection.cursor, ready);
    assert_eq!(s.app.develop_layout.compact_panel, Panel::Memory);
    assert_eq!(s.app.joypad_state, 0xff);
}

#[test]
fn a_stop_respects_memory_focus_chosen_during_a_run() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.app.show_memory(&s.ctx, 0xc000);
    s.settle();
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("VBlank".into())]);
    s.key(Key::Enter);
    s.toggle_pause();
    assert!(!s.app.paused);
    let y = s.label("WR00:C000").y;
    s.click_at(s.label_in_row("2A", Some(y)));
    s.stop(DebuggerPauseReason::Frame);
    s.settle();
    s.key(Key::ArrowDown);
    assert_eq!(s.app.memory.selection.cursor, 0xc010);
    assert_eq!(s.app.joypad_state, 0xff);
}

#[test]
fn select_copy_and_mark_memory_ranges_without_writing_the_rom() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.show_memory(&s.ctx, 0xc000);
    s.size = desktop::DEVELOP;
    s.settle();
    let y = s.label("WR00:C000").y;
    let first = s.label_in_row("2A", Some(y));
    let third = s.label_in_row("00", Some(y));
    s.drag(third, first, 5);
    assert_eq!(s.app.memory.selection.bounds(), (0xc000, 0xc002));
    s.pass(vec![Event::Copy]);
    assert!(
        s.output.platform_output.commands.iter().any(|cmd| {
            matches!(cmd, egui::OutputCommand::CopyText(text) if text == "2A 28 00")
        })
    );
    s.shortcut(Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(s.app.memory.selection.bounds(), (0xc001, 0xc002));
    s.shortcut(Modifiers::SHIFT, Key::End);
    assert_eq!(s.app.memory.selection.bounds(), (0xc002, 0xc00f));
    s.key(Key::Home);
    assert_eq!(s.app.memory.selection.bounds(), (0xc000, 0xc000));
    s.app.show_memory(&s.ctx, 0x100);
    s.settle();
    let y = s.label("RO00:0100").y;
    let first = s.label_in_row("00", Some(y));
    s.click_at(first);
    assert_eq!(s.app.memory.selection.bounds(), (0x100, 0x100));
    s.shortcut(Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(s.app.memory.selection.bounds(), (0x100, 0x101));
    let snapshot = s.app.debugger_snapshot.clone().unwrap();
    let original = snapshot.debugger.mem_image.as_ref().unwrap()[0x101];
    let first = s.label_in_row("00", Some(s.label("RO00:0100").y));
    s.click_button(first, egui::PointerButton::Secondary);
    assert_eq!(s.app.memory.selection.bounds(), (0x100, 0x101));
    s.click("Mark as Data");
    assert!(!egui::Popup::is_any_open(&s.ctx));
    assert_eq!(s.app.memory.selection.bounds(), (0x100, 0x101));
    assert!(s.app.debugger_state.is_data(&snapshot, 0x100));
    assert!(s.app.debugger_state.is_data(&snapshot, 0x101));
    assert!(!s.app.debugger_state.is_data(&snapshot, 0x102));
    assert_eq!(s.app.gb.lock().unwrap().inspect().peek(0x101), original);
    let first = s.label_in_row("00", Some(s.label("RO00:0100").y));
    s.click_button(first, egui::PointerButton::Secondary);
    s.click("Clear Data Mark");
    assert!(!s.app.debugger_state.is_data(&snapshot, 0x100));
    s.click("Watch…");
    s.click("Add");
    assert_eq!(s.app.watchpoints.points()[0].range, 0x100..=0x101);
}

#[test]
fn memory_cursor_preserves_the_column_when_paging_and_enter_edits() {
    use egui::Key;
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.show_memory(&s.ctx, 0xc000);
    s.size = desktop::DEVELOP;
    s.settle();
    let y = s.label("WR00:C000").y;
    s.click_at(s.label_in_row("2A", Some(y)));
    s.key(Key::ArrowRight);
    assert_eq!(s.app.memory.selection.cursor, 0xc001);
    s.key(Key::End);
    s.key(Key::ArrowDown);
    assert_eq!(s.app.memory.selection.cursor, 0xc01f);
    s.key(Key::PageDown);
    assert!(s.app.memory.selection.cursor > 0xc03f);
    assert_eq!(s.app.memory.selection.cursor % 16, 15);
    s.key(Key::PageUp);
    s.key(Key::Home);
    assert_eq!(s.app.memory.selection.cursor, 0xc010);
    s.key(Key::Enter);
    assert!(s.app.value_editor.is_some());
    s.key(Key::Escape);
    assert!(s.app.value_editor.is_none());
    assert!(!s.app.show_game_menu);
}

#[test]
fn watchpoint_rows_use_arrow_keys_space_and_enter() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.app.inspect_panel(&s.ctx, Panel::Watchpoints);
    for addr in [0xff43, 0xff44] {
        s.app.watchpoints.prepare(addr..=addr, true);
        s.settle();
        s.click("Add");
    }
    s.click("FF43");
    s.key(egui::Key::ArrowDown);
    s.key(egui::Key::Space);
    let points = s.app.watchpoints.points();
    assert!(points[0].enabled && !points[1].enabled);
    s.key(egui::Key::Enter);
    assert_eq!(s.app.memory.selection.cursor, 0xff44);
    assert_eq!(s.app.develop_layout.compact_panel, Panel::Memory);
}

#[test]
fn profile_keyboard_uses_the_visible_sort_order() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.app.inspect_panel(&s.ctx, Panel::Events);
    s.settle();
    s.record();
    s.click("Profiler");
    s.click("DrawBalloon");
    s.key(egui::Key::ArrowDown);
    s.key(egui::Key::Enter);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x023c);
    assert_eq!(s.app.develop_layout.compact_panel, Panel::Disassembly);
}

#[test]
fn quick_drops_use_the_release_position_and_can_be_cancelled() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    let video = |s: &Desktop| s.app.develop_layout.dock.find_tab(&Panel::Video).unwrap();
    let initial = video(&s);
    s.drag(s.label("Video"), egui::pos2(99.0, 8.0), 1);
    assert_eq!(video(&s), initial);
    s.drag(s.label("Video"), s.label("Memory") - vec2(10.0, 0.0), 1);
    assert_eq!(video(&s).tab.0, 0);
    let game = s
        .app
        .develop_layout
        .dock
        .find_tab(&Panel::Game)
        .unwrap()
        .node_path();
    let rect = s.app.develop_layout.dock[game].rect().unwrap();
    s.drag(s.label("Video"), rect.center(), 1);
    assert_eq!(video(&s).node_path(), game);
    s.drag(s.label("Video"), rect.left_center() + vec2(8.0, 0.0), 2);
    let dock = &s.app.develop_layout.dock;
    assert_ne!(
        video(&s).node_path(),
        dock.find_tab(&Panel::Game).unwrap().node_path()
    );
    assert_eq!(dock.iter_leaves().count(), 5);
    assert_eq!(dock.iter_all_tabs().count(), Panel::ALL.len());
}

#[test]
fn tab_commands_move_the_same_panel_across_groups() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    let menu = |s: &mut Desktop| s.click_button(s.label("Video"), egui::PointerButton::Secondary);
    menu(&mut s);
    s.click("Move Tab Left");
    assert_eq!(
        s.app
            .develop_layout
            .dock
            .find_tab(&Panel::Video)
            .unwrap()
            .tab
            .0,
        2
    );
    menu(&mut s);
    s.click("Group With");
    let popup = s.menu_frame("Group With");
    let item = s
        .output
        .shapes
        .iter()
        .find_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == "Game Preview"
                && text.pos.y > 200.0
            {
                Some(text.visual_bounding_rect())
            } else {
                None
            }
        })
        .expect("destination in the submenu");
    assert!(!item.intersects(popup));
    s.click_at(item.center());
    let dock = &s.app.develop_layout.dock;
    assert_eq!(
        dock.find_tab(&Panel::Video).unwrap().node_path(),
        dock.find_tab(&Panel::Game).unwrap().node_path()
    );
    menu(&mut s);
    s.click("Split Below");
    let dock = &s.app.develop_layout.dock;
    assert_eq!(dock.iter_leaves().count(), 5);
    assert_eq!(dock.iter_all_tabs().count(), Panel::ALL.len());
}

#[test]
fn desktop_workflows_with_mac_text_metrics_and_button_order() {
    let mac = Desktop::on_platform(egui::os::OperatingSystem::Mac);
    tour::tour_with(mac, |s, _| s.output.textures_delta.clear());
}

#[test]
fn compact_inspectors_keep_the_chart_and_recording_controls_accessible() {
    for desktop in Desktop::platforms() {
        tour::compact_with(desktop, |screen, name| {
            if name == "profiler-compact" {
                // The next profile defaults to 60 frames. The current result
                // was recorded from Event Viewer and covers just one frame.
                screen.single_line("60 frames");
                screen.single_line("Recorded 1 frame");
                // Optional timing details must leave room for the third routine.
                screen.single_line("Ripple");
            }
            if name == "event-compact" {
                check_compact_chart(screen);
            }
            screen.output.textures_delta.clear();
        });
    }
}

fn check_compact_chart(screen: &Desktop) {
    screen.label_in_row("Options", Some(screen.label("Record").y));
    let recorded = screen.app.analysis.latest_trace().unwrap();
    let frame = format!("Frame {}", recorded.number);
    screen.single_line(&frame);
    for field in ["Sources", "Fit"] {
        screen.label_in_row(field, Some(screen.label(&frame).y));
    }
    screen.image_rect(|r| r.width() >= 180.0 && (r.aspect_ratio() - 456.0 / 154.0).abs() < 0.02);
}

#[test]
fn preview_and_event_viewer_offer_the_same_scale_choices_and_keep_separate_zoom() {
    let mut screen = Desktop::on_platform(egui::os::OperatingSystem::Mac);
    screen.stop(DebuggerPauseReason::Manual);
    screen.size = vec2(784., 580.);
    screen.view = View::Tool(Panel::Game);
    screen.settle();
    screen.click("Fit");
    screen.click("3×");
    screen.settle();
    let picture = screen.image_rect(|r| r.size() == vec2(480., 432.));
    screen.pass(vec![
        Event::PointerMoved(picture.center()),
        Event::Zoom(1.30),
    ]);
    screen.settle();
    screen.single_line("4×");
    assert_eq!(screen.ctx.zoom_factor(), 1.);
    screen.view = View::Tool(Panel::Events);
    screen.settle();
    screen.record();
    screen.click("Fit");
    screen.click("5×");
    screen.settle();
    screen.single_line("5×");
    screen.view = View::Tool(Panel::Game);
    screen.settle();
    screen.single_line("4×");
    screen.click("4×");
    screen.click("Fit");
    screen.settle();
    screen.single_line("Fit");
}

#[test]
fn native_fonts_keep_compact_recording_controls_on_one_line() {
    Desktop::each_native_font(check_recording_durations);
    check_recording_durations(Desktop::on_platform(egui::os::OperatingSystem::Mac));
}

fn check_recording_durations(mut s: Desktop) {
    s.stop(DebuggerPauseReason::Manual);
    s.size = vec2(320.0, 240.0);
    s.view = View::Tool(Panel::Events);
    s.settle();
    s.record();
    s.click("Chart");
    check_compact_chart(&s);
    let mut previous = "1 frame";
    for duration in ["10 frames", "60 frames", "300 frames", "Until stopped"] {
        s.click(previous);
        s.click(duration);
        s.settle();
        s.single_line(duration);
        check_compact_chart(&s);
        previous = duration;
    }
    // The same choice has to fit after enlarging the window, when the
    // standard button padding comes back.
    s.size = vec2(840.0, 520.0);
    s.settle();
    s.single_line("Until stopped");

    s.size = vec2(320.0, 240.0);
    s.view = View::Tool(Panel::Profiler);
    s.settle();
    s.label_in_row("Options", Some(s.label("Record").y));
    s.single_line("60 frames");
    s.view = View::Tool(Panel::Sound);
    s.sound_samples();
    let row = s.label("Freeze").y;
    s.label_in_row("Reset mix", Some(row));
    s.single_line("1024 samples");
    s.click("1024 samples");
    s.click("4096 samples");
    s.single_line("4096 samples");
    s.label_in_row("Reset mix", Some(row));

    // Even the validation state must fit alongside the longest duration.
    s.view = View::Tool(Panel::Events);
    s.settle();
    let options = s.button_rect("Options");
    s.click("Options");
    s.click("ROM range");
    s.pass(vec![Event::Text("C000".into())]);
    s.settle();
    s.label("Use 0000–7FFF");
    s.key(egui::Key::Escape);
    s.label_in_row("Options!", Some(s.label("Record").y));
    assert_eq!(options.min, s.button_rect("Options!").min);
    s.single_line("Until stopped");
}

#[test]
fn edit_memory_from_develop_and_reject_an_invalid_byte_before_applying() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.show_memory(&s.ctx, 0xc000);
    s.size = desktop::DEVELOP;
    s.settle();
    let read = |s: &Desktop| s.app.gb.lock().unwrap().inspect().peek(0xc000);
    let original = read(&s);
    s.click("Edit bytes…");
    s.pass(vec![Event::Text("100".into())]);
    s.key(egui::Key::Enter);
    assert_eq!(read(&s), original);
    assert!(s.app.value_editor.is_some());
    s.click("Cancel");
    assert!(s.app.value_editor.is_none());
    s.click("Edit bytes…");
    s.pass(vec![Event::Text("5a".into())]);
    s.key(egui::Key::Enter);
    assert_eq!(read(&s), 0x5a);
    assert!(s.app.value_editor.is_none());
}

#[test]
fn pasted_memory_bytes_replace_a_selection_in_ascending_address_order() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.show_memory(&s.ctx, 0xc00e);
    s.size = desktop::DEVELOP;
    s.app.select_memory_range(0xc00e..=0xc010);
    s.settle();
    assert_eq!(s.app.memory.selection.cursor, 0xc00e);
    let read = |s: &Desktop| {
        let gb = s.app.gb.lock().unwrap();
        [0xc00d, 0xc00e, 0xc00f, 0xc010, 0xc011].map(|address| gb.inspect().peek(address))
    };
    let original = read(&s);
    s.click("Edit bytes…");
    s.pass(vec![Event::Paste("3E 2A 0G".into())]);
    s.key(egui::Key::Enter);
    assert!(s.app.value_editor.is_some());
    assert_eq!(read(&s), original);
    s.click("Cancel");
    s.click("Edit bytes…");
    s.pass(vec![Event::Paste("3E 2A\nC9".into())]);
    s.key(egui::Key::Enter);
    assert!(s.app.value_editor.is_none());
    assert_eq!(read(&s), [original[0], 0x3e, 0x2a, 0xc9, original[4]]);
    assert_eq!(s.app.memory.selection.bounds(), (0xc00e, 0xc010));
    s.click("Edit bytes…");
    s.pass(vec![Event::Text("F00D".into())]);
    s.click("Apply");
    assert_eq!(s.app.memory.selection.bounds(), (0xc00e, 0xc00f));
    assert_eq!(read(&s), [original[0], 0xf0, 0x0d, 0xc9, original[4]]);
}

#[test]
fn memory_editor_keeps_the_dialog_open_on_a_failed_range_write() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.app.show_memory(&s.ctx, 0xfe9f);
    s.size = desktop::DEVELOP;
    s.settle();
    let read = |s: &Desktop| s.app.gb.lock().unwrap().inspect().peek(0xfe9f);
    let original = read(&s);
    let other = !original;
    s.click("Edit bytes…");
    s.pass(vec![Event::Text(format!("{other:02x} 00"))]);
    s.key(egui::Key::Enter);
    assert!(s.app.value_editor.is_some());
    assert_eq!(read(&s), original);
    s.settle();
    s.pass(vec![Event::Text(format!("{other:02x}"))]);
    s.key(egui::Key::Enter);
    assert_eq!(read(&s), other);
    assert!(s.app.value_editor.is_none());
}

#[test]
fn breakpoint_editor_shows_the_same_rgbds_label_as_the_list() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    for (addr, label) in [
        (0x023c, "Breakpoint at 00:023C  Ripple"),
        (0x021d, "Breakpoint at 00:021D  ScrollLayer.wait"),
        (0x0224, "Breakpoint at 00:0224"),
    ] {
        let bp = BreakpointSpec {
            bank: vibe_emu_core::gameboy::BankMatch::Rom(0),
            addr,
        };
        s.app.edit_breakpoint(&s.ctx, bp);
        s.settle();
        s.single_line(label);
        s.key(egui::Key::Escape);
        assert!(s.app.value_editor.is_none());
    }
}

#[test]
fn memory_accepts_an_eight_kib_wram0_symbol_and_rejects_a_different_bank() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("flat.sym");
    std::fs::write(&path, "00:D35D wScene\n02:D35E wOther\n").unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.develop_layout.set_detached(Panel::Memory, true);
    s.view = View::Tool(Panel::Memory);
    s.size = vec2(735.0, 384.0);
    s.settle();
    for name in ["wScene", "00:D35D", "01:D35D", "wOther"] {
        s.click("Address or symbol");
        s.pass(vec![Event::Text(name.into())]);
        s.key(egui::Key::Enter);
        s.settle();
        assert_eq!(s.app.memory.selection.cursor, 0xd35d);
        if name == "wOther" {
            s.single_line("Bank 02 is not mapped at $D35E.");
        } else {
            s.single_line("wScene");
        }
    }
}

#[test]
fn condition_help_keeps_long_names_and_input_inside_the_dialog() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("long.sym");
    let name = "UpdateAudioChannels.loop".repeat(5);
    std::fs::write(&path, format!("00:0224 {name}\n")).unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.size = vec2(320.0, 336.0);
    let bp = BreakpointSpec {
        bank: vibe_emu_core::gameboy::BankMatch::Rom(0),
        addr: 0x224,
    };
    s.app.edit_breakpoint(&s.ctx, bp);
    s.settle();
    s.single_line("Break on every visit");
    s.pass(vec![Event::Text("A = 19".into())]);
    s.click("Condition syntax");
    s.single_line("Hide syntax");
    s.single_line("Apply");
    s.single_line("Cancel");
    s.click("Apply");
    assert_eq!(s.app.debugger_state.condition(&bp), Some("A = 19"));
}

#[test]
fn symbol_suggestions_navigate_close_and_complete_before_a_single_jump() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("scrolll".into())]);
    s.settle();
    let original = s.app.debugger_state.cursor();
    s.single_line("ScrollLayer.horizon");
    s.single_line("00:0206");
    s.key(Key::ArrowDown);
    s.key(Key::Escape);
    assert_eq!(s.app.goto_disasm_input, "scrolll");
    assert_eq!(s.app.debugger_state.cursor(), original);
    assert!(!s.app.show_game_menu && s.ctx.egui_wants_keyboard_input());
    s.key(Key::ArrowDown);
    s.key(Key::ArrowDown);
    s.key(Key::Tab);
    assert_eq!(s.app.goto_disasm_input, "ScrollLayer.done");
    assert_eq!(s.app.debugger_state.cursor(), original);
    s.key(Key::Enter);
    assert!(s.app.goto_disasm_input.is_empty());
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x238);
}

#[test]
fn symbol_suggestions_click_a_case_variant_in_a_narrow_memory_tool() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("labels.sym");
    std::fs::write(
        &path,
        "00:C123 wMapName\n00:C234 wMapNAME\n00:C345 wMapEntry\n",
    )
    .unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.develop_layout.set_detached(Panel::Memory, true);
    s.view = View::Tool(Panel::Memory);
    s.size = vec2(320.0, 242.0);
    s.settle();
    s.click("Address or symbol");
    s.pass(vec![Event::Text("wmapname".into())]);
    s.settle();
    for name in ["wMapName", "wMapNAME", "00:C123", "00:C234"] {
        s.single_line(name);
    }
    s.key(egui::Key::Enter);
    assert_ne!(s.app.memory.selection.cursor, 0xc123);
    assert_ne!(s.app.memory.selection.cursor, 0xc234);
    s.single_line("wMapNAME");
    s.click("wMapName");
    s.single_line("wMapName");
    s.key(egui::Key::Enter);
    assert_eq!(s.app.memory.selection.cursor, 0xc123);
    s.single_line("Address or symbol");
}

#[test]
fn symbol_suggestions_complete_initials_only_after_selection() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    let path = s._profile.path().join("abbreviations.sym");
    std::fs::write(&path, "00:0310 CopyBytes\n00:0314 CopyBuffer\n").unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("cpyb".into())]);
    s.settle();
    s.single_line("CopyBytes");
    s.single_line("CopyBuffer");
    let original = s.app.debugger_state.cursor();
    s.key(Key::Tab);
    assert_eq!(s.app.goto_disasm_input, "CopyBytes");
    assert_eq!(s.app.debugger_state.cursor(), original);
    s.key(Key::Enter);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x310);
    s.shortcut(Modifiers::COMMAND, Key::G);
    s.pass(vec![Event::Text("CB".into())]);
    s.settle();
    s.single_line("CopyBytes");
    s.key(Key::Enter);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0xcb);
}

#[test]
fn symbol_suggestions_handle_long_lists_and_reloaded_symbols() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("many.sym");
    let names = (0..1500)
        .map(|n| format!("00:{:04X} Check{n:04}\n", n + 0x100))
        .collect::<String>();
    std::fs::write(&path, names).unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.show_debugger = true;
    s.view = View::Debugger;
    s.size = vec2(610.0, 430.0);
    s.settle();
    s.shortcut(egui::Modifiers::COMMAND, egui::Key::G);
    s.pass(vec![Event::Text("check".into())]);
    s.settle();
    s.key(egui::Key::ArrowUp);
    s.single_line("Check1499");
    std::fs::write(&path, "00:0421 CheckVBlank\n").unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.settle();
    s.single_line("CheckVBlank");
    s.key(egui::Key::ArrowDown);
    std::fs::write(&path, "00:0422 CheckHBlank\n").unwrap();
    s.app.debugger_state.reload_symbols();
    s.settle();
    s.single_line("CheckHBlank");
    let original = s.app.debugger_state.cursor();
    s.key(egui::Key::Enter);
    assert_eq!(s.app.debugger_state.cursor(), original);
    assert_eq!(s.app.goto_disasm_input, "check");
    s.key(egui::Key::ArrowDown);
    s.key(egui::Key::Enter);
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x422);
}

#[test]
fn symbol_suggestions_set_breakpoints_and_watchpoints_in_their_own_fields() {
    let mut s = Desktop::on_platform(egui::os::OperatingSystem::Mac);
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    let entry = s.label_in_row("Address or symbol", Some(s.label("Add").y));
    s.click_at(entry);
    s.pass(vec![Event::Text("sCaNlInE".into())]);
    s.settle();
    s.single_line("Scanline");
    s.key(egui::Key::Enter);
    let points = s
        .app
        .debugger_state
        .all_breakpoints()
        .map(|(p, _)| p.addr)
        .collect::<Vec<_>>();
    assert_eq!(points, [0x48]);

    s.app.inspect_panel(&s.ctx, Panel::Watchpoints);
    s.settle();
    s.click("Range or symbol");
    s.pass(vec![Event::Text("wreA".into())]);
    s.settle();
    s.single_line("wReady");
    s.key(egui::Key::Tab);
    assert!(s.app.watchpoints.points().is_empty());
    s.key(egui::Key::Enter);
    assert_eq!(s.app.watchpoints.points()[0].range, 0xc0a2..=0xc0a2);
}

#[test]
fn symbol_suggestions_keep_the_bank_visible_beside_long_names() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("long.sym");
    let name = format!("Compute{}.loop", "LongName".repeat(12));
    std::fs::write(&path, format!("104:4312 {name}\n00:C124 ComputeOffset\n")).unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.develop_layout.set_detached(Panel::Memory, true);
    s.view = View::Tool(Panel::Memory);
    s.size = vec2(320.0, 200.0);
    s.settle();
    s.click("Address or symbol");
    s.pass(vec![Event::Text("comp".into())]);
    s.settle();
    s.single_line("104:4312");
    s.single_line("00:C124");
    s.single_line("ComputeOffset");
    s.click("104:4312");
    s.key(egui::Key::Enter);
    s.label("No ROM data at 104:4312.");
}

#[test]
fn symbol_suggestions_keep_generated_watchpoint_addresses_numeric() {
    let mut s = Desktop::new();
    let path = s._profile.path().join("collision.sym");
    std::fs::write(&path, "00:0100 CAFE\n").unwrap();
    s.app.debugger_state.load_symbols_for_rom_path(Some(&path));
    s.stop(DebuggerPauseReason::Manual);
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.app.watchpoints.prepare(0xcafe..=0xcafe, true);
    s.app.inspect_panel(&s.ctx, Panel::Watchpoints);
    s.settle();
    s.click("Add");
    s.click("Read");
    s.click("Update");
    assert_eq!(s.app.watchpoints.points()[0].range, 0xcafe..=0xcafe);
}
