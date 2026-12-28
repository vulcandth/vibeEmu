//! Optional parts of a disassembly row. Addresses used by navigation,
//! copying and breakpoint commands are independent of the visible columns.
use super::*;
use serde::{Deserialize, Serialize};
use ui::highlight::Colors;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Columns {
    address: bool,
    bank: bool,
    pub(super) bytes: bool,
    pub(super) hints: bool,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            address: true,
            bank: true,
            bytes: true,
            hints: true,
        }
    }
}

impl Columns {
    fn options(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.address, "Address");
        ui.add_enabled(
            self.address,
            egui::Checkbox::new(&mut self.bank, "Bank Prefix"),
        )
        .on_disabled_hover_text("Select Address first.");
        ui.checkbox(&mut self.bytes, "Instruction Bytes");
        ui.checkbox(&mut self.hints, "Value Hints")
            .on_hover_text("Register values and branch conditions");
        ui.separator();
        if ui
            .add_enabled(*self != Self::default(), egui::Button::new("Show All"))
            .clicked()
        {
            *self = Self::default();
        }
    }

    /// Only visible columns reserve space. Keep the stop marker in place and
    /// align mnemonics even when a row has fewer than three instruction bytes.
    pub(super) fn prefix(
        self,
        ui: &egui::Ui,
        colors: &Colors,
        marker: &str,
        point: BreakpointSpec,
        bytes: &[u8],
        data: bool,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        let prefix = if !self.address {
            format!("{marker} ")
        } else if self.bank {
            format!("{marker} {:02X}:{:04X}  ", point.bank, point.addr)
        } else {
            format!("{marker} {:04X}  ", point.addr)
        };
        colors.append(ui, &mut job, &prefix, Role::Plain);
        if self.bytes {
            for (offset, byte) in bytes.iter().enumerate() {
                let role = if data {
                    Role::Plain
                } else {
                    byte_role(bytes[0], offset)
                };
                colors.append(ui, &mut job, &format!("{byte:02X} "), role);
            }
            colors.append(
                ui,
                &mut job,
                &" ".repeat((3 - bytes.len()) * 3 + 1),
                Role::Plain,
            );
        }
        job
    }

    pub(super) fn hidden_details(self) -> bool {
        !(self.address && self.bank && self.bytes)
    }
}

impl VibeEmuApp {
    pub(crate) fn disassembly_columns_button(&mut self, ui: &mut egui::Ui) {
        let columns = &mut self.ui_config.disassembly_columns;
        let before = *columns;
        desktop::options(ui, "Columns", 170.0, |ui| columns.options(ui));
        if before != *columns {
            self.save_ui_config();
            ui.ctx().request_repaint();
        }
    }
}
