use super::*;

#[test]
fn exit_finishes_a_print_while_the_worker_still_owns_the_machine() {
    let mut s = Desktop::new();
    let worker = Arc::clone(&s.app.gb);
    let album = s.send_postcards(1);
    assert!(worker.lock().unwrap().save_state().is_err());
    eframe::App::on_exit(&mut s.app, None);
    assert!(!s.app.gallery.attached());
    assert!(worker.lock().unwrap().save_state().is_ok());
    let pictures = album.entries().unwrap();
    assert_eq!(pictures.len(), 1);
    assert_eq!(album.pixels(pictures[0].id).unwrap().len(), 160 * 144);
}

#[test]
fn link_resume_only_releases_the_link_partners_pause() {
    let mut s = Desktop::new();
    let peer = s.connect_peer(true);
    assert!(s.app.paused);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Remote)
    );
    peer.set_paused(false);
    s.wait_for_link(|status| status.connected() && !status.peer_paused());
    assert!(!s.app.paused);
    assert!(s.app.debugger_state.pause_reason().is_none());

    for reason in [DebuggerPauseReason::Manual, DebuggerPauseReason::Step] {
        s.stop(reason);
        peer.set_paused(true);
        s.wait_for_link(LinkStatus::peer_paused);
        peer.set_paused(false);
        s.wait_for_link(|status| status.connected() && !status.peer_paused());
        assert!(s.app.paused);
        assert_eq!(s.app.debugger_state.pause_reason(), Some(reason));
    }
}

#[test]
fn going_to_code_only_creates_a_click_to_resume_stop_if_running() {
    let mut s = Desktop::new();
    s.app.request_address_input();
    assert!(s.app.paused);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Inspection)
    );
    s.app.pause();
    s.app.request_address_input();
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Manual)
    );
}

#[test]
fn quick_states_wait_for_disconnect_and_reset_stops_listening() {
    let mut s = Desktop::new();
    s.app.serial_peripheral = SerialPeripheral::LinkCable;
    let quick = [Action::QuickSave, Action::QuickLoad, Action::UndoLoad];
    assert!(quick.iter().all(|&action| s.app.action_enabled(action)));
    s.app.link.start(
        network_link::Request::Listen("127.0.0.1:0".parse().unwrap()),
        false,
    );
    for action in quick {
        assert!(!s.app.action_enabled(action));
        s.app.dispatch_action(&s.ctx, action);
        assert!(s.app.states.pending.is_none());
    }
    s.app.dispatch_action(&s.ctx, Action::Reset);
    assert_eq!(s.app.link.status(), &LinkStatus::Disconnected);
    assert!(quick.iter().all(|&action| s.app.action_enabled(action)));
}

impl Desktop {
    pub(super) fn wait_for_link(&mut self, test: impl Fn(&LinkStatus) -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            self.app.poll_link_events();
            let status = self.app.link.status();
            if test(status) {
                return;
            }
            assert!(
                status.in_use() && Instant::now() < until,
                "unexpected link state {status:?}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub(super) fn join_room(&mut self) -> network_link::Cable {
        let mut host = network_link::Cable::default();
        host.start_room(
            network_link::Request::Listen("127.0.0.1:0".parse().unwrap()),
            false,
        );
        let mut console = Box::new(GameBoy::default());
        let mut clock = None;
        let until = Instant::now() + Duration::from_secs(5);
        let port = loop {
            host.poll(&mut console, &mut clock);
            if let LinkStatus::Room(room) = host.status() {
                break room.port;
            }
            assert!(
                host.status().in_use() && Instant::now() < until,
                "{:?}",
                host.status()
            );
            thread::sleep(Duration::from_millis(2));
        };
        self.app.serial_peripheral = SerialPeripheral::FourPlayer;
        self.app.link.start_room(
            network_link::Request::Connect {
                host: "127.0.0.1".into(),
                port,
            },
            self.app.local_pause(),
        );
        self.wait_for_link(
            |s| matches!(s,LinkStatus::Room(room) if room.number()==2 && room.members==3),
        );
        // Keep the host socket open but withhold its first console reply.
        host
    }

    pub(super) fn connect_peer(&mut self, paused: bool) -> network_link::Cable {
        self.app.serial_peripheral = SerialPeripheral::LinkCable;
        self.app.link.start(
            network_link::Request::Listen("127.0.0.1:0".parse().unwrap()),
            self.app.local_pause(),
        );
        self.wait_for_link(|status| matches!(status, LinkStatus::Listening { .. }));
        let &LinkStatus::Listening { port } = self.app.link.status() else {
            unreachable!()
        };
        let mut peer = network_link::Cable::default();
        peer.start(
            network_link::Request::Connect {
                host: "127.0.0.1".into(),
                port,
            },
            paused,
        );
        self.wait_for_link(LinkStatus::connected);
        assert_eq!(self.app.link.status().peer_paused(), paused);
        peer
    }
}

#[test]
fn a_room_waits_at_the_packet_boundary_and_preserves_local_pauses() {
    let mut screen = Desktop::new();
    let host = screen.join_room();
    assert!(!screen.app.action_enabled(Action::QuickSave));
    host.set_paused(true);
    screen.wait_for_link(LinkStatus::peer_paused);
    assert_eq!(screen.app.link_label(), "Room paused");
    screen.app.pause();
    host.set_paused(false);
    screen.wait_for_link(|s| s.connected() && !s.peer_paused());
    assert!(screen.app.paused);
    assert_eq!(
        screen.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Manual)
    );
    screen.app.link.set_paused(false);
    let gb = Arc::clone(&screen.app.gb);
    let now = || gb.lock().unwrap().elapsed_dots();
    let before = now();
    screen
        .app
        .emu_tx
        .send(EmuCommand::SetSpeed(Speed::Unlimited))
        .unwrap();
    screen
        .app
        .emu_tx
        .send(EmuCommand::SetPaused(false))
        .unwrap();
    let worker = screen.spawn_worker();
    let until = Instant::now() + Duration::from_secs(5);
    while now() - before < 70_000 {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(25));
    let (reply, rx) = mpsc::channel();
    screen
        .app
        .emu_tx
        .send(EmuCommand::Inspect {
            memory: false,
            reply,
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    screen.app.emu_tx.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
    assert!((70_000..72_000).contains(&(now() - before)));
    drop(host);
    screen.wait_for_link(|s| !s.in_use());
    assert!(screen.app.action_enabled(Action::QuickSave));
}

#[test]
fn a_delayed_link_reply_limits_fast_forward_without_blocking_worker_commands() {
    let mut s = Desktop::new();
    let _peer = s.connect_peer(false);
    // Freeze just the sending socket. Keep the player in unlimited mode.
    s.app.link.set_paused(true);
    let first = {
        let mut gb = s.app.gb.lock().unwrap();
        gb.edit().write(0xff01, 0x3d).unwrap();
        gb.edit().write(0xff02, 0x81).unwrap();
        gb.frame(FrameSource::Display).number()
    };
    let tx = &s.app.emu_tx;
    tx.send(EmuCommand::SetSpeed(Speed::Unlimited)).unwrap();
    tx.send(EmuCommand::SetPaused(false)).unwrap();
    let worker = s.spawn_worker();
    let frame = || {
        s.app
            .gb
            .lock()
            .unwrap()
            .frame(FrameSource::Display)
            .number()
    };
    let until = Instant::now() + Duration::from_secs(5);
    while frame() == first {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(1));
    }
    // Ensure the worker still services the inspector after several ticks.
    thread::sleep(Duration::from_millis(25));
    let (reply, result) = mpsc::channel();
    s.app
        .emu_tx
        .send(EmuCommand::Inspect {
            memory: false,
            reply,
        })
        .unwrap();
    result.recv_timeout(Duration::from_secs(5)).unwrap();
    s.app.emu_tx.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
    assert_eq!(frame(), first + 1);
}

#[cfg(windows)]
#[test]
fn playback_priority_tracks_pause_suspension_and_speed() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::{
        GetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL,
    };
    let mut s = Desktop::new();
    let worker = s.spawn_worker();
    let wait_for = |expected| {
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            // SAFETY: the join handle owns the thread handle until we join below.
            let actual = unsafe { GetThreadPriority(worker.as_raw_handle()) };
            if actual == expected {
                break;
            }
            assert!(Instant::now() < limit, "expected {expected}, got {actual}");
            thread::sleep(Duration::from_millis(2));
        }
    };
    wait_for(THREAD_PRIORITY_ABOVE_NORMAL);
    for (command, expected) in [
        (EmuCommand::Suspend(true), THREAD_PRIORITY_NORMAL),
        (EmuCommand::Suspend(false), THREAD_PRIORITY_ABOVE_NORMAL),
        (EmuCommand::SetPaused(true), THREAD_PRIORITY_NORMAL),
        (EmuCommand::SetPaused(false), THREAD_PRIORITY_ABOVE_NORMAL),
        (
            EmuCommand::SetSpeed(Speed::Percent(200)),
            THREAD_PRIORITY_NORMAL,
        ),
        (
            EmuCommand::SetSpeed(Speed::Percent(100)),
            THREAD_PRIORITY_ABOVE_NORMAL,
        ),
        (
            EmuCommand::SetSpeed(Speed::Unlimited),
            THREAD_PRIORITY_NORMAL,
        ),
    ] {
        s.app.emu_tx.send(command).unwrap();
        wait_for(expected);
    }
    s.app.emu_tx.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
}

