//! Shared layout, hit targets and scroll limits for desktop menus.
use super::{Icon, egui, popup};

pub fn context_menu(response: &egui::Response, content: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::context_menu(response)
        .style(popup)
        .show(|ui| popup_body(ui, content));
}

pub fn menu_button(
    ui: &mut egui::Ui,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    use egui::containers::menu::{MenuButton, MenuConfig};
    MenuButton::new(title)
        .config(MenuConfig::new().style(popup))
        .ui(ui, |ui| popup_body(ui, content))
        .0
}

fn popup_body(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let room = ui.ctx().content_rect().size() - egui::Vec2::splat(12.0);
    scroll(ui, room, content);
}

/// The measured size from an earlier frame can be too small after a resize,
/// or once the menu acquires a solid scrollbar. Budget for both axes afresh.
pub fn scroll(ui: &mut egui::Ui, room: egui::Vec2, content: impl FnOnce(&mut egui::Ui)) {
    let room = room.max(egui::vec2(24.0, 40.0));
    ui.set_max_height(room.y);
    if ui.is_sizing_pass() {
        ui.set_max_width(room.x);
    } else {
        ui.set_max_width(room.x.min(ui.max_rect().width()));
    }
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    let area = egui::ScrollArea::vertical()
        .max_height(room.y)
        .show(ui, |ui| {
            content(ui);
            // Popup navigation considers every enabled command, including
            // rows outside this scroll area. Reveal a newly focused command
            // once, without fighting later wheel or scrollbar movement.
            if let Some(id) = ui.memory(|m| m.focused())
                && let Some(row) = ui.ctx().read_response(id)
                && row.layer_id == ui.layer_id()
                && row.gained_focus()
            {
                row.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
            }
        });
    if area.content_size.y > room.y.ceil() {
        // Include the scrollbar on the sizing pass, before it first appears.
        let width = area.content_size.x + ui.spacing().scroll.allocated_width();
        ui.set_min_width(width.min(room.x));
    }
}

pub const SEPARATOR: f32 = 9.0;

/// Tighten every row equally if a short player would otherwise hide one
/// or two items. Preserve space around icons and larger system fonts.
pub fn fit_rows(ui: &mut egui::Ui, rows: usize, separators: usize) {
    if rows == 0 {
        return;
    }
    let room = ui.max_rect().height() - separators as f32 * SEPARATOR;
    // At 1× and 2× the neighboring menu may also need room for a solid
    // scrollbar and a check mark. Reclaim padding before clipping names.
    let width = ui.ctx().content_rect().width();
    if width < 350.0 {
        ui.spacing_mut().button_padding.x = if super::width_in_ems(ui, width) < 23.0 {
            2.0
        } else {
            4.0
        };
    }
    // egui rounds each button margin to whole points. Round down first so
    // a fractional line height cannot add an extra point to every row.
    let line = ui.text_style_height(&egui::TextStyle::Button);
    let padding = ((room / rows as f32).floor() - line) * 0.5;
    ui.spacing_mut().button_padding.y = padding.floor().clamp(0.0, 1.0);
    let minimum = (line + 2.0 * ui.spacing().button_padding.y).max(19.0);
    let visible = rows.min((room / minimum).floor() as usize).max(1);
    ui.spacing_mut().interact_size.y = (room / visible as f32)
        .floor()
        .clamp(minimum.min(super::BAR), super::BAR);
}

/// Navigate the top level only. egui handles vertical movement and entering
/// and leaving children. Do not steal Left when focus is in a submenu.
pub fn bar_navigation(
    ui: &egui::Ui,
    titles: impl Iterator<Item = &'static str> + Clone,
) -> Option<usize> {
    use egui::{Key, Modifiers, Popup, containers::menu::MenuState};
    let mut titles = titles.enumerate();
    let len = titles.clone().count();
    let (index, title) =
        titles.find(|&(_, title)| Popup::is_id_open(ui.ctx(), ui.make_persistent_id(title)))?;
    let popup = ui.make_persistent_id(title);
    let child = MenuState::from_id(ui.ctx(), popup, |m| m.open_item);
    let key = |key| crate::shortcuts::consume(ui.ctx(), Modifiers::NONE, key);
    if let Some(child) = child {
        let focus = ui
            .memory(|m| m.focused())
            .and_then(|id| ui.ctx().read_response(id));
        if focus.is_none_or(|r| r.layer_id.id == child) {
            return None;
        }
    }
    if key(Key::ArrowLeft) {
        Some((index + len - 1) % len)
    } else if child.is_none() && key(Key::ArrowRight) {
        Some((index + 1) % len)
    } else {
        None
    }
}

