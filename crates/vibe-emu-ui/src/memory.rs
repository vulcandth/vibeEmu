//! Selection, navigation and commands for every view of mapped memory.
use super::*;

#[derive(Default)]
pub(super) struct State {
    pub selection: Selection,
    goto: String,
    pub search: Option<String>,
    focus_search: bool,
    error: Option<String>,
    scroll_to: Option<usize>,
}

impl State {
    pub fn find(&mut self) {
        self.search.get_or_insert_default();
        self.focus_search = true;
        self.error = None;
    }
}

/// The cursor is the active end. Keep the anchor fixed when a selection
/// changes direction, including across a row or page boundary.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub cursor: u16,
    anchor: u16,
}

impl Selection {
    pub fn bounds(self) -> (u16, u16) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }

    fn contains(self, addr: u16) -> bool {
        let (start, end) = self.bounds();
        (start..=end).contains(&addr)
    }

    fn bytes(self, memory: &[u8]) -> &[u8] {
        let (start, end) = self.bounds();
        &memory[usize::from(start)..=usize::from(end)]
    }

    fn move_to(&mut self, addr: u16, extend: bool) {
        self.cursor = addr;
        if !extend {
            self.anchor = addr;
        }
    }

    fn copy(self, ctx: &egui::Context, memory: &[u8]) {
        ctx.copy_text(ui::disasm::format_bytes(self.bytes(memory)));
    }
}

fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (0x20..=0x7e).contains(&b) {
                char::from(b)
            } else {
                '.'
            }
        })
        .collect()
}

fn parse_pattern(input: &str) -> Option<Vec<Option<u8>>> {
    let s = input.trim();
    let pattern = if let Some(literal) = s.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        literal.bytes().map(Some).collect::<Vec<_>>()
    } else {
        let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.len().is_multiple_of(2) || !compact.is_ascii() {
            return None;
        }
        compact
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if pair == b"??" {
                    Some(None)
                } else {
                    ui::address::hex_byte(std::str::from_utf8(pair).ok()?).map(Some)
                }
            })
            .collect::<Option<Vec<_>>>()?
    };
    (!pattern.is_empty()).then_some(pattern)
}

/// Wrap the search cursor once. An individual match cannot straddle the
/// end of the displayed address space.
fn find_pattern(mem: &[u8], pattern: &[Option<u8>], cursor: u16, backwards: bool) -> Option<u16> {
    if pattern.is_empty() || pattern.len() > mem.len() {
        return None;
    }
    let cursor = usize::from(cursor) % mem.len();
    (1..=mem.len()).find_map(|n| {
        let start = (cursor + if backwards { mem.len() - n } else { n }) % mem.len();
        let block = mem.get(start..start + pattern.len())?;
        block
            .iter()
            .zip(pattern)
            .all(|(&b, &p)| p.is_none_or(|v| v == b))
            .then_some(start as u16)
    })
}

impl VibeEmuApp {
    fn edit_byte(&mut self, ctx: &egui::Context, addr: u16, value: u8) {
        if self.paused {
            self.value_editor = Some(value_editor::Editor::new(
                ctx,
                value_editor::Target::Byte(addr),
                u16::from(value),
            ));
        }
    }

