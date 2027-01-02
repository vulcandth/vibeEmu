use super::*;
use vibe_emu_core::state_store::{Slot, StateStore};

pub use vibe_emu_frontend::states::Request;
use vibe_emu_frontend::{
    machine::model_label,
    states::{SlotInfo, load_clock},
};

pub(super) struct Preview {
    slot: Slot,
    image: egui::ColorImage,
    thumbnail: std::sync::OnceLock<egui::TextureHandle>,
    texture: std::sync::OnceLock<egui::TextureHandle>,
}

impl Preview {
    pub(super) fn capture(slot: Slot, machine: &GameBoy) -> Self {
        let frame = machine.frame(FrameSource::GameArea);
        let (w, h) = frame.dimensions();
        let pixels = frame.rows().flatten().copied().map(desktop::rgb).collect();
        Self {
            slot,
            image: egui::ColorImage::new([w, h], pixels),
            thumbnail: Default::default(),
            texture: Default::default(),
        }
    }

    fn thumbnail(&self) -> egui::ColorImage {
        // The game area is 160×144 even on SGB. Average each 4×4 block
        // once. Sampling a 50×45 quad with NEAREST put some output pixels
        // exactly between source texels, which differed across GPU backends.
        let [w, h] = self.image.resolution();
        let mut pixels = Vec::with_capacity(w * h / 16);
        for y in 0..h / 4 {
            for x in 0..w / 4 {
                let (mut r, mut g, mut b) = (0u16, 0u16, 0u16);
                for dy in 0..4 {
                    let start = (y * 4 + dy) * w + x * 4;
                    for p in &self.image.pixels()[start..start + 4] {
                        r += u16::from(p.r());
                        g += u16::from(p.g());
                        b += u16::from(p.b());
                    }
                }
                let mean = |v: u16| ((v + 8) / 16) as u8;
                pixels.push(egui::Color32::from_rgb(mean(r), mean(g), mean(b)));
            }
        }
        egui::ColorImage::new([w / 4, h / 4], pixels)
    }

    fn show(&self, ui: &mut egui::Ui) {
        let small = self.thumbnail.get_or_init(|| {
            ui.ctx().load_texture(
                format!("slot-small-{}", self.slot.label()),
                self.thumbnail(),
                egui::TextureOptions::NEAREST,
            )
        });
        ui.image(small).on_hover_ui(|ui| {
            let full = self.texture.get_or_init(|| {
                ui.ctx().load_texture(
                    format!("slot-{}", self.slot.label()),
                    self.image.clone(),
                    egui::TextureOptions::NEAREST,
                )
            });
            ui.image(full);
        });
    }
}

pub struct Reply {
    pub(super) previews: Vec<Preview>,
    pub message: String,
    pub restored: bool,
    pub rows: Option<Vec<SlotInfo>>,
}
impl Reply {
    pub fn error(message: String) -> Self {
        Self {
            message,
            restored: false,
            rows: Some(Vec::new()),
            previews: Vec::new(),
        }
    }
}
#[derive(Default)]
pub struct StateUi {
    pub open: bool,
    pub pending: Option<mpsc::Receiver<Reply>>,
    message: String,
    notify_until: Option<Instant>,
    rows: Vec<SlotInfo>,
    previews: Vec<Preview>,
}

pub fn execute(
    gb: &mut GameBoy,
    session: &mut vibe_emu_achievements::Session,
    root: &std::path::Path,
    request: Request,
    refresh_slots: bool,
    keep_clock_running: bool,
) -> Reply {
    let store = match StateStore::new(root, gb) {
        Ok(s) => s.with_clock(load_clock(keep_clock_running)),
        Err(e) => return Reply::error(e.to_string()),
    };
    let success = match &request {
        Request::List => String::new(),
        Request::Save(slot) => format!("Saved to {}.", slot.label()),
        Request::Export(_) => "State exported.".into(),
        Request::Load(_) | Request::Import(_) => "State loaded.".into(),
    };
    let result = session.state_operation(&request, &store, gb);
    let restored = matches!(result, Ok(true));
    let message = match result {
        Ok(_) => success,
        Err(e) => format!("State operation failed: {e}"),
    };
    // Quick save and quick load while playing need no directory scan or
    // decoding of the other eleven slots.
    let mut previews = Vec::new();
    let rows = refresh_slots.then(|| {
        Slot::ALL
            .into_iter()
            .map(|slot| {
                SlotInfo::inspect(&store, slot, gb, |meta, snapshot| {
                    previews.push(Preview::capture(slot, snapshot));
                    format!(
                        "{}  ·  {}",
                        desktop::paths::local_time(meta.created_unix),
                        model_label(meta.model)
                    )
                })
            })
            .collect()
    });
    Reply {
        message,
        restored,
        rows,
        previews,
    }
}

impl VibeEmuApp {
    pub(super) fn serial_in_use(&self) -> bool {
        self.mobile_adapter.is_some() || self.gallery.attached() || self.link.status().in_use()
    }

