//! Capture keyboard input only in the Settings viewport. One staging area
//! handles a new key, an explicit swap and clearing a previous assignment.
use super::*;
use crate::keybinds::{Binding, caption};
use egui::{Event, Key};

pub(crate) struct KeyCapture {
    binding: Binding,
    reserved: Option<Key>,
    conflict: Option<(Key, Vec<Binding>)>,
}

enum Choice {
    Cancel,
    Assign(Option<Key>),
    Swap(Key, RebindTarget),
}

impl KeyCapture {
    fn proposed(&mut self, key: Key, bindings: &KeyBindings) -> Option<Choice> {
        if self.binding.key == Some(key) {
            return Some(Choice::Cancel);
        }
        if shortcuts::reserved(key, cfg!(target_os = "macos")) {
            self.reserved = Some(key);
            return None;
        }
        let used: Vec<_> = bindings
            .rows
            .iter()
            .copied()
            .filter(|r| r.key == Some(key))
            .collect();
        if used.is_empty() {
            return Some(Choice::Assign(Some(key)));
        }
        self.conflict = Some((key, used));
        None
    }

    fn read_key(&self, ctx: &egui::Context) -> Option<Key> {
        if !ctx.input(|i| i.focused) || self.conflict.is_some() {
            return None;
        }
        ctx.input_mut(|i| {
            let mut pressed = None;
            i.events.retain(|event| {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                    && *key != Key::Escape
                    && !(modifiers.command || modifiers.ctrl || modifiers.alt)
                {
                    pressed.get_or_insert(*key);
                    return false;
                }
                true
            });
            pressed
        })
    }

    fn prompt(&self, ctx: &egui::Context) -> Option<Choice> {
        let dialog = desktop::modal(ctx, egui::Id::unique("change-control")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 36.0).clamp(188.0, 320.0));
            ui.strong(format!("Change {}", self.binding.label));
            if let Some((key, used)) = &self.conflict {
                let names = used.iter().map(|r| r.label).collect::<Vec<_>>().join(", ");
                if matches!(self.binding.target, RebindTarget::Quit)
                    || used.iter().any(|r| r.target == RebindTarget::Quit)
                {
                    ui.label(format!(
                        "{} is assigned to {names}. Quit needs its own key.",
                        caption(*key)
                    ));
                    return cancel(ui);
                }
                if let [previous] = used.as_slice() {
                    let label = if self.binding.key.is_some() {
                        "Swap keys"
                    } else {
                        "Move key"
                    };
                    let rows = [
                        (self.binding.label, caption(*key)),
                        (previous.label, self.binding.key.map_or("Unbound", caption)),
                    ];
                    return confirm_reassignment(ui, "New key", rows, label).map(|ok| {
                        if ok {
                            Choice::Swap(*key, previous.target)
                        } else {
                            Choice::Cancel
                        }
                    });
                }
                ui.label(format!(
                    "{} is assigned to {names}. Unbind those actions first.",
                    caption(*key)
                ));
                return cancel(ui);
            }
            ui.label("Press a key to assign it. Escape cancels.");
            if let Some(key) = self.reserved {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!(
                        "{} is an application shortcut. Choose another key.",
                        caption(key)
                    ),
                );
            }
            if self.binding.target == RebindTarget::Quit
                && self.binding.key != Some(Key::Escape)
                && ui
                    .button("Use Escape to quit")
                    .on_hover_text(
                        "In fullscreen or Picture only, Escape restores the window first.",
                    )
                    .clicked()
            {
                return Some(Choice::Assign(Some(Key::Escape)));
            }
            if self.binding.key.is_some() {
                desktop::actions(ui, "Unbind", true, "Cancel").map(|ok| {
                    if ok {
                        Choice::Assign(None)
                    } else {
                        Choice::Cancel
                    }
                })
            } else {
                cancel(ui)
            }
        });
        if dialog.should_close() {
            Some(Choice::Cancel)
        } else {
            dialog.inner
        }
    }
}

fn cancel(ui: &mut egui::Ui) -> Option<Choice> {
    desktop::dismiss_button(ui, "Cancel").then_some(Choice::Cancel)
}

impl VibeEmuApp {
    pub(super) fn save_bindings(&mut self, bindings: KeyBindings) {
        self.rebinding = None;
        if let Err(e) = bindings.save_to_file(&self.keybinds_path) {
            self.problem = Some(Problem::Controls(e.to_string()));
        } else {
            self.keybinds = bindings;
        }
    }

    pub(super) fn capture_key(&mut self, ctx: &egui::Context) {
        let Some(capture) = &mut self.rebinding else {
            return;
        };
        let key = capture.read_key(ctx);
        let choice = key
            .and_then(|key| capture.proposed(key, &self.keybinds))
            .or_else(|| capture.prompt(ctx));
        let Some(choice) = choice else { return };
        let binding = capture.binding;
        self.rebinding = None;
        let mut revised = self.keybinds.clone();
        let next = match choice {
            Choice::Cancel => return,
            Choice::Assign(key) => key,
            Choice::Swap(key, other) => {
                revised.assign(other, binding.key);
                Some(key)
            }
        };
        revised.assign(binding.target, next);
        self.save_bindings(revised);
    }

    pub(super) fn keyboard_controls(&mut self, ui: &mut egui::Ui) {
        let pairs = if ui.available_width() >= 430.0 { 2 } else { 1 };
        egui::Grid::new(("keybinds", pairs))
            .num_columns(2 * pairs)
            .spacing([16.0, 5.0])
            .show(ui, |ui| {
                for chunk in self.keybinds.rows.chunks(pairs) {
                    for &row in chunk {
                        ui.label(row.label);
                        let name = row.key.map_or("Unbound", caption);
                        let button =
                            egui::Button::new(name).min_size(egui::vec2(96.0, desktop::BAR));
                        if ui
                            .add(button)
                            .on_hover_text(format!("Change {}", row.label))
                            .clicked()
                        {
                            self.rebinding = Some(KeyCapture {
                                binding: row,
                                reserved: None,
                                conflict: None,
                            });
                            ui.ctx().request_repaint();
                        }
                    }
                    ui.end_row();
                }
            });
        if self.rebinding.is_some() {
            self.release_gameplay_input();
        }
    }
}
