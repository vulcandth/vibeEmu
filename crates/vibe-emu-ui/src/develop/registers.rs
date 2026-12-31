use super::*;

fn dot_counter(ui: &mut egui::Ui, start: &mut Option<u64>, now: u64, frame: u64) {
    if start.is_some_and(|start| start > now) {
        *start = None;
    }
    let title = if start.is_some() { "Elapsed" } else { "Total" };
    let dots = desktop::count(now - start.unwrap_or_default(), "dot", "dots");
    // Keep the buttons on their own row even at the first frame. Increasing
    // the dot count must never move a button while the user clicks it.
    ui.add(egui::Label::new(egui::RichText::new(format!("{title} {dots}")).monospace()).truncate())
        .on_hover_text(format!("Frame {frame}\nTotal {now} LCD dots"));
    ui.horizontal(|ui| {
        if ui.button("Reset Counter").clicked() {
            *start = Some(now);
        }
        if ui
            .add_enabled(start.is_some(), egui::Button::new("Show Total"))
            .clicked()
        {
            *start = None;
        }
    });
}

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
        let button_height = ui.spacing().interact_size.y;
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
                        self.value_editor =
                            Some(value_editor::Editor::register(ui.ctx(), reg, value));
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
            if dbg.mbc6.is_some() {
                ui.monospace(format!(
                    "{} {}",
                    dbg.rom_label(0x4000),
                    dbg.rom_label(0x6000)
                ));
            } else {
                ui.monospace(format!("ROM {:02X}", dbg.active_rom_bank));
            }
        });
        if flags != cpu.f
            && let Err(error) = self.apply_edit(
                ui.ctx(),
                value_editor::Edit::Register(RegisterId::AF, u16::from_be_bytes([cpu.a, flags])),
            )
        {
            self.problem = Some(Problem::Edit(error));
            ui.ctx().request_repaint();
        }
        ui.spacing_mut().interact_size.y = button_height;
        dot_counter(ui, &mut self.stopwatch_start, cpu.dots, ppu.frame_counter);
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
                        .mapped_label(snapshot, val)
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
                        if ui.button(format!("View Stack at ${addr:04X}")).clicked() {
                            self.show_memory(ui.ctx(), addr);
                        }
                        if ui.button(format!("View ${val:04X} in Memory")).clicked() {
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