    pub(super) fn start_state_operation(&mut self, request: Request) {
        if !crate::RA_RULES.allows_state(&request)
            || self.serial_in_use()
            || self.states.pending.is_some()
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
            .send(EmuCommand::State {
                request,
                root,
                refresh_slots: self.states.open,
                keep_clock_running: self.ui_config.preferences.keep_clock_running_on_load,
                reply: tx,
            })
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
        if let Some(rows) = reply.rows {
            self.states.rows = rows;
            self.states.previews = reply.previews;
        } else if self.states.open {
            // The browser opened during a keyboard quick save or load.
            self.start_state_operation(Request::List);
        }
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
                self.restore_live_input(&mut gb);
                self.screen.refresh(&gb);
                self.playback.attach();
            }
        }
    }

    pub(super) fn draw_save_states(&mut self, ctx: &egui::Context) {
        let enabled = self.loading.is_none() && self.current_rom_path.is_some();
        let linked = self.serial_in_use();
        if let Some(request) = self.states.draw(ctx, enabled, linked) {
            self.start_state_operation(request);
        }
    }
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
                .add_enabled(
                    ready && !crate::RA_RULES.hardcore(),
                    egui::Button::new("Import and load…"),
                )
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
                "Disconnect the serial device to use save states.",
            );
        } else {
            ui.label("Loading replaces in-game save data.")
                .on_hover_text("Undo load restores the previous state and cartridge RAM.");
        }
        if !linked && !self.message.is_empty() {
            ui.add(egui::Label::new(&self.message).truncate())
                .on_hover_text(&self.message);
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let actions = SlotButtons {
                    load: desktop::button_width(ui, &["Load", "Undo load"], 80.),
                    save: desktop::button_width(ui, &["Save", "Overwrite"], 80.),
                };
                for (index, row) in self.rows.iter().enumerate() {
                    let preview = self
                        .previews
                        .iter()
                        .find(|preview| preview.slot == row.slot);
                    egui::Frame::NONE
                        .fill(desktop::stripe(ui, index))
                        .inner_margin(egui::Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            if let Some(chosen) = actions.row(ui, row, preview, ready) {
                                request = Some(chosen);
                            }
                        });
                }
            });
        request
    }
}

struct SlotButtons {
    save: f32,
    load: f32,
}

