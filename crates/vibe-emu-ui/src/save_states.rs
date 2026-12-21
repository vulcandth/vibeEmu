use super::*;
use vibe_emu_core::state_store::{Slot, StateStore};

pub enum Request {
    List,
    Save(Slot),
    Load(Slot),
    Import(PathBuf),
    Export(PathBuf),
}
pub struct Reply {
    pub message: String,
    pub restored: bool,
    pub rows: Vec<(Slot, String, bool)>,
}
impl Reply {
    pub fn error(message: String) -> Self {
        Self {
            message,
            restored: false,
            rows: Vec::new(),
        }
    }
}
#[derive(Default)]
pub struct StateUi {
    pub open: bool,
    pub pending: Option<mpsc::Receiver<Reply>>,
    message: String,
    notify_until: Option<Instant>,
    rows: Vec<(Slot, String, bool)>,
}

pub fn execute(gb: &mut GameBoy, root: &std::path::Path, request: Request) -> Reply {
    let store = match StateStore::new(root, gb) {
        Ok(s) => s,
        Err(e) => return Reply::error(e.to_string()),
    };
    let success = match &request {
        Request::List => String::new(),
        Request::Save(slot) => format!("Saved to {}.", slot.label()),
        Request::Export(_) => "State exported.".into(),
        Request::Load(_) | Request::Import(_) => "State loaded. Use Undo load to go back.".into(),
    };
    let restores = matches!(request, Request::Load(_) | Request::Import(_));
    let result = match request {
        Request::List => Ok(()),
        Request::Save(slot) => store.save(gb, slot),
        Request::Load(slot) => store.load(gb, slot),
        Request::Import(path) => store.import(gb, &path),
        Request::Export(path) => store.export(gb, &path),
    };
    let restored = restores && result.is_ok();
    let message = match result {
        Ok(()) => success,
        Err(e) => format!("State operation failed: {e}"),
    };
    let rows = Slot::ALL
        .into_iter()
        .map(|slot| {
            let (label, available) = match store.metadata(slot) {
                Ok(Some(m)) => (
                    format!(
                        "{}  ·  {}  ·  {} dots",
                        state_time(m.created_unix),
                        match m.model {
                            Model::Dmg(rev) =>
                                format!("DMG-{}", format!("{rev:?}").trim_start_matches("Rev")),
                            Model::Cgb(rev) =>
                                format!("CGB-{}", format!("{rev:?}").trim_start_matches("Rev")),
                            other => format!("{other:?}").to_uppercase(),
                        },
                        m.cycles
                    ),
                    true,
                ),
                Ok(None) => ("Empty".into(), false),
                Err(e) => (format!("Unavailable: {e}"), false),
            };
            (slot, label, available)
        })
        .collect();
    Reply {
        message,
        restored,
        rows,
    }
}

impl VibeEmuApp {
    pub(super) fn start_state_operation(&mut self, request: Request) {
        if self.states.pending.is_some()
            || self.loading.is_some()
            || self.current_rom_path.is_none()
        {
            return;
        }
        self.release_gameplay_input();
        let (tx, rx) = mpsc::channel();
        let root = self.ui_config_path.with_file_name("states");
        self.states.message = "Working…".into();
        self.states.notify_until = Some(Instant::now() + Duration::from_secs(5));
        if self
            .emu_tx
            .send(EmuCommand::State(request, root, tx))
            .is_ok()
        {
            self.states.pending = Some(rx);
        } else {
            self.states.message = "Emulator worker is unavailable".into();
        }
    }

