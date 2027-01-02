use super::*;
use ui::highlight::{Role, byte_role};

mod columns;
pub(crate) use columns::Columns;
mod operand;
use operand::Kind;

fn symbolicate(
    text: &mut String,
    target: Option<u16>,
    snapshot: &UiSnapshot,
    debugger: &DebuggerState,
) {
    if let Some(addr) = target {
        let literal = format!("${addr:04X}");
        if let Some(label) = debugger.mapped_label(snapshot, addr) {
            *text = text.replace(&literal, label);
        } else if let Some(port) = ui::ports::name(addr) {
            *text = text.replace(&literal, &format!("r{port}"));
        }
    }
}

impl VibeEmuApp {
    pub(super) fn request_address_input(&mut self) {
        // Navigation needs the current mapping, including when opened
        // from a frozen listing of a bank which has since switched out.
        if !self.paused {
            self.pause_for(DebuggerPauseReason::Inspection);
        }
        self.debugger_state.focus_address = true;
    }

    fn disassembly_controls(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        focus: egui::Id,
        floating: bool,
    ) {
        let tight = desktop::width_in_ems(ui, ui.available_width()) < 30.0;
        desktop::toolbar(ui, tight, |ui| {
            if !self.paused {
                let state = if self.focus_paused {
                    "Inactive"
                } else {
                    "Running"
                };
                let status = if tight && floating {
                    "Listing frozen".to_owned()
                } else {
                    format!("{state} · Listing frozen")
                };
                ui.weak(status)
                    .on_hover_text("Pause to see the current instruction and set breakpoints.");
                // Develop and the combined debugger have their own toolbar.
                if floating
                    && ui
                        .button("Pause")
                        .on_hover_text(format!(
                            "Pause at the current instruction ({})",
                            self.shortcut_text(ui.ctx(), Action::TogglePause)
                        ))
                        .clicked()
                {
                    self.pause();
                }
                if ui
                    .button("Go to…")
                    .on_hover_text(format!(
                        "Pause and go to an address or symbol ({})",
                        self.shortcut_text(ui.ctx(), Action::GoToAddress)
                    ))
                    .clicked()
                {
                    self.request_address_input();
                    ui.ctx().request_repaint();
                }
                self.disassembly_columns_button(ui);
                return;
            }
            if ui
                .add_enabled(self.debugger_state.can_go_back(), egui::Button::new("Back"))
                .clicked()
            {
                self.debugger_state.go_back(snapshot);
            }
            let width =
                desktop::room_before_buttons(ui, &["Go", "PC", "Columns"]).clamp(74.0, 158.0);
            let hint = if width < 150.0 {
                "Address"
            } else {
                "Address or symbol"
            };
            let response = crate::ui::symbol_input::entry(
                ui,
                &self.debugger_state,
                &mut self.goto_disasm_input,
                width,
                hint,
            );
            if std::mem::take(&mut self.debugger_state.focus_address) {
                desktop::focus_and_select(&response, &self.goto_disasm_input);
            }
            let response = response.on_hover_text(format!(
                "Go to address ({})",
                self.shortcut_text(ui.ctx(), Action::GoToAddress)
            ));
            if ui.button("Go").clicked() || desktop::submitted(&response) {
                if self
                    .debugger_state
                    .goto_address(&self.goto_disasm_input, snapshot)
                {
                    self.goto_disasm_input.clear();
                    ui.memory_mut(|m| m.request_focus(focus));
                } else {
                    desktop::focus_and_select(&response, &self.goto_disasm_input);
                }
            }
            if ui
                .button("PC")
                .on_hover_text("Go to the current instruction")
                .clicked()
            {
                self.debugger_state.go_to(
                    BreakpointSpec {
                        addr: snapshot.cpu.pc,
                        bank: snapshot.breakpoint_bank(snapshot.cpu.pc),
                    },
                    snapshot,
                );
            }
            self.disassembly_columns_button(ui);
        });
    }

