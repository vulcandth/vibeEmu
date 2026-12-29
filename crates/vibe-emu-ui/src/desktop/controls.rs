//! Reusable fields for property sheets, toolbars and the debugger.
use super::{BAR, Icon, egui, popup};
use egui::{Align, Color32, ComboBox, Key, Layout, Modifiers, Response, Shape, Stroke, Ui, vec2};

pub fn entry(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .align(egui::Align2::LEFT_CENTER)
        .margin(egui::Margin::symmetric(6, 2))
        .min_size(vec2(0.0, 22.0))
}

/// Reclaim horizontal padding before wrapping a toolbar onto another line.
/// Keep the button height, text size and the rest of the panel unchanged.
pub fn toolbar<R>(
    ui: &mut Ui,
    tight: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.horizontal_wrapped(|ui| {
        if tight {
            ui.spacing_mut().button_padding.x = 4.0;
            ui.spacing_mut().item_spacing.x = 4.0;
        }
        body(ui)
    })
}

/// Keep neighboring controls still when a live value changes. Size for
/// representative wide values in the active font. egui shows the full
/// string on hover if an exceptional value exceeds that space.
pub fn readout(ui: &mut Ui, text: impl Into<egui::WidgetText>, samples: &[&str]) -> Response {
    let width = super::label_width(ui, samples) + 2.0;
    let size = vec2(width, ui.spacing().interact_size.y);
    ui.add_sized(size, egui::Label::new(text).truncate())
}

/// Use only to the left of a control. Headings above inputs, readouts and
/// the text of a checkbox are not field prompts.
fn field_text(label: &str) -> String {
    format!("{label}:")
}

pub fn field_width(ui: &Ui, label: &str) -> f32 {
    super::text_width(ui, egui::TextStyle::Body, &field_text(label)).ceil()
}

pub fn field_label(ui: &mut Ui, label: &str) -> Response {
    ui.label(field_text(label))
}

/// Reserve a label and its control as one item in a wrapping toolbar.
pub fn labeled<R>(ui: &mut Ui, label: &str, width: f32, control: impl FnOnce(&mut Ui) -> R) -> R {
    labeled_column(ui, label, 0.0, width, control)
}

/// Align related form fields when a narrow toolbar wraps to another row.
pub fn labeled_column<R>(
    ui: &mut Ui,
    label: &str,
    minimum: f32,
    width: f32,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let text = field_width(ui, label);
    let size = vec2(
        text.max(minimum) + ui.spacing().item_spacing.x + width,
        ui.spacing().interact_size.y,
    );
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        let label = field_label(ui, label);
        if label.rect.width() < minimum {
            ui.add_space(minimum - label.rect.width());
        }
        control(ui)
    })
    .inner
}

/// A small persistent sheet of related controls. Toggling one checkbox
/// leaves the others available until Escape or a click outside.
pub fn options(ui: &mut Ui, title: &str, width: f32, body: impl FnOnce(&mut Ui)) -> Response {
    let button = ui.button(title);
    egui::Popup::from_toggle_button_response(&button)
        .frame(egui::Frame::popup(ui.style()).inner_margin(8))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let screen = ui.ctx().content_rect().size();
            ui.set_width(width.min(screen.x - 24.0));
            ui.set_max_height((screen.y - 32.0).max(100.0));
            ui.spacing_mut().item_spacing.y = 5.0;
            body(ui);
        });
    button
}

/// A text field submits on Enter only when that same edit releases focus.
/// A click into another field may also end editing, but must not commit it.
pub fn submitted(field: &Response) -> bool {
    // A successful Go may immediately focus a table whose Enter also
    // follows an operand or edits a byte. Dispatch this key only once.
    field.lost_focus()
        && field
            .ctx
            .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
}

/// An icon-only control still needs a name for keyboard and screen reader users.
pub fn step_button(ui: &mut Ui, icon: Icon, enabled: bool, label: &str) -> Response {
    let response = ui.add_enabled(enabled, egui::Button::new(icon.atom()));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.on_hover_text(label)
}

pub(super) const MOVEMENT: [Key; 8] = [
    Key::ArrowUp,
    Key::ArrowLeft,
    Key::ArrowDown,
    Key::ArrowRight,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
];

/// A single-key binding must not take a key from a focused control.
pub fn widget_key(key: Key) -> bool {
    MOVEMENT.contains(&key)
        || matches!(
            key,
            Key::Tab
                | Key::Enter
                | Key::Escape
                | Key::Space
                | Key::Backspace
                | Key::Delete
                | Key::ShiftLeft
                | Key::ShiftRight
        )
}

/// Keep navigation in the active grid, yielding to any open popup.
pub fn navigation_key(ui: &Ui, id: egui::Id) -> Option<Key> {
    if !ui.memory(|m| m.has_focus(id)) || egui::Popup::is_any_open(ui.ctx()) {
        return None;
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                vertical_arrows: true,
                horizontal_arrows: true,
                escape: true,
                ..Default::default()
            },
        )
    });
    MOVEMENT
        .into_iter()
        .chain([Key::Enter, Key::Escape])
        .find(|&key| crate::shortcuts::consume(ui.ctx(), Modifiers::NONE, key))
}

pub fn triangle(ui: &Ui, center: egui::Pos2, direction: egui::Direction, color: Color32) {
    let points = match direction {
        egui::Direction::TopDown => [(-4.0, -2.0), (4.0, -2.0), (0.0, 2.0)],
        egui::Direction::BottomUp => [(-4.0, 2.0), (4.0, 2.0), (0.0, -2.0)],
        egui::Direction::LeftToRight => [(-2.0, -4.0), (-2.0, 4.0), (2.0, 0.0)],
        egui::Direction::RightToLeft => [(2.0, -4.0), (2.0, 4.0), (-2.0, 0.0)],
    };
    ui.painter().add(Shape::convex_polygon(
        points.map(|(x, y)| center + vec2(x, y)).into(),
        color,
        Stroke::NONE,
    ));
}

