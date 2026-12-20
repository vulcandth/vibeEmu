use super::atlas::outline;
use super::*;

/// Palette rows always run from index 0 on the left to index 3 on the
/// right. The outlines stay legible even for black and white swatches.
fn table(ui: &mut Ui, ppu: &PpuSnapshot, source: Source, selected: &mut (Source, usize, usize)) {
    ui.strong(if source == Source::Obj {
        "Sprites"
    } else {
        "Background"
    });
    let size = vec2(40.0, 24.0);
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    ui.horizontal(|ui| {
        ui.add_space(26.0);
        for n in 0..4 {
            ui.add_sized(
                [size.x, 18.0],
                egui::Label::new(n.to_string()).selectable(false),
            );
        }
    });
    for p in 0..source.palettes(ppu) {
        ui.horizontal(|ui| {
            ui.add_sized(
                [22.0, size.y],
                egui::Label::new(p.to_string()).selectable(false),
            );
            for n in 0..4 {
                let rgb = source.color(ppu, p, n);
                let value = (source, p, n);
                let title = format!("{} {p}  ·  Color {n}  ·  #{rgb:06X}", source.name());
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, *selected == value, &title)
                });
                if resp.clicked() {
                    *selected = value;
                }
                let painter = ui.painter();
                painter.rect_filled(rect, 0, color(rgb));
                if *selected == value {
                    outline(painter, rect);
                } else {
                    let stroke = if resp.hovered() || resp.has_focus() {
                        Stroke::new(2.0, ui.visuals().hyperlink_color)
                    } else {
                        ui.visuals().window_stroke
                    };
                    painter.rect_stroke(rect, 0, stroke, StrokeKind::Inside);
                }
                resp.on_hover_text(title);
            }
        });
    }
}

fn details(ui: &mut Ui, ppu: &PpuSnapshot, (source, p, n): (Source, usize, usize)) {
    let rgb = source.color(ppu, p, n);
    let swatch = color(rgb);
    let [r, g, b, _] = swatch.to_array();
    let hex = format!("#{rgb:06X}");
    ui.strong(format!("{} {p}  ·  Color {n}", source.name()));
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(174.0, 56.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, swatch);
    ui.painter()
        .rect_stroke(rect, 0, ui.visuals().window_stroke, StrokeKind::Inside);
    ui.horizontal(|ui| {
        ui.monospace(&hex);
        if ui.button("Copy hex").clicked() {
            ui.ctx().copy_text(hex);
        }
    });
    ui.monospace(format!("RGB  {r}, {g}, {b}"));
    if ppu.cgb {
        let word = u16::from(r >> 3) | (u16::from(g >> 3) << 5) | (u16::from(b >> 3) << 10);
        let text = format!("${word:04X}");
        ui.horizontal(|ui| {
            ui.monospace(&text);
            if ui.button("Copy RGB555").clicked() {
                ui.ctx().copy_text(text);
            }
        });
    }
    if !ppu.native_color {
        let shade = source.mapping(ppu, p) >> (n * 2) & 3;
        ui.label(format!("Monochrome shade {shade}"));
    }
    if source == Source::Obj && n == 0 {
        ui.weak("Color 0 is transparent on sprites.");
    }
}

impl Viewer {
    pub(super) fn palettes(&mut self, ui: &mut Ui, ppu: &PpuSnapshot) {
        let (source, p, n) = self.palette;
        self.palette = (source, p.min(source.palettes(ppu) - 1), n);
        let width = ui.available_width();
        let selected = &mut self.palette;
        egui::ScrollArea::both().id_salt("palettes").show(ui, |ui| {
            let tables = |ui: &mut Ui, selected: &mut (Source, usize, usize)| {
                for source in [Source::Bg, Source::Obj] {
                    ui.vertical(|ui| {
                        ui.set_width(212.0);
                        table(ui, ppu, source, selected);
                    });
                }
            };
            if width >= 680.0 {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    tables(ui, selected);
                    ui.vertical(|ui| details(ui, ppu, *selected));
                });
            } else if width >= 468.0 {
                ui.horizontal_top(|ui| tables(ui, selected));
                ui.separator();
                details(ui, ppu, *selected);
            } else {
                details(ui, ppu, *selected);
                ui.separator();
                tables(ui, selected);
            }
        });
    }
}
