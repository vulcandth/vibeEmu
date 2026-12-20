//! Shared selection and navigation for the timing plot and event table.
use super::*;
use crate::desktop::{self, Icon};
use egui::{Key, Ui};

/// A point on the LCD grid doesn't necessarily have a corresponding bus
/// timestamp. Only recorded events can serve as endpoints for a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Event(usize),
    Dot(u8, u16),
}

impl Pick {
    pub(super) fn index(self) -> Option<usize> {
        if let Self::Event(i) = self {
            Some(i)
        } else {
            None
        }
    }

    pub(super) fn point(self, trace: &Trace) -> Option<egui::Vec2> {
        match self {
            Self::Event(i) => trace.events.get(i).and_then(coordinates),
            Self::Dot(line, dot) => Some(pixel_center(line, dot)),
        }
    }
}

fn focus_id(ui: &Ui) -> egui::Id {
    ui.layer_id().id.with("event-viewer-cursor")
}

fn elapsed(a: &Event, b: &Event) -> String {
    let dots = i128::from(b.dot) - i128::from(a.dot);
    let unit = if dots.abs() == 1 { "dot" } else { "dots" };
    format!("{dots:+} {unit}")
}

impl Viewer {
    pub(super) fn pick(&mut self, ui: &Ui, trace: &Trace, pick: Pick, from_plot: bool) {
        self.selected = Some(pick);
        self.scroll_to_selection = from_plot && pick.index().is_some();
        if !from_plot && let Some(at) = pick.point(trace) {
            self.view.center(at);
        }
        if ui.input(|i| i.modifiers.shift)
            && let Some(index) = pick.index()
        {
            self.mark = Some((trace.number, trace.events[index]));
        }
        let id = focus_id(ui);
        ui.memory_mut(|m| m.request_focus(id));
    }

    fn readout(&self, trace: &Trace, indices: &[usize]) -> String {
        match self.selected {
            Some(Pick::Dot(line, dot)) => raster::description(trace, line, dot),
            Some(Pick::Event(i)) => {
                let e = &trace.events[i];
                let pos = e.beam.map_or_else(
                    || "LCD off".to_string(),
                    |(line, dot)| format!("Line {line}  ·  Dot {dot}"),
                );
                let n = indices.binary_search(&i).unwrap_or_default() + 1;
                format!("{n} of {}  ·  {pos}  ·  {}", indices.len(), register(e))
            }
            None => desktop::count(indices.len(), "event", "events"),
        }
    }

    /// Use a stable focus target, even when the dock is too narrow for
    /// the event description. A virtualized row can disappear on each key.
    fn measurement(&mut self, ui: &mut Ui, trace: &Trace, indices: &[usize]) {
        let id = focus_id(ui);
        let event = self
            .selected
            .and_then(Pick::index)
            .and_then(|i| trace.events.get(i));
        let width = desktop::button_width(ui, &["Set start", "Clear start"], 76.0);
        let gap = ui.spacing().item_spacing.x;
        if let Some((frame, start)) = self.mark {
            let delta = event.map_or_else(|| "Select an event".to_owned(), |e| elapsed(&start, e));
            let room = (ui.available_width() - width - gap * 2.0).max(0.0);
            ui.add_sized(
                [room.min(120.0), 22.0],
                egui::Label::new(egui::RichText::new(&delta).strong()).truncate(),
            )
            .on_hover_text(format!(
                "{delta} from {} in frame {frame}",
                register(&start)
            ));
        }
        let available = ui.available_width() - width - gap;
        let readout = self.readout(trace, indices);
        let field = if available >= 36.0 {
            ui.add_sized(
                [available, 22.0],
                egui::Label::new(&readout).selectable(false).truncate(),
            )
            .rect
        } else {
            ui.allocate_space(vec2(available.max(0.0), 22.0)).1
        };
        let target = ui.interact(field, id, Sense::focusable_noninteractive());
        if target.has_focus() {
            ui.painter().hline(
                field.x_range(),
                field.bottom(),
                (1.0, ui.visuals().hyperlink_color),
            );
        }
        target.on_hover_text(readout);
        let label = if self.mark.is_some() {
            "Clear start"
        } else {
            "Set start"
        };
        let button = egui::Button::new(label).min_size(vec2(width, 22.0));
        if ui
            .add_enabled(event.is_some() || self.mark.is_some(), button)
            .on_hover_text("Measure elapsed dots from an event. Shift-click to set a new start.")
            .on_disabled_hover_text("Select a recorded event to measure elapsed dots")
            .clicked()
        {
            self.mark = if self.mark.is_some() {
                None
            } else {
                event.map(|&e| (trace.number, e))
            };
            ui.memory_mut(|m| m.request_focus(id));
        }
    }

    pub(super) fn cursor_bar(
        &mut self,
        ui: &mut Ui,
        trace: &Trace,
        indices: &[usize],
        intent: &mut Option<Intent>,
    ) {
        let key = desktop::navigation_key(ui, focus_id(ui));
        let last = indices.len().checked_sub(1);
        let current = self
            .selected
            .and_then(Pick::index)
            .and_then(|i| indices.binary_search(&i).ok());
        let previous = current.map_or(last, |n| n.checked_sub(1));
        let next = Some(current.map_or(0, |n| n + 1)).filter(|&n| n < indices.len());
        let page = ((ui.available_height() / super::table::HEIGHT).floor() as usize)
            .saturating_sub(3)
            .max(1);
        let mut jump = match key {
            Some(Key::ArrowLeft) => previous,
            Some(Key::ArrowRight) => next,
            Some(Key::Escape) => {
                self.selected = None;
                ui.memory_mut(|m| m.surrender_focus(focus_id(ui)));
                None
            }
            Some(Key::Enter) => {
                if let Some(pc) = current.and_then(|n| trace.events[indices[n]].source) {
                    *intent = Some(Intent::Code(pc));
                }
                None
            }
            _ => desktop::move_row(key, current, indices.len(), page),
        };
        ui.horizontal(|ui| {
            if desktop::step_button(
                ui,
                Icon::Previous,
                previous.is_some(),
                "Previous visible event (Up)",
            )
            .clicked()
            {
                jump = previous;
            }
            if desktop::step_button(ui, Icon::Next, next.is_some(), "Next visible event (Down)")
                .clicked()
            {
                jump = next;
            }
            if let Some(n) = jump {
                self.pick(ui, trace, Pick::Event(indices[n]), false);
                self.scroll_to_selection = true;
            }
            self.measurement(ui, trace, indices);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_event_timestamps_can_measure_elapsed_time() {
        let a = Event {
            dot: 80_000,
            beam: Some((143, 400)),
            address: 0xff40,
            source: None,
            access: Access::Write(0),
            previous: Some(0x91),
        };
        let b = Event {
            dot: 80_912,
            beam: None,
            ..a
        };
        assert_eq!(elapsed(&a, &b), "+912 dots");
        assert_eq!(elapsed(&b, &a), "-912 dots");
        assert_eq!(elapsed(&b, &Event { dot: 80_913, ..b }), "+1 dot");
        assert_eq!(Pick::Dot(12, 88).index(), None);
    }
}