#[test]
fn two_overlapping_suspensions_only_release_the_worker_once() {
    for partner_first in [true, false] {
        let mut s = Desktop::new();
        let peer = s.connect_peer(partner_first);
        s.app.focus_paused = true;
        s.app.update_suspension();
        if partner_first {
            peer.set_paused(false);
            s.wait_for_link(|status| status.connected() && !status.peer_paused());
            assert!(s.app.worker_suspended);
            s.app.focus_paused = false;
            s.app.update_suspension();
        } else {
            peer.set_paused(true);
            s.wait_for_link(LinkStatus::peer_paused);
            s.app.focus_paused = false;
            s.app.update_suspension();
            assert!(s.app.worker_suspended);
            peer.set_paused(false);
            s.wait_for_link(|status| status.connected() && !status.peer_paused());
        }
        assert!(!s.app.paused && !s.app.worker_suspended);
        let changes: Vec<_> = s
            .commands
            .try_iter()
            .filter_map(|cmd| match cmd {
                EmuCommand::Suspend(suspended) => Some(suspended),
                EmuCommand::SetPaused(_) => panic!("temporary pause cancelled the run"),
                _ => None,
            })
            .collect();
        assert_eq!(changes, [true, false]);
    }
}

#[test]
fn reset_must_not_schedule_an_old_frame_while_unplugging_a_peer() {
    let mut s = Desktop::new();
    let _peer = s.connect_peer(true);
    assert!(s.app.paused);
    let _ = s.commands.try_iter().count();
    s.app.dispatch_action(&s.ctx, Action::Reset);
    assert!(matches!(
        s.commands.try_recv(),
        Ok(EmuCommand::Reset { .. })
    ));
    assert!(matches!(
        s.commands.try_recv(),
        Ok(EmuCommand::Suspend(false))
    ));
    assert!(s.commands.try_recv().is_err());
}

#[test]
fn switching_devices_discards_queued_and_late_cable_events() {
    let mut s = Desktop::new();
    let peer = s.connect_peer(false);
    assert!(s.app.link_clock.lock().unwrap().is_some());
    assert_eq!(s.app.link_label(), "Connected");
    s.app.quit = rom::Quit::Requested;
    peer.set_paused(true);
    s.wait_for_link(LinkStatus::peer_paused);
    assert_eq!(s.app.link_label(), "Partner paused");
    assert!(!s.app.paused);
    s.app.quit = rom::Quit::Idle;
    s.app.poll_link_events();
    assert!(s.app.paused);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Remote)
    );
    s.app.dispatch_action(&s.ctx, Action::TogglePause);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Manual)
    );
    s.app.dispatch_action(&s.ctx, Action::TogglePause);
    assert!(s.app.paused);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Remote)
    );
    s.app.serial_peripheral = SerialPeripheral::None;
    s.app.disconnect_serial_peripheral();
    peer.set_paused(false);
    peer.set_paused(true);
    s.app.poll_link_events();
    assert!(!s.app.paused);
    assert!(s.app.link_clock.lock().unwrap().is_none());
    assert_eq!(s.app.link.status(), &LinkStatus::Disconnected);
}

fn resize_commands(
    screen: &mut Desktop,
    size: Vec2,
    fullscreen: bool,
    command: impl Fn(&mut VibeEmuApp, &egui::Context),
) -> Vec<egui::ViewportCommand> {
    let rect = Rect::from_min_size(Pos2::ZERO, size);
    let mut input = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };
    let root = egui::ViewportId::ROOT;
    let viewport = input.viewports.entry(root).or_default();
    viewport.fullscreen = Some(fullscreen);
    viewport.inner_rect = Some(rect);
    let mut frame = screen.ctx.run_ui(input, |ui| {
        screen.app.observe_window(ui.ctx(), false);
        command(&mut screen.app, ui.ctx());
    });
    frame.textures_delta.clear();
    frame.viewport_output.remove(&root).unwrap().commands
}

#[test]
fn resizing_a_floating_player_never_unsets_fullscreen_on_wayland() {
    use egui::ViewportCommand::*;
    let mut s = Desktop::new();
    let play = s.size;
    let picture = vec2(320.0, 288.0);
    for (start, action, expected) in [
        (play, Action::PictureOnly, picture),
        (picture, Action::Play, play),
        (play, Action::Develop, desktop::DEVELOP),
        (vec2(977.0, 620.0), Action::Play, play),
        (play, Action::Develop, vec2(977.0, 620.0)),
    ] {
        let cmds = resize_commands(&mut s, start, false, |app, ctx| {
            app.dispatch_action(ctx, action)
        });
        assert!(!cmds.iter().any(|cmd| matches!(cmd, Fullscreen(_))));
        assert!(cmds.contains(&InnerSize(expected)), "{action:?}: {cmds:?}");
    }
}

