//! Bridge native Edit commands to the egui pass that owns the selection.
//! eframe 0.38 drains RequestCopy/Cut/Paste on deferred paints. Immediate
//! tool windows have a different paint path on both Glow and wgpu.
use eframe::egui::{self, Context, Event, OutputCommand, Ui, ViewportId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Cut,
    Copy,
    Paste,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Availability {
    pub editing: bool,
    selected: bool,
    label: bool,
}

impl Availability {
    pub fn allows(self, action: Edit) -> bool {
        match action {
            Edit::Copy => self.selected || self.label,
            Edit::Cut => self.selected,
            Edit::Paste => self.editing,
        }
    }
}

/// No text is cached for menu validation. A pending Paste stays in memory
/// only until its destination draws, or the end of this root pass.
#[derive(Default)]
pub struct Router {
    states: egui::ViewportIdMap<Availability>,
    pending: Vec<(ViewportId, Event)>,
}

impl Router {
    pub fn availability(ctx: &Context, target: ViewportId) -> Availability {
        ctx.plugin::<Self>()
            .lock()
            .states
            .get(&target)
            .copied()
            .unwrap_or_default()
    }

    pub fn send(ctx: &Context, target: ViewportId, event: Event) {
        if target == ctx.viewport_id() {
            ctx.input_mut(|i| i.events.push(event));
        } else {
            ctx.plugin::<Self>().lock().pending.push((target, event));
            ctx.request_repaint_of(target);
        }
    }
}

impl egui::Plugin for Router {
    fn debug_name(&self) -> &'static str {
        "Native Edit menu"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let id = ui.ctx().viewport_id();
        if !self.pending.is_empty() {
            ui.input_mut(|input| {
                for (_, event) in self.pending.extract_if(.., |(target, _)| *target == id) {
                    if input.focused {
                        input.events.push(event);
                    }
                }
            });
        }
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let id = ctx.viewport_id();
        if id == ViewportId::ROOT {
            self.pending.clear();
            ctx.input(|i| self.states.retain(|id, _| i.raw.viewports.contains_key(id)));
        }
        let editor = ctx
            .memory(|m| m.focused())
            .and_then(|id| egui::TextEdit::load_state(ctx, id));
        let has_labels = ctx
            .plugin::<egui::text_selection::LabelSelectionState>()
            .lock()
            .has_selection();
        let settled = ctx.output(|o| {
            o.commands.iter().any(
                |cmd| matches!(cmd, OutputCommand::TextSelectionSettled(text) if !text.is_empty()),
            )
        });
        let state = self.states.entry(id).or_default();
        // The selection plugin is shared by all windows. Authorize Copy
        // only in the window that actually reported the selected text.
        let label = editor.is_none()
            && has_labels
            && (settled
                || state.label
                    && !ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape)));
        let next = Availability {
            editing: editor.is_some(),
            selected: editor
                .and_then(|e| e.cursor.char_range())
                .is_some_and(|range| !range.is_empty()),
            label,
        };
        if next != *state {
            *state = next;
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        // egui publishes a drag selection on the first pass after release.
        if has_labels && ctx.input(|i| i.pointer.any_released()) {
            ctx.request_repaint();
        }
    }
}
