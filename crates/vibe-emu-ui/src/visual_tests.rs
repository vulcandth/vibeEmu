//! Exercise the real player, docking layout and recording controls using
//! Cloudrise. Ordinary tests need no window, GPU, sound card or settings.
//! The opt-in renderer uses the same frames and defaults to target/ui-screenshots/.
use super::*;
use develop_layout::Panel;
use eframe::App;
use egui::{Event, Pos2, Rect, Vec2, vec2};
use vibe_emu_frontend::Theme;

mod airmail;
mod baseline;
mod cheat_editor;
mod commands;
mod inspections;
mod menus;
mod recording;
mod render;
mod session;
mod tour;
use tour::tour;

fn viewport_pass(
    ctx: &egui::Context,
    input: egui::RawInput,
    draw: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, draw);
    output.textures_delta.clear();
    output
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cloudrise(mode: EmulationMode) -> (Box<GameBoy>, LoadConfig) {
    let config = LoadConfig {
        dmg_revision: 2,
        cgb_revision: 5,
        emulation_mode: mode,
        dmg_neutral: false,
        boot: BootOverrides::default(),
        boot_fallback: BootFallback::Skip,
        bootrom_paths: Default::default(),
    };
    let bytes = include_bytes!("../../../examples/cloudrise/Cloudrise.gb");
    let mut gb = create_machine(Some(Cartridge::from_bytes(bytes.to_vec())), &config).unwrap();
    warm_up_player(&mut gb);
    // B enters free flight. Keep the debugger's water and timing examples
    // independent of the Air Mail title card and its window interrupt.
    gb.set_buttons(
        Player::One,
        Buttons::default().with(vibe_emu_core::gameboy::Button::B, true),
    );
    run_headless_frame(&mut gb).unwrap();
    gb.set_buttons(Player::One, Buttons::default());
    for _ in 0..2 {
        run_headless_frame(&mut gb).unwrap();
    }
    (gb, config)
}

fn warm_up_player(gb: &mut GameBoy) {
    for _ in 0..158 {
        run_headless_frame(gb).unwrap();
    }
}

#[derive(Clone, Copy)]
enum View {
    Desktop,
    Tool(Panel),
    Debugger,
    Settings,
    States,
    Cheats,
    Prints,
    Achievements,
    Updates,
    Troubleshooting,
    About,
    Reader,
}

struct Desktop {
    ctx: egui::Context,
    app: VibeEmuApp,
    commands: mpsc::Receiver<EmuCommand>,
    size: Vec2,
    view: View,
    output: egui::FullOutput,
    // Drop the directory only after the app and its worker handles.
    _profile: tempfile::TempDir,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // Also release unrendered frames when an interaction assertion fails.
        self.output.textures_delta.clear();
    }
}

impl Desktop {
    fn new() -> Self {
        Self::with_model(EmulationMode::ForceCgb)
    }

    fn on_platform(os: egui::os::OperatingSystem) -> Self {
        let screen = Self::new();
        screen.ctx.set_os(os);
        screen
            .ctx
            .all_styles_mut(|s| desktop::platform_typography(s, os));
        screen
    }

    fn platforms() -> impl Iterator<Item = Self> {
        use egui::os::OperatingSystem::{Mac, Nix, Windows};
        [Mac, Nix, Windows].into_iter().map(Self::on_platform)
    }

    fn assert_dialog_order(&self, primary: &str) {
        use egui::os::OperatingSystem::{Mac, Nix};
        let action = self.label(primary);
        let cancel = self.label_in_row("Cancel", Some(action.y));
        assert_eq!(
            action.x > cancel.x,
            matches!(self.ctx.os(), Mac | Nix),
            "{primary} and Cancel on {:?}",
            self.ctx.os()
        );
    }

    fn each_native_font(mut test: impl FnMut(Self)) {
        for fonts in desktop::system_fonts() {
            let s = Self::new();
            s.ctx.set_fonts(fonts);
            test(s);
        }
    }