#[test]
fn scale_change_waits_for_fullscreen_to_end_and_tracks_native_toggles() {
    use egui::ViewportCommand::*;
    let mut s = Desktop::new();
    let play = s.size;
    let large = vec2(1600.0, 900.0);
    let enter = resize_commands(&mut s, play, false, |app, ctx| {
        app.dispatch_action(ctx, Action::ToggleFullscreen);
    });
    assert!(enter.contains(&Fullscreen(true)));
    let exit = resize_commands(&mut s, large, true, |app, ctx| {
        app.set_window_size(ctx, WindowSize::X3);
    });
    assert!(exit.contains(&Fullscreen(false)));
    assert!(!exit.iter().any(|cmd| matches!(cmd, InnerSize(_))));
    resize_commands(&mut s, large, true, |_, _| {});
    let restored = resize_commands(&mut s, play, false, |_, _| {});
    let target = s.app.chrome().play_size((160, 144), 3);
    assert!(restored.contains(&InnerSize(target)));
    assert_eq!(s.app.ui_config.window_size, WindowSize::X3);
    for full in [true, false] {
        let cmds = resize_commands(&mut s, if full { large } else { target }, full, |_, _| {});
        assert_eq!(s.app.ui_config.window_size.is_fullscreen(), full);
        assert_eq!(s.app.ui_config.windowed_size(), WindowSize::X3);
        assert!(!cmds.iter().any(|cmd| matches!(cmd, Fullscreen(_))));
    }
}

#[test]
fn escape_restores_the_window_before_a_saved_quit_binding() {
    use egui::{Key, Modifiers, ViewportCommand, ViewportId};
    for size in [WindowSize::Fullscreen, WindowSize::FullscreenStretched] {
        for quit in [false, true] {
            let mut s = Desktop::new();
            if quit {
                s.app.keybinds.assign(RebindTarget::Quit, Some(Key::Escape));
            }
            s.app.ui_config.set_window_size(WindowSize::X3);
            s.app.set_window_size(&s.ctx, size);
            s.settle();
            let press = |repeat| Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                modifiers: Modifiers::NONE,
                repeat,
            };
            s.pass(vec![press(false)]);
            s.pass(vec![press(true)]);
            assert_eq!(s.app.ui_config.window_size, WindowSize::X3);
            assert!(!s.app.show_game_menu);
            let commands = &s.output.viewport_output[&ViewportId::ROOT].commands;
            assert!(commands.contains(&ViewportCommand::Fullscreen(false)));
            assert!(!commands.contains(&ViewportCommand::Close));

            // A distinct press in a regular window still respects the profile.
            s.pass(vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: false,
                modifiers: Modifiers::NONE,
                repeat: false,
            }]);
            s.key(Key::Escape);
            let commands = &s.output.viewport_output[&ViewportId::ROOT].commands;
            assert_eq!(commands.contains(&ViewportCommand::Close), quit);
            assert_eq!(s.app.show_game_menu, !quit);
        }
    }
}

#[test]
fn floating_game_uses_the_play_scale_and_makes_manual_pause_visible() {
    let mut s = Desktop::new();
    s.view = View::Tool(Panel::Game);
    for scale in 1..=6 {
        s.size = desktop::Chrome::PREVIEW.play_size((160, 144), scale);
        s.settle();
        s.single_line("Dock in Develop");
        s.single_line("Running");
        let lcd = s.image_rect(|r| r.size() == vec2(160., 144.) * scale as f32);
        assert_eq!(lcd.top(), desktop::BAR);
        assert_eq!(lcd.bottom(), s.size.y);
        s.click("Running");
        s.single_line("Paused");
        s.click_at(lcd.center());
        assert_eq!(
            s.app.debugger_state.pause_reason(),
            Some(DebuggerPauseReason::Manual)
        );
        s.click("Paused");
        assert!(!s.app.paused);
    }
}

#[test]
fn fullscreen_follows_the_active_tool_and_never_changes_the_player_scale() {
    use egui::{Key, Modifiers, ViewportCommand::Fullscreen, ViewportId};
    let mut s = Desktop::on_platform(egui::os::OperatingSystem::Windows);
    s.ctx.set_embed_viewports(false);
    let panel = Panel::Game;
    let id = develop::panel_viewport(panel);
    s.app.develop_layout.set_detached(panel, true);
    s.size = vec2(1600., 900.);
    for player in [WindowSize::X3, WindowSize::FullscreenStretched] {
        s.app.ui_config.set_window_size(player);
        for full in [false, true] {
            let mut input = egui::RawInput {
                viewport_id: id,
                focused: true,
                events: [true, false]
                    .map(|pressed| Event::Key {
                        key: Key::F11,
                        physical_key: Some(Key::F11),
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .into(),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, s.size)),
                ..Default::default()
            };
            let native = input.viewports.entry(id).or_default();
            native.focused = Some(true);
            native.fullscreen = Some(full);
            s.output.textures_delta.clear();
            s.output = s.ctx.run_ui(input, |ui| {
                desktop::window::panel(ui, panel.window_inset(), |ui| {
                    s.app.draw_detached_tool(ui, panel)
                });
            });
            let output = &s.output.viewport_output;
            assert!(output[&id].commands.contains(&Fullscreen(!full)));
            assert!(
                output
                    .get(&ViewportId::ROOT)
                    .is_none_or(|o| !o.commands.iter().any(|cmd| matches!(cmd, Fullscreen(_))))
            );
            assert_eq!(s.app.ui_config.window_size, player);
            assert_eq!(s.app.ui_config.windowed_size(), WindowSize::X3);
            if full {
                let lcd = s.image_rect(|r| r.size() == vec2(960., 864.));
                assert_eq!(lcd.center(), (s.size / 2.).to_pos2());
            } else {
                s.label("Dock in Develop");
            }
        }
    }
}

#[test]
fn clicking_the_game_continues_debug_stops_in_every_player() {
    use DebuggerPauseReason::*;
    for view in [View::Desktop, View::Tool(Panel::Game)] {
        let mut s = Desktop::new();
        s.view = view;
        s.size = vec2(500., 460.);
        for reason in [
            Manual,
            Remote,
            Inspection,
            Fault,
            Step,
            Frame,
            Capture,
            Breakpoint {
                bank: BankMatch::Rom(0),
                addr: 0x0200,
            },
            Watchpoint {
                id: 1,
                trigger: vibe_emu_core::watchpoints::WatchpointTrigger::Write,
                addr: 0xff43,
                value: Some(1),
                pc: Some(0x0224),
            },
        ] {
            let peer = if reason == Remote {
                let peer = s.connect_peer(true);
                s.app.dispatch_action(&s.ctx, Action::TogglePause);
                Some(peer)
            } else {
                s.stop(reason);
                None
            };
            s.settle();
            assert_eq!(s.app.debugger_state.pause_reason(), Some(reason));
            let center = s
                .image_rect(|r| r.width() >= 160.0 && r.height() >= 144.0)
                .center();
            let _ = s.commands.try_iter().count();
            s.click_at(center);
            let resume = !matches!(reason, Manual | Remote | Fault);
            assert_eq!(!s.app.paused, resume, "{reason:?}");
            assert_eq!(
                s.commands
                    .try_iter()
                    .filter(|cmd| matches!(cmd, EmuCommand::Run(_, execution::RunMode::Continue)))
                    .count(),
                usize::from(resume)
            );
            assert_eq!(
                s.app.debugger_state.pause_reason(),
                (!resume).then_some(reason)
            );
            if peer.is_some() {
                s.app.disconnect_serial_peripheral();
                assert!(!s.app.paused);
            }
        }
    }
}

#[test]
fn holding_a_command_key_does_not_reopen_the_menu_or_repeat_a_toggle() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.settle();
    let press = |key, modifiers, repeat| Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        modifiers,
        repeat,
    };
    for repeated in [false, true, true] {
        s.pass(vec![press(Key::Num3, Modifiers::COMMAND, repeated)]);
        assert!(s.app.picture_only);
    }
    for repeated in [false, true, true] {
        s.pass(vec![press(Key::Escape, Modifiers::NONE, repeated)]);
        assert!(!s.app.picture_only);
        assert!(!s.app.show_game_menu);
    }
}

