use super::address::{address_label, address_range, hex_byte};
use super::debugger::{DebuggerPauseReason, DebuggerState};
use crate::desktop;
use eframe::egui;
use vibe_emu_core::watchpoints::Watchpoint;

/// Signal a change to the machine's rules only when the selected rule changes.
pub(crate) fn enable_button(
    ui: &mut egui::Ui,
    selected: Option<&mut Watchpoint>,
    enabled: bool,
) -> egui::Response {
    let mut response = ui.add_enabled(
        selected
            .as_ref()
            .is_some_and(|point| point.enabled != enabled),
        egui::Button::new(if enabled { "Enable" } else { "Disable" }),
    );
    if response.clicked()
        && let Some(point) = selected
        && point.enabled != enabled
    {
        point.enabled = enabled;
        response.mark_changed();
    }
    response
}

/// The editor stays separate from installed rules until Add or Update.
#[derive(Debug, Clone)]
struct Draft {
    address: String,
    byte: String,
    read: bool,
    write: bool,
    execute: bool,
    jump: bool,
    message: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            address: String::new(),
            byte: String::new(),
            read: false,
            write: true,
            execute: false,
            jump: false,
            message: String::new(),
        }
    }
}

// A generated address must still refer to the same byte when the .sym
// file also contains a label like CAFE. Ranges are always numeric.
fn draft_address(range: &std::ops::RangeInclusive<u16>) -> String {
    if range.start() == range.end() {
        format!("${:04X}", range.start())
    } else {
        address_label(range)
    }
}

impl From<&Watchpoint> for Draft {
    fn from(wp: &Watchpoint) -> Self {
        Self {
            address: draft_address(&wp.range),
            byte: wp
                .value_match
                .map(|v| format!("{v:02X}"))
                .unwrap_or_default(),
            read: wp.on_read,
            write: wp.on_write,
            execute: wp.on_execute,
            jump: wp.on_jump,
            message: wp.message.clone().unwrap_or_default(),
        }
    }
}

fn access_label(point: &Watchpoint, compact: bool) -> String {
    let mut text = String::new();
    for (checked, title, initial) in [
        (point.on_read, "Read", "R"),
        (point.on_write, "Write", "W"),
        (point.on_execute, "Exec", "X"),
        (point.on_jump, "Jump", "J"),
    ] {
        if checked {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(if compact { initial } else { title });
        }
    }
    text
}

#[derive(Default)]
pub(crate) struct Changes {
    pub updated: bool,
    pub memory: Option<u16>,
}

impl Draft {
    fn fields(&mut self, ui: &mut egui::Ui, debugger: &DebuggerState, focus: bool) -> (bool, bool) {
        ui.horizontal_wrapped(|ui| {
            let address = desktop::labeled(ui, "Address", 136.0, |ui| {
                super::symbol_input::entry(
                    ui,
                    debugger,
                    &mut self.address,
                    136.0,
                    "Range or symbol",
                )
            })
            .on_hover_text("Hex address, inclusive range or symbol. Matches all banks.");
            if focus {
                desktop::focus_and_select(&address, &self.address);
            }
            let byte = desktop::labeled(ui, "Value", 44.0, |ui| {
                ui.add(
                    desktop::entry(&mut self.byte)
                        .desired_width(44.0)
                        .hint_text("Any"),
                )
            })
            .on_hover_text("Optional hex byte. Execute matches the instruction opcode.");
            let submit = desktop::submitted(&address) || desktop::submitted(&byte);
            if ui.available_rect_before_wrap().width() < 255.0 {
                ui.end_row();
            } else {
                ui.separator();
            }
            ui.checkbox(&mut self.read, "Read");
            ui.checkbox(&mut self.write, "Write");
            ui.checkbox(&mut self.execute, "Execute");
            ui.checkbox(&mut self.jump, "Jump")
                .on_hover_text("Break on a branch to this address");
            (submit, address.has_focus())
        })
        .inner
    }