    fn with_model(mode: EmulationMode) -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let (tx, commands) = mpsc::channel();
        let (gb, config) = cloudrise(mode);
        let root = workspace();
        let profile = test_profile();
        let mut app = VibeEmuApp::new(
            &cc,
            Arc::new(Mutex::new(gb)),
            tx,
            display::Frames::default(),
            Some(root.join("examples/cloudrise/Cloudrise.gb")),
            KeyBindings::default(),
            profile.path().join("keybinds.toml"),
            config,
            profile.path().join("ui.toml"),
            UiConfig::default(),
            profile.path().join("mobile.config"),
            Default::default(),
        );
        app.gallery = print_gallery::Gallery::new(profile.path().join("prints"));
        app.ui_config.boot_fallback = BootFallback::Skip;
        app.develop_layout.reset();
        // Keep glyph metrics independent of what is installed on the runner.
        ctx.set_fonts(egui::FontDefinitions::default());
        app.ui_config.preferences.theme = Theme::Dark;
        app.ui_config.preferences.workspace = Workspace::Play;
        app.ui_config.preferences.show_status = true;
        app.current_fps = app.console.fps;
        app.apply_appearance(&ctx);
        let size = app.chrome().play_size(app.frame_dimensions(), 2);
        Self {
            ctx,
            app,
            commands,
            view: View::Desktop,
            size,
            output: Default::default(),
            _profile: profile,
        }
    }

    fn spawn_worker(&mut self) -> thread::JoinHandle<()> {
        let channels = EmuThreadChannels {
            rx: std::mem::replace(&mut self.commands, mpsc::channel().1),
            frames: self.app.frames.clone(),
        };
        let machine = Arc::clone(&self.app.gb);
        let paused = self.app.paused;
        let clock = self.app.link_clock.clone();
        thread::spawn(move || {
            run_emulator_thread(machine, Speed::Percent(100), paused, channels, clock);
        })
    }

    fn pass(&mut self, events: Vec<Event>) {
        let app = &mut self.app;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        if matches!(self.view, View::Debugger) {
            input.viewport_id = *VIEWPORT_DEBUGGER;
            input
                .viewports
                .entry(input.viewport_id)
                .or_default()
                .focused = Some(true);
        }
        let output = self.ctx.run_ui(input, |ui| match self.view {
            View::Desktop => {
                app.handle_input(ui.ctx());
                app.ui(ui, &mut eframe::Frame::_new_kittest());
            }
            View::Tool(panel) => desktop::window::panel(ui, panel.window_inset(), |ui| {
                app.draw_detached_tool(ui, panel)
            }),
            View::Debugger => desktop::window::panel(ui, 6, |ui| app.draw_debugger_content(ui)),
            View::Settings => {
                desktop::window::panel(ui, 12, |ui| app.draw_options_content(ui, &self.ctx));
            }
            View::States => {
                desktop::window::panel(ui, 12, |ui| {
                    app.states.contents(ui, true, false);
                });
            }
            View::Cheats => desktop::window::panel(ui, 12, |ui| {
                app.draw_cheat_content(ui);
            }),
            View::Prints => desktop::window::panel(ui, 12, |ui| {
                app.gallery.contents(ui);
            }),
            View::Achievements => desktop::window::panel(ui, 12, |ui| {
                app.achievements.contents(ui, &app.emu_tx);
            }),
            View::Updates => desktop::window::panel(ui, 12, |ui| {
                app.updates.contents(ui);
            }),
            View::Troubleshooting => {
                desktop::window::panel(ui, 12, |ui| app.draw_support_content(ui))
            }
            View::About => desktop::window::panel(ui, 12, |ui| app.draw_about_content(ui)),
            View::Reader => desktop::window::panel(ui, 12, |ui| {
                app.reader.as_mut().unwrap().contents(ui);
            }),
        });
        self.output.append(output);
    }

    fn settle(&mut self) {
        // Let auto-sized grids, docking and scroll targets resolve before painting.
        self.pass(vec![Event::PointerGone]);
        self.pass(vec![]);
        self.pass(vec![]);
    }

    #[track_caller]
    fn image_rect(&self, expected: impl Fn(Rect) -> bool) -> Rect {
        // A plain egui::Image is a painted rectangle. Plots and
        // atlas views may emit a textured mesh instead.
        let bounds = self
            .output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.brush.is_some() => Some(rect.rect),
                egui::Shape::Mesh(image) => Some(image.calc_bounds()),
                _ => None,
            });
        if let Some(found) = bounds.clone().find(|&r| expected(r)) {
            return found;
        }
        panic!(
            "No matching texture at {:?} on {:?}, saw {:?}",
            self.size,
            self.ctx.os(),
            bounds.collect::<Vec<_>>()
        )
    }

    fn has_label(&self, name: &str) -> bool {
        self.output.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == name),
        )
    }

    fn label(&self, name: &str) -> Pos2 {
        self.label_in_row(name, None)
    }

    fn label_in_row(&self, name: &str, y: Option<f32>) -> Pos2 {
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
        let mut other_row = None;
        self.output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text() == name
                {
                    let rect = text.visual_bounding_rect();
                    if y.is_some_and(|row| (rect.center().y - row).abs() > 3.0) {
                        other_row = Some(rect);
                        return None;
                    }
                    let clip = shape.clip_rect.intersect(screen);
                    assert!(
                        clip.expand(1.0).contains_rect(rect),
                        "{name} clipped: {rect:?} in {clip:?}"
                    );
                    return Some(rect.center());
                }
                None
            })
            .unwrap_or_else(|| {
                panic!(
                    "Missing control {name:?} at {:?} on {:?} (expected row {y:?}, found {other_row:?})",
                    self.size, self.ctx.os()
                )
            })
    }

    fn key(&mut self, key: egui::Key) {
        self.shortcut(egui::Modifiers::NONE, key);
    }

    fn toggle_pause(&mut self) {
        let binding = shortcuts::defaults(self.ctx.os() == egui::os::OperatingSystem::Mac)
            .iter()
            .find(|(action, _)| *action == Action::TogglePause)
            .unwrap()
            .1;
        self.shortcut(binding.modifiers, binding.logical_key);
    }

    fn shortcut(&mut self, modifiers: egui::Modifiers, key: egui::Key) {
        for pressed in [true, false] {
            self.pass(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.settle();
    }

    fn button_rect(&self, label: &str) -> Rect {
        let center = self.label(label);
        self.output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Rect(rect) = &shape.shape
                    && rect.rect.contains(center)
                    && rect.rect.height() >= 18.0
                {
                    Some(rect.rect)
                } else {
                    None
                }
            })
            .min_by(|r, s| r.area().total_cmp(&s.area()))
            .unwrap_or_else(|| panic!("Missing button {label}"))
    }

    fn menu_frame(&self, name: &str) -> Rect {
        fn find(shape: &egui::Shape, center: Pos2) -> Option<Rect> {
            match shape {
                egui::Shape::Vec(items) => items.iter().find_map(|s| find(s, center)),
                egui::Shape::Rect(r)
                    if r.rect.contains(center)
                        && r.rect.height() > desktop::BAR
                        && r.stroke.width > 0.0
                        && r.fill != egui::Color32::TRANSPARENT =>
                {
                    Some(r.rect)
                }
                _ => None,
            }
        }
        let center = self.label(name);
        self.output
            .shapes
            .iter()
            .filter_map(|s| find(&s.shape, center))
            .min_by(|r, s| r.area().total_cmp(&s.area()))
            .unwrap_or_else(|| panic!("Missing menu containing {name}"))
    }

    fn check_cascade(&self, parent: &str, child: &str) {
        let (a, b) = (self.menu_frame(parent), self.menu_frame(child));
        assert!(
            b.left() > a.right() || b.right() < a.left(),
            "{parent} {a:?} and {child} {b:?} overlap at {:?}",
            self.size
        );
        let bounds = Rect::from_min_size(Pos2::ZERO, self.size);
        assert!(
            bounds.contains_rect(a) && bounds.contains_rect(b),
            "popup clipped {a:?} {b:?} at {:?}",
            self.size
        );
        self.single_line(child);
    }

    #[track_caller]
    fn single_line(&self, name: &str) {
        let _ = self.label(name);
        for s in &self.output.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.text() == name
            {
                assert!(
                    !t.galley.elided,
                    "{name} shortened at {:?} to {:?} with {:?}",
                    self.size,
                    t.galley.size(),
                    t.galley.job.wrap,
                );
                assert_eq!(t.galley.rows.len(), 1, "{name} wrapped at {:?}", self.size);
            }
        }
    }

    fn click(&mut self, name: &str) {
        let pos = self.label(name);
        self.click_at(pos);
    }

    fn click_at(&mut self, pos: Pos2) {
        self.click_button(pos, egui::PointerButton::Primary);
    }

    fn click_button(&mut self, pos: Pos2, button: egui::PointerButton) {
        self.pass(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.pass(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        self.settle();
    }

    fn drag(&mut self, start: Pos2, target: Pos2, steps: usize) {
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.pass(vec![Event::PointerMoved(start)]);
        self.pass(vec![press(start, true)]);
        for n in 1..=steps {
            self.pass(vec![Event::PointerMoved(
                start + (target - start) * (n as f32 / steps as f32),
            )]);
        }
        self.pass(vec![Event::PointerMoved(target), press(target, false)]);
        self.settle();
    }

    fn stop(&mut self, reason: DebuggerPauseReason) {
        self.app.frames.stop(reason);
        self.app.poll_frames();
    }

    fn sound_samples(&mut self) {
        let mut gb = self.app.gb.lock().unwrap();
        gb.set_audio_monitor(Some([false; 4]));
        for _ in 0..8 {
            run_headless_frame(&mut gb).unwrap();
        }
        let tap = gb.inspect().audio_monitor().unwrap();
        assert_eq!(tap.samples().len(), 4096);
        for channel in 0..4 {
            let mut newest = tap.samples().rev().take(1024);
            let start = newest.next().unwrap()[channel];
            assert!(
                newest.any(|s| s[channel] != start),
                "flat channel {channel}"
            );
        }
        drop(gb);
        self.stop(DebuggerPauseReason::Manual);
        self.settle();
    }

    fn flush_rom(&mut self) {
        let mut paused = false;
        let reply = self
            .commands
            .try_iter()
            .find_map(|cmd| match cmd {
                EmuCommand::SetPaused(value) => {
                    paused = value;
                    None
                }
                EmuCommand::FlushBattery(reply) => Some(reply),
                _ => None,
            })
            .expect("saving the old cartridge was requested");
        assert!(paused, "save only after the worker is paused");
        reply.run(&self.app.gb);
        self.app.poll_rom_change(&self.ctx);
    }

    fn record(&mut self) {
        assert_eq!(self.capture(), DebuggerPauseReason::Capture);
    }

    fn capture(&mut self) -> DebuggerPauseReason {
        self.click("Record");
        let plan = self
            .commands
            .try_iter()
            .find_map(|command| match command {
                EmuCommand::Run(_, execution::RunMode::Record(plan)) => Some(plan),
                _ => None,
            })
            .expect("Record should start the worker");
        assert_eq!(plan.frames, 1);
        let mut rec = recorder::Recorder::new(plan);
        let mut run = execution::Execution::default();
        let reason = {
            let mut gb = self.app.gb.lock().unwrap();
            let before = gb.elapsed_dots();
            rec.begin_frame(&mut gb);
            let result = rec.slice(&mut gb, &mut run, 70_224);
            let complete = result.is_none();
            assert_eq!(rec.end_frame(&mut gb, complete), complete);
            match result {
                None => {
                    assert_eq!(gb.elapsed_dots() - before, 70_224);
                    DebuggerPauseReason::Capture
                }
                Some(reason) => reason,
            }
        };
        assert!(rec.finish());
        self.stop(reason);
        self.app
            .analysis
            .poll(&self.ctx, &mut self.app.debugger_state);
        self.settle();
        reason
    }

    fn send_postcards(&mut self, count: usize) -> vibe_emu_frontend::prints::Album {
        use vibe_emu_core::gameboy::Button;
        use vibe_emu_frontend::prints::Album;

        let album = Album::new(self._profile.path().join("prints"));
        // The debugger tour left active breakpoints and watchpoints.
        // Start the flight as a player with a freshly opened cartridge.
        *self.app.gb.lock().unwrap() = cloudrise(EmulationMode::ForceCgb).0;
        self.app.serial_peripheral = SerialPeripheral::Printer;
        self.app.activate_serial_peripheral();
        assert!(self.app.gallery.attached());
        assert!(!self.app.action_enabled(Action::QuickLoad));
        {
            let mut gb = self.app.gb.lock().unwrap();
            let mut advance = |button, frames| {
                gb.set_buttons(Player::One, button);
                for _ in 0..frames {
                    run_headless_frame(&mut gb).unwrap();
                }
            };
            let none = Buttons::default();
            for (dir, n) in [(Button::Left, 43), (Button::Right, 80), (Button::Left, 37)]
                .into_iter()
                .take(count)
            {
                advance(none.with(dir, true), n);
                advance(none.with(Button::A, true), 3);
                advance(none, 740);
            }
        }
        album
    }

    fn postcards(&mut self) {
        let album = self.send_postcards(3);
        self.app.disconnect_serial_peripheral();
        self.app.serial_peripheral = SerialPeripheral::None;
        assert!(self.app.action_enabled(Action::QuickLoad));
        let list = album.entries().unwrap();
        assert_eq!(list.len(), 3);
        let mut last = None;
        for (i, entry) in list.iter().enumerate() {
            let pixels = album.pixels(entry.id).unwrap();
            assert_eq!(pixels.len(), 160 * 144);
            assert!([0, 85, 170, 255].iter().all(|shade| pixels.contains(shade)));
            assert_ne!(last.as_ref(), Some(&pixels));
            last = Some(pixels);
            // Reproducible sample timestamps, even across time zones.
            let stamp = 1_797_703_200_000_000 - i as u64 * 60_000_000;
            std::fs::rename(album.path(entry.id), album.path(stamp)).unwrap();
        }
        self.app.gallery.open(&self.ctx);
        self.view = View::Prints;
        self.size = vec2(548.0, 708.0);
        self.settle();
    }

    fn slots(&mut self) {
        use vibe_emu_core::state_store::Slot;
        let (tx, rx) = mpsc::channel();
        self.app.states.pending = Some(rx);
        let rows = Slot::ALL
            .into_iter()
            .map(|slot| {
                let quick = slot == Slot::Quick;
                vibe_emu_frontend::states::SlotInfo {
                    slot,
                    description: if quick {
                        "2026-12-19 18:00 UTC  ·  CGB-E".into()
                    } else {
                        "Empty".into()
                    },
                    available: quick,
                    present: quick,
                    created_unix: 0,
                }
            })
            .collect();
        tx.send(save_states::Reply {
            previews: vec![save_states::Preview::capture(
                Slot::Quick,
                &self.app.gb.lock().unwrap(),
            )],
            message: String::new(),
            rows: Some(rows),
            restored: false,
        })
        .unwrap();
        self.app.poll_state_operation();
        self.view = View::States;
        self.size = vec2(584.0, 510.0);
        self.settle();
    }
}

#[test]
fn desktop_controls_and_recordings() {
    tour(|screen, _| screen.output.textures_delta.clear());
}

#[test]
#[ignore = "requires a wgpu adapter, writes the review gallery"]
fn screenshots() {
    let dir = std::env::var_os("VIBE_UI_SCREENSHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace().join("target/ui-screenshots"));
    let mut gallery = render::Gallery::new(dir.clone());
    tour(|screen, name| gallery.capture(screen, name));
    tour::compact(|screen, name| gallery.capture(screen, name));
    // Keep the WSL example on Windows and the cheat form on Linux, regardless
    // of the capture host. Interaction tests check each platform’s button order.
    use egui::os::OperatingSystem::{Nix, Windows};
    session::save_failure_dialog(Desktop::on_platform(Windows), |screen, name| {
        gallery.capture(screen, name)
    });
    cheat_editor::visit(Desktop::on_platform(Nix), |screen, name| {
        gallery.capture(screen, name)
    });
    for (mode, name) in [
        (EmulationMode::ForceDmg, "play-dmg"),
        (EmulationMode::ForceSgb, "play-sgb"),
        (EmulationMode::CgbInitialSgbBorder, "play-sgb-color"),
    ] {
        let mut screen = Desktop::with_model(mode);
        screen.settle();
        gallery.capture(&mut screen, name);
    }
    if std::env::var_os("VIBE_UI_COMPARE").is_some() {
        baseline::compare(&dir);
    }
}
