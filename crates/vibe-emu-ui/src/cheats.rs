//! One editor per cartridge. The emulation worker only sees validated rules.
use super::{GameBoy, VibeEmuApp, desktop, help};
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, Ui};
use std::{
    num::NonZeroU32,
    sync::{LazyLock, Mutex},
};
use vibe_emu_frontend::cheats::{Change, Details, Entry, MAX_FRAMES, Session, describe};

static ID: LazyLock<egui::ViewportId> = LazyLock::new(|| egui::ViewportId::from_hash_of("cheats"));
pub(super) const SIZE: [f32; 2] = [420.0, 308.0];

type Machine = Mutex<Box<GameBoy>>;

#[derive(Default)]
pub(super) struct Panel {
    session: Session,
    open: bool,
    draft: Option<Draft>,
    error: Option<String>,
}

struct Draft {
    index: Option<usize>,
    entry: Entry,
    duration: DurationPicker,
    preview: Option<Result<Details, String>>,
    focus: bool,
    deleting: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Continuous,
    Once,
    Count,
}

struct DurationPicker {
    mode: Mode,
    count: u32,
}

impl DurationPicker {
    fn new(frames: Option<NonZeroU32>) -> Self {
        let mode = match frames.map(NonZeroU32::get) {
            None => Mode::Continuous,
            Some(1) => Mode::Once,
            _ => Mode::Count,
        };
        Self {
            mode,
            count: frames.map(NonZeroU32::get).filter(|n| *n > 1).unwrap_or(60),
        }
    }

    fn draw(&mut self, ui: &mut Ui) -> Option<NonZeroU32> {
        ui.horizontal_wrapped(|ui| {
            let label = desktop::field_label(ui, "Duration");
            desktop::dropdown(
                ui,
                "cheat-duration",
                138.0,
                &mut self.mode,
                &[
                    (Mode::Continuous, "Until turned off"),
                    (Mode::Once, "Once (1 frame)"),
                    (Mode::Count, "Set frame count"),
                ],
            )
            .labelled_by(label.id);
            if self.mode == Mode::Count {
                let field = ui.add(egui::DragValue::new(&mut self.count).range(1..=MAX_FRAMES));
                field.labelled_by(ui.label("frames").id);
            }
        });
        match self.mode {
            Mode::Continuous => None,
            Mode::Once => NonZeroU32::new(1),
            Mode::Count => NonZeroU32::new(self.count),
        }
    }
}

impl VibeEmuApp {
    pub(super) fn draw_cheats(&mut self, ctx: &egui::Context) {
        if !self.cheats.open {
            return;
        }
        let enabled = self.action_enabled(super::Action::Cheats);
        if desktop::Window::new(*ID, "Cheats", SIZE)
            .min([332.0, 260.0])
            .escape(self.cheats.draft.is_none())
            .show(ctx, |ui| {
                if !enabled {
                    ui.disable();
                }
                self.draw_cheat_content(ui);
            })
        {
            self.cheats.close();
        }
    }

    pub(super) fn draw_cheat_content(&mut self, ui: &mut Ui) {
        let panel = &mut self.cheats;
        let Some(draft) = &mut panel.draft else {
            panel.list(ui, &self.gb);
            return;
        };
        match draft.draw(ui, &self.gb, panel.error.as_deref()) {
            Some(Decision::Change(change)) => panel.commit(&self.gb, Some(change)),
            Some(Decision::Cancel) => {
                panel.draft = None;
                panel.error = None;
            }
            Some(Decision::CodeFormats) => self.open_guide_topic(ui.ctx(), help::CHEAT_FORMATS),
            None => {}
        }
    }
}

impl Panel {
    pub(super) fn load(gb: &mut GameBoy) -> Self {
        Self::load_in(&desktop::paths::cheats(), gb)
    }

    pub(super) fn load_in(directory: &std::path::Path, gb: &mut GameBoy) -> Self {
        if !crate::RA_RULES.allows(vibe_emu_frontend::Action::Cheats) {
            return Self::default();
        }
        Self {
            session: Session::open(directory, gb),
            ..Self::default()
        }
    }

    pub(super) fn open(&mut self, ctx: &egui::Context) {
        desktop::window::focus(ctx, *ID);
        self.open = true;
    }

    /// Expiry is enforced by the core. Don't wait for its lock to refresh
    /// the menu count, even if the player is running at unlimited speed.
    pub(super) fn sync(&mut self, machine: &Machine) {
        if !self.session.has_timers() {
            return;
        }
        if let Ok(gb) = machine.try_lock() {
            let index = self.draft.as_ref().and_then(|draft| draft.index);
            let active = index.filter(|&i| self.session.list().entries[i].enabled);
            self.session.synchronize(&gb);
            if let Some(i) = active
                && !self.session.list().entries[i].enabled
                && let Some(draft) = &mut self.draft
            {
                draft.entry.enabled = false;
            }
        }
    }

