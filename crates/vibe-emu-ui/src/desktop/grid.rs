//! One focus target for a virtualized data view. Its rows scroll in and
//! out of existence, so a particular row's widget id cannot own focus.
use super::{egui, navigation_key};
use egui::{Id, Key, ScrollArea, Sense, Ui, scroll_area::State};

/// Move in visible row order, starting at the first or last row of an
/// unselected table. Horizontal keys belong to the particular inspector.
pub fn move_row(
    key: Option<Key>,
    current: Option<usize>,
    count: usize,
    page: usize,
) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let current = current.filter(|&n| n <= last);
    Some(match key? {
        Key::ArrowUp => current.map_or(last, |n| n.saturating_sub(1)),
        Key::ArrowDown => current.map_or(0, |n| (n + 1).min(last)),
        Key::PageUp => current.map_or(last, |n| n.saturating_sub(page)),
        Key::PageDown => current.map_or(0, |n| (n + page).min(last)),
        Key::Home => 0,
        Key::End => last,
        _ => return None,
    })
}

pub struct GridCursor {
    id: Id,
    pub key: Option<Key>,
    page: usize,
    stride: f32,
}

impl GridCursor {
    /// Temporarily yield navigation to the game while a grid displays live
    /// data. Restore it only for the same uninterrupted view. A hidden tab,
    /// a click elsewhere or another focused widget cancels the handoff.
    pub fn suspend_while(ui: &Ui, id: Id, live: bool) {
        let ctx = ui.ctx();
        let next = id.with(("resume-grid", ctx.viewport_id()));
        let pass = ctx.cumulative_pass_nr();
        let interrupted = ui.input(|i| i.pointer.any_pressed()) || egui::Popup::is_any_open(ctx);
        ui.memory_mut(|m| {
            let waiting = m.data.remove_temp::<u64>(next) == Some(pass);
            let resume = waiting && m.focused().is_none();
            if interrupted || !(m.has_focus(id) || resume) {
                return;
            }
            if live {
                m.surrender_focus(id);
                m.data.insert_temp(next, pass + 1);
            } else if resume {
                m.request_focus(id);
            }
        });
    }

    pub fn new(ui: &mut Ui, id: Id, stride: f32, label: &str) -> Self {
        let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let focus = ui.interact(area, id, Sense::focusable_noninteractive());
        focus.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, label));
        let key = navigation_key(ui, id);
        if key == Some(Key::Escape) {
            focus.surrender_focus();
        } else if focus.has_focus() {
            ui.painter().hline(
                area.x_range(),
                area.top(),
                (1.0, ui.visuals().hyperlink_color),
            );
        }
        // Reserve room for a possible horizontal scrollbar. Leave one row
        // of context between pages, even when glyph sizes change with DPI.
        let visible = (area.height() - ui.spacing().scroll.allocated_width()) / stride;
        let page = (visible.floor() as usize).saturating_sub(1).max(1);
        Self {
            id,
            key,
            page,
            stride,
        }
    }

    /// A focused data view owns the native Copy command as well as
    /// Ctrl/Cmd+C. Do not intercept it from an editor or popup.
    pub fn take_copy(&self, ui: &Ui) -> bool {
        self.focused(ui)
            && ui.input_mut(|i| {
                let before = i.events.len();
                i.events.retain(|e| !matches!(e, egui::Event::Copy));
                i.events.len() != before
            })
    }

    /// Extend a range using the same movement rules as ordinary navigation.
    pub fn extend_selection(&mut self, ui: &Ui) -> bool {
        if self.key.is_some() || !self.focused(ui) {
            return false;
        }
        self.key = super::controls::MOVEMENT
            .into_iter()
            .find(|&key| crate::shortcuts::consume(ui.ctx(), egui::Modifiers::SHIFT, key));
        self.key.is_some()
    }

    pub fn focused(&self, ui: &Ui) -> bool {
        ui.memory(|m| m.has_focus(self.id)) && !egui::Popup::is_any_open(ui.ctx())
    }

    pub fn focus(&self, ui: &Ui) {
        ui.memory_mut(|m| m.request_focus(self.id));
    }

    pub fn cell() -> Sense {
        Sense::click() - Sense::focusable_noninteractive()
    }

    pub fn move_row(&self, current: Option<usize>, count: usize) -> Option<usize> {
        move_row(self.key, current, count, self.page)
    }

    /// Scroll the minimum distance necessary to show the new selection.
    /// The destination may be well outside the virtualized range, where
    /// scroll_to_me would have no widget to target.
    pub fn reveal(
        &self,
        ui: &Ui,
        scroll: ScrollArea,
        salt: impl egui::AsIdSalt,
        row: usize,
    ) -> ScrollArea {
        let offset = State::load(ui.ctx(), ui.make_persistent_id(salt))
            .map_or(0.0, |s| s.clamped_offset().y);
        let top = row as f32 * self.stride;
        let min = row.saturating_sub(self.page) as f32 * self.stride;
        scroll.vertical_scroll_offset(offset.clamp(min, top))
    }
}