impl SlotButtons {
    fn row(
        &self,
        ui: &mut egui::Ui,
        row: &SlotInfo,
        preview: Option<&Preview>,
        ready: bool,
    ) -> Option<Request> {
        let recovery = row.slot == Slot::Recovery;
        let label = if recovery {
            "Recovery".into()
        } else {
            row.slot.label()
        };
        let gap = ui.spacing().item_spacing.x;
        let buttons = self.load + self.save + gap * 2.;
        let narrow = ui.available_width() < buttons + if preview.is_some() { 336. } else { 122. };
        let height = if preview.is_some() { 36. } else { 22. };
        let mut request = None;
        let mut actions = |ui: &mut egui::Ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = |text: &'static str, width| {
                    egui::Button::new(text).min_size(egui::vec2(width, 22.))
                };
                let load = if recovery { "Undo load" } else { "Load" };
                if ui
                    .add_enabled(
                        ready
                            && row.available
                            && crate::RA_RULES.allows_state(&Request::Load(row.slot)),
                        button(load, self.load),
                    )
                    .clicked()
                {
                    request = Some(Request::Load(row.slot));
                }
                let save = if row.present { "Overwrite" } else { "Save" };
                if !recovery && ui.add_enabled(ready, button(save, self.save)).clicked() {
                    request = Some(Request::Save(row.slot));
                }
            });
        };
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(62., height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(62.);
                    ui.strong(label);
                },
            );
            if let Some(picture) = preview {
                picture.show(ui);
            }
            let room = if narrow {
                ui.available_width()
            } else {
                ui.available_width() - buttons
            };
            ui.allocate_ui(egui::vec2(room.max(20.), height), |ui| {
                let mut text = egui::RichText::new(&row.description);
                if !row.available {
                    text = text.weak()
                }
                let label = egui::Label::new(text);
                ui.add(if narrow {
                    label.wrap()
                } else {
                    label.truncate()
                })
                .on_hover_text(&row.description);
            });
            if !narrow {
                actions(ui)
            }
        });
        if narrow {
            ui.horizontal(actions);
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slot_times_use_calendar_dates_and_handle_invalid_metadata() {
        assert_eq!(desktop::paths::utc_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(
            desktop::paths::utc_time(951_827_696),
            "2000-02-29 12:34 UTC"
        );
        assert_eq!(
            desktop::paths::utc_time(4_107_542_400),
            "2100-03-01 00:00 UTC"
        );
        assert_eq!(desktop::paths::utc_time(u64::MAX), "Unknown date");
    }

    #[test]
    fn state_browser_renders_busy_errors_and_reopening_in_small_windows() {
        let ctx = egui::Context::default();
        let mut state = StateUi {
            open: true,
            rows: Slot::ALL
                .into_iter()
                .map(|slot| SlotInfo {
                    slot,
                    description: "Empty".into(),
                    present: false,
                    available: false,
                    created_unix: 0,
                })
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

    fn offline(gb: &mut GameBoy, root: &std::path::Path, request: Request, refresh: bool) -> Reply {
        execute(gb, &mut Default::default(), root, request, refresh, true)
    }

    #[test]
    fn wrong_revision_and_corrupt_slots_are_neither_empty_nor_loadable() {
        use vibe_emu_core::hardware::DmgRevision;
        let profile = crate::test_profile();
        let root = profile.path().join("states");
        let new_game = |rev| {
            let mut gb = GameBoy::new(Model::Dmg(rev));
            gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
            gb
        };
        let mut gb = new_game(DmgRevision::RevC);
        let store = StateStore::new(&root, &gb).unwrap();
        store.save(&gb, Slot::Number(1)).unwrap();
        std::fs::write(store.path(Slot::Number(2)).unwrap(), b"invalid").unwrap();
        let reply = offline(&mut gb, &root, Request::List, true);
        assert_eq!(reply.previews.len(), 1);
        assert_eq!(reply.previews[0].slot, Slot::Number(1));
        assert_eq!(reply.previews[0].image.resolution(), [160, 144]);
        assert_eq!(reply.previews[0].thumbnail().resolution(), [40, 36]);
        let here = reply.rows.unwrap();
        assert!(here[0].available && here[0].description.contains("DMG-C"));
        assert!(!here[1].available && here[1].present);
        assert!(!here[2].available && !here[2].present);
        let mut other = new_game(DmgRevision::RevB);
        let there = offline(&mut other, &root, Request::List, true)
            .rows
            .unwrap();
        assert!(!there[0].available && there[0].present);
        assert_eq!(
            there[0].description,
            "Requires DMG-C · Current hardware is DMG-B"
        );
        assert_eq!(there[0].created_unix, here[0].created_unix);
    }

    #[test]
    fn clock_preference_applies_to_slots_undo_and_imports() {
        use std::time::SystemTime;
        use vibe_emu_core::cartridge::RtcSnapshot;
        let profile = crate::test_profile();
        let root = profile.path().join("states");
        let mut gb = GameBoy::new(Model::default());
        let mut rom = vec![0; 0x8000];
        rom[0x147] = 0x0f;
        gb.load_cart(Cartridge::from_bytes(rom));
        let old = gb
            .save_state_at(SystemTime::now() - Duration::from_secs(6 * 3600))
            .unwrap();
        let store = StateStore::new(&root, &gb).unwrap();
        let path = store.path(Slot::Quick).unwrap();
        let mut session = vibe_emu_achievements::Session::for_launch(true);
        for (request, keep, hours) in [
            (Request::Load(Slot::Quick), true, 6),
            (Request::Load(Slot::Number(1)), false, 0),
            (Request::Load(Slot::Recovery), true, 6),
            (Request::Import(path.clone()), false, 0),
            (Request::Import(path.clone()), true, 6),
        ] {
            let target = match &request {
                Request::Load(slot) => store.path(*slot).unwrap(),
                _ => path.clone(),
            };
            vibe_emu_core::state_store::write_atomic(&target, &old).unwrap();
            assert!(execute(&mut gb, &mut session, &root, request, false, keep).restored);
            let Some(RtcSnapshot::Mbc3 { live, .. }) = gb.inspect().rtc() else {
                panic!()
            };
            assert_eq!(live.hours, hours);
        }
    }

    #[test]
    fn repeated_load_undo_and_failed_import_preserve_machine_and_recovery() {
        let profile = crate::test_profile();
        let root = profile.path().join("states");
        let mut gb = GameBoy::new(Model::default());
        gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
        let list = offline(&mut gb, &root, Request::List, true);
        assert_eq!(list.rows.unwrap().len(), 12);
        gb.edit()
            .set_register(vibe_emu_core::debug::Register::AF, 17 << 8);
        let saved = offline(&mut gb, &root, Request::Save(Slot::Quick), false);
        assert!(!saved.restored);
        assert!(saved.rows.is_none());
        let palette = [0xf0f0ff, 0x8888ff, 0x5555ee, 0x111133];
        gb.set_dmg_palette(palette);
        gb.edit()
            .set_register(vibe_emu_core::debug::Register::AF, 42 << 8);
        assert!(offline(&mut gb, &root, Request::Load(Slot::Quick), false).restored);
        assert_eq!(gb.inspect().dmg_palette(), palette);
        assert_eq!(gb.inspect().cpu().a, 17);
        assert!(offline(&mut gb, &root, Request::Load(Slot::Recovery), false).restored);
        assert_eq!(gb.inspect().cpu().a, 42);
        assert!(offline(&mut gb, &root, Request::Load(Slot::Recovery), false).restored);
        assert_eq!(gb.inspect().cpu().a, 17);
        let failed = offline(&mut gb, &root, Request::Import(root.join("missing")), true);
        assert!(!failed.restored);
        assert!(failed.message.contains("failed"));
        assert_eq!(gb.inspect().cpu().a, 17);
    }
}