    pub(super) fn menu_label(&self) -> String {
        let list = self.session.list();
        let count = if list.enabled {
            list.entries.iter().filter(|entry| entry.enabled).count()
        } else {
            0
        };
        match count {
            0 => "Cheats…".into(),
            n => format!("Cheats ({n} Active)…"),
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.draft = None;
        self.error = None;
    }

    fn edit(&mut self, index: Option<usize>) {
        let entry = index
            .map(|i| self.session.list().entries[i].clone())
            .unwrap_or_else(|| Entry::new("", "", true));
        self.error = None;
        self.draft = Some(Draft {
            index,
            duration: DurationPicker::new(entry.frames),
            entry,
            preview: None,
            focus: true,
            deleting: false,
        });
    }

    fn commit(&mut self, gb: &Machine, change: Option<Change>) {
        if !crate::RA_RULES.allows(vibe_emu_frontend::Action::Cheats) {
            return;
        }
        let result = gb
            .lock()
            .map_err(|_| "Emulation stopped.".to_owned())
            .and_then(|mut gb| match change {
                Some(edit) => self.session.change(&mut gb, edit),
                None => self.session.reload(&mut gb),
            });
        self.error = result.err();
        if self.error.is_none() {
            self.draft = None;
        }
    }

    fn list(&mut self, ui: &mut Ui, gb: &Machine) {
        let mut add = false;
        let mut reload = false;
        let failed = self.session.problem().is_some();
        if desktop::footer(ui, |ui| {
            add = ui
                .add_enabled(!failed, egui::Button::new("Add cheat…"))
                .clicked();
            if failed || self.error.is_some() {
                reload = ui.button("Reload").clicked();
            }
        }) {
            self.close();
            return;
        }
        if add {
            self.edit(None);
            return;
        }
        if reload {
            self.commit(gb, None);
            return;
        }
        if let Some(error) = self.error.as_deref().or(self.session.problem()) {
            desktop::error(ui, error);
        }
        let list = self.session.list();
        if failed {
            if list.entries.is_empty() {
                return;
            }
            ui.disable();
        }
        if list.entries.is_empty() && list.enabled {
            ui.centered_and_justified(|ui| ui.weak("No cheats for this game"));
            return;
        }
        let mut enabled = list.enabled;
        let mut change = None;
        let mut edit = None;
        if ui.checkbox(&mut enabled, "Enable cheats").changed() {
            change = Some(Change::Master { enabled });
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, entry) in list.entries.iter().enumerate() {
                    ui.push_id(index, |ui| {
                        egui::Frame::NONE
                            .fill(desktop::stripe(ui, index))
                            .inner_margin(5)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let width = (ui.available_width() - 66.0).max(40.0);
                                    let mut selected = entry.enabled;
                                    let first = entry.codes.lines().next().unwrap_or_default();
                                    let count = entry.codes.lines().count();
                                    let caption = if count > 1 {
                                        format!("{first}  +{}", count - 1)
                                    } else {
                                        first.to_owned()
                                    };
                                    let caption = match entry.frames.map(NonZeroU32::get) {
                                        None => caption,
                                        Some(1) => format!("{caption} · 1 frame"),
                                        Some(n) => format!("{caption} · {n} frames"),
                                    };
                                    let label = if entry.name.is_empty() {
                                        RichText::new(&caption).monospace()
                                    } else {
                                        RichText::new(&entry.name)
                                    };
                                    ui.allocate_ui(egui::vec2(width, desktop::BAR), |ui| {
                                        ui.set_max_width(width);
                                        ui.vertical(|ui| {
                                            ui.style_mut().wrap_mode =
                                                Some(egui::TextWrapMode::Truncate);
                                            if ui
                                                .add_enabled(
                                                    enabled,
                                                    egui::Checkbox::new(&mut selected, label),
                                                )
                                                .changed()
                                            {
                                                change = Some(Change::Toggle {
                                                    index,
                                                    enabled: selected,
                                                });
                                            }
                                            if !entry.name.is_empty() {
                                                ui.horizontal(|ui| {
                                                    ui.add_space(
                                                        ui.spacing().icon_width
                                                            + ui.spacing().icon_spacing,
                                                    );
                                                    ui.label(
                                                        RichText::new(caption).monospace().weak(),
                                                    );
                                                });
                                            }
                                        });
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add_sized(
                                                [54.0, desktop::BAR],
                                                egui::Button::new("Edit…"),
                                            )
                                            .clicked()
                                        {
                                            edit = Some(index);
                                        }
                                    });
                                });
                            });
                    });
                }
            });
        if let Some(index) = edit {
            self.edit(Some(index));
        } else if let Some(change) = change {
            self.commit(gb, Some(change));
        }
    }
}

