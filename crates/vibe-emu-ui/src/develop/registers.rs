use super::*;

impl VibeEmuApp {
    pub(super) fn draw_state_panes(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        let cpu = &snapshot.cpu;
        let ppu = &snapshot.ppu;
        let dbg = &snapshot.debugger;

        let af = u16::from_be_bytes([cpu.a, cpu.f]);
        let bc = u16::from_be_bytes([cpu.b, cpu.c]);
        let de = u16::from_be_bytes([cpu.d, cpu.e]);
        let hl = u16::from_be_bytes([cpu.h, cpu.l]);

        ui.spacing_mut().item_spacing.y = 2.0;
        ui.spacing_mut().interact_size.y = 18.0;
        // Each value uses the same text origin and editing gesture.
        egui::Grid::new("cpu_registers")
            .num_columns(4)
            .min_col_width(34.0)
            .spacing([14.0, 1.0])
            .show(ui, |ui| {
                for (reg, value, name, other) in [
                    (RegisterId::AF, af, "LCDC", ppu.lcdc),
                    (RegisterId::BC, bc, "STAT", ppu.stat),
                    (RegisterId::DE, de, "LY", ppu.ly),
                    (RegisterId::HL, hl, "IE", dbg.ie_reg),
                    (RegisterId::SP, cpu.sp, "IF", dbg.if_reg),
                    (RegisterId::PC, cpu.pc, "IME", u8::from(cpu.ime)),
                ] {
                    ui.label(egui::RichText::new(format!("{reg:?}")).weak().monospace());
                    let label = egui::RichText::new(format!("{value:04X}"))
                        .monospace()
                        .color(ui.visuals().hyperlink_color);
                    let response = ui
                        .add(egui::Label::new(label).sense(egui::Sense::click()))
                        .on_hover_text(if self.paused {
                            "Double-click or right-click to edit"
                        } else {
                            "Pause to edit registers"
                        });
                    if (response.secondary_clicked() || response.double_clicked()) && self.paused {
                        self.value_editor = Some(value_editor::Editor::new(
                            ui.ctx(),
                            value_editor::Target::Register(reg),
                            value,
                        ));
                    }
                    ui.label(egui::RichText::new(name).weak().monospace());
                    ui.monospace(format!("{other:02X}"))
                        .on_hover_text(format!("{name}   %{other:08b}   {other}"));
                    ui.end_row();
                }
            });

        ui.add_space(4.0);

        let mut flags = cpu.f;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(self.paused, |ui| {
                for (bit, label) in [(0x80, "Z"), (0x40, "N"), (0x20, "H"), (0x10, "C")] {
                    let mut enabled = flags & bit != 0;
                    if ui.checkbox(&mut enabled, label).changed() {
                        flags ^= bit;
                    }
                }
            });
            ui.monospace(format!("ROM {:02X}", dbg.active_rom_bank));
        });
        if flags != cpu.f
            && let Err(error) = self.apply_edit(
                ui.ctx(),
                value_editor::Target::Register(RegisterId::AF),
                u16::from_be_bytes([cpu.a, flags]),
            )
        {
            self.problem = Some(Problem::Edit(error));
            ui.ctx().request_repaint();
        }
        if self.stopwatch_start.is_some_and(|start| start > cpu.dots) {
            self.stopwatch_start = None;
        }
        ui.horizontal_wrapped(|ui| {
            let dots = cpu.dots - self.stopwatch_start.unwrap_or_default();
            let title = if self.stopwatch_start.is_some() {
                "Elapsed"
            } else {
                "Total"
            };
            let label = if ui.available_width() >= 228.0 && dots < 1_000_000_000 {
                format!("{title} {dots} dots")
            } else {
                format!("{dots} dots")
            };
            ui.add(egui::Label::new(egui::RichText::new(label).monospace()).extend())
                .on_hover_text(format!(
                    "{title} {dots} LCD dots\nFrame {} · {} total LCD dots",
                    ppu.frame_counter, cpu.dots
                ));
            if ui
                .small_button("Zero")
                .on_hover_text("Measure LCD dots from this snapshot")
                .clicked()
            {
                self.stopwatch_start = Some(cpu.dots);
            }
            if self.stopwatch_start.is_some() && ui.small_button("Total").clicked() {
                self.stopwatch_start = None;
            }
        });
        ui.separator();
        self.breakpoint_editor(ui, snapshot);
        ui.separator();

        // Stack view
        ui.strong("Stack");

        let base = snapshot.debugger.stack_base;
        let bytes = &snapshot.debugger.stack_bytes;

        egui::ScrollArea::vertical()
            .id_salt("stack_view")
            .max_height(ui.available_height().clamp(75.0, 480.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, chunk) in bytes.as_chunks::<2>().0.iter().enumerate() {
                    let addr = base.wrapping_add((i as u16) * 2);
                    let val = u16::from_le_bytes(*chunk);
                    let point = BreakpointSpec {
                        addr: val,
                        bank: snapshot.breakpoint_bank(val),
                    };
                    let name = self
                        .debugger_state
                        .first_label_for_mapping(point.bank, val)
                        .unwrap_or("");
                    let text = format!("{addr:04X}: {val:04X}  {name}");
                    let response = ui.add(
                        egui::Label::new(egui::RichText::new(&text).monospace())
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if response.double_clicked() && self.paused {
                        self.show_code(ui.ctx(), point, snapshot);
                    }
                    crate::desktop::menu::context_menu(&response, |ui| {
                        if ui.button(format!("View stack at ${addr:04X}")).clicked() {
                            self.show_memory(ui.ctx(), addr);
                        }
                        if ui.button(format!("View ${val:04X} in memory")).clicked() {
                            self.show_memory(ui.ctx(), val);
                        }
                    });
                    response.on_hover_text(format!(
                        "{text}\nDouble-click while paused to follow the value as code."
                    ));
                }
            });
    }
}