#[test]
fn a_focused_preview_owns_game_keys_until_another_tool_takes_focus() {
    use egui::{Key, Modifiers, ViewportId};
    let mut s = Desktop::new();
    let panel = Panel::Game;
    s.ctx.set_embed_viewports(false);
    s.app.develop_layout.set_detached(panel, true);
    let preview = develop::panel_viewport(panel);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let pass = |s: &mut Desktop, id, focus, events| {
        let mut input = egui::RawInput {
            viewport_id: id,
            focused: id == focus,
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 460.))),
            ..Default::default()
        };
        for view in [ViewportId::ROOT, preview, focus] {
            input.viewports.entry(view).or_default().focused = Some(view == focus);
        }
        s.output.append(s.ctx.run_ui(input, |ui| {
            if id == ViewportId::ROOT {
                s.app.handle_input(ui.ctx());
                // Register the secondary viewport as a live child. Otherwise
                // egui prunes it and its held keys between root passes.
                ui.ctx()
                    .show_viewport_deferred(preview, Default::default(), |_, _| {});
            } else {
                s.app.draw_detached_tool(ui, panel);
            }
        }));
    };
    pass(&mut s, ViewportId::ROOT, preview, vec![]);
    pass(&mut s, preview, preview, vec![key(Key::A), key(Key::Space)]);
    let held = s.app.joypad_state;
    assert_ne!(held, 0xff);
    assert!(s.app.fast_forward);
    let _ = s.commands.try_iter().count();
    pass(&mut s, ViewportId::ROOT, preview, vec![]);
    assert_eq!(s.app.joypad_state, held);
    pass(&mut s, preview, preview, vec![]);
    assert_eq!(s.app.joypad_state, held);
    assert!(s.app.fast_forward);
    assert!(s.commands.try_iter().next().is_none());
    pass(&mut s, ViewportId::ROOT, *VIEWPORT_DEBUGGER, vec![]);
    assert_eq!(s.app.joypad_state, 0xff);
    assert!(!s.app.fast_forward);
}

#[test]
fn quick_taps_reach_the_game_in_order_even_when_egui_coalesces_the_press_and_release() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.settle();
    let key = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    let states = |s: &Desktop| {
        s.commands
            .try_iter()
            .filter_map(|cmd| match cmd {
                EmuCommand::UpdateInput { state, .. } => Some(state),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    s.pass(vec![
        key(Key::A, true, Modifiers::NONE),
        key(Key::ArrowRight, true, Modifiers::NONE),
        key(Key::ArrowRight, false, Modifiers::NONE),
        key(Key::A, false, Modifiers::NONE),
        key(Key::S, true, Modifiers::COMMAND),
        key(Key::S, false, Modifiers::NONE),
    ]);
    assert_eq!(states(&s), [0xef, 0xee, 0xef, 0xff]);
    s.settle();
    assert!(states(&s).is_empty(), "a repaint must not replay a tap");
    s.pass(vec![key(Key::A, true, Modifiers::NONE)]);
    assert_eq!(states(&s), [0xef]);
    s.pass(vec![
        key(Key::A, true, Modifiers::NONE), // key repeat
        key(Key::S, true, Modifiers::NONE),
        key(Key::S, false, Modifiers::NONE),
    ]);
    assert_eq!(states(&s), [0xcf, 0xef]);
    s.pass(vec![key(Key::A, false, Modifiers::NONE)]);
    assert_eq!(states(&s), [0xff]);

    // A keyboard release must leave a button held on the controller alone.
    for keyboard in [0xff, 0xef, 0xff] {
        s.app
            .set_gameplay_input(keyboard, [0xef, 0xff, 0xff, 0xff], false);
    }
    assert_eq!(states(&s), [0xef]);
    s.app.release_gameplay_input();
    assert_eq!(states(&s), [0xff]);
}

#[test]
fn physical_shifts_stay_independent_and_repeat_does_not_toggle_pause() {
    use egui::{Key, Modifiers};
    let mut s = Desktop::new();
    s.settle();
    s.app
        .keybinds
        .assign(RebindTarget::Joypad(0x40), Some(Key::ShiftLeft));
    s.app
        .keybinds
        .assign(RebindTarget::Joypad(0x80), Some(Key::ShiftRight));
    let event = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    s.pass(vec![event(Key::ShiftLeft, true, Modifiers::SHIFT)]);
    assert_eq!(s.app.joypad_state, 0xbf);
    s.pass(vec![event(Key::ShiftRight, true, Modifiers::SHIFT)]);
    assert_eq!(s.app.joypad_state, 0x3f);
    s.pass(vec![event(Key::ShiftLeft, false, Modifiers::SHIFT)]);
    assert_eq!(s.app.joypad_state, 0x7f);
    s.pass(vec![Event::WindowFocused(false)]);
    assert_eq!(s.app.joypad_state, 0xff);
    s.pass(vec![Event::WindowFocused(true)]);
    // The unmodified gameplay binding must ignore Control-P. Command-P
    // is the native Run/Pause shortcut, so use a Windows input map here.
    s.ctx.set_os(egui::os::OperatingSystem::Windows);
    s.shortcut(Modifiers::COMMAND, Key::P);
    assert!(!s.app.paused);
    s.pass(vec![event(Key::P, true, Modifiers::NONE)]);
    assert!(s.app.paused);
    s.pass(vec![event(Key::P, true, Modifiers::NONE)]);
    assert!(s.app.paused);
    s.pass(vec![event(Key::P, false, Modifiers::NONE)]);
    s.key(Key::P);
    assert!(!s.app.paused);
}

#[test]
fn bound_commands_follow_debugger_focus_and_leave_editing_and_navigation_alone() {
    use egui::{Key, Modifiers};
    for view in [
        View::Desktop,
        View::Debugger,
        View::Tool(Panel::Disassembly),
    ] {
        let mut s = Desktop::new();
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        let pictures = s._profile.path().join("pictures");
        s.app.ui_config.screenshot_directory = Some(pictures.clone());
        s.view = view;
        s.size = desktop::DEVELOP;
        s.stop(DebuggerPauseReason::Manual);
        s.settle();

        s.shortcut(Modifiers::COMMAND, Key::G);
        s.key(Key::P);
        s.key(Key::F12);
        assert!(s.app.paused);
        assert!(!pictures.exists());
        s.pass(vec![Event::Text("0040".into())]);
        s.key(Key::Enter);
        assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x40);

        s.key(Key::P);
        assert!(!s.app.paused, "the paused grid swallowed the pause binding");
        s.key(Key::P);
        assert!(s.app.paused);
        s.key(Key::F12);
        assert_eq!(pictures.read_dir().unwrap().count(), 1);

        let cursor = s.app.debugger_state.cursor();
        s.app
            .keybinds
            .assign(RebindTarget::Pause, Some(Key::ArrowDown));
        s.key(Key::ArrowDown);
        assert!(s.app.paused, "cursor movement should take priority");
        assert_ne!(s.app.debugger_state.cursor(), cursor);

        s.app.keybinds.assign(RebindTarget::Pause, Some(Key::T));
        s.key(Key::P);
        assert!(s.app.paused);
        s.key(Key::T);
        assert!(!s.app.paused);
    }
}

#[test]
fn empty_panes_leave_one_open_action_and_only_light_up_for_games() {
    let mut s = Desktop::new();
    s.app.current_rom_path = None;
    s.app.clear_debug_history();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.settle();
    if let Some(status) = s.app.debugger_state.status_line() {
        assert!(!s.has_label(status));
    }
    assert!(!s.has_label("Open a ROM to inspect the machine."));
    assert!(!s.has_label("or drop a .gb or .gbc file here"));
    let initial = s.label("Open ROM…");
    for (name, accepted) in [
        ("cartridge.GBC", true),
        ("save.sav", false),
        ("test.gb", true),
        ("", false),
    ] {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, s.size)),
            ..Default::default()
        };
        if !name.is_empty() {
            input.hovered_files.push(egui::HoveredFile {
                path: Some(name.into()),
                ..Default::default()
            });
        }
        s.output.append(viewport_pass(&s.ctx, input, |ui| {
            s.app.ui(ui, &mut eframe::Frame::_new_kittest());
        }));
        if accepted {
            s.single_line("Release to Open");
        } else {
            assert_eq!(s.label("Open ROM…"), initial);
        }
        assert!(s.app.pending_rom_load.is_none());
    }
}