    fn parse(&self, id: u32, debugger: &DebuggerState) -> Result<Watchpoint, &'static str> {
        let input = self.address.trim();
        let range = debugger
            .lookup_symbol(input)
            .map(|(_, a)| a..=a)
            .or_else(|| address_range(input))
            .ok_or("Enter a hex address, symbol or ascending range.")?;
        if !(self.read || self.write || self.execute || self.jump) {
            return Err("Choose at least one access type.");
        }
        let text = self.byte.trim();
        let value_match = if text.is_empty() {
            None
        } else {
            if self.jump {
                return Err("Jump targets have no byte. Clear the value or deselect Jump.");
            }
            Some(hex_byte(text).ok_or("Enter a hex byte from 00 to FF.")?)
        };
        let message = self.message.trim();
        Ok(Watchpoint {
            id,
            enabled: true,
            range,
            value_match,
            on_read: self.read,
            on_write: self.write,
            on_execute: self.execute,
            on_jump: self.jump,
            message: (!message.is_empty()).then(|| message.to_owned()),
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct WatchpointsState {
    points: Vec<Watchpoint>,
    selected: Option<usize>,
    draft: Draft,
    next_id: u32,
    reveal: bool,
    focus_address: bool,
}

impl WatchpointsState {
    pub fn points(&self) -> Vec<Watchpoint> {
        self.points.clone()
    }

    pub fn get(&self, id: u32) -> Option<&Watchpoint> {
        self.points.iter().find(|point| point.id == id)
    }

    /// Keep the editor's selection and pending text intact when a stop
    /// toggles a different rule. Rule IDs survive edits and list removals.
    pub fn set_enabled(&mut self, id: u32, enabled: bool) -> bool {
        if let Some(point) = self.points.iter_mut().find(|p| p.id == id)
            && point.enabled != enabled
        {
            point.enabled = enabled;
            return true;
        }
        false
    }

    fn select(&mut self, index: usize, reveal: bool) {
        self.selected = Some(index);
        self.draft = Draft::from(&self.points[index]);
        self.reveal = reveal;
    }

    pub fn reveal(&mut self, id: u32) -> bool {
        if let Some(index) = self.points.iter().position(|p| p.id == id) {
            self.select(index, true);
            return true;
        }
        false
    }

    pub fn prepare(&mut self, range: std::ops::RangeInclusive<u16>, write: bool) {
        self.selected = None;
        self.draft = Draft {
            address: draft_address(&range),
            read: !write,
            write,
            ..Default::default()
        };
    }

    fn clear(&mut self) {
        self.selected = None;
        self.draft = Draft::default();
        self.focus_address = true;
    }

    fn commit(&mut self, mut point: Watchpoint, replace: bool) -> bool {
        if replace && let Some(i) = self.selected {
            let old = &mut self.points[i];
            point.id = old.id;
            point.enabled = old.enabled;
            if point == *old {
                return false;
            }
            *old = point;
        } else {
            self.next_id = point.id;
            self.selected = Some(self.points.len());
            self.points.push(point);
            self.reveal = true;
        }
        true
    }

    fn editor(&mut self, ui: &mut egui::Ui, debugger: &DebuggerState) -> bool {
        let (mut submit, editing_address) =
            self.draft
                .fields(ui, debugger, std::mem::take(&mut self.focus_address));
        let selected = self.selected.is_some();
        let mut changed = false;
        let mut warning = None;
        ui.horizontal_wrapped(|ui| {
            let width = ui.available_width();
            let reserve = if selected { 312.0 } else { 122.0 };
            let field = ui.add(
                desktop::entry(&mut self.draft.message)
                    .desired_width(if width - reserve < 148.0 {
                        width - 16.0
                    } else {
                        (width - reserve).min(324.0)
                    })
                    .hint_text("Optional stop message"),
            );
            submit |= desktop::submitted(&field);
            let candidate = self.draft.parse(self.next_id + 1, debugger);
            let valid = candidate.is_ok();
            let apply = if selected { "Update" } else { "Add" };
            submit |= ui.add_enabled(valid, egui::Button::new(apply)).clicked();
            let copy = selected
                && ui
                    .add_enabled(valid, egui::Button::new("Add copy"))
                    .on_hover_text("Add the edited rule as a new watchpoint")
                    .clicked();
            match candidate {
                Ok(point) if submit || copy => changed |= self.commit(point, selected && !copy),
                Err(error)
                    if submit || (!editing_address && !self.draft.address.trim().is_empty()) =>
                {
                    warning = Some(error)
                }
                _ => {}
            }
            if let Some(i) = self.selected {
                let point = &mut self.points[i];
                let enable = !point.enabled;
                changed |= enable_button(ui, Some(point), enable).changed();
                if ui.button("Delete").clicked() {
                    self.points.remove(i);
                    self.clear();
                    changed = true;
                    warning = None;
                }
            }
            if ui
                .button("New")
                .on_hover_text("Clear the editor and keep all installed rules")
                .clicked()
            {
                self.clear();
                warning = None;
            }
        });
        if let Some(error) = warning {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        changed
    }

    /// All access rules are matched in the CPU address space across banks.
    /// Only assign a label when it names a fixed, unambiguous address.
    fn rows(&mut self, ui: &mut egui::Ui, debugger: &DebuggerState, changes: &mut Changes) {
        use desktop::table::{Column, Columns};
        let wide = ui.available_width() >= 510.0;
        let columns = [
            Column::mono("Address", 92.0),
            Column::text("Access", if wide { 154.0 } else { 65.0 }),
            Column::mono("Value", 55.0),
            Column::text("Message or symbol", 142.0),
        ];
        let table = Columns {
            columns: &columns,
            inset: 30.0,
            height: desktop::BAR,
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        let header = table.reserve_header(ui);
        let focus = ui.make_persistent_id("watchpoint-selection");
        let cursor = desktop::GridCursor::new(ui, focus, table.height, "Watchpoints");
        if let Some(next) = cursor.move_row(self.selected, self.points.len()) {
            self.select(next, true);
        }
        if let Some(i) = self.selected
            && let Some(point) = self.points.get_mut(i)
        {
            if cursor.key == Some(egui::Key::Enter) {
                changes.memory = Some(*point.range.start());
            }
            if cursor.focused(ui)
                && crate::shortcuts::consume(ui.ctx(), egui::Modifiers::NONE, egui::Key::Space)
            {
                point.enabled = !point.enabled;
                changes.updated = true;
            }
        }
        let mut body = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("watchpoint-list");
        if std::mem::take(&mut self.reveal)
            && let Some(n) = self.selected
        {
            body = cursor.reveal(ui, body, "watchpoint-list", n);
        }
        let body = body.show_rows(ui, table.height, self.points.len(), |ui, rows| {
            for i in rows {
                self.row(ui, table, i, debugger, changes, &cursor);
            }
        });
        table.header(ui, header, &body);
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        table: desktop::table::Columns<'_>,
        i: usize,
        debugger: &DebuggerState,
        changes: &mut Changes,
        cursor: &desktop::GridCursor,
    ) {
        let width = ui.available_width().max(320.0);
        let rect = ui.allocate_space(egui::vec2(width, table.height)).1;
        let (toggle, area) = rect.split_left_right_at_x(rect.left() + 26.0);
        let response = ui.interact(
            area,
            ui.make_persistent_id(("wp", self.points[i].id)),
            desktop::GridCursor::cell(),
        );
        if response.clicked() || response.secondary_clicked() {
            cursor.focus(ui);
            self.select(i, false);
        }
        let wp = &mut self.points[i];
        let addr = *wp.range.start();
        let access = access_label(wp, false);
        let value = wp
            .value_match
            .map_or_else(|| "Any".into(), |v| format!("${v:02X}"));
        let symbol = if (0x4000..0x8000).contains(&addr) {
            None
        } else {
            debugger.first_label_for(0, addr)
        };
        let message = wp.message.as_deref().or(symbol).unwrap_or_default();
        let address = address_label(&wp.range);
        let label = format!("{address}  {access}  {value}  {message}");
        if response.double_clicked() {
            changes.memory = Some(addr);
        }
        desktop::menu::context_menu(&response, |ui| {
            if ui.button("Show in memory").clicked() {
                changes.memory = Some(addr);
            }
            if ui.button("Copy address").clicked() {
                ui.ctx().copy_text(address.clone());
            }
        });
        desktop::paint_row(ui, i, &response, self.selected == Some(i));
        let highlight = matches!(debugger.pause_reason(), Some(DebuggerPauseReason::Watchpoint{id,..}) if id==wp.id);
        if highlight {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(3.0, table.height)),
                0,
                ui.visuals().warn_fg_color,
            );
        }
        let fields = [
            address,
            if ui.available_width() >= 510.0 {
                access
            } else {
                access_label(wp, true)
            },
            value,
            message.to_owned(),
        ];
        table.row(ui, rect, &fields, wp.enabled);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.selected == Some(i), &label)
        });
        response.on_hover_text(format!("{label}\nDouble-click to open Memory."));
        let checkbox = ui.put(
            toggle.shrink2(egui::vec2(3.0, 0.0)),
            egui::Checkbox::without_text(&mut wp.enabled),
        );
        checkbox.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::CheckBox,
                true,
                wp.enabled,
                format!("Enable {label}"),
            )
        });
        changes.updated |= checkbox.on_hover_text("Enable watchpoint").changed();
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, debugger: &DebuggerState) -> Changes {
        let mut changes = Changes::default();
        egui::ScrollArea::vertical()
            .id_salt("watchpoints")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                changes.updated = self.editor(ui, debugger);
                ui.separator();
                if self.points.is_empty() {
                    ui.weak("No watchpoints");
                } else {
                    ui.set_min_height(ui.min_size().y + 2.0 * desktop::BAR);
                    self.rows(ui, debugger, &mut changes);
                }
            });
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{Cartridge, GameBoy};

    #[test]
    fn invalid_edits_never_install_an_unfiltered_watchpoint() {
        let debugger = DebuggerState::default();
        let mut d = Draft {
            address: "$c000-0XC01F".into(),
            byte: "0x4a".into(),
            message: "  scroll  ".into(),
            ..Default::default()
        };
        let wp = d.parse(7, &debugger).unwrap();
        assert_eq!(wp.range, 0xc000..=0xc01f);
        assert_eq!(wp.value_match, Some(0x4a));
        assert_eq!(wp.message.as_deref(), Some("scroll"));
        for invalid in ["zz", "$", "100", "0X", "+a", "$0x22"] {
            d.byte = invalid.into();
            assert!(d.parse(7, &debugger).is_err());
        }
        d.jump = true;
        d.byte = "80".into();
        assert!(d.parse(7, &debugger).is_err());
        d.byte.clear();
        assert!(d.parse(7, &debugger).unwrap().on_jump);
        d.address = "C010-C00F".into();
        assert!(d.parse(7, &debugger).is_err());
        d.address = "C010".into();
        d.write = false;
        d.jump = false;
        assert!(d.parse(7, &debugger).is_err());
    }

    #[test]
    fn clicking_disable_and_enable_updates_the_running_watchpoint() {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR back to the watchpoint.
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(rom));
        let mut points = vec![Watchpoint {
            id: 1,
            enabled: true,
            range: 0x100..=0x100,
            on_execute: true,
            on_jump: false,
            on_read: false,
            on_write: false,
            value_match: None,
            message: None,
        }];
        gb.set_watchpoints(points.clone());
        assert_eq!(gb.step().hit.unwrap().id, 1);

        let ctx = egui::Context::default();
        let mut draw = |events, gb: &mut GameBoy| {
            let mut changed = false;
            let mut centers = [egui::Pos2::ZERO; 2];
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        for (i, enabled) in [false, true].into_iter().enumerate() {
                            let response = enable_button(ui, points.first_mut(), enabled);
                            centers[i] = response.rect.center();
                            changed |= response.changed();
                        }
                    });
                    if changed {
                        gb.set_watchpoints(points.clone());
                    }
                },
            )
            .textures_delta
            .clear();
            (centers, changed)
        };
        let (centers, _) = draw(vec![], &mut gb);
        for (button, expect_change, expect_hit) in
            [(0, true, false), (0, false, false), (1, true, true)]
        {
            let pos = centers[button];
            let mut changed = false;
            for pressed in [true, false] {
                let events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ];
                changed |= draw(events, &mut gb).1;
            }
            assert_eq!(changed, expect_change);
            assert_eq!(gb.step().hit.is_some(), expect_hit);
        }
    }
}
