//! Shared address field for the debugger, memory viewer and profiler.
//! Each focused field keeps its search and selection until dismissed.
mod search;

const VISIBLE_ROWS: usize = 6;
use super::debugger::{DebuggerState, Symbol};
use crate::desktop;
use eframe::egui::{self, Key, Modifiers, Response, RichText, Ui, vec2};

#[derive(Clone, Default)]
struct Picker {
    open: bool,
    selection: Option<(usize, Symbol)>,
    offset: f32,
}

impl Picker {
    fn cursor(&self) -> Option<usize> {
        self.selection.as_ref().map(|(index, _)| *index)
    }

    fn handle_keys<'a>(
        &mut self,
        ui: &Ui,
        rows: &'a [Symbol],
        input: &mut String,
    ) -> Option<&'a Symbol> {
        if rows.is_empty() {
            return None;
        }
        // Reloading a .sym file can replace the row under the cursor.
        if let Some((index, symbol)) = &self.selection
            && rows.get(*index) != Some(symbol)
        {
            self.selection = None;
            self.offset = 0.0;
        }
        let consume = |key| crate::shortcuts::consume(ui.ctx(), Modifiers::NONE, key);
        let last = rows.len() - 1;
        let target = if consume(Key::ArrowDown) {
            self.open = true;
            self.cursor().map_or(0, |i| (i + 1).min(last))
        } else if !self.open {
            return None;
        } else if consume(Key::ArrowUp) {
            self.cursor().map_or(last, |i| i.saturating_sub(1))
        } else {
            let name = input.trim();
            if consume(Key::Escape) {
                self.open = false;
            } else if consume(Key::Tab) {
                let index = self
                    .cursor()
                    .or_else(|| Symbol::exact_index(rows, name))
                    .unwrap_or(0);
                return Some(&rows[index]);
            } else if ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::Enter)) {
                if let Some(index) = self.cursor() {
                    input.clone_from(&rows[index].name);
                } else if rows
                    .get(1)
                    .is_some_and(|s| s.name.eq_ignore_ascii_case(name))
                    && Symbol::exact_index(rows, name).is_none()
                    && super::address::address(name).is_none()
                {
                    // Keep the choices open until the player identifies a bank or spelling.
                    consume(Key::Enter);
                    return None;
                }
                // The caller handles the normal Enter action exactly once.
                self.open = false;
            }
            return None;
        };
        self.selection = Some((target, rows[target].clone()));
        None
    }
}

pub(crate) fn entry(
    ui: &mut Ui,
    debugger: &DebuggerState,
    input: &mut String,
    width: f32,
    hint: &str,
) -> Response {
    let id = ui.next_auto_id().with("symbol");
    let picker_id = id.with("picker");
    let (mut picker, mut matches) = ui
        .data_mut(|d| d.remove_temp::<(Picker, search::Matches)>(picker_id))
        .unwrap_or_default();
    let mut chosen = None;
    let prior = picker.cursor();
    // A closed picker has no cached rows. Search again on edit, click or Down.
    if ui.memory(|m| m.has_focus(id))
        && (picker.open || ui.input(|i| i.key_pressed(Key::ArrowDown)))
    {
        chosen = picker
            .handle_keys(ui, matches.rows(debugger, input), input)
            .cloned();
    }
    let moved = picker.cursor() != prior;
    let mut field = ui.add(
        desktop::entry(input)
            .id(id)
            .font(egui::TextStyle::Monospace)
            .hint_text(hint)
            .desired_width(width),
    );
    if field.changed() || field.clicked() {
        picker = Picker {
            open: true,
            ..Default::default()
        };
    }
    if picker.open && chosen.is_none() && (field.has_focus() || field.lost_focus()) {
        let rows = matches.rows(debugger, input);
        if !rows.is_empty() && ui.is_rect_visible(field.rect) {
            chosen = popup(ui, &field, rows, &mut picker, moved).cloned();
        } else {
            picker.open = false;
        }
    }
    if let Some(symbol) = chosen {
        *input = symbol.name;
        field.mark_changed();
        field.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            let end = egui::text::CCursor::new(input.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
        }
        ui.ctx().request_repaint();
    } else if picker.open && field.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    tab: true,
                    escape: true,
                },
            )
        });
        ui.data_mut(|d| d.insert_temp(picker_id, (picker, matches)));
    }
    field
}

fn popup<'a>(
    ui: &Ui,
    field: &Response,
    rows: &'a [Symbol],
    picker: &mut Picker,
    moved: bool,
) -> Option<&'a Symbol> {
    let screen = ui.ctx().content_rect();
    let room = (field.rect.top() - screen.top()).max(screen.bottom() - field.rect.bottom());
    let frame = desktop::menu_frame(ui);
    let margin = frame.total_margin().sum();
    let row = desktop::BAR;
    let lines = ((room - margin.y - 2.0) / row)
        .floor()
        .min(VISIBLE_ROWS as f32);
    if lines < 1.0 {
        return None;
    }
    let height = lines * row;
    let width = (screen.width() - margin.x - 8.0).clamp(1.0, 324.0);
    if moved && let Some(index) = picker.cursor() {
        let top = index as f32 * row;
        picker.offset = picker.offset.clamp((top + row - height).max(0.0), top);
    }
    let mut chosen = None;
    let output = egui::Popup::from_response(field)
        .style(desktop::popup)
        .frame(frame)
        .width(width)
        .gap(2.0)
        .show(|ui| {
            ui.set_width(width);
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(height)
                .vertical_scroll_offset(picker.offset)
                .show_rows(ui, row, rows.len(), |ui, indices| {
                    for index in indices {
                        let symbol = &rows[index];
                        let address = format!("{:02X}:{:04X}", symbol.bank, symbol.addr);
                        let button = egui::Button::selectable(
                            picker.cursor() == Some(index),
                            RichText::new(&symbol.name).monospace(),
                        )
                        .shortcut_text(RichText::new(&address).monospace())
                        .truncate();
                        let response = ui.add_sized(vec2(ui.available_width(), row), button);
                        if response.clicked() {
                            chosen = Some(symbol);
                        } else if response.hovered() {
                            let width =
                                |s: &str| desktop::text_width(ui, egui::TextStyle::Monospace, s);
                            let padding =
                                2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
                            if width(&symbol.name) + width(&address) + padding
                                > response.rect.width()
                            {
                                response.on_hover_text(RichText::new(&symbol.name).monospace());
                            }
                        }
                    }
                });
            picker.offset = scroll.state.clamped_offset().y;
        });
    // A pointer press in the menu or on the scrollbar must not dismiss
    // the field before the matching release can select a row.
    if let Some(popup) = output
        && popup.response.contains_pointer()
        && ui.input(|i| i.pointer.any_down())
    {
        field.request_focus();
    }
    chosen
}
