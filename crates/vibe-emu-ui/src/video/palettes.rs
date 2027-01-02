use super::atlas::outline;
use super::details::property;
use super::*;

const SWATCH: egui::Vec2 = egui::Vec2::splat(24.0);
const GAP: f32 = 4.0;
const ROW_LABEL: f32 = 22.0;
const COLORS: usize = 4;
const TABLE_WIDTH: f32 = ROW_LABEL + COLORS as f32 * (GAP + SWATCH.x);
const COLUMN_GAP: f32 = 16.0;
const COPY_HEX: &str = "Copy hex";
const COPY_RGB555: &str = "Copy RGB555";
const ACTION_GAP: f32 = 6.0;

/// Palette rows always run from index 0 on the left to index 3 on the
/// right. The outlines stay legible even for black and white swatches.
fn table(ui: &mut Ui, ppu: &PpuSnapshot, source: Source, selected: &mut (Source, usize, usize)) {
    ui.strong(if source == Source::Obj {
        "Sprites"
    } else {
        "Background"
    });
    ui.spacing_mut().item_spacing = egui::Vec2::splat(GAP);
    ui.horizontal(|ui| {
        ui.add_space(ROW_LABEL + GAP);
        for n in 0..COLORS {
            ui.add_sized(
                [SWATCH.x, 18.0],
                egui::Label::new(n.to_string()).selectable(false),
            );
        }
    });
    for p in 0..source.palettes(ppu) {
        ui.horizontal(|ui| {
            ui.add_sized(
                [ROW_LABEL, SWATCH.y],
                egui::Label::new(p.to_string()).selectable(false),
            );
            for n in 0..COLORS {
                let rgb = source.color(ppu, p, n);
                let value = (source, p, n);
                let title = format!("{} {p}  ·  Color {n}  ·  #{rgb:06X}", source.name());
                let (rect, resp) = ui.allocate_exact_size(SWATCH, Sense::click());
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

fn details(ui: &mut Ui, ppu: &PpuSnapshot, (source, p, n): (Source, usize, usize), width: f32) {
    let rgb = source.color(ppu, p, n);
    let swatch = color(rgb);
    let [r, g, b, _] = swatch.to_array();
    let hex = format!("#{rgb:06X}");
    let rgb555 = ppu.cgb.then(|| {
        let word = u16::from(r >> 3) | (u16::from(g >> 3) << 5) | (u16::from(b >> 3) << 10);
        format!("${word:04X}")
    });
    ui.strong(format!("{} {p}  ·  Color {n}", source.name()));
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 56.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, swatch);
    ui.painter()
        .rect_stroke(rect, 0, ui.visuals().window_stroke, StrokeKind::Inside);
    egui::Grid::new("palette-values")
        .spacing([9.0, 1.0])
        .min_col_width(36.0)
        .show(ui, |ui| {
            property(ui, "Hex", &hex);
            property(ui, "RGB", format!("{r}, {g}, {b}"));
            if let Some(text) = &rgb555 {
                property(ui, "RGB555", text);
            }
            if !ppu.native_color {
                property(ui, "Shade", source.mapping(ppu, p) >> (n * 2) & 3);
            }
        });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ACTION_GAP;
        if ui.button(COPY_HEX).clicked() {
            ui.ctx().copy_text(hex);
        }
        if let Some(text) = rgb555
            && ui.button(COPY_RGB555).clicked()
        {
            ui.ctx().copy_text(text);
        }
    });
}

impl Viewer {
    pub(super) fn palettes(&mut self, ui: &mut Ui, ppu: &PpuSnapshot) {
        let (source, p, n) = self.palette;
        self.palette = (source, p.min(source.palettes(ppu) - 1), n);
        let width = ui.available_width();
        let preview_width = (desktop::button_width(ui, &[COPY_HEX], 0.0)
            + ACTION_GAP
            + desktop::button_width(ui, &[COPY_RGB555], 0.0))
        .max(174.0);
        let selected = &mut self.palette;
        egui::ScrollArea::both().id_salt("palettes").show(ui, |ui| {
            let tables = |ui: &mut Ui, selected: &mut (Source, usize, usize)| {
                for source in [Source::Bg, Source::Obj] {
                    ui.vertical(|ui| {
                        ui.set_width(TABLE_WIDTH);
                        table(ui, ppu, source, selected);
                    });
                }
            };
            let pair_width = 2.0 * TABLE_WIDTH + COLUMN_GAP;
            if width >= pair_width {
                let inline = width >= pair_width + COLUMN_GAP + preview_width;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    tables(ui, selected);
                    if inline {
                        ui.vertical(|ui| details(ui, ppu, *selected, preview_width));
                    }
                });
                if !inline {
                    ui.separator();
                    details(ui, ppu, *selected, preview_width);
                }
            } else {
                details(ui, ppu, *selected, preview_width);
                ui.separator();
                tables(ui, selected);
            }
        });
    }
}
