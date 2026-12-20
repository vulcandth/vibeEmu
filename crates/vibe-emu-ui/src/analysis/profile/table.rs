//! Sortable, virtualized profile rows with a shared header and fixed metrics.
use super::*;
use crate::desktop;
use egui::Direction;

impl Viewer {
    fn columns(&self, ui: &egui::Ui, report: &Report) -> Vec<(Column, f32)> {
        let calls = self.mode != Mode::Instructions;
        let mut columns = vec![
            (Column::Address, 94.0),
            (Column::Name, 0.0),
            (Column::Hits, 82.0),
            (Column::Own, 94.0),
        ];
        if calls {
            columns.push((Column::Total, 96.0));
        }
        columns.extend([
            (Column::Min, 80.0),
            (Column::Mean, 96.0),
            (Column::Peak, 80.0),
            (Column::Share, 144.0),
        ]);
        // Leave room for a permanent scroll bar and the sort arrow. Custom
        // system fonts can be wider than egui's fallback, even at the same DPI.
        let mut free = ui.available_width() - ui.spacing().scroll.allocated_width();
        let digits = report.dots.to_string().len();
        let font = TextStyle::Monospace.resolve(ui.style());
        let digit_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        for (column, width) in &mut columns {
            if *column == Column::Name {
                continue;
            }
            let caption = desktop::button_width(ui, &[column.label(self.mode)], 0.0) + 22.0;
            let chars = match column {
                Column::Address => 9,
                Column::Mean => digits + 3,
                Column::Share => 7,
                _ => digits,
            };
            *width = f32::max(*width, caption.max(chars as f32 * digit_width + 12.0)).ceil();
            free -= *width;
        }
        if ui.available_width() < 480.0 {
            // Keep a time value visible without horizontal scrolling even in
            // the narrowest tool window. The rest of the columns still scroll.
            let cost = if self.mode == Mode::Tree { 4 } else { 3 };
            columns.swap(2, cost);
            columns[1].1 = (ui.available_width()
                - ui.spacing().scroll.allocated_width()
                - columns[0].1
                - columns[2].1)
                .clamp(96.0, 180.0);
        } else {
            columns[1].1 = free.max(215.0);
        }
        columns
    }

    fn headings(&mut self, ui: &mut egui::Ui, columns: &[(Column, f32)]) {
        ui.horizontal(|ui| {
            for &(column, w) in columns {
                let text = match (column, self.mode) {
                    (Column::Name, Mode::Instructions) if w < 168.0 => "Instruction",
                    (Column::Name, Mode::Calls) if w < 168.0 => "Call site",
                    _ => column.label(self.mode),
                };
                let response = ui.add_sized([w, 22.0], egui::Button::new(text).corner_radius(0));
                if self.column == column {
                    let p = response.rect.right_center() - vec2(9.0, 0.0);
                    let direction = if self.descending {
                        Direction::TopDown
                    } else {
                        Direction::BottomUp
                    };
                    desktop::triangle(ui, p, direction, ui.visuals().hyperlink_color);
                }
                if response.on_hover_text(column.tip(self.mode)).clicked() {
                    self.descending = if self.column == column {
                        !self.descending
                    } else {
                        !matches!(column, Column::Name | Column::Address)
                    };
                    self.column = column;
                    self.rows = None;
                }
            }
        });
    }