/// Use the same continuous, edge-to-edge rows for every choice. Arrow keys
/// preview a row. Escape leaves the old selection intact, Enter commits it.
pub fn dropdown<T: Copy + PartialEq, S: AsRef<str>>(
    ui: &mut Ui,
    salt: &str,
    width: f32,
    value: &mut T,
    options: &[(T, S)],
) -> Response {
    let start = *value;
    let selected = options.iter().position(|(k, _)| *k == start);
    let label = selected.map_or("Custom", |i| options[i].1.as_ref());
    let screen = ui.ctx().content_rect();
    let top = ui.available_rect_before_wrap().top();
    let bottom = top + ui.spacing().interact_size.y;
    let room = (top - screen.top()).max(screen.bottom() - bottom)
        - super::menu_frame(ui).total_margin().sum().y
        - 2.0;
    let height = (room / BAR).floor() * BAR;
    let cursor_id = ui.make_persistent_id(("choice-cursor", salt));
    // ComboBox::width is a minimum. Also constrain the trigger's allocation
    // so a long selection never pushes the next control beyond the window.
    let output = ui
        .allocate_ui_with_layout(
            vec2(width, ui.spacing().interact_size.y),
            Layout::left_to_right(Align::Center),
            |ui| {
                ComboBox::from_id_salt(salt)
                    .selected_text(label)
                    .width(width)
                    .truncate()
                    .height(height.max(BAR))
                    .icon(|ui, rect, v, _| {
                        triangle(
                            ui,
                            rect.center(),
                            egui::Direction::TopDown,
                            v.fg_stroke.color,
                        )
                    })
                    .popup_style(popup.into())
                    .show_ui(ui, |ui| {
                        if options.is_empty() {
                            return;
                        }
                        let prior = ui.data(|d| d.get_temp::<usize>(cursor_id));
                        let last = options.len() - 1;
                        let mut cursor = prior.or(selected).unwrap_or(0).min(last);
                        let enter = ui.input_mut(|i| {
                            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                                cursor = (cursor + 1).min(last);
                            }
                            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                                cursor = cursor.saturating_sub(1);
                            }
                            if i.consume_key(Modifiers::NONE, Key::Home) {
                                cursor = 0;
                            }
                            if i.consume_key(Modifiers::NONE, Key::End) {
                                cursor = last;
                            }
                            prior.is_some() && i.consume_key(Modifiers::NONE, Key::Enter)
                        });
                        ui.data_mut(|d| d.insert_temp(cursor_id, cursor));
                        // Let the list grow wider than a narrow field while keeping its
                        // rightmost text, scrollbar and border inside the viewport.
                        if ui.is_sizing_pass() {
                            ui.set_max_width(
                                (screen.width() - ui.spacing().scroll.allocated_width() - 6.0)
                                    .max(width),
                            );
                        }
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                            for (n, (v, text)) in options.iter().enumerate() {
                                let row = ui.selectable_label(cursor == n, text.as_ref());
                                if cursor == n && prior != Some(cursor) {
                                    row.scroll_to_me_animation(
                                        prior.is_none().then_some(Align::Center),
                                        egui::style::ScrollAnimation::none(),
                                    );
                                }
                                if row.clicked() || (enter && cursor == n) {
                                    *value = *v;
                                    ui.close();
                                }
                            }
                        });
                    })
            },
        )
        .inner;
    if output.inner.is_none() {
        ui.data_mut(|d| d.remove::<usize>(cursor_id));
    }
    let mut response = output.response;
    if start != *value {
        response.mark_changed();
    }
    response
}

pub fn choice<T: Copy + PartialEq, S: AsRef<str>>(
    ui: &mut Ui,
    name: &str,
    value: &mut T,
    options: &[(T, S)],
) {
    let label = field_label(ui, name);
    dropdown(ui, name, 185.0, value, options).labelled_by(label.id);
    ui.end_row();
}

/// Platform order for the two right-aligned actions. rfd uses GTK on Linux.
fn affirmative_last(os: egui::os::OperatingSystem) -> bool {
    matches!(
        os,
        egui::os::OperatingSystem::Mac | egui::os::OperatingSystem::Nix
    )
}

pub fn dialog_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text).min_size(vec2(80.0, BAR))
}

pub fn trailing_button(ui: &mut Ui, text: &str) -> bool {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add(dialog_button(text)).clicked()
    })
    .inner
}

/// Returns Some(true) for the primary action and Some(false) for dismissal.
pub fn actions(ui: &mut Ui, primary: &str, enabled: bool, dismiss: &str) -> Option<bool> {
    ui.add_space(4.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let last = affirmative_last(ui.ctx().os());
        let mut decision = None;
        for confirm in [last, !last] {
            let text = if confirm { primary } else { dismiss };
            let button = dialog_button(text);
            if ui.add_enabled(!confirm || enabled, button).clicked() {
                decision = Some(confirm);
            }
        }
        decision
    })
    .inner
}

/// Use a single opaque surface and inset for transient dialogs. egui handles
/// backdrop clicks, modal focus and returning Escape to an open popup first.
pub fn modal(ctx: &egui::Context, id: egui::Id) -> egui::Modal {
    egui::Modal::new(id).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(12))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::os::OperatingSystem as Os;
    #[test]
    fn dialog_order_follows_native_toolkits() {
        assert!(!affirmative_last(Os::Windows));
        assert!(affirmative_last(Os::Mac));
        assert!(affirmative_last(Os::Nix));
    }
}
