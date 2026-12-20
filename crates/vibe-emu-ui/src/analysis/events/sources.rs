//! Per-device and per-register visibility. The tree and the compact popup
//! edit the same filter so detaching the viewer preserves selections.
use super::*;

impl Source {
    fn members(self) -> &'static [&'static str] {
        match self {
            Self::Lcd => &[
                "LCDC", "STAT", "SCX", "SCY", "LY", "LYC", "DMA", "BGP", "OBP0", "OBP1", "WX",
                "WY", "BCPS", "BCPD", "OCPS", "OCPD", "HDMA1", "HDMA2", "HDMA3", "HDMA4", "HDMA5",
                "VBK", "OPRI",
            ],
            Self::Sound => &[
                "NR10", "NR11", "NR12", "NR13", "NR14", "NR21", "NR22", "NR23", "NR24", "NR30",
                "NR31", "NR32", "NR33", "NR34", "NR41", "NR42", "NR43", "NR44", "NR50", "NR51",
                "NR52", "Wave", "PCM12", "PCM34",
            ],
            Self::Video => &["VRAM", "OAM"],
            Self::Timer => &["DIV", "TIMA", "TMA", "TAC", "SB", "SC"],
            Self::Memory => &["WRAM", "HRAM", "SRAM", "ROM", "Unusable"],
            Self::Interrupt => &[
                "VBlank IRQ",
                "STAT IRQ",
                "Timer IRQ",
                "Serial IRQ",
                "Joypad IRQ",
                "Canceled",
                "IF",
                "IE",
                "HALT",
                "Break",
            ],
            Self::Io => &["JOYP", "KEY1", "BOOT", "RP", "SVBK", "I/O"],
            Self::Mapper => &["Mapper"],
        }
    }

    pub(super) fn ink(self, ui: &egui::Ui, name: &str) -> Color32 {
        use crate::desktop::TraceColor;
        match name {
            "SCX" | "SCY" => TraceColor::Lime.ink(ui),
            "LY" | "LYC" => TraceColor::Violet.ink(ui),
            "HALT" => TraceColor::Cyan.ink(ui),
            "WRAM" | "HRAM" => TraceColor::Amber.ink(ui),
            "OAM" | "Break" => TraceColor::Pink.ink(ui),
            _ => self.color(ui),
        }
    }
}

impl Viewer {
    /// Selecting one child of a hidden group must not enable its siblings.
    /// Links from other tools act exactly like the corresponding checkbox.
    pub(super) fn enable_member(&mut self, source: Source, name: &'static str) {
        let on = &mut self.sources[source as usize];
        if !*on {
            self.hidden.extend(source.members().iter().copied());
            *on = true;
        }
        self.hidden.remove(name);
    }

    pub(super) fn source_tree(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong("Sources");
            for (name, value) in [("All", true), ("None", false)] {
                if ui.small_button(name).clicked() {
                    self.sources.fill(value);
                    self.hidden.clear();
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("source-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.spacing_mut().interact_size.y = 19.0;
                for source in Source::ALL {
                    let items = source.members();
                    let index = source as usize;
                    let on = self.sources[index];
                    let count = items.iter().filter(|s| !self.hidden.contains(**s)).count();
                    let mut all = on && count > 0;
                    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        ui.make_persistent_id(source.label()),
                        matches!(source, Source::Lcd | Source::Memory),
                    );
                    state
                        .show_header(ui, |ui| {
                            let group = egui::Checkbox::new(
                                &mut all,
                                egui::RichText::new(source.label()).strong(),
                            )
                            .indeterminate(on && count > 0 && count < items.len());
                            if ui.add(group).changed() {
                                self.sources[index] = all;
                                for name in items {
                                    self.hidden.remove(name);
                                }
                            }
                        })
                        .body(|ui| {
                            for &name in items {
                                let mut checked =
                                    self.sources[index] && !self.hidden.contains(name);
                                let label = egui::RichText::new(name).color(source.ink(ui, name));
                                if ui.checkbox(&mut checked, label).changed() {
                                    if checked {
                                        self.enable_member(source, name);
                                    } else {
                                        self.hidden.insert(name);
                                    }
                                }
                            }
                        });
                }
            });
    }
}