    pub(super) fn draw_disassembly_pane(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Arc<UiSnapshot>,
        floating: bool,
    ) {
        // Keep both the instruction bytes and their bank mapping from the
        // same stop. A live register, video or memory refresh must not move
        // either copy of the listing while the game runs.
        if (self.paused || self.inspection.listing.is_none())
            && snapshot.debugger.mem_image.is_some()
        {
            self.inspection.listing = Some(snapshot.clone());
        }
        let listing = self.inspection.listing.clone();
        let live = listing.as_ref().unwrap_or(snapshot);
        if live.debugger.mem_image.is_none() {
            return self.wait_for_inspection(ui);
        }
        let pc = live.cpu.pc;
        let bank = live.breakpoint_bank(pc);
        let focus = ui.make_persistent_id("instructions");
        // A toolbar action may have just requested a pause. Do not consume
        // the stop's navigation request until its fresh sample is available.
        let frozen = !self.paused || !live.debugger.paused;
        self.disassembly_controls(ui, live, focus, floating);
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 18.0;
        ui.spacing_mut().button_padding = egui::vec2(1.0, 0.0);
        // Keep the same scroll area, symbols, cursor and gutter when
        // running. Yield navigation keys to the game and disable edits.
        desktop::GridCursor::suspend_while(ui, focus, frozen);
        if frozen {
            // The text remains a useful reference. Keep its contrast even
            // though the rows no longer accept edits or keyboard focus.
            let opacity = ui.opacity();
            ui.disable();
            ui.set_opacity(opacity * 0.86);
        }
        let height = ui
            .text_style_height(&egui::TextStyle::Monospace)
            .max(ui.spacing().interact_size.y);
        let stride = height + ui.spacing().item_spacing.y;
        let keyboard = desktop::GridCursor::new(ui, focus, stride, "Disassembly");
        if keyboard.key == Some(egui::Key::ArrowLeft) {
            self.debugger_state.go_back(live);
        }
        // Each viewport follows independently; one panel must not consume another
        // panel's follow request. Manual Go still takes precedence in this frame.
        let follow_id = ui.scope_id().with("last-disassembly-pc");
        let changed = ui.data_mut(|data| {
            let previous = data.get_temp::<(u16, BankMatch)>(follow_id);
            data.insert_temp(follow_id, (pc, bank));
            previous != Some((pc, bank))
        });
        let pending = if frozen {
            None
        } else {
            self.debugger_state.take_pending_scroll(live)
        };
        if self.debugger_state.cursor().is_none() {
            self.debugger_state
                .set_cursor(BreakpointSpec { addr: pc, bank });
        }
        // Only the listing follows a bank-qualified cursor. PC, Back and
        // unqualified Go commands resolve against the CPU's real mapping.
        let window = self.debugger_state.cursor().and_then(|p| p.preview(live));
        let Some(view) = self.inspection.code_view.image(live, window, &self.gb) else {
            // The worker still owns the cartridge. Retry the same jump
            // when the instruction rows can actually be laid out.
            if pending.is_some() {
                self.debugger_state.request_scroll_to_cursor();
            }
            return self.wait_for_inspection(ui);
        };
        let snapshot = view.as_ref();
        let mem = snapshot.debugger.mem_image.as_ref().unwrap();
        let target = pending.or_else(|| changed.then_some(pc));
        let cursor = self
            .debugger_state
            .cursor()
            .filter(|p| p.mapped(snapshot))
            .map(|p| p.addr);
        let origin = self
            .debugger_state
            .watchpoint_origin()
            .filter(|&addr| !snapshot.debugger.previewing(addr));
        let selection = cursor.or(target).unwrap_or(pc);
        let pc_anchor = if snapshot.at_pc(pc) { pc } else { selection };
        let rows = self.debugger_state.disassembly_rows(
            snapshot,
            mem.as_slice(),
            [pc_anchor, selection, origin.unwrap_or(pc_anchor)],
        );
        let row_for = |addr| rows.partition_point(|&(a, label)| a < addr || a == addr && label);
        let current = row_for(selection);
        let moved = keyboard.move_row(Some(current), rows.len()).map(|row| {
            // Labels are separate display rows. Never land the instruction
            // cursor there, even when paging through consecutive symbols.
            if rows[row].1 {
                if row < current && row > 0 {
                    row - 1
                } else {
                    row + 1
                }
            } else {
                row
            }
        });
        if let Some(index) = moved {
            let addr = rows[index].0;
            self.debugger_state.set_cursor(BreakpointSpec {
                addr,
                bank: snapshot.breakpoint_bank(addr),
            });
        }
        let target_row = target.map(row_for);
        let colors = self.ui_config.debugger_colors.clone();
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let cell = ui.fonts_mut(|f| f.glyph_width(&mono, '0')).max(1.0);
        let columns = self.ui_config.disassembly_columns;
        let capacity = ((ui.available_width()
            - 16.0
            - ui.spacing().item_spacing.x
            - ui.spacing().scroll.bar_width
            - 6.0)
            / cell) as usize;
        let mut scroll = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("disasm_scroll");
        if let Some(row) = moved {
            scroll = keyboard.reveal(ui, scroll, "disasm_scroll", row);
        } else if let Some(row) = target_row {
            scroll = scroll.vertical_scroll_offset(
                (row as f32 - (ui.available_height() / (2.0 * stride)).floor()).max(0.0) * stride,
            );
        }
        scroll.show_rows(ui, height, rows.len(), |ui, range| {
            for index in range {
                let (addr, label_row) = rows[index];
                let bp = BreakpointSpec {
                    addr,
                    bank: snapshot.breakpoint_bank(addr),
                };
                if label_row {
                    let name = self
                        .debugger_state
                        .mapped_label(snapshot, addr)
                        .unwrap_or_default();
                    let (short_name, local) = label_name(name);
                    ui.horizontal(|ui| {
                        ui.set_min_height(height);
                        // Labels do not have a breakpoint target. Let global
                        // names use the whole row and indent locals one cell.
                        if local {
                            ui.add_space(cell);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{short_name}:"))
                                    .monospace()
                                    .strong()
                                    .size(mono.size)
                                    .background_color(if local {
                                        egui::Color32::TRANSPARENT
                                    } else {
                                        ui.visuals().faint_bg_color
                                    })
                                    .color(colors.color(ui, Role::Symbol)),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        )
                        .on_hover_text(name);
                    });
                    continue;
                }
                let bytes = [
                    mem[addr as usize],
                    mem[addr.wrapping_add(1) as usize],
                    mem[addr.wrapping_add(2) as usize],
                ];
                let is_data = self.debugger_state.display_data(snapshot, addr, bytes[0]);
                let (text, len, target) = if is_data {
                    (format!("db ${:02X}", bytes[0]), 1, None)
                } else {
                    let (mut text, len, operand_target) = ui::disasm::decode_sm83(&bytes, addr);
                    symbolicate(&mut text, operand_target, snapshot, &self.debugger_state);
                    (
                        text,
                        len,
                        operand::target(snapshot, addr, bytes, operand_target),
                    )
                };
                let is_pc = snapshot.at_pc(addr);
                let selected = cursor == Some(addr);
                let wildcard = BreakpointSpec {
                    bank: BankMatch::Any,
                    addr,
                };
                let selected_any = selected && self.debugger_state.cursor() == Some(wildcard);
                let gutter_point = if selected_any
                    || (self.debugger_state.has_breakpoint(&bp).is_none()
                        && self.debugger_state.has_breakpoint(&wildcard).is_some())
                {
                    wildcard
                } else {
                    bp
                };
                let marker = if is_pc {
                    ">"
                } else if origin == Some(addr) {
                    "!"
                } else {
                    " "
                };
                let display_point = if selected_any { wildcard } else { bp };
                let line_bytes = &bytes[..len as usize];
                let mut job =
                    columns.prefix(ui, &colors, marker, display_point, line_bytes, is_data);
                if is_data {
                    colors.append(ui, &mut job, &text, Role::Symbol);
                } else {
                    colors.instruction(ui, &mut job, &text, bytes[0]);
                }
                // These values come from the snapshot, never a device read.
                // Indirect addresses and flags are only meaningful at PC.
                let hint = if is_data {
                    None
                } else {
                    operand::hint(snapshot, addr, bytes[0], target)
                };
                let padding = 18_usize.saturating_sub(text.chars().count()).max(2);
                if columns.hints
                    && let Some(note) = &hint
                    && job.text.chars().count() + padding + 2 + note.len() <= capacity
                {
                    job.append(
                        &format!("{}; {note}", " ".repeat(padding)),
                        0.0,
                        egui::TextFormat {
                            font_id: egui::TextStyle::Monospace.resolve(ui.style()),
                            color: ui.visuals().weak_text_color(),
                            ..Default::default()
                        },
                    );
                }
                if is_pc || selected {
                    let background = if is_pc {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().faint_bg_color
                    };
                    for section in &mut job.sections {
                        section.format.background = background;
                    }
                }
                ui.horizontal(|ui| {
                    let enabled = self.debugger_state.has_breakpoint(&gutter_point);
                    let (gutter, response) = ui
                        .allocate_exact_size(egui::vec2(16.0, height), desktop::GridCursor::cell());
                    if response.hovered() || enabled.is_some() {
                        let center = gutter.center();
                        let red = ui.visuals().error_fg_color;
                        if enabled == Some(true) {
                            ui.painter().circle_filled(center, 4.5, red);
                        } else {
                            ui.painter().circle_stroke(center, 4.5, (1.3, red));
                        }
                    }
                    let tooltip =
                        if gutter_point.bank == BankMatch::Any && bp.bank != BankMatch::Any {
                            "Toggle breakpoint in all banks (F2)"
                        } else {
                            "Toggle breakpoint (F2)"
                        };
                    if response.on_hover_text(tooltip).clicked() {
                        self.debugger_state.set_cursor(gutter_point);
                        keyboard.focus(ui);
                        self.debugger_state.toggle_breakpoint(gutter_point);
                    }
                    let response = ui.add(
                        egui::Label::new(job)
                            .wrap_mode(egui::TextWrapMode::Extend)
                            .sense(desktop::GridCursor::cell()),
                    );
                    if response.clicked() || response.secondary_clicked() {
                        self.debugger_state.set_cursor(bp);
                        keyboard.focus(ui);
                    }
                    if columns.hidden_details() || hint.is_some() {
                        response.clone().on_hover_ui(|ui| {
                            if columns.hidden_details() {
                                ui.monospace(format!(
                                    "{:02X}:{addr:04X}  {}",
                                    display_point.bank,
                                    ui::disasm::format_bytes(line_bytes)
                                ));
                            }
                            if let Some(note) = &hint {
                                ui.label(format!("Current snapshot   {note}"));
                            }
                        });
                    }
                    let follow = target.map(|t| BreakpointSpec {
                        addr: t.address,
                        bank: snapshot.breakpoint_bank(t.address),
                    });
                    // Absolute loads point at data. Calls and branches point
                    // at instructions, including code executing from RAM.
                    let data = target.is_some_and(|t| t.kind != Kind::Code);
                    let activate = index == current
                        && matches!(keyboard.key, Some(egui::Key::Enter | egui::Key::ArrowRight));
                    if (response.double_clicked() || activate)
                        && let Some(dest) = follow
                    {
                        if data {
                            self.show_memory_point(ui.ctx(), dest, live);
                        } else {
                            self.debugger_state.go_to(dest, live);
                        }
                    }
                    crate::desktop::menu::context_menu(&response, |ui| {
                        if let Some(dest) = follow
                            && ui
                                .button(format!("View ${:04X} in Memory", dest.addr))
                                .clicked()
                        {
                            self.show_memory_point(ui.ctx(), dest, live);
                        }
                        if let Some(t) = target
                            && matches!(t.kind, Kind::Read | Kind::Write)
                            && let Some(dest) = follow
                            && ui.button(format!("Watch ${:04X}…", dest.addr)).clicked()
                        {
                            self.prepare_watchpoint(dest.addr..=dest.addr, t.kind == Kind::Write);
                        }
                        if let Some(dest) = follow
                            && ui.button(format!("Follow ${:04X}", dest.addr)).clicked()
                        {
                            self.debugger_state.go_to(dest, live);
                        }
                        if ui
                            .button(if is_data {
                                "View Byte in Memory"
                            } else {
                                "View Instruction Bytes"
                            })
                            .clicked()
                        {
                            self.show_memory_point(ui.ctx(), bp, live);
                        }
                        if self.debugger_state.is_data(snapshot, addr)
                            && ui.button("Clear Data Mark").clicked()
                        {
                            self.debugger_state.mark_data(snapshot, addr, addr, false);
                        }
                        if !is_data && ui.button("Time from Here…").clicked() {
                            self.analysis.time_from(bp);
                            self.develop_layout.pending_focus =
                                Some(develop_layout::Panel::Profiler);
                        }
                        if ui.button("Copy Bytes").clicked() {
                            ui.ctx().copy_text(ui::disasm::format_bytes(line_bytes));
                        }
                        if ui
                            .button(if is_data {
                                "Copy Data Line"
                            } else {
                                "Copy Instruction"
                            })
                            .clicked()
                        {
                            ui.ctx()
                                .copy_text(format!("{:02X}:{addr:04X}  {text}", bp.bank));
                        }
                        ui.separator();
                        for action in [
                            Action::ToggleBreakpoint,
                            Action::EditBreakpoint,
                            Action::RunToCursor,
                            Action::JumpToCursor,
                        ] {
                            self.action_button(ui, shortcuts::debug_label(action), action);
                        }
                    });
                });
            }
        });
    }
}

fn label_name(name: &str) -> (&str, bool) {
    name.find('.')
        .map_or((name, false), |dot| (&name[dot..], true))
}

#[cfg(test)]
mod tests {
    #[test]
    fn rgbds_local_labels_keep_their_short_name() {
        assert_eq!(super::label_name("DelayFrame"), ("DelayFrame", false));
        assert_eq!(super::label_name("DelayFrame.wait"), (".wait", true));
    }
}
