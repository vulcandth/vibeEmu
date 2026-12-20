//! The x axis is LCD time, so two adjacent screen pixels need not be
//! adjacent in this view. The blank columns in the picture are intentional.
use super::*;

pub(super) struct Texture {
    handle: egui::TextureHandle,
    key: (u64, u64, bool, bool),
}

fn phases(dark: bool) -> [Color32; 4] {
    let colors = if dark {
        [[70, 58, 35], [67, 70, 79], [34, 53, 43], [28, 56, 73]]
    } else {
        [
            [252, 230, 169],
            [174, 180, 188],
            [220, 239, 217],
            [203, 234, 246],
        ]
    };
    colors.map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

pub(super) fn legend(ui: &mut egui::Ui) {
    for (name, color) in ["OAM", "Transfer", "HBlank", "VBlank"]
        .into_iter()
        .zip(phases(ui.visuals().dark_mode))
    {
        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(rect, 1.0, color);
        ui.small(name);
    }
}

fn background(trace: &Trace, dark: bool, lcd: bool) -> egui::ColorImage {
    let [oam, transfer, hblank, vblank] = phases(dark);
    let absent = if dark {
        Color32::from_rgb(36, 39, 44)
    } else {
        Color32::from_rgb(228, 231, 236)
    };
    let mut image = egui::ColorImage::filled([456, 154], absent);
    image.pixels_mut()[456 * 144..].fill(vblank);
    for line in &trace.lines {
        let y = usize::from(line.line);
        let row = &mut image.pixels_mut()[y * 456..(y + 1) * 456];
        let end = usize::from(line.hblank).clamp(80, 456);
        row[..80].fill(oam);
        row[80..end].fill(transfer);
        row[end..].fill(hblank);
        if lcd && let Some(pixels) = trace.pixels.get(y * 160..(y + 1) * 160) {
            for (&x, &v) in line.pixels.iter().zip(pixels) {
                if let Some(dot) = row.get_mut(usize::from(x)) {
                    *dot = crate::desktop::rgb(v);
                }
            }
        }
    }
    image
}

pub(super) fn description(trace: &Trace, line: u8, dot: u16) -> String {
    let mode = if line >= 144 {
        "VBlank".into()
    } else if let Some(t) = trace.lines.iter().find(|l| l.line == line) {
        if dot < 80 {
            "OAM scan".into()
        } else if dot >= t.hblank {
            "HBlank".into()
        } else if let Ok(x) = t.pixels.binary_search(&dot) {
            let method = if t.reconstructed {
                "reconstructed timing"
            } else {
                "FIFO timing"
            };
            format!("LCD pixel ({x}, {line})  ·  {method}")
        } else {
            "Pixel transfer".into()
        }
    } else {
        "No line timing captured".into()
    };
    format!("Line {line}  ·  Dot {dot}  ·  {mode}")
}

impl Viewer {
    fn texture(&mut self, ctx: &egui::Context, trace: &Trace, dark: bool) -> egui::TextureId {
        let key = (trace.number, trace.end, dark, self.show_lcd);
        let tex = self.raster.get_or_insert_with(|| Texture {
            handle: ctx.load_texture(
                "LCD timing",
                background(trace, dark, self.show_lcd),
                egui::TextureOptions::NEAREST,
            ),
            key,
        });
        if tex.key != key {
            tex.key = key;
            tex.handle.set(
                background(trace, dark, self.show_lcd),
                egui::TextureOptions::NEAREST,
            );
        }
        tex.handle.id()
    }

    pub(super) fn plot(
        &mut self,
        ui: &mut egui::Ui,
        trace: &Trace,
        indices: &[usize],
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        let size = ui.available_size();
        if size.x < 120.0 || size.y < 60.0 {
            ui.weak("Enlarge the panel to show timing.");
            return;
        }
        let (area, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(area);
        let fit = ((size.x - 44.0) / FRAME.x).min((size.y - 25.0) / FRAME.y);
        let fit = if self.integer && fit >= 1.0 {
            fit.floor()
        } else {
            fit
        };
        let origin = (area.center() - FRAME * fit * 0.5 + vec2(8.0, -6.0)).round();
        let rect = Rect::from_min_size(origin, FRAME * fit);
        let hover = response.hover_pos().filter(|pos| rect.contains(*pos));
        if let Some(mouse) = hover {
            let wheel = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::MouseWheel {
                        delta, modifiers, ..
                    } if !modifiers.command && delta.y != 0.0 => Some(delta.y),
                    _ => None,
                })
            });
            if let Some(delta) = wheel {
                let anchor = self.view.offset + (mouse - origin) / (fit * self.view.scale);
                self.view.zoom(if delta > 0.0 { 2.0 } else { 0.5 }, anchor);
            }
        }
        let scale = fit * self.view.scale;
        if response.dragged() {
            self.view.offset -= response.drag_delta() / scale;
            self.view.constrain();
        }
        let offset = self.view.offset;
        let point = |at: egui::Vec2| origin + (at - offset) * scale;
        let plot = p.with_clip_rect(rect);
        let tex = self.texture(ui.ctx(), trace, ui.visuals().dark_mode);
        let uv = Rect::from_min_size((offset / FRAME).to_pos2(), vec2(1.0, 1.0) / self.view.scale);
        plot.image(tex, rect, uv, Color32::WHITE);
        let ink = ui.visuals().weak_text_color();
        let font = FontId::monospace(11.0);
        let grid = Stroke::new(1.0, ui.visuals().window_stroke.color);
        p.rect_stroke(rect, 0.0, grid, egui::StrokeKind::Outside);
        let line_step = (36.0 / self.view.scale).ceil() as usize;
        let mut last = rect.top() - 18.0;
        for y in (0..154).step_by(line_step) {
            let pos = point(vec2(0.0, y as f32)).y;
            if rect.y_range().contains(pos) && pos - last > 12.0 {
                p.text(
                    pos2(rect.left() - 4.0, pos),
                    Align2::RIGHT_CENTER,
                    y.to_string(),
                    font.clone(),
                    ink,
                );
                last = pos;
            }
        }
        let mut last = rect.left() - 32.0;
        for x in (0..456)
            .step_by((80.0 / self.view.scale) as usize)
            .chain([456])
        {
            let pos = point(vec2(x as f32, 0.0)).x;
            if rect.x_range().contains(pos) && pos - last > 25.0 {
                p.text(
                    pos2(pos, rect.bottom() + 3.0),
                    Align2::CENTER_TOP,
                    x.to_string(),
                    font.clone(),
                    ink,
                );
                last = pos;
            }
        }

        let mut nearest = None;
        let mut distance = 7.0;
        for &i in indices {
            let e = &trace.events[i];
            let Some(at) = coordinates(e) else { continue };
            let pos = point(at);
            if !rect.contains(pos) {
                continue;
            }
            if let Some(mouse) = hover {
                let d = mouse.distance(pos);
                if d < distance || d == distance && matches!(e.access, Access::Break { .. }) {
                    distance = d;
                    nearest = Some(i);
                }
            }
            let color = Source::of(e).ink(ui, register(e));
            let side = (3.75 * scale).clamp(3.0, 10.0);
            let marker = Rect::from_center_size(pos, vec2(side, side));
            if matches!(e.access, Access::Break { .. }) {
                plot.add(egui::Shape::convex_polygon(
                    vec![
                        marker.center_top(),
                        marker.right_center(),
                        marker.center_bottom(),
                        marker.left_center(),
                    ],
                    color,
                    Stroke::new(1., ui.visuals().extreme_bg_color),
                ));
            } else if matches!(e.access, Access::Read(_)) {
                plot.circle_filled(pos, side * 0.35, color);
            } else {
                plot.rect_stroke(
                    marker,
                    0.0,
                    Stroke::new((side * 0.27).max(1.0), color),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if ui.input(|i| i.modifiers.alt) {
            nearest = None; // Inspect a pixel even in a dense cluster of bus events.
        }
        if (response.clicked() || response.secondary_clicked())
            && let Some(mouse) = hover
        {
            let d = offset + (mouse - origin) / scale;
            let pick = nearest
                .map(Pick::Event)
                .unwrap_or_else(|| Pick::Dot((d.y as u8).min(153), (d.x as u16).min(455)));
            self.pick(ui, trace, pick, true);
        }
        if response.double_clicked()
            && let Some(pc) = nearest.and_then(|i| trace.events[i].source)
        {
            *intent = Some(Intent::Code(pc));
        }
        if let Some(index) = self.selected.and_then(Pick::index) {
            crate::desktop::menu::context_menu(&response, |ui| {
                self.event_menu(ui, trace.number, &trace.events[index], debugger, intent)
            });
        }
        if let Some((frame, event)) = self.mark
            && frame == trace.number
            && let Some(at) = coordinates(&event)
        {
            let pos = point(at);
            plot.circle_stroke(pos, 9.0, Stroke::new(4.0, Color32::from_black_alpha(190)));
            plot.circle_stroke(pos, 9.0, Stroke::new(2.0, Color32::from_rgb(255, 193, 61)));
        }
        let cursor = self
            .selected
            .and_then(|pick| pick.point(trace))
            .or_else(|| nearest.and_then(|i| coordinates(&trace.events[i])))
            .or_else(|| hover.map(|mouse| offset + (mouse - origin) / scale));
        if let Some(at) = cursor {
            let pos = point(at);
            if rect.contains(pos) {
                for (color, width) in [(Color32::from_black_alpha(170), 3.0), (Color32::WHITE, 1.0)]
                {
                    let stroke = Stroke::new(width, color);
                    plot.hline(rect.x_range(), pos.y, stroke);
                    plot.vline(pos.x, rect.y_range(), stroke);
                    plot.circle_stroke(pos, 6.0, stroke);
                }
            }
        }
        if let Some(i) = nearest {
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(event_detail(&trace.events[i], debugger));
        } else if let Some(mouse) = hover {
            let d = offset + (mouse - origin) / scale;
            let info = description(trace, (d.y as u8).min(153), (d.x as u16).min(455));
            response.on_hover_text(format!("{info}\nClick to hold a dot. Alt-click ignores nearby events.\nScroll to zoom. Drag to pan."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fetch_stall_leaves_a_gap_in_the_lcd_trace() {
        let trace = Trace {
            lines: vec![vibe_emu_core::debug::LineTiming {
                line: 4,
                reconstructed: true,
                hblank: 260,
                pixels: std::array::from_fn(|x| 92 + x as u16 + if x >= 40 { 8 } else { 0 }),
            }],
            pixels: vec![0xab1234; 160 * 144],
            ..Default::default()
        };
        let picture = background(&trace, true, true);
        let lcd = Color32::from_rgb(0xab, 0x12, 0x34);
        assert_eq!(picture[(131, 4)], lcd);
        assert_eq!(picture[(140, 4)], lcd);
        assert_ne!(picture[(132, 4)], lcd);
        assert_ne!(picture[(259, 4)], picture[(260, 4)]);
        assert!(description(&trace, 4, 140).contains("(40, 4)"));
        assert!(description(&trace, 4, 140).contains("reconstructed timing"));
    }
}