enum Decision {
    Change(Change),
    CodeFormats,
    Cancel,
}

impl Draft {
    fn draw(&mut self, ui: &mut Ui, gb: &Machine, error: Option<&str>) -> Option<Decision> {
        let mut submit = false;
        if !self.deleting
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input(|i| i.focused && i.viewport().fullscreen != Some(true))
        {
            let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || mac && i.consume_key(Modifiers::COMMAND, Key::Period)
            }) {
                return Some(Decision::Cancel);
            }
            submit = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        }
        let mut action = None;
        let valid = matches!(self.preview, Some(Ok(_)));
        egui::Panel::bottom("cheat-actions")
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui.separator();
                ui.horizontal(|ui| {
                    if self.index.is_some() && ui.button("Delete…").clicked() {
                        self.deleting = true;
                    }
                    action = desktop::actions(ui, "Save", valid, "Cancel");
                });
            });
        let mut formats = false;
        // Measure the window before the scroll area gives us unlimited height.
        let rows = if ui.available_height() < 226.0 { 2 } else { 3 };
        egui::ScrollArea::vertical()
            .id_salt("cheat-edit")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let label = ui
                    .horizontal(|ui| {
                        let label = ui.label("Codes");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            formats = ui.link("Code formats").clicked();
                        });
                        label
                    })
                    .inner;
                let codes = ui
                    .add(
                        egui::TextEdit::multiline(&mut self.entry.codes)
                            .code_editor()
                            .lock_focus(false)
                            .id_salt("cheat-codes")
                            .desired_rows(rows)
                            .desired_width(f32::INFINITY)
                            .hint_text("Game Genie or GameShark"),
                    )
                    .labelled_by(label.id);
                if self.focus {
                    codes.request_focus();
                    self.focus = false;
                }
                if codes.changed() || self.preview.is_none() {
                    self.preview = if self.entry.codes.trim().is_empty() {
                        None
                    } else {
                        Some(
                            gb.lock()
                                .map_err(|_| "Emulation stopped.".to_owned())
                                .and_then(|gb| describe(&gb, &self.entry.codes)),
                        )
                    };
                }
                if let Some(preview) = &self.preview {
                    match preview {
                        Ok(details) => {
                            ui.label(&details.summary);
                            if let Some(message) = &details.warning {
                                ui.colored_label(desktop::TraceColor::Amber.ink(ui), message);
                            }
                        }
                        Err(message) => {
                            desktop::error(ui, message);
                        }
                    }
                } else {
                    ui.add_space(
                        ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y,
                    );
                }
                let label = ui.label("Name (optional)");
                let field = ui
                    .add(
                        desktop::entry(&mut self.entry.name)
                            .desired_width(f32::INFINITY)
                            .id_salt("cheat-name"),
                    )
                    .labelled_by(label.id);
                submit |= desktop::submitted(&field);
                ui.add_space(4.0);
                self.entry.frames = self.duration.draw(ui);
                ui.add_space(4.0);
                ui.checkbox(&mut self.entry.enabled, "Enabled");
                if let Some(error) = error {
                    desktop::error(ui, error);
                }
            });
        if self.deleting
            && let Some(index) = self.index
        {
            let ctx = ui.ctx();
            let dialog = desktop::modal(ctx, egui::Id::unique("delete-cheat")).show(ctx, |ui| {
                ui.set_width(244.0);
                ui.strong("Delete cheat?");
                ui.label(if self.entry.name.is_empty() {
                    self.entry.codes.lines().next().unwrap_or_default()
                } else {
                    self.entry.name.as_str()
                });
                desktop::actions(ui, "Delete", true, "Cancel")
            });
            if dialog.inner == Some(true) {
                self.deleting = false;
                return Some(Decision::Change(Change::Delete { index }));
            }
            if dialog.inner.is_some() || dialog.should_close() {
                self.deleting = false;
            }
            return None;
        }
        if action == Some(false) {
            Some(Decision::Cancel)
        } else if formats {
            Some(Decision::CodeFormats)
        } else if (submit || action == Some(true)) && matches!(self.preview, Some(Ok(_))) {
            Some(Decision::Change(Change::Save {
                index: self.index,
                entry: self.entry.clone(),
            }))
        } else {
            None
        }
    }
}