    pub(super) fn table(
        &mut self,
        ui: &mut egui::Ui,
        report: &Report,
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().button_padding = vec2(4.0, 1.0);
        let columns = self.columns(ui, report);
        let width = columns.iter().map(|(_, w)| *w).sum::<f32>();
        let mut action = None;
        let scope = (self.mode as u8, self.routine.as_ref().map(|r| r.entry));
        egui::ScrollArea::horizontal()
            .id_salt(("profile_x", scope))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(width);
                self.headings(ui, &columns);
                self.ensure_rows(report, debugger);
                let rows = self.rows.as_deref().unwrap_or_default();
                if rows.is_empty() {
                    ui.label(self.empty_message());
                    return;
                }

                let height = (ui.text_style_height(&TextStyle::Monospace) + 5.0).max(21.0);
                let focus = ui.make_persistent_id(("profile-focus", scope));
                let cursor = desktop::GridCursor::new(ui, focus, height, "Profiler results");
                let salt = ("profile_y", scope);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(salt)
                    .auto_shrink([false, false]);
                if cursor.key.is_some() {
                    let current = self
                        .selected
                        .and_then(|key| rows.iter().position(|r| r.key() == key));
                    if let Some(next) = cursor.move_row(current, rows.len()) {
                        self.selected = Some(rows[next].key());
                        scroll = cursor.reveal(ui, scroll, salt, next);
                    } else if let Some(n) = current {
                        let row = &rows[n];
                        match cursor.key {
                            Some(egui::Key::Enter) => *intent = Some(Intent::Code(row.pc)),
                            Some(egui::Key::ArrowRight | egui::Key::ArrowLeft)
                                if self.filter.trim().is_empty() && row.has_children =>
                            {
                                if let Some(id) = row.node
                                    && self.collapsed.contains(&id)
                                        == (cursor.key == Some(egui::Key::ArrowRight))
                                {
                                    action = Some(TableAction::Toggle(id));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let table = Table {
                    cursor,
                    inspect: self.can_inspect(),
                    columns: &columns,
                    size: vec2(width, height),
                    debugger,
                    dots: report.dots.max(1),
                    highest: self.highest,
                    collapsed: self.filter.trim().is_empty().then_some(&self.collapsed),
                };
                scroll.show_rows(ui, table.size.y, rows.len(), |ui, range| {
                    for n in range {
                        if let Some(next) = table.row(ui, n, &rows[n], &mut self.selected, intent) {
                            action = Some(next);
                        }
                    }
                });
            });
        match action {
            Some(TableAction::Toggle(id)) => {
                if !self.collapsed.insert(id) {
                    self.collapsed.remove(&id);
                }
                self.rows = None;
            }
            Some(TableAction::Inspect(key)) => self.inspect(key),
            None => {}
        }
    }

    fn empty_message(&self) -> &'static str {
        if !self.filter.trim().is_empty() {
            "No matching rows."
        } else if self.mode == Mode::Callees {
            "No routines were called directly."
        } else if self.mode == Mode::Calls {
            "No call sites were observed."
        } else {
            "No instructions were executed."
        }
    }
}

enum TableAction {
    Toggle(usize),
    Inspect(Key),
}

struct Table<'a> {
    cursor: desktop::GridCursor,
    inspect: bool,
    columns: &'a [(Column, f32)],
    size: egui::Vec2,
    debugger: &'a DebuggerState,
    dots: u64,
    highest: u64,
    // Filtering temporarily expands matching paths, preserving the user's tree.
    collapsed: Option<&'a HashSet<usize>>,
}

impl Table<'_> {
    /// Defer changes to the row cache until the virtualized list has finished traversing it.
    fn row(
        &self,
        ui: &mut egui::Ui,
        n: usize,
        row: &Row,
        selected: &mut Option<Key>,
        intent: &mut Option<Intent>,
    ) -> Option<TableAction> {
        let (rect, response) = ui.allocate_exact_size(self.size, desktop::GridCursor::cell());
        let arrow = row.node.map(|_| {
            let indent = (row.depth as f32 * 14.0).min(self.columns[1].1 - 94.0);
            pos2(
                rect.left() + self.columns[0].1 + indent + 11.0,
                rect.center().y,
            )
        });
        let over_arrow = row.has_children
            && self.collapsed.is_some()
            && arrow
                .zip(response.hover_pos())
                .is_some_and(|(p, m)| (p.x - m.x).abs() < 10.0);
        let toggle = response.clicked() && over_arrow;
        if !toggle && (response.clicked() || response.secondary_clicked()) {
            *selected = Some(row.key());
            self.cursor.focus(ui);
        }
        if response.double_clicked() && !over_arrow {
            *intent = Some(Intent::Code(row.pc));
        }
        let mut action = row.node.filter(|_| toggle).map(TableAction::Toggle);
        desktop::menu::context_menu(&response, |ui| {
            if self.inspect && ui.button("Inspect routine").clicked() {
                action = Some(TableAction::Inspect(row.key()));
            }
            address_menu(ui, row.pc, self.debugger, intent);
            if let Some(caller) = row.caller
                && ui.button("Go to call site").clicked()
            {
                *intent = Some(Intent::Code(caller));
            }
        });
        desktop::paint_row(ui, n, &response, *selected == Some(row.key()));
        if let Some(p) = arrow
            && row.has_children
        {
            let closed = self
                .collapsed
                .zip(row.node)
                .is_some_and(|(set, id)| set.contains(&id));
            let direction = if closed {
                Direction::LeftToRight
            } else {
                Direction::TopDown
            };
            let color = if over_arrow {
                ui.visuals().hyperlink_color
            } else {
                ui.visuals().text_color()
            };
            desktop::triangle(ui, p, direction, color);
        }
        let mut x = rect.left();
        for &(column, w) in self.columns {
            let mut cell = Rect::from_min_size(pos2(x, rect.top()), vec2(w, self.size.y))
                .shrink2(vec2(6.0, 0.0));
            if column == Column::Name
                && let Some(p) = arrow
            {
                cell.min.x = p.x + 10.0;
            }
            row.paint_cell(ui, cell, column, self.dots, self.highest);
            x += w;
        }
        if over_arrow {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        } else {
            response.on_hover_ui(|ui| row.tooltip(ui));
        }
        action
    }
}