#[test]
fn the_status_bar_preserves_field_boundaries_between_samples() {
    let check = |mut screen: Desktop| {
        for width in [320., 480., 960.] {
            screen.size.x = width;
            screen.app.paused = false;
            screen.app.current_rom_path = Some("My long test cartridge filename.gbc".into());
            screen.app.current_fps = 59.7;
            screen.settle();
            let speed = screen.label("100%");
            let state = screen.label("Running");
            for (rate, expected) in [
                (0., "— FPS"),
                (0.9, "0.9 FPS"),
                (60., "60.0 FPS"),
                (1000., "1000.0 FPS"),
                (9999.9, "9999.9 FPS"),
            ] {
                screen.app.current_fps = rate;
                screen.settle();
                screen.single_line(expected);
                assert_eq!(screen.label("100%"), speed);
                assert_eq!(screen.label("Running"), state);
                assert!(screen.label(expected).x > speed.x);
            }
            screen.app.paused = true;
            screen.settle();
            screen.single_line("0.0 FPS");
            screen.single_line("Paused");
            assert_eq!(screen.label("100%"), speed);
            screen.app.paused = false;
            screen.app.ui_config.preferences.fast_forward_unlimited = true;
            screen.pass(vec![fast_forward_key(true)]);
            screen.app.current_fps = 9999.9;
            screen.settle();
            screen.single_line("Max");
            screen.single_line("Fast");
            screen.single_line("9999.9 FPS");
            screen.pass(vec![fast_forward_key(false)]);
        }
    };
    Desktop::each_native_font(check);
    check(Desktop::on_platform(egui::os::OperatingSystem::Mac));
}

#[test]
fn compact_status_bar_fits_the_title_at_both_system_type_sizes() {
    use egui::os::OperatingSystem::{Mac, Windows};
    for os in [Mac, Windows] {
        let mut s = Desktop::on_platform(os);
        s.settle();
        s.single_line("Cloudrise");
        s.single_line("Running");
        s.single_line("100%");
        s.app.current_fps = 9999.9;
        s.settle();
        s.single_line("Cloudrise");
        s.single_line("9999.9 FPS");
    }
}

#[test]
fn playback_uses_the_full_status_column_for_hover_and_clicks() {
    use egui::os::OperatingSystem::{Mac, Windows};
    for os in [Mac, Windows] {
        let mut s = Desktop::on_platform(os);
        s.size.x = 480.;
        s.settle();
        let state = s.label("Running");
        let name = s.label("Cloudrise.gb");
        let right = s
            .output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::LineSegment { points: [a, b], .. } = shape.shape
                    && a.x == b.x
                    && a.x > state.x
                    && a.x < name.x
                    && a.y < state.y
                    && state.y < b.y
                {
                    Some(a.x)
                } else {
                    None
                }
            })
            .reduce(f32::min)
            .unwrap();
        let edge = egui::pos2(right - 2., state.y);
        for (fast, label) in [(false, "Running"), (true, "Fast")] {
            s.pass(vec![fast_forward_key(fast)]);
            s.settle();
            s.pass(vec![Event::PointerMoved(edge)]);
            let hit = s.button_rect(label);
            assert!(
                hit.left() <= 1. && (hit.right() - right).abs() <= 1.,
                "{label} {hit:?}"
            );
            s.click_at(edge);
            assert!(s.app.paused);
            s.click_at(edge);
            assert!(!s.app.paused);
            assert_eq!(s.label("Cloudrise.gb"), name);
        }
    }
}

#[test]
fn mobile_status_opens_the_peripheral_settings() {
    let mut s = Desktop::new();
    s.size.x = 480.;
    s.app.serial_peripheral = SerialPeripheral::MobileAdapter;
    s.settle();
    s.click("Mobile");
    assert!(s.app.show_options);
    assert_eq!(s.app.options_tab, OptionsTab::Peripherals);
    assert!(s.app.mobile_adapter.is_none());
}

#[test]
fn status_text_does_not_select_and_mute_is_next_to_playback() {
    let mut s = Desktop::new();
    s.size.x = 480.;
    s.settle();
    let name = s.label("Cloudrise.gb");
    let rate = s.label("100%");
    let state = s.label("Running");
    let mouse = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    s.pass(vec![Event::PointerMoved(name), mouse(name, true)]);
    s.pass(vec![Event::PointerMoved(rate)]);
    s.pass(vec![mouse(rate, false)]);
    s.pass(vec![Event::Copy]);
    assert!(
        !s.output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_)))
    );
    let sound = s.app.audio_controls.enabled();
    let separators = |s: &Desktop| {
        s.output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::LineSegment { points: [a, b], .. } = shape.shape
                    && a.x == b.x
                    && a.x > state.x
                    && a.x < name.x
                    && a.y < state.y
                    && state.y < b.y
                {
                    return Some(a.x);
                }
                None
            })
            .collect::<Vec<_>>()
    };
    let lines = separators(&s);
    assert_eq!(lines.len(), 2);
    let mute = egui::pos2((lines[0] + lines[1]) / 2., state.y);
    s.click_at(mute);
    assert_eq!(s.app.audio_controls.enabled(), !sound);
    assert_eq!(s.label("Cloudrise.gb"), name);
    s.click_at(mute);
    assert_eq!(s.app.audio_controls.enabled(), sound);
    assert_eq!(s.label("100%"), rate);
    s.app.paused = true;
    s.settle();
    assert_eq!(separators(&s), lines);
}

