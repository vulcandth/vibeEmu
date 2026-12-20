//! Shared column geometry for the debugger's read-only tables. Widgets
//! (enable switches, context menus, navigation) belong to the caller.
use eframe::egui::{
    Color32, FontId, Painter, Rect, Sense, Ui, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

/// Left-align a single-line value, keeping a complete final glyph even in
/// a narrow inspector. The row's tooltip supplies the unabridged details.
pub fn cell_text(painter: &Painter, cell: Rect, text: &str, font: FontId, color: Color32) {
    if !cell.is_positive() || !cell.intersects(painter.clip_rect()) {
        return;
    }
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(cell.width());
    let galley = painter.layout_job(job);
    let position = pos2(cell.left(), cell.center().y - galley.size().y * 0.5);
    painter.galley(position, galley, color);
}

#[derive(Clone, Copy)]
pub struct Column {
    name: &'static str,
    width: f32,
    mono: bool,
}

impl Column {
    pub const fn text(name: &'static str, width: f32) -> Self {
        Self {
            name,
            width,
            mono: false,
        }
    }
    pub const fn mono(name: &'static str, width: f32) -> Self {
        Self {
            name,
            width,
            mono: true,
        }
    }
}

/// Both the pinned header and body use this geometry. The final column
/// expands to fill the row. The inset leaves room for e.g. an enable box.
#[derive(Clone, Copy)]
pub struct Columns<'a> {
    pub columns: &'a [Column],
    pub inset: f32,
    pub height: f32,
}

impl Columns<'_> {
    pub fn reserve_header(self, ui: &mut Ui) -> Rect {
        let (header, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), self.height), Sense::hover());
        ui.painter().hline(
            header.x_range(),
            header.bottom(),
            ui.visuals().window_stroke,
        );
        header
    }

    pub fn header<R>(
        self,
        ui: &Ui,
        mut header: Rect,
        body: &eframe::egui::scroll_area::ScrollAreaOutput<R>,
    ) {
        // Match the actual body viewport. A pinned heading must neither
        // drift as the table scrolls nor extend above a solid scrollbar.
        header.max.x = header.right().min(body.inner_rect.right());
        let mut rect = header;
        rect.min.x -= body.state.clamped_offset().x;
        rect.max.x = rect.left() + body.content_size.x;
        self.paint(ui, rect, header, None, false);
    }

    pub fn row(self, ui: &Ui, rect: Rect, values: &[String], enabled: bool) {
        debug_assert!(values.len() >= self.columns.len());
        self.paint(ui, rect, rect, Some(values), enabled);
    }

    fn paint(self, ui: &Ui, rect: Rect, clip: Rect, values: Option<&[String]>, enabled: bool) {
        let painter = ui.painter_at(clip);
        let mut x = rect.left() + self.inset;
        let color = if enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        for (i, column) in self.columns.iter().enumerate() {
            if x >= clip.right() {
                break;
            }
            let text = values.map_or(column.name, |a| a[i].as_str());
            let font = if values.is_some() && column.mono {
                FontId::monospace(13.0)
            } else {
                FontId::proportional(13.0)
            };
            let right = if i + 1 == self.columns.len() {
                rect.right()
            } else {
                x + column.width - 3.0
            };
            let cell = Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom()));
            cell_text(&painter, cell, text, font, color);
            x += column.width;
        }
    }
}