impl Row {
    fn tooltip(&self, ui: &mut egui::Ui) {
        ui.monospace(format!("{}   {}", format_address(self.pc), self.label));
        if let Some(caller) = self.caller {
            ui.monospace(format!("Caller  {}", format_address(caller)));
        }
        let stats = self.stats;
        ui.label(format!(
            "Min {}   ·   Mean {:.2}   ·   Max {} dots",
            stats.min,
            stats.mean(),
            stats.peak
        ));
        ui.weak("Double-click to open disassembly. Right-click for actions.");
    }

    fn paint_cell(&self, ui: &egui::Ui, cell: Rect, column: Column, dots: u64, highest: u64) {
        let s = self.stats;
        let painter = ui.painter_at(cell);
        let v = ui.visuals();
        let text = match column {
            Column::Address => format_address(self.pc),
            Column::Name => {
                return desktop::table::cell_text(
                    &painter,
                    cell,
                    &self.label,
                    TextStyle::Monospace.resolve(ui.style()),
                    v.text_color(),
                );
            }
            Column::Hits => s.hits.to_string(),
            Column::Own => s.own.to_string(),
            Column::Total => s.total.to_string(),
            Column::Min => s.min.to_string(),
            Column::Mean => format!("{:.2}", s.mean()),
            Column::Peak => s.peak.to_string(),
            Column::Share => {
                let bar = Rect::from_min_size(
                    cell.left_center() - vec2(0.0, 4.0),
                    vec2(cell.width() - 61.0, 8.0),
                );
                painter.rect_filled(bar, 1.0, v.window_stroke.color);
                let ratio = s.own as f32 / highest as f32;
                let mut fill = bar;
                fill.max.x = bar.left() + bar.width() * ratio;
                let color = if v.dark_mode {
                    egui::Color32::from_rgb(247, 126, 112)
                } else {
                    egui::Color32::from_rgb(190, 62, 49)
                };
                painter.rect_filled(fill, 1.0, color);
                format!("{:.2}%", 100.0 * s.own as f64 / dots as f64)
            }
        };
        let (pos, align) = if column == Column::Address {
            (cell.left_center(), Align2::LEFT_CENTER)
        } else {
            (cell.right_center(), Align2::RIGHT_CENTER)
        };
        let color = if column == Column::Address {
            v.hyperlink_color
        } else {
            v.text_color()
        };
        painter.text(
            pos,
            align,
            text,
            TextStyle::Monospace.resolve(ui.style()),
            color,
        );
    }
}
