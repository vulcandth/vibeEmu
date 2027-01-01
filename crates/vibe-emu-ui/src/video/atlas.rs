use super::*;
use egui::Key;
use graphics::Grid;

/// Preserve an exact row and column under all zoom levels, even for
/// half-size inspection in a short dock and for both banks side by side.
fn step(index: usize, grid: Grid, key: Key) -> usize {
    let last = grid.columns * grid.rows - 1;
    match key {
        Key::ArrowLeft => index.saturating_sub(1),
        Key::ArrowRight => (index + 1).min(last),
        Key::ArrowUp if index >= grid.columns => index - grid.columns,
        Key::ArrowDown if index + grid.columns <= last => index + grid.columns,
        Key::Home => 0,
        Key::End => last,
        _ => index,
    }
}

/// The middle white line must have a black neighbor even on a white swatch.
pub(super) fn outline(paint: &egui::Painter, rect: Rect) {
    for (inset, color) in [
        (-1.0, Color32::BLACK),
        (0.0, Color32::WHITE),
        (1.0, Color32::BLACK),
    ] {
        if rect.width().min(rect.height()) <= 2.0 * inset {
            break;
        }
        paint.rect_stroke(
            rect.shrink(inset),
            0,
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
    }
}

fn draw_viewport(paint: &egui::Painter, rect: Rect, ppu: &PpuSnapshot) {
    let scale = rect.width() / 256.0;
    let chart = paint.with_clip_rect(paint.clip_rect().intersect(rect));
    // Clip copies of the whole outline. Drawing four clipped rectangles
    // instead would add false edges across the wrapped viewport.
    for x in [ppu.scx as f32, ppu.scx as f32 - 256.0] {
        for y in [ppu.scy as f32, ppu.scy as f32 - 256.0] {
            let area =
                Rect::from_min_size(rect.min + vec2(x, y) * scale, vec2(160.0, 144.0) * scale);
            if area.intersects(rect) {
                chart.rect_stroke(
                    area,
                    0,
                    Stroke::new(3.0, Color32::from_black_alpha(154)),
                    StrokeKind::Inside,
                );
                chart.rect_stroke(
                    area.shrink(1.0),
                    0,
                    (1.0, Color32::from_rgb(97, 236, 252)),
                    StrokeKind::Inside,
                );
            }
        }
    }
}

fn draw_grid(p: &egui::Painter, rect: Rect, grid: Grid, pitch: egui::Vec2) {
    let stroke = Stroke::new(1.0, Color32::from_black_alpha(84));
    for i in 1..grid.columns {
        p.vline(rect.left() + i as f32 * pitch.x, rect.y_range(), stroke);
    }
    for i in 1..grid.rows {
        p.hline(rect.x_range(), rect.top() + i as f32 * pitch.y, stroke);
    }
}

fn cell_name(ppu: &PpuSnapshot, sheet: Sheet, grid: Grid, cell: usize) -> String {
    match sheet {
        Sheet::Map(map, set) => {
            let r = Reference::map(ppu, map.base(ppu.lcdc) + cell, set);
            format!(
                "({}, {})  ·  ${:04X}  ·  Tile {}",
                cell % 32,
                cell / 32,
                r.address,
                r.tile.label()
            )
        }
        Sheet::Objects => {
            let r = Reference::object(ppu, cell);
            format!(
                "Sprite {cell}  ·  ${:04X}  ·  Tile {}{}",
                r.address,
                r.tile.label(),
                if model::ObjectBounds::at(ppu, cell).overlaps_lcd() {
                    ""
                } else {
                    "  ·  Off screen"
                }
            )
        }
        Sheet::Tiles => {
            let tile = Tile::from_cell(cell, grid.columns);
            format!("Tile ${:02X}  ·  {}", tile.index, tile.label())
        }
    }
}

fn cell_rect(rect: Rect, pitch: egui::Vec2, cols: usize, index: usize) -> Rect {
    Rect::from_min_size(
        rect.min + vec2((index % cols) as f32, (index / cols) as f32) * pitch,
        pitch,
    )
}

fn sprite_label(pitch: egui::Vec2) -> bool {
    pitch.y >= 38.0 && pitch.x >= 24.0
}

fn sprite_fit(pitch: egui::Vec2, natural: egui::Vec2) -> f32 {
    let inset = if sprite_label(pitch) { 18. } else { 4. };
    let scale = ((pitch - vec2(4., inset)) / natural).min_elem();
    if scale >= 1. {
        scale.floor()
    } else {
        scale.max(0.25)
    }
}

impl Viewer {
    fn draw_sprites(&self, ui: &Ui, ppu: &PpuSnapshot, rect: Rect, pitch: egui::Vec2, grid: Grid) {
        let natural = vec2(8.0, grid.height as f32);
        // At small scales the label disappears. That extra room belongs
        // to the cell margin, not to the pixels of a fixed-scale sprite.
        let zoom = self.cells[self.tab as usize]
            .zoom
            .fixed()
            .unwrap_or_else(|| sprite_fit(pitch, natural));
        for n in 0..40 {
            let cell = cell_rect(rect, pitch, grid.columns, n);
            if !ui.is_rect_visible(cell) {
                continue;
            }
            let mut area = cell.shrink(2.0);
            let p = ui.painter();
            p.rect_filled(area, 2, ui.visuals().faint_bg_color);
            if sprite_label(pitch) {
                p.text(
                    area.center_bottom() - vec2(0.0, 1.0),
                    Align2::CENTER_BOTTOM,
                    format!("{n:02}"),
                    egui::TextStyle::Small.resolve(ui.style()),
                    ui.visuals().weak_text_color(),
                );
                area.max.y -= 14.0;
            }
            let sprite = Rect::from_center_size(area.center(), natural * zoom);
            let tint = if model::ObjectBounds::at(ppu, n).overlaps_lcd() {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(62)
            };
            p.image(self.cache.texture.id(), sprite, grid.uv(n), tint);
        }
    }

    pub(super) fn atlas(&mut self, ui: &mut Ui, ppu: &PpuSnapshot, sheet: Sheet) -> bool {
        let grid = sheet.grid(ppu);
        let pos = &mut self.cells[self.tab as usize];
        let cols = grid.columns;
        let cells = vec2(cols as f32, grid.rows as f32);
        let sprites = sheet == Sheet::Objects;
        let cell = vec2(8.0, grid.height as f32);
        let room = (ui.available_size() - vec2(4.0, 4.0)).max(vec2(8.0, 8.0));
        let square = egui::Vec2::splat((room / cells).min_elem().floor().max(8.0));
        let fit = if sprites {
            sprite_fit(square, cell)
        } else {
            let available = (room / cells / cell).min_elem();
            if available >= 1. {
                (available * 2.).floor() * 0.5
            } else {
                available.max(0.125)
            }
        };
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            pos.reveal |= pos.zoom.gesture(ui, fit, false);
        }
        let pitch = match (sprites, pos.zoom.fixed()) {
            (true, None) => square,
            (true, Some(scale)) => cell * scale + vec2(12., 20.),
            (false, None) => cell * fit,
            (false, Some(scale)) => cell * scale,
        };
        let size = pitch * cells;
        let tab = self.tab as usize;
        let focus = ui.make_persistent_id(("video-atlas", tab));
        let key = desktop::navigation_key(ui, focus);
        let mut open = key == Some(Key::Enter);
        if key == Some(Key::Escape) {
            ui.memory_mut(|m| m.surrender_focus(focus));
        }
        if let Some(key) = key {
            pos.selected = if matches!(key, Key::PageUp | Key::PageDown) {
                let page = (ui.available_height() / pitch.y).floor().max(1.0) as usize;
                let row = pos.selected / grid.columns;
                let dest = desktop::move_row(Some(key), Some(row), grid.rows, page).unwrap_or(row);
                dest * grid.columns + pos.selected % grid.columns
            } else {
                step(pos.selected, grid, key)
            };
            pos.reveal = true;
        }
        let before = pos.selected;
        let show_grid = pos.grid;
        let reveal = std::mem::take(&mut pos.reveal);
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt(("video_image", tab))
            .show(ui, |ui| {
                // Center in the pane when space permits. Scrolling a zoomed
                // image must never move its left or top edge out of reach.
                let needed = size + vec2(4.0, 4.0);
                let (bounds, _) =
                    ui.allocate_exact_size(ui.available_size().max(needed), Sense::hover());
                let rect = Rect::from_min_size((bounds.center() - size / 2.0).round(), size);
                let response = ui.interact(rect, focus, Sense::click());
                if sprites {
                    self.draw_sprites(ui, ppu, rect, pitch, grid);
                } else {
                    ui.painter().image(
                        self.cache.texture.id(),
                        rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    if show_grid {
                        draw_grid(ui.painter(), rect, grid, pitch);
                    }
                    if self.viewport && matches!(sheet, Sheet::Map(..)) {
                        draw_viewport(ui.painter(), rect, ppu);
                    }
                    if matches!(sheet, Sheet::Tiles) && cols == 32 {
                        ui.painter().vline(
                            rect.center().x,
                            rect.y_range(),
                            (1.0, ui.visuals().hyperlink_color),
                        );
                    }
                }
                let selected = &mut self.cells[tab].selected;
                if let Some(point) = response
                    .hover_pos()
                    .or_else(|| response.interact_pointer_pos())
                {
                    let at = (point - rect.min) / pitch;
                    let n =
                        (at.y as usize).min(grid.rows - 1) * cols + (at.x as usize).min(cols - 1);
                    if response.clicked() || response.secondary_clicked() {
                        *selected = n;
                        response.request_focus();
                    }
                    open |= response.double_clicked();
                    if n != *selected {
                        let frame = cell_rect(rect, pitch, cols, n);
                        ui.painter().rect_stroke(
                            frame,
                            0,
                            (1.0, Color32::WHITE),
                            StrokeKind::Inside,
                        );
                    }
                    response
                        .clone()
                        .on_hover_text(cell_name(ppu, sheet, grid, n));
                }
                let frame = cell_rect(rect, pitch, cols, *selected);
                outline(ui.painter(), frame);
                if reveal || *selected != before {
                    ui.scroll_to_rect(frame.expand(2.0), None);
                }
                desktop::menu::context_menu(&response, |ui| {
                    if !matches!(sheet, Sheet::Tiles) && ui.button("Show Tile").clicked() {
                        open = true;
                    }
                    if ui.button("Copy Details").clicked() {
                        ui.ctx().copy_text(cell_name(ppu, sheet, grid, *selected));
                    }
                });
            });
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_navigation_is_bounded_and_preserves_the_column() {
        let grid = Grid {
            columns: 8,
            rows: 5,
            height: 16,
        };
        assert_eq!(step(4, grid, Key::ArrowUp), 4);
        assert_eq!(step(4, grid, Key::ArrowDown), 12);
        assert_eq!(step(35, grid, Key::ArrowDown), 35);
        assert_eq!(step(39, grid, Key::ArrowRight), 39);
        assert_eq!(step(0, grid, Key::End), 39);
    }
}