/// Use the same popup for a click, a mnemonic and horizontal navigation.
/// A stationary mouse over a previous title must not undo a keyboard move.
pub fn bar_item(
    ui: &mut egui::Ui,
    title: &str,
    activate: bool,
    content: impl FnOnce(&mut egui::Ui),
) {
    use egui::{Button, FocusDirection, Popup};
    let id = ui.make_persistent_id(title);
    let focus = id.with("enter-menu");
    if activate {
        Popup::open_id(ui.ctx(), id);
        ui.data_mut(|data| data.insert_temp(focus, true));
    }
    let mut button = Button::new(title);
    let open = Popup::is_id_open(ui.ctx(), id);
    if open {
        button = button.fill(ui.visuals().widgets.open.weak_bg_fill);
    }
    let response = ui.add(button);
    let bar = ui.make_persistent_id("open-menu");
    if !open
        && response.hovered()
        && !response.clicked()
        && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO)
        && let Some(previous) = ui.data(|d| d.get_temp::<egui::Id>(bar))
        && Popup::is_id_open(ui.ctx(), previous)
    {
        Popup::open_id(ui.ctx(), id);
    }
    let bounds = ui.ctx().content_rect();
    let room = egui::vec2(bounds.width(), bounds.bottom() - response.rect.bottom())
        - super::menu_frame(ui).total_margin().sum();
    Popup::menu(&response).id(id).style(popup).show(|ui| {
        ui.data_mut(|data| data.insert_temp(bar, id));
        if !ui.is_sizing_pass()
            && ui
                .data_mut(|data| data.remove_temp::<bool>(focus))
                .is_some()
        {
            ui.memory_mut(|m| {
                m.request_focus(response.id);
                m.move_focus(FocusDirection::Down);
            });
        }
        scroll(ui, room, content);
    });
}

pub fn command_button<'a>(
    ui: &egui::Ui,
    label: &'a str,
    shortcut: &'a str,
    icon: Icon,
) -> egui::Button<'a> {
    let text_width = [label, shortcut]
        .into_iter()
        .map(|text| super::text_width(ui, egui::TextStyle::Button, text))
        .sum::<f32>();
    // Reserve an explicit gap as well as both text columns. A one-item menu
    // otherwise sizes itself too narrowly for a long shortcut such as Ctrl+Comma.
    // One 16 pt icon, a 5 pt gutter and at least 12 pt before the shortcut.
    // An empty shortcut atom still takes two gutters in egui, which would
    // force short filenames to wrap in a 320 pt window.
    let gap = if shortcut.is_empty() { 21.0 } else { 33.0 };
    let width = text_width + gap + 2.0 * ui.spacing().button_padding.x;
    let limit = ui
        .max_rect()
        .width()
        .min(ui.ctx().content_rect().width() - 16.0);
    let button = egui::Button::new((icon.atom(), label))
        .gap(5.0)
        .min_size(egui::vec2(width.min(limit), 0.0));
    if shortcut.is_empty() {
        button
    } else {
        button.shortcut_text(shortcut)
    }
}

/// Plain context menus have no icon column.
pub fn text_submenu(
    ui: &mut egui::Ui,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    cascade(ui, title, egui::Button::new(title), content)
}

pub fn submenu(
    ui: &mut egui::Ui,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    cascade(
        ui,
        title,
        egui::Button::new((Icon::Blank.atom(), title)).gap(5.0),
        content,
    )
}

/// Keep egui's own hover, focus and arrow-key handling. Only adjust the
/// popup anchor: the hit target is the row, but the child must clear the
/// *whole* parent, including a scrollbar to the right of that row.
fn cascade(
    ui: &mut egui::Ui,
    title: &str,
    button: egui::Button<'_>,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    use egui::containers::menu::{self, MenuState, SubMenu, SubMenuButton};

    if !menu::is_in_menu(ui) {
        return menu_button(ui, title, content);
    }
    let id = SubMenu::id_from_widget_id(ui.next_auto_id());
    let (open, root) = MenuState::from_ui(ui, |state, root| {
        (state.open_item == Some(id), root.unique_id)
    });
    let mut button = button.right_text(SubMenuButton::arrow_atom(None));
    if open {
        button = button.fill(ui.visuals().widgets.open.weak_bg_fill);
    }
    let response = ui.add(button);
    let parent = ui
        .ctx()
        .read_response(root)
        .map_or(response.rect, |r| r.rect);
    let screen = ui.ctx().content_rect();
    // SubMenu offsets its anchor by the parent frame, even if the parent
    // uses egui's default style. Only the child uses our compact menu inset.
    let margin = egui::Frame::menu(ui.style()).total_margin().sum();
    let config = menu::MenuConfig::find(ui).style(popup);
    let side_room = (parent.left() - screen.left()).max(screen.right() - parent.right());
    let room = egui::vec2(
        side_room - config.submenu_gap - 1.0,
        screen.bottom() - parent.top(),
    ) - super::menu_frame(ui).total_margin().sum();

    // Start level with the invoking row when possible. Slide the popup up
    // before introducing a scrollbar, keeping the menu bar accessible.
    let height = egui::Popup::from_response(&response)
        .id(id)
        .get_expected_size()
        .map_or(0.0, |size| size.y);
    let top = (response.rect.top() - margin.y * 0.5)
        .min(screen.bottom() - height)
        .max(parent.top());
    let mut anchor = response.clone();
    // SubMenu adds half the frame on every side of the anchor.
    anchor.interact_rect.min = egui::pos2(parent.left(), top) + margin * 0.5;
    anchor.interact_rect.max.x = parent.right() - margin.x * 0.5;
    SubMenu::new().config(config).show(ui, &anchor, |ui| {
        scroll(ui, room, content);
    });
    response
}