    pub(super) fn draw_memory_viewer(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        let Some(mem) = snapshot.debugger.mem_image.as_ref() else {
            ui.weak("Waiting for memory…");
            ui.ctx().request_repaint_after(FRAME_TIME);
            return;
        };
        let focus_id = ui.make_persistent_id("memory-bytes");
        if self.paused {
            self.debugger_state.prepare_code_colors(snapshot);
        }
        self.memory_toolbar(ui, snapshot, mem.as_slice(), focus_id);
        self.memory_find_bar(ui, mem.as_slice());
        if let Some(error) = &self.memory.error {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
        ui.separator();

        self.memory_grid(ui, snapshot, mem.as_slice(), focus_id);
    }

    fn memory_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        mem: &[u8],
        focus_id: egui::Id,
    ) {
        ui.horizontal_wrapped(|ui| {
            let goto_resp = ui.add(
                crate::desktop::entry(&mut self.memory.goto)
                    .hint_text("Address or symbol")
                    .desired_width(140.0)
                    .font(egui::TextStyle::Monospace),
            );
            let submitted = crate::desktop::submitted(&goto_resp);
            if ui.button("Go").clicked() || submitted {
                let input = self.memory.goto.clone();
                self.memory.error = None;
                if let Some(addr) = self.parse_mem_viewer_address(&input, snapshot) {
                    self.select_memory(addr);
                    self.memory.goto.clear();
                    ui.memory_mut(|m| m.request_focus(focus_id));
                } else {
                    self.memory.error
                        .get_or_insert_with(|| "Unknown symbol or address".into());
                    desktop::focus_and_select(&goto_resp, &input);
                }
            }
            if ui
                .selectable_label(self.memory.search.is_some(), "Find…")
                .clicked()
            {
                if self.memory.search.take().is_some() {
                    self.memory.error = None;
                } else {
                    self.memory.find();
                }
            }
            ui.separator();
            let addr = self.memory.selection.cursor;
            let byte = mem[addr as usize];
            let (start, end) = self.memory.selection.bounds();
            if start == end {
                ui.monospace(format!("${addr:04X} = ${byte:02X}"))
                    .on_hover_text(format!(
                        "Decimal {byte}   Binary {byte:08b}   Signed {}\nShift-click or drag to select bytes.",
                        byte as i8
                    ));
                if ui
                    .add_enabled(self.paused, egui::Button::new("Edit byte…"))
                    .on_disabled_hover_text("Pause to edit memory")
                    .clicked()
                {
                    self.edit_byte(ui.ctx(), addr, byte);
                }
            } else {
                let count = usize::from(end) - usize::from(start) + 1;
                ui.monospace(format!("${start:04X}–${end:04X}  {count} bytes"));
                if ui.button("Copy bytes").clicked() {
                    self.memory.selection.copy(ui.ctx(), mem);
                }
            }
            if self.debugger_state.is_data(snapshot, addr) {
                ui.weak("Data").on_hover_text("This ROM byte is marked as data for this session.");
            }
            if ui
                .button("Watch…")
                .on_hover_text("Prepare a write watchpoint for the selected bytes")
                .clicked()
            {
                self.prepare_watchpoint(start..=end, true);
            }
            if let Some(port) = ui::ports::name(addr) {
                ui.colored_label(
                    self.ui_config
                        .debugger_colors
                        .color(ui, ui::highlight::Role::Symbol),
                    format!("r{port}"),
                );
            } else if ui.available_rect_before_wrap().width() > 80.0
                && let Some((label, offset)) = self.debugger_state.symbols().and_then(|sym| {
                    sym.nearest_label_for(self.bank_for_address(addr, snapshot), addr)
                })
                && (addr - offset) / 0x1000 == addr / 0x1000
            {
                let name = if offset == 0 {
                    label.to_owned()
                } else {
                    format!("{label}+${offset:X}")
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&name).monospace().color(
                            self.ui_config
                                .debugger_colors
                                .color(ui, ui::highlight::Role::Symbol),
                        ),
                    )
                    .truncate(),
                )
                .on_hover_text(name);
            }
        });
    }

    fn memory_find_bar(&mut self, ui: &mut egui::Ui, mem: &[u8]) {
        if let Some(query) = &mut self.memory.search {
            ui.horizontal_wrapped(|ui| {
                let response = ui.add(
                    crate::desktop::entry(query)
                        .desired_width(216.0)
                        .hint_text("3E ?? EA  or  \"text\"")
                        .char_limit(256),
                );
                if std::mem::take(&mut self.memory.focus_search) {
                    response.request_focus();
                }
                if response.changed() {
                    self.memory.error = None;
                }
                let submitted = crate::desktop::submitted(&response);
                let previous = ui.button("Previous").clicked();
                if ui.button("Next").clicked() || submitted || previous {
                    if let Some(pattern) = parse_pattern(query) {
                        if let Some(addr) =
                            find_pattern(mem, &pattern, self.memory.selection.cursor, previous)
                        {
                            self.memory.selection.move_to(addr, false);
                            self.memory.selection.anchor = addr + (pattern.len() - 1) as u16;
                            self.memory.scroll_to = Some(usize::from(addr) / 16);
                            self.memory.error = None;
                        } else {
                            self.memory.error = Some("No match in mapped memory".into());
                        }
                    } else {
                        self.memory.error = Some("Enter hex byte pairs, ?? or quoted text.".into());
                    }
                }
            });
        }
    }

    fn memory_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        mem: &[u8],
        addr: u16,
    ) {
        if ui.button("Copy address").clicked() {
            ui.ctx().copy_text(format!("${addr:04X}"));
        }
        let (start, end) = self.memory.selection.bounds();
        if ui
            .button(if start == end {
                "Copy byte"
            } else {
                "Copy bytes"
            })
            .clicked()
        {
            self.memory.selection.copy(ui.ctx(), mem);
        }
        if ui.button("Copy as text").clicked() {
            ui.ctx().copy_text(ascii(self.memory.selection.bytes(mem)));
        }
        if self.paused && snapshot.rom_range_bank(start, end).is_some() {
            let marked = (start..=end).all(|a| self.debugger_state.is_data(snapshot, a));
            let label = if marked {
                "Clear data mark"
            } else {
                "Mark as data"
            };
            if ui
                .button(label)
                .on_hover_text(
                    "Show the selected ROM bytes as data in Disassembly for this session.",
                )
                .clicked()
            {
                self.debugger_state.mark_data(snapshot, start, end, !marked);
            }
        }
        if ui.button("Watch writes…").clicked() {
            self.prepare_watchpoint(start..=end, true);
        }
        if ui.button("Disassemble here").clicked() {
            self.show_code(
                ui.ctx(),
                BreakpointSpec {
                    addr,
                    bank: snapshot.breakpoint_bank(addr),
                },
                snapshot,
            );
        }
    }

    fn memory_grid(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        mem: &[u8],
        focus_id: egui::Id,
    ) {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 18.0;
        // Render all rows - egui's ScrollArea handles virtualization
        // show_rows expects row_height_sans_spacing - it adds item_spacing.y internally
        let text_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let spacing = ui.spacing();
        let row_height_sans_spacing = text_height.max(spacing.interact_size.y);
        let row_height_with_spacing = row_height_sans_spacing + spacing.item_spacing.y;
        let bytes_per_row = 16usize;
        let total_rows = 0x10000usize.div_ceil(bytes_per_row);

        let mut cursor =
            desktop::GridCursor::new(ui, focus_id, row_height_with_spacing, "Memory bytes");
        let extend = cursor.extend_selection(ui);
        if cursor.take_copy(ui) {
            self.memory.selection.copy(ui.ctx(), mem);
        }
        let addr = self.memory.selection.cursor;
        let destination = match cursor.key {
            Some(egui::Key::ArrowLeft) => Some(if extend {
                addr.saturating_sub(1)
            } else {
                addr.wrapping_sub(1)
            }),
            Some(egui::Key::ArrowRight) => Some(if extend {
                addr.saturating_add(1)
            } else {
                addr.wrapping_add(1)
            }),
            Some(egui::Key::ArrowUp) => Some(if extend && addr < 16 {
                addr
            } else {
                addr.wrapping_sub(16)
            }),
            Some(egui::Key::ArrowDown) => Some(if extend && addr >= 0xfff0 {
                addr
            } else {
                addr.wrapping_add(16)
            }),
            Some(egui::Key::Home) => Some(addr & 0xfff0),
            Some(egui::Key::End) => Some(addr | 0x000f),
            Some(egui::Key::PageUp | egui::Key::PageDown) => cursor
                .move_row(Some(usize::from(addr) / bytes_per_row), total_rows)
                .map(|n| (n as u16) * 16 + addr % 16),
            Some(egui::Key::Enter) => {
                self.edit_byte(ui.ctx(), addr, mem[addr as usize]);
                None
            }
            _ => None,
        };
        let scroll_to_row = self.memory.scroll_to.take();

        let mut scroll_area = egui::ScrollArea::both()
            .id_salt("mem_viewer_scroll")
            .auto_shrink([false, false]);

        // Set scroll offset using the same row height that show_rows uses internally
        if let Some(dest) = destination {
            self.memory.selection.move_to(dest, extend);
            scroll_area = cursor.reveal(
                ui,
                scroll_area,
                "mem_viewer_scroll",
                usize::from(dest) / bytes_per_row,
            );
        } else if let Some(target_row) = scroll_to_row {
            let target_offset = target_row as f32 * row_height_with_spacing;
            scroll_area = scroll_area.vertical_scroll_offset(target_offset);
        }

        let drag_id = focus_id.with("selection-drag");
        let drag_pos = ui.input(|i| i.pointer.interact_pos());
        let mut dragging = ui.data(|data| data.get_temp::<bool>(drag_id).unwrap_or(false));
        let mut drag_target = None;
        scroll_area.show_rows(ui, row_height_sans_spacing, total_rows, |ui, row_range| {
            for row_idx in row_range {
                let row_addr = (row_idx * bytes_per_row) as u16;
                let region = self.mem_region_prefix(row_addr, snapshot);

                ui.horizontal(|ui| {
                    ui.monospace(format!("{}:{:04X}", region, row_addr));
                    ui.add_space(8.0);

                    for col in 0..bytes_per_row {
                        let addr = row_addr.wrapping_add(col as u16);
                        let byte = mem[addr as usize];

                        let is_cursor = addr == self.memory.selection.cursor;
                        let text = format!("{:02X}", byte);

                        let label = if self.memory.selection.contains(addr) {
                            egui::RichText::new(text)
                                .monospace()
                                .background_color(ui.visuals().selection.bg_fill)
                        } else {
                            egui::RichText::new(text).monospace()
                        };
                        let role = if self.paused {
                            self.debugger_state.memory_byte_role(snapshot, addr)
                        } else {
                            ui::highlight::Role::Plain
                        };
                        let label = label.color(self.ui_config.debugger_colors.color(ui, role));

                        let response = ui.add(
                            egui::Label::new(label)
                                .sense(desktop::GridCursor::cell() | egui::Sense::drag()),
                        );
                        if response.clicked()
                            || response.drag_started_by(egui::PointerButton::Primary)
                        {
                            self.memory
                                .selection
                                .move_to(addr, ui.input(|i| i.modifiers.shift));
                            cursor.focus(ui);
                            dragging |= response.drag_started_by(egui::PointerButton::Primary);
                        } else if response.secondary_clicked() {
                            if !self.memory.selection.contains(addr) {
                                self.memory.selection.move_to(addr, false);
                            }
                            cursor.focus(ui);
                        }
                        if let Some(p) = drag_pos
                            && ui.clip_rect().contains(p)
                            && response
                                .rect
                                .expand2(ui.spacing().item_spacing * 0.5)
                                .contains(p)
                        {
                            drag_target = Some(addr);
                        }
                        if response.double_clicked() {
                            self.edit_byte(ui.ctx(), addr, byte);
                        }
                        if is_cursor && (destination.is_some() || scroll_to_row.is_some()) {
                            response.scroll_to_me(None);
                        }

                        desktop::menu::context_menu(&response, |ui| {
                            self.memory_context_menu(ui, snapshot, mem, addr)
                        });
                        if col == 7 {
                            ui.add_space(4.0);
                        }
                    }

                    ui.add_space(8.0);

                    let first = usize::from(row_addr);
                    ui.monospace(ascii(&mem[first..first + bytes_per_row]));
                });
            }
        });
        if dragging {
            if let Some(addr) = drag_target {
                self.memory.selection.move_to(addr, true);
            }
            let held = ui.input(|i| i.pointer.primary_down());
            ui.data_mut(|data| data.insert_temp(drag_id, held));
        }
    }

    pub(super) fn prepare_watchpoint(&mut self, range: std::ops::RangeInclusive<u16>, write: bool) {
        self.watchpoints.prepare(range, write);
        self.develop_layout.pending_focus = Some(develop_layout::Panel::Watchpoints);
    }

    pub(super) fn select_memory(&mut self, addr: u16) {
        self.select_memory_range(addr..=addr);
    }

    pub(super) fn select_memory_range(&mut self, range: std::ops::RangeInclusive<u16>) {
        let (start, end) = range.into_inner();
        self.memory.selection.move_to(end, false);
        self.memory.selection.move_to(start, true);
        self.memory.scroll_to = Some(usize::from(start) / 16);
        self.memory.error = None;
    }

    fn parse_mem_viewer_address(&mut self, input: &str, snapshot: &UiSnapshot) -> Option<u16> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }

        // Try parsing as bank:address format (e.g., 00:c000 or 05:4200)
        if let Some((bank_str, addr_str)) = trimmed.split_once(':')
            && let (Some(bank), Some(addr)) = (
                ui::address::hex_word(bank_str),
                ui::address::address(addr_str),
            )
        {
            // The bytes shown belong to the CPU's active mapping.
            if bank != self.bank_for_address(addr, snapshot) {
                self.memory.error = Some("The memory viewer shows the currently mapped bank. Select an address in that bank.".into());
                return None;
            }
            return Some(addr);
        }

        if let Some(addr) = ui::address::address(trimmed) {
            return Some(addr);
        }

        // Try symbol lookup
        if let Some(sym) = self.debugger_state.symbols()
            && let Some((bank, addr)) = sym.lookup_name(trimmed)
        {
            if bank != self.bank_for_address(addr, snapshot) {
                self.memory.error = Some(format!("Bank {bank:02X} is not mapped at ${addr:04X}."));
                return None;
            }
            return Some(addr);
        }

        None
    }

    fn mem_region_prefix(&self, addr: u16, snapshot: &UiSnapshot) -> String {
        match addr {
            0x0000..=0x3FFF => format!("RO{:02X}", snapshot.debugger.lower_rom_bank),
            0x4000..=0x7FFF => {
                let bank = snapshot.debugger.active_rom_bank;
                format!("RO{:02X}", bank)
            }
            0x8000..=0x9FFF => format!("VR{:02X}", snapshot.debugger.vram_bank),
            0xA000..=0xBFFF if !snapshot.debugger.sram_enabled => "SR--".to_string(),
            0xA000..=0xBFFF => format!("SR{:02X}", snapshot.debugger.sram_bank),
            0xC000..=0xCFFF => "WR00".to_string(),
            0xD000..=0xDFFF => {
                let bank = snapshot.debugger.wram_bank.max(1);
                format!("WR{:02X}", bank)
            }
            0xE000..=0xFDFF => "ECHO".to_string(),
            0xFE00..=0xFE9F => "OAM ".to_string(),
            0xFEA0..=0xFEFF => "----".to_string(),
            0xFF00..=0xFF7F => "I/O ".to_string(),
            0xFF80..=0xFFFE => "HRAM".to_string(),
            0xFFFF => "IE  ".to_string(),
        }
    }

    fn bank_for_address(&self, addr: u16, snapshot: &UiSnapshot) -> u16 {
        match addr {
            0x0000..=0x3FFF => snapshot.debugger.lower_rom_bank,
            0x4000..=0x7FFF => snapshot.debugger.active_rom_bank,
            0x8000..=0x9FFF => snapshot.debugger.vram_bank.into(),
            0xA000..=0xBFFF => snapshot.debugger.sram_bank.into(),
            0xC000..=0xCFFF => 0,
            0xD000..=0xDFFF => snapshot.debugger.wram_bank.into(),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_wraps_once_and_supports_wildcards_and_text() {
        let data = b"ABCAXC";
        let hex = parse_pattern("41 ?? 43").unwrap();
        assert_eq!(find_pattern(data, &hex, 0, false), Some(3));
        assert_eq!(find_pattern(data, &hex, 0, true), Some(3));
        assert_eq!(find_pattern(data, &hex, 3, false), Some(0));
        assert_eq!(
            find_pattern(data, &parse_pattern("\"ABC\"").unwrap(), 0, true),
            Some(0)
        );
        assert_eq!(
            find_pattern(data, &parse_pattern("434142").unwrap(), 0, true),
            None
        );
        assert_eq!(
            find_pattern(data, &parse_pattern("414243").unwrap(), 3, true),
            Some(0)
        );
        for invalid in ["", "0", "??0", "XX", "💡", "\u{22}\u{22}"] {
            assert!(parse_pattern(invalid).is_none());
        }
    }
}