#[test]
fn capture_feedback_fits_the_status_bar_without_obscuring_the_picture() {
    let mut s = Desktop::new();
    let pictures = s
        ._profile
        .path()
        .join("Folder with spaces")
        .join("pictures");
    s.app.ui_config.screenshot_directory = Some(pictures.clone());
    // A preceding battery export must not intercept clicks on a fresh capture.
    s.app.battery.exported = Some(desktop::paths::SavedFile::new(
        pictures.join("previous.sav"),
    ));
    for (width, feedback, paused) in [
        (320., "Saved", false),
        (480., "Screenshot saved", false),
        (480., "Screenshot saved", true),
    ] {
        s.size.x = width;
        s.app.paused = paused;
        s.settle();
        s.key(egui::Key::F12);
        s.single_line(feedback);
        s.single_line(if paused { "Paused" } else { "Running" });
        s.single_line("100%");
        let label = s.label(feedback);
        let game = s.image_rect(|r| r.size() == vec2(320.0, 288.0));
        assert!(label.y > game.bottom());
        let path = s.app.last_screenshot.as_ref().unwrap().path.clone();
        assert!(path.is_file(), "{path:?}");
        assert_eq!(
            path.parent().unwrap().canonicalize().unwrap(),
            pictures.canonicalize().unwrap()
        );
        s.click_at(label);
        assert!(s.output.platform_output.commands.iter().any(|command| matches!(
            command, egui::OutputCommand::CopyText(text) if *text == path.display().to_string()
        )));
    }

    s.app.set_picture_only(&s.ctx, true);
    s.size = vec2(160.0, 144.0);
    s.key(egui::Key::F12);
    assert!(s.app.picture_only);
    assert_eq!(pictures.read_dir().unwrap().count(), 4);
    assert!(
        !s.output
            .shapes
            .iter()
            .any(|s| matches!(s.shape, egui::Shape::Text(_)))
    );
    s.image_rect(|r| r.size() == vec2(160.0, 144.0));
    s.app.set_picture_only(&s.ctx, false);
    s.view = View::Settings;
    s.size = vec2(700.0, 520.0);
    s.app.options_tab = OptionsTab::Capture;
    s.settle();
    s.single_line("Screenshot folder");
    s.single_line("Last screenshot");
    s.click("Capture PNG");
    assert_eq!(pictures.read_dir().unwrap().count(), 5);
    s.app.ui_config.screenshot_directory =
        Some(s.app.last_screenshot.as_ref().unwrap().path.clone());
    s.settle();
    s.click("Capture PNG");
    assert!(matches!(s.app.problem, Some(Problem::Screenshot(_))));
    assert!(s.app.last_screenshot.is_none());
}

#[test]
fn sampling_screen_effect_and_cgb_colors_are_independent_and_reset_together() {
    use vibe_emu_frontend::palette::CgbColors;
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(670.0, 480.0);
    s.app.show_options = true;
    s.app.options_tab = OptionsTab::Video;
    s.settle();
    assert!(!s.has_label("Preset:"));
    s.click("None");
    s.click("LCD grid");
    s.click("Nearest neighbor");
    s.click("Vertical blur");
    s.click("Unfiltered");
    s.click("DMG palette");
    let saved = ui_config::load_from_file(&s.app.ui_config_path);
    assert_eq!(saved.video_filter.horizontal, AxisFilter::Nearest);
    assert_eq!(saved.video_filter.vertical, AxisFilter::Linear);
    assert_eq!(saved.video_filter.effect, DisplayEffect::LcdGrid);
    assert_eq!(saved.cgb_colors, CgbColors::DmgPalette);
    s.click("DMG palette");
    s.click("Game Boy Color LCD");
    assert_eq!(s.app.ui_config.cgb_colors, CgbColors::Lcd);
    s.click("Restore defaults");
    assert_eq!(s.app.ui_config.cgb_colors, CgbColors::Unfiltered);
    assert_eq!(s.app.ui_config.video_filter, VideoFilterConfig::default());
}

#[test]
fn png_capture_uses_the_visible_sgb_crop_before_screen_effects() {
    let mut s = Desktop::new();
    let pictures = s._profile.path().join("pictures");
    s.app.ui_config.screenshot_directory = Some(pictures);
    s.app.ui_config.video_filter.effect = DisplayEffect::Scanlines;
    let mut frame: Vec<_> = (0_u32..224)
        .flat_map(|y| (0..256).map(move |x| (x << 16) | (y << 8) | 0xa5))
        .collect();
    s.app.screen.swap(&mut frame);
    for (border, width, height, x0, y0) in [(true, 256, 224, 0, 0), (false, 160, 144, 48, 40)] {
        s.app.ui_config.show_sgb_border = border;
        s.key(egui::Key::F12);
        let path = &s.app.last_screenshot.as_ref().unwrap().path;
        let png = png::Decoder::new(std::io::Cursor::new(std::fs::read(path).unwrap()));
        let mut reader = png.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(
            (info.width, info.height, info.color_type),
            (width, height, png::ColorType::Rgb)
        );
        for (i, &pixel) in pixels.as_chunks::<3>().0.iter().enumerate() {
            let (x, y) = (i as u32 % width + x0, i as u32 / width + y0);
            assert_eq!(pixel, [x as u8, y as u8, 0xa5]);
        }
    }
}

#[test]
fn embedded_inspectors_dispatch_a_bound_command_only_once() {
    let mut s = Desktop::new();
    s.app.show_debugger = true;
    // Legacy profiles can bind more than one action to the same key.
    let pictures = s._profile.path().join("pictures");
    s.app.ui_config.screenshot_directory = Some(pictures.clone());
    s.app
        .keybinds
        .assign(RebindTarget::Screenshot, Some(egui::Key::P));
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Manual);
    s.settle();
    s.key(egui::Key::P);
    assert!(!s.app.paused);
    assert_eq!(pictures.read_dir().unwrap().count(), 1);
    s.key(egui::Key::P);
    assert!(s.app.paused);
}

#[test]
fn controls_swap_unbind_and_cancel_without_stealing_shortcuts() {
    use egui::Key;
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(700.0, 520.0);
    s.app.show_options = true;
    s.app.options_tab = OptionsTab::Controls;
    s.settle();
    s.click("S");
    s.key(Key::F5);
    s.label("F5 is an application shortcut. Choose another key.");
    s.key(Key::Escape);
    assert!(s.app.rebinding.is_none());
    assert!(s.app.states.pending.is_none());
    assert_eq!(s.app.keybinds, KeyBindings::default());
    s.click("S");
    s.key(Key::A);
    s.label("Swap keys");
    assert_eq!(s.app.keybinds, KeyBindings::default());
    s.click("Swap keys");
    let a = RebindTarget::Joypad(0x10);
    let b = RebindTarget::Joypad(0x20);
    assert_eq!(s.app.keybinds.key(a), Some(Key::S));
    assert_eq!(s.app.keybinds.key(b), Some(Key::A));
    s.click("S");
    s.click("Unbind");
    assert_eq!(s.app.keybinds.key(a), None);
    s.click("F12");
    s.key(Key::Semicolon);
    let restored = KeyBindings::load_from_file(&s.app.keybinds_path);
    assert_eq!(restored, s.app.keybinds);
    assert_eq!(restored.key(RebindTarget::Screenshot), Some(Key::Semicolon));
    s.click("Restore defaults");
    assert_eq!(
        KeyBindings::load_from_file(&s.app.keybinds_path),
        KeyBindings::default()
    );
    s.click("Unbound");
    s.click("Use Escape to quit");
    assert!(s.app.keybinds.escape_quits());
    s.click("Escape");
    s.click("Unbind");
    assert!(!s.app.keybinds.escape_quits());
}

#[test]
fn delayed_presentation_gets_the_latest_frame_and_counts_all_of_them() {
    let mut s = Desktop::new();
    let mut pixels = vec![0; 160 * 144];
    // Simulate an occluded player or a window drag. With one pending
    // picture the worker should alternate between two reusable buffers.
    let mut buffers = std::collections::HashSet::new();
    for n in 1..=600 {
        pixels.resize(160 * 144, 0);
        buffers.insert(pixels.as_ptr());
        pixels.fill(n);
        s.app.frames.publish(&mut pixels, true, 0);
    }
    assert_eq!(buffers.len(), 2);
    let start = Instant::now();
    s.app.reset_frame_rate(start);
    s.app.poll_frames();
    assert!(s.app.picture().pixels().all(|pixel| pixel == 600));
    s.app.poll_frames();
    s.app.update_frame_rate(start + Duration::from_secs(1));
    assert_eq!(s.app.current_fps, 600.);

    pixels.resize(160 * 144, 0);
    pixels.fill(601);
    s.app.frames.publish(&mut pixels, false, 0);
    s.app.frames.stop(DebuggerPauseReason::Frame);
    s.app.frames.discard();
    s.app.poll_frames();
    assert!(!s.app.paused);
    assert!(s.app.picture().pixels().all(|pixel| pixel == 600));
}

