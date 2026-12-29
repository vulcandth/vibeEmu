//! Controller setup is sampled in the settings viewport. Gameplay input
//! stays released until Settings closes, including during a reassignment.
use super::*;
use crate::gamepad::{ACTIONS, Held, Input, Slot};

const COLUMNS: [&str; 2] = ["Primary", "Alternate"];
// Match the keyboard page without changing the persisted joypad bit order.
const ROWS: [usize; ACTIONS.len()] = [2, 3, 1, 0, 4, 5, 6, 7, 8];

#[derive(Default)]
pub(crate) struct PadEditor {
    pub selected: ControlsPage,
    #[cfg(test)]
    pub test_sample: Option<gamepad::Sample>,
    pub capture: Option<Capture>,
}

pub(crate) struct Capture {
    slot: Slot,
    previous: [Held; 4],
    conflict: Option<Input>,
}

enum Response {
    Cancel,
    Assign(Input),
}

impl Capture {
    fn prompt(
        &mut self,
        ctx: &egui::Context,
        held: [Held; 4],
        layout: &gamepad::Layout,
    ) -> Option<Response> {
        let current = layout.binding(self.slot);
        let mut pick = None;
        if self.conflict.is_none() && ctx.input(|i| i.focused) {
            pick = held
                .into_iter()
                .zip(self.previous)
                .find_map(|(now, last)| now.first_new(last));
        }
        self.previous = held;
        if let Some(input) = pick {
            if layout.conflict(self.slot, input).is_none() {
                return Some(Response::Assign(input));
            }
            self.conflict = Some(input);
        }
        let dialog = desktop::modal(ctx, egui::Id::unique("change-controller")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 36.).clamp(188., 320.));
            ui.strong(format!("Change {}", ACTIONS[self.slot.0]));
            if let Some(input) = self.conflict
                && let Some((action, other)) = layout.conflict(self.slot, input)
            {
                let (first, second) = if self.slot.0 == action {
                    (COLUMNS[self.slot.1], COLUMNS[other])
                } else {
                    (ACTIONS[self.slot.0], ACTIONS[action])
                };
                let rows = [(first, input.label()), (second, current.label())];
                let ok = if current == Input::Unbound {
                    "Move button"
                } else {
                    "Swap buttons"
                };
                return confirm_reassignment(ui, "New button", rows, ok).map(|yes| {
                    if yes {
                        Response::Assign(input)
                    } else {
                        Response::Cancel
                    }
                });
            }
            ui.label("Press a button or move a stick.");
            desktop::actions(ui, "Unbind", current != Input::Unbound, "Cancel").map(|yes| {
                if yes {
                    Response::Assign(Input::Unbound)
                } else {
                    Response::Cancel
                }
            })
        });
        if dialog.should_close() {
            Some(Response::Cancel)
        } else {
            dialog.inner
        }
    }
}

impl VibeEmuApp {
    pub(super) fn controller_controls(&mut self, ui: &mut egui::Ui) {
        let connected = self.gamepad.as_mut().map(|pads| pads.poll(true));
        #[cfg(test)]
        let connected = connected.or_else(|| self.pad_editor.test_sample.clone());
        let available = connected.is_some();
        let sample = connected.unwrap_or_default();
        let is_connected = sample.names.iter().any(Option::is_some);
        ui.ctx().request_repaint_after(if is_connected {
            Duration::from_millis(32)
        } else {
            Duration::from_millis(400)
        });
        if !is_connected {
            ui.weak(if available {
                "No controller connected."
            } else {
                "Controller input unavailable."
            });
        }
        for (i, name) in sample.names.iter().enumerate() {
            if let Some(name) = name {
                ui.add(egui::Label::new(format!("Player {}  ·  {}", i + 1, name)).truncate())
                    .on_hover_text(name);
            }
        }
        if let Some(capture) = &mut self.pad_editor.capture
            && let Some(response) =
                capture.prompt(ui.ctx(), sample.held, &self.ui_config.controller)
        {
            let slot = capture.slot;
            self.pad_editor.capture = None;
            if let Response::Assign(key) = response {
                self.ui_config.controller.assign(slot, key);
                self.persist_runtime_settings();
            }
        }
        ui.separator();
        let small = ui.available_width() < 340.;
        let width =
            ((ui.available_width() - if small { 10. } else { 131. }) * 0.5).clamp(78., 136.);
        egui::Grid::new(("controller", small))
            .num_columns(if small { 2 } else { 3 })
            .spacing(egui::vec2(8., 5.))
            .show(ui, |ui| {
                if !small {
                    ui.strong("Action");
                }
                for heading in COLUMNS {
                    ui.strong(heading);
                }
                ui.end_row();
                for i in ROWS {
                    let action = ACTIONS[i];
                    if small {
                        ui.strong(action);
                        ui.end_row();
                    } else {
                        desktop::field_label(ui, action);
                    }
                    for j in 0..2 {
                        let slot = (i, j);
                        let input = self.ui_config.controller.binding(slot);
                        let down = sample.held.iter().any(|keys| keys.contains(input));
                        let button = egui::Button::new(input.label())
                            .selected(down)
                            .min_size(egui::vec2(width, desktop::BAR));
                        if ui
                            .add(button)
                            .on_hover_text(format!("Change {action}"))
                            .clicked()
                        {
                            self.pad_editor.capture = Some(Capture {
                                slot,
                                previous: sample.held,
                                conflict: None,
                            });
                            self.release_gameplay_input();
                            ui.ctx().request_repaint();
                        }
                    }
                    ui.end_row();
                }
            });
        if is_connected {
            let mut pressed = Vec::new();
            for (i, keys) in sample.held.iter().enumerate() {
                for &key in Input::ALL {
                    if keys.contains(key) {
                        pressed.push(format!("P{} {}", i + 1, key.label()));
                    }
                }
            }
            ui.separator();
            if pressed.is_empty() {
                ui.weak("No buttons pressed");
            } else {
                ui.label(pressed.join("  ·  "));
            }
        }
    }
}