    pub(super) fn poll_state_operation(&mut self) {
        let Some(rx) = &self.states.pending else {
            return;
        };
        let reply = match rx.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Reply::error("State worker stopped unexpectedly".into())
            }
        };
        self.states.pending = None;
        self.states.message = reply.message;
        self.states.notify_until = (!self.states.open && !self.states.message.is_empty())
            .then(|| Instant::now() + Duration::from_secs(4));
        self.states.rows = reply.rows;
        if reply.restored {
            self.clear_debug_history();
            if self.paused {
                self.debugger_state.repositioned();
            } else {
                self.debugger_state.request_scroll_to_pc();
            }
            self.frames.discard();
            if let Ok(mut gb) = self.gb.lock() {
                // Host input must be reconciled after restoring historical input.
                gb.restore_buttons(
                    crate::Player::One,
                    crate::Buttons::from_active_low(self.joypad_state),
                );
                for (i, state) in self.sgb_joypad_states.iter().enumerate() {
                    gb.restore_buttons(
                        crate::Player::from_index(i + 1).unwrap(),
                        crate::Buttons::from_active_low(*state),
                    );
                }
                self.screen.refresh(&gb);
                self._audio_stream = audio::start_stream(
                    &mut gb,
                    true,
                    self.sound_enabled.clone(),
                    self.audio_controls.clone(),
                );
            }
        }
    }

    pub(super) fn draw_save_states(&mut self, ctx: &egui::Context) {
        let enabled = self.loading.is_none() && self.current_rom_path.is_some();
        let linked = self.serial_peripheral == SerialPeripheral::MobileAdapter
            || self.link_cable_state != LinkCableState::Disconnected;
        if let Some(request) = self.states.draw(ctx, enabled, linked) {
            self.start_state_operation(request);
        }
    }
}

// State files store Unix seconds. Show the same UTC time on all platforms,
// including for states imported from another machine.
fn state_time(seconds: u64) -> String {
    let mut days = seconds / 86400;
    if days >= 2932897 {
        // 10000-01-01
        return "Unknown date".into();
    }
    let mut year = 1970_u64;
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    format!(
        "{year}-{month:02}-{:02} {:02}:{:02} UTC",
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60
    )
}