#[test]
fn audio_settings_can_mute_fast_forward_without_muting_normal_play() {
    let mut s = Desktop::new();
    s.view = View::Settings;
    s.size = vec2(320.0, 360.0);
    s.app.show_options = true;
    s.app.options_tab = OptionsTab::Audio;
    s.app.ui_config.preferences.fast_forward_percent = 400;
    s.settle();
    let saved = |s: &Desktop| ui_config::load_from_file(&s.app.ui_config_path).preferences;
    assert!(!s.has_label("No audio output available."));
    for label in ["System default", "Stereo", "Keep pitch"] {
        s.single_line(label);
        assert!(s.button_rect(label).right() <= s.size.x - 12., "{label}");
    }
    assert_eq!(
        s.app.ui_config.preferences.fast_forward_audio,
        FastForwardAudio::KeepPitch
    );
    s.click("Keep pitch");
    s.click("Speed up audio");
    assert_eq!(saved(&s).fast_forward_audio, FastForwardAudio::SpeedUp);
    s.click("Speed up audio");
    s.click("Mute");
    assert_eq!(saved(&s).fast_forward_audio, FastForwardAudio::Mute);
    assert!(s.app.audio_controls.enabled());
    assert!(!s.app.speed_muted());
    s.click("Restore defaults");
    let preferences = saved(&s);
    assert_eq!(preferences.fast_forward_audio, FastForwardAudio::KeepPitch);
    assert_eq!(preferences.fast_forward_percent, 400);
}

pub(super) fn fast_forward_key(pressed: bool) -> Event {
    Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn the_fast_forward_limit_only_applies_while_held() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.fast_forward_percent = 1000;
    let speed = |s: &Desktop| {
        s.commands
            .try_iter()
            .filter_map(|cmd| match cmd {
                EmuCommand::SetSpeed(speed) => Some(speed),
                _ => None,
            })
            .last()
            .unwrap()
    };
    s.pass(vec![fast_forward_key(true)]);
    let target = speed(&s);
    assert_eq!(target, Speed::Percent(1000));
    s.single_line("1000%");
    assert!(!s.app.speed_muted());
    s.app.ui_config.preferences.fast_forward_audio = FastForwardAudio::Mute;
    assert!(s.app.speed_muted());
    s.pass(vec![fast_forward_key(false)]);
    assert_eq!(speed(&s), Speed::Percent(100));
    s.app.ui_config.preferences.fast_forward_unlimited = true;
    s.pass(vec![fast_forward_key(true)]);
    assert_eq!(speed(&s), Speed::Unlimited);
    s.single_line("Max");
    assert!(s.app.speed_muted());
    s.pass(vec![fast_forward_key(false)]);
    assert!(!s.app.speed_muted());
    let normal = speed(&s);
    assert_eq!(normal, Speed::Percent(100));
    assert_eq!(s.app.ui_config.preferences.fast_forward_percent, 1000);
    assert!(!s.app.fast_forward);
}

#[test]
fn a_debug_stop_resumes_from_the_docked_picture_but_not_the_game_menu() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.workspace = Workspace::Develop;
    s.size = desktop::DEVELOP;
    s.stop(DebuggerPauseReason::Frame);
    s.settle();
    let pos = s
        .image_rect(|rect| rect.width() >= 160. && rect.height() >= 144.)
        .center();
    s.click_button(pos, egui::PointerButton::Secondary);
    assert!(s.app.paused);
    s.key(egui::Key::Escape);
    s.click_at(pos);
    assert!(!s.app.paused);
    s.key(egui::Key::P);
    s.click_at(pos);
    assert!(s.app.paused);
}

#[test]
fn frame_rate_starts_at_the_measured_rate_and_excludes_pauses() {
    let mut screen = Desktop::new();
    let app = &mut screen.app;
    app.current_fps = 0.0;
    let start = app.last_fps_update;
    for (seconds, frames, paused, expected) in [
        (1, 60, false, 60.0),
        (200, 1, true, 0.0),
        (201, 30, false, 30.0),
    ] {
        app.frame_count_since_update = frames;
        app.paused = paused;
        app.update_frame_rate(start + Duration::from_secs(seconds));
        assert_eq!(app.current_fps, expected);
        assert_eq!(app.frame_count_since_update, 0);
    }
}

#[test]
fn picture_only_is_temporary_and_can_always_be_left_with_the_keyboard() {
    use egui::{Key, Modifiers};
    let mut screen = Desktop::new();
    screen.app.ui_config.preferences.show_status = false;
    screen.settle();
    let mut command = Modifiers::COMMAND;
    if cfg!(target_os = "macos") {
        command.mac_cmd = true;
    } else {
        command.ctrl = true;
    }
    for exit in [Key::Escape, Key::Num1, Key::Num3, Key::Num2] {
        screen.shortcut(command, Key::Num3);
        assert!(screen.app.picture_only && !screen.app.chrome().menu);
        assert_eq!(screen.app.chrome().min_size(), vec2(160.0, 144.0));
        screen.size = screen.app.chrome().play_size((160, 144), 2);
        screen.settle();
        screen.shortcut(
            if exit == Key::Escape {
                Modifiers::NONE
            } else {
                command
            },
            exit,
        );
        assert!(!screen.app.picture_only && !screen.app.show_game_menu);
        assert!(!screen.app.chrome().status);
        assert_eq!(screen.app.chrome().min_size(), vec2(320.0, 168.0));
    }
    assert_eq!(
        screen.app.ui_config.preferences.workspace,
        Workspace::Develop
    );
    assert!(!screen.app.action_enabled(Action::PictureOnly));
}

