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

    fn color(self, name: &str) -> Color32 {
        use crate::desktop::TraceColor;
        let accent = match name {
            "SCX" | "SCY" => TraceColor::Lime,
            "LY" | "LYC" => TraceColor::Violet,
            "HALT" => TraceColor::Cyan,
            "WRAM" | "HRAM" => TraceColor::Amber,
            "OAM" | "Break" => TraceColor::Pink,
            _ => {
                return match self {
                    Self::Lcd => Color32::from_rgb(108, 196, 255),
                    Self::Video => Color32::from_rgb(110, 218, 175),
                    Self::Sound => Color32::from_rgb(220, 150, 255),
                    Self::Timer => Color32::from_rgb(255, 190, 84),
                    Self::Interrupt => Color32::from_rgb(255, 111, 133),
                    Self::Mapper => Color32::from_rgb(230, 215, 128),
                    Self::Io => Color32::from_rgb(180, 191, 215),
                    Self::Memory => Color32::from_rgb(106, 220, 230),
                };
            }
        };
        accent.color(true)
    }
}

/// Use the same swatch on both themes. Labels keep the normal text color
/// so a bright marker never needs to double as text on a light background.
pub(super) fn marker(event: &Event) -> Color32 {
    Source::of(event).color(register(event))
}

pub(super) fn swatch(ui: &egui::Ui, rect: Rect, color: Color32) {
    ui.painter()
        .rect(rect, 0., color, edge(color), egui::StrokeKind::Inside);
}

pub(super) fn edge(color: Color32) -> Stroke {
    Stroke::new(
        1.,
        Color32::from_rgb(color.r() / 2, color.g() / 2, color.b() / 2),
    )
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
                if ui.button(name).clicked() {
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
                                let color = source.color(name);
                                let chip = egui::Atom::paint(vec2(8., 12.), move |ui, args| {
                                    swatch(ui, args.rect, color);
                                });
                                if ui
                                    .add(egui::Checkbox::new(&mut checked, (chip, name)))
                                    .changed()
                                {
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