impl StateUi {
    fn draw(&mut self, ctx: &egui::Context, enabled: bool, linked: bool) -> Option<Request> {
        if !self.open {
            if self.pending.is_some()
                || self
                    .notify_until
                    .is_some_and(|until| Instant::now() < until)
            {
                egui::Area::new(egui::Id::unique("state-notification"))
                    .anchor(egui::Align2::RIGHT_TOP, [-12.0, 64.0])
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_max_width(300.0);
                            ui.label(&self.message);
                        });
                    });
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            return None;
        }
        let mut request = None;
        if desktop::Window::new(*VIEWPORT_STATES, "Save states", [584.0, 510.0])
            .min([340.0, 260.0])
            .show(ctx, |ui| request = self.contents(ui, enabled, linked))
        {
            self.open = false;
        }
        if self.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        request
    }

    pub(super) fn contents(
        &mut self,
        ui: &mut egui::Ui,
        enabled: bool,
        linked: bool,
    ) -> Option<Request> {
        let mut request = None;
        let busy = self.pending.is_some();
        let ready = !busy && enabled && !linked;
        if desktop::footer(ui, |ui| {
            if ui
                .add_enabled(!busy && enabled, egui::Button::new("Refresh"))
                .clicked()
            {
                request = Some(Request::List);
            }
        }) {
            self.open = false;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(ready, egui::Button::new("Import and load…"))
                .clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("vibeEmu state", &["vstate"])
                    .pick_file()
            {
                request = Some(Request::Import(path));
            }
            if ui
                .add_enabled(ready, egui::Button::new("Export current state…"))
                .clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("vibeEmu state", &["vstate"])
                    .set_file_name("game.vstate")
                    .save_file()
            {
                request = Some(Request::Export(path));
            }
        });
        ui.separator();
        if linked {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Disconnect the link cable or Mobile Adapter to save or load.",
            );
        } else {
            ui.label(
                "Loading replaces cartridge SRAM. Undo load restores the previous state and SRAM.",
            );
        }
        if self.message.is_empty() {
            ui.weak("Choose a slot or import a .vstate file.");
        } else {
            ui.add(egui::Label::new(&self.message).truncate())
                .on_hover_text(&self.message);
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let load_width = desktop::button_width(ui, &["Load", "Undo load"], 80.0);
                let save_width = desktop::button_width(ui, &["Save", "Overwrite"], 80.0);
                for (index, (slot, metadata, available)) in self.rows.iter().enumerate() {
                    egui::Frame::NONE
                        .fill(desktop::stripe(ui, index))
                        .inner_margin(egui::Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let recovery = *slot == Slot::Recovery;
                                let label = if recovery {
                                    "Recovery".into()
                                } else {
                                    slot.label()
                                };
                                ui.allocate_ui(egui::vec2(62.0, 22.0), |ui| {
                                    ui.set_min_width(62.0);
                                    ui.strong(label);
                                });
                                let width = (ui.available_width()
                                    - save_width
                                    - load_width
                                    - ui.spacing().item_spacing.x * 2.0)
                                    .max(32.0);
                                ui.allocate_ui(egui::vec2(width, 22.0), |ui| {
                                    let mut text = egui::RichText::new(metadata);
                                    if !*available {
                                        text = text.weak();
                                    }
                                    ui.add(egui::Label::new(text).truncate())
                                        .on_hover_text(metadata);
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let load = if recovery { "Undo load" } else { "Load" };
                                        if ui
                                            .add_enabled(
                                                ready && *available,
                                                egui::Button::new(load)
                                                    .min_size(egui::vec2(load_width, 22.0)),
                                            )
                                            .clicked()
                                        {
                                            request = Some(Request::Load(*slot));
                                        }
                                        let save = if *available { "Overwrite" } else { "Save" };
                                        if !recovery
                                            && ui
                                                .add_enabled(
                                                    ready,
                                                    egui::Button::new(save)
                                                        .min_size(egui::vec2(save_width, 22.0)),
                                                )
                                                .clicked()
                                        {
                                            request = Some(Request::Save(*slot));
                                        }
                                    },
                                );
                            });
                        });
                }
            });
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slot_times_use_calendar_dates_and_handle_invalid_metadata() {
        assert_eq!(state_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(state_time(951_827_696), "2000-02-29 12:34 UTC");
        assert_eq!(state_time(4_107_542_400), "2100-03-01 00:00 UTC");
        assert_eq!(state_time(u64::MAX), "Unknown date");
    }

    #[test]
    fn state_browser_renders_busy_errors_and_reopening_in_small_windows() {
        let ctx = egui::Context::default();
        let mut state = StateUi {
            open: true,
            rows: Slot::ALL
                .into_iter()
                .map(|s| (s, "Empty".into(), false))
                .collect(),
            ..Default::default()
        };
        for size in [egui::vec2(320.0, 300.0), egui::vec2(1100.0, 760.0)] {
            for busy in [false, true, false] {
                let (_tx, rx) = mpsc::channel();
                state.pending = busy.then_some(rx);
                state.message =
                    "A failed import leaves the current machine and Recovery unchanged.".into();
                state.open = true;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(state.draw(ui.ctx(), true, false).is_none());
                    },
                );
                // This layout test has no renderer to upload the font atlas.
                output.textures_delta.clear();
                assert!(!output.shapes.is_empty());
                state.open = false;
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    assert!(state.draw(ui.ctx(), true, false).is_none());
                })
                .textures_delta
                .clear();
            }
        }
    }

    #[test]
    fn repeated_load_undo_and_failed_import_preserve_machine_and_recovery() {
        let profile = crate::test_profile();
        let root = profile.path().join("states");
        let mut gb = GameBoy::new(Model::default());
        gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
        let list = execute(&mut gb, &root, Request::List);
        assert_eq!(list.rows.len(), 12);
        gb.edit()
            .set_register(vibe_emu_core::debug::Register::AF, 17 << 8);
        assert!(!execute(&mut gb, &root, Request::Save(Slot::Quick)).restored);
        gb.edit()
            .set_register(vibe_emu_core::debug::Register::AF, 42 << 8);
        assert!(execute(&mut gb, &root, Request::Load(Slot::Quick)).restored);
        assert_eq!(gb.inspect().cpu().a, 17);
        assert!(execute(&mut gb, &root, Request::Load(Slot::Recovery)).restored);
        assert_eq!(gb.inspect().cpu().a, 42);
        assert!(execute(&mut gb, &root, Request::Load(Slot::Recovery)).restored);
        assert_eq!(gb.inspect().cpu().a, 17);
        let failed = execute(&mut gb, &root, Request::Import(root.join("missing")));
        assert!(!failed.restored);
        assert!(failed.message.contains("failed"));
        assert_eq!(gb.inspect().cpu().a, 17);
    }
}