#[test]
fn moving_between_inspectors_keeps_auto_pause_separate_from_manual_stops() {
    let mut s = Desktop::new();
    s.app.ui_config.preferences.pause_on_focus_loss = true;
    let focus = |s: &mut Desktop, root: bool, tool: bool| {
        let mut input = egui::RawInput {
            focused: root,
            ..Default::default()
        };
        input
            .viewports
            .entry(develop::panel_viewport(Panel::Profiler))
            .or_default()
            .focused = Some(tool);
        s.output
            .append(s.ctx.run_ui(input, |ui| s.app.update_focus_pause(ui.ctx())));
    };
    focus(&mut s, false, true);
    assert!(!s.app.focus_paused);
    focus(&mut s, false, false);
    assert!(s.app.focus_paused && !s.app.paused);
    focus(&mut s, false, false);
    s.stop(DebuggerPauseReason::Manual);
    focus(&mut s, true, false);
    assert!(s.app.paused && !s.app.focus_paused);
    let changes = s
        .commands
        .try_iter()
        .filter_map(|cmd| match cmd {
            EmuCommand::Suspend(suspend) => Some(suspend),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(changes, [true, false]);
}

#[test]
fn occupied_slots_keep_both_actions_visible_in_a_narrow_window() {
    let mut screen = Desktop::new();
    screen.slots();
    screen.size = vec2(340., 510.);
    screen.settle();
    for name in ["Quick", "Overwrite", "Load"] {
        screen.single_line(name);
        assert!(screen.label(name).x < screen.size.x - 16.);
    }
}

#[test]
fn import_requires_confirmation_and_restarts_before_resuming() {
    let mut screen = Desktop::new();
    let dir = screen.app.ui_config_path.parent().unwrap().to_owned();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("game.gb");
    let mut rom = vec![0; 32768];
    rom[0x147] = 0x1b;
    rom[0x149] = 2;
    std::fs::write(&path, rom).unwrap();
    let (cart, session) = battery::Session::load(&path).unwrap();
    screen.app.gb.lock().unwrap().load_cart(cart);
    screen.app.current_rom_path = Some(path.clone());
    screen.app.battery = battery::Panel::new(session);
    let patch = dir.join("patched.sav");
    std::fs::write(&patch, vec![42; 8192]).unwrap();
    for confirm in [false, true] {
        screen.app.problem = Some(Problem::ConfirmImport {
            path: patch.clone(),
            restore: false,
        });
        screen.settle();
        screen.single_line("Import in-game save?");
        screen.click(if confirm {
            "Import and restart"
        } else {
            "Cancel"
        });
        assert!(screen.app.problem.is_none());
        if !confirm {
            assert!(screen.app.loading.is_none());
            assert!(!path.with_extension("sav").exists());
        }
    }
    screen.flush_rom();
    assert_eq!(
        std::fs::read(path.with_extension("sav")).unwrap(),
        vec![42; 8192]
    );
    let mut commands = screen.commands.try_iter();
    assert!(commands.any(|cmd| matches!(cmd, EmuCommand::Reset { .. })));
    assert!(commands.any(|cmd| matches!(cmd, EmuCommand::Run(..))));
    assert!(screen.app.battery.can_restore());
    screen.app.battery_command(battery::Action::Restore);
    screen.settle();
    screen.single_line("Restore previous save?");
    screen.click("Restore and restart");
    screen.flush_rom();
    assert_ne!(
        std::fs::read(path.with_extension("sav")).unwrap(),
        vec![42; 8192]
    );
}

fn blocked_save() -> (Desktop, PathBuf) {
    let mut screen = Desktop::new();
    let dir = screen.app.ui_config_path.parent().unwrap().to_owned();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("battery.gb");
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 3;
    rom[0x149] = 2;
    std::fs::write(&path, rom).unwrap();
    let (cart, battery) = battery::Session::load(&path).unwrap();
    screen.app.battery = battery::Panel::new(battery);
    screen.app.gb.lock().unwrap().load_cart(cart);
    screen
        .app
        .gb
        .lock()
        .unwrap()
        .import_sav(
            &vec![0x42; 8192],
            vibe_emu_core::cartridge::BatteryClock::Emulated,
        )
        .unwrap();
    screen.app.current_rom_path = Some(path.clone());
    // A directory at the save file destination gives a real, repeatable
    // replacement error on Windows, macOS and Linux, even as root.
    let save = path.with_extension("sav");
    std::fs::create_dir(&save).unwrap();
    (screen, save)
}

pub(super) fn save_failure_dialog(
    mut screen: Desktop,
    mut capture: impl FnMut(&mut Desktop, &str),
) {
    screen.stop(DebuggerPauseReason::Manual);
    let detail = concat!(
        "The disk is full.\n",
        r"\\wsl$\Ubuntu\home\player\Documents\Games\Game Boy Color\",
        r"Cloudrise Air Mail\Cloudrise.sav"
    )
    .to_owned();
    screen.app.battery.failure = Some(detail.clone());
    screen.app.problem = Some(Problem::Battery {
        detail,
        change: rom::Change::Quit,
    });
    for (size, name) in [
        (vec2(320., 192.), "save-error-compact"),
        (vec2(480., 480.), "save-error"),
    ] {
        screen.size = size;
        screen.settle();
        for action in ["Retry", "Cancel", "Save As…", "Quit without saving"] {
            screen.single_line(action);
            assert!(
                screen
                    .ctx
                    .content_rect()
                    .contains_rect(screen.button_rect(action)),
                "{action} at {size:?}"
            );
        }
        screen.assert_dialog_order("Retry");
        assert!(
            screen.button_rect("Quit without saving").right() + 12.0
                <= screen.button_rect("Save As…").left()
        );
        capture(&mut screen, name);
    }
    screen.click("Quit without saving");
    assert!(screen.app.quit == rom::Quit::Ready);
}

#[test]
fn a_save_failure_has_reachable_recovery_actions_in_small_windows() {
    for screen in Desktop::platforms() {
        save_failure_dialog(screen, |_, _| {});
    }
    Desktop::each_native_font(|screen| save_failure_dialog(screen, |_, _| {}));
}

#[test]
fn a_failed_battery_write_preserves_the_game_during_reload_close_and_exit() {
    let (mut screen, save) = blocked_save();
    let path = save.with_extension("gb");
    for (change, exit) in [
        (rom::Change::Open(path.clone()), false),
        (rom::Change::Close, false),
        (rom::Change::Quit, true),
    ] {
        screen.app.begin_rom_change(change);
        screen.flush_rom();
        assert_eq!(screen.app.current_rom_path.as_ref(), Some(&path));
        assert!(screen.app.loading.is_none());
        assert!(screen.app.paused);
        assert!(
            matches!(&screen.app.problem, Some(Problem::Battery {change,..})
            if matches!(change, rom::Change::Quit) == exit)
        );
        assert!(screen.app.quit == rom::Quit::Idle);
        screen.settle();
        screen.label("Could not write the in-game save");
        let detail = screen.app.problem.as_ref().unwrap().detail();
        assert_eq!(detail.lines().last(), Some(save.to_string_lossy().as_ref()));
        assert!(detail.lines().count() >= 2);
        screen.single_line("Save As…");
        screen.single_line("Retry");
        screen.single_line(if exit {
            "Quit without saving"
        } else {
            "Close without saving"
        });
        screen.click("Cancel");
        assert!(screen.app.problem.is_none());
    }
    screen.app.begin_rom_change(rom::Change::Close);
    screen.flush_rom();
    screen.settle();
    std::fs::remove_dir(&save).unwrap();
    screen.click("Retry");
    screen.flush_rom();
    assert_eq!(std::fs::read(save).unwrap(), vec![0x42; 8192]);
    assert!(screen.app.current_rom_path.is_none());
}

#[test]
fn failed_or_canceled_save_as_keeps_the_game_and_quit_request() {
    let (mut screen, save) = blocked_save();
    screen.app.begin_rom_change(rom::Change::Quit);
    screen.flush_rom();
    let alternate = save.with_file_name("backup.sav");
    for choice in [None, Some(save)] {
        let result = screen.app.export_to(choice);
        screen.app.finish_alternate_save(&screen.ctx, result);
        screen.settle();
        screen.single_line("Quit without saving");
        screen.single_line("Save As…");
        assert!(screen.app.paused);
        assert!(screen.app.current_rom_path.is_some());
        assert!(screen.app.quit == rom::Quit::Idle);
    }
    let result = screen.app.export_to(Some(alternate.clone()));
    screen.app.finish_alternate_save(&screen.ctx, result);
    assert_eq!(std::fs::read(alternate).unwrap(), vec![0x42; 8192]);
    assert!(screen.app.problem.is_none());
    assert!(screen.app.quit == rom::Quit::Ready);
}
