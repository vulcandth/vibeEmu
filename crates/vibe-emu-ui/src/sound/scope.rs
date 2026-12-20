//! Digital, shared-time scopes. Keep the trace independent of stereo volume.
use crate::desktop;
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};

pub(super) struct Scope {
    pub(super) response: Response,
    plot: Rect,
    ink: Color32,
}

pub(super) struct Pick {
    pub index: usize,
    pub pin: bool,
}

impl Scope {
    pub fn allocate(ui: &mut Ui, height: f32, ink: Color32, name: &str) -> Self {
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), height.max(38.0)),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Group, true, format!("{name} samples"))
        });
        let mut plot = rect.shrink2(vec2(8.0, if height < 64.0 { 7.0 } else { 10.0 }));
        plot.min.x += 15.0;
        Self {
            response,
            plot,
            ink,
        }
    }

    pub fn inspect(
        &self,
        ui: &Ui,
        samples: &[[u8; 4]],
        rate: u32,
        cursor: Option<usize>,
    ) -> Option<Pick> {
        let end = samples.len().checked_sub(1)?;
        let r = &self.response;
        if let Some(key) = desktop::navigation_key(ui, r.id) {
            let index = cursor.unwrap_or(end);
            let index = match key {
                Key::Home => 0,
                Key::End => end,
                Key::ArrowLeft | Key::ArrowUp => index.saturating_sub(1),
                Key::ArrowRight | Key::ArrowDown => (index + 1).min(end),
                Key::PageUp => index.saturating_sub(64),
                Key::PageDown => (index + 64).min(end),
                Key::Enter => index,
                Key::Escape => {
                    r.surrender_focus();
                    return None;
                }
                _ => return None,
            };
            return Some(Pick { index, pin: true });
        }
        let pin = r.clicked() || r.dragged();
        if !pin && (!r.hovered() || cursor.is_some()) {
            return None;
        }
        let pos = r.interact_pointer_pos().or_else(|| r.hover_pos())?;
        let fraction = ((pos.x - self.plot.left()) / self.plot.width()).clamp(0.0, 1.0);
        let index = ((fraction * samples.len() as f32) as usize).min(end);
        if pin {
            r.request_focus();
        }
        let [p1, p2, w, n] = samples[index];
        let age = (end - index) as f32 * 1000.0 / rate as f32;
        r.clone().on_hover_ui_at_pointer(|ui| {
            ui.strong(format!("Sample {index}   {age:.2} ms from end"));
            ui.label(format!(
                "Pulse 1   {p1}      Pulse 2   {p2}      Wave   {w}      Noise   {n}"
            ));
            ui.weak("Click or drag to freeze. Use Left and Right to step.");
        });
        Some(Pick { index, pin })
    }

    pub fn paint(&self, ui: &Ui, channel: usize, samples: &[[u8; 4]], cursor: Option<usize>) {
        let rect = self.response.rect;
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter_at(rect);
        let v = ui.visuals();
        let edge = if self.response.has_focus() {
            v.selection.stroke
        } else {
            v.window_stroke
        };
        painter.rect(rect, 2.0, v.extreme_bg_color, edge, StrokeKind::Inside);
        let grid = Stroke::new(1.0, v.window_stroke.color.gamma_multiply(0.55));
        for i in 0..=8 {
            let x = self.plot.left() + i as f32 * self.plot.width() / 8.0;
            painter.vline(x, self.plot.y_range(), grid);
        }
        for i in 0..=4 {
            let y = self.plot.top() + i as f32 * self.plot.height() / 4.0;
            painter.hline(self.plot.x_range(), y, grid);
        }
        for (label, y) in [("15", self.plot.top()), ("0", self.plot.bottom())] {
            painter.text(
                pos2(self.plot.left() - 5.0, y),
                Align2::RIGHT_CENTER,
                label,
                FontId::monospace(11.0),
                v.weak_text_color(),
            );
        }
        if samples.is_empty() {
            return;
        }
        let points = trace(self.plot, channel, samples, ui.ctx().pixels_per_point());
        painter.add(Shape::line(points, Stroke::new(1.4, self.ink)));
        if let Some(index) = cursor.filter(|i| *i < samples.len()) {
            let x =
                self.plot.left() + (index as f32 + 0.5) / samples.len() as f32 * self.plot.width();
            let y = level(self.plot, samples[index][channel]);
            painter.vline(x, self.plot.y_range(), Stroke::new(1.0, v.text_color()));
            painter.circle(
                pos2(x, y),
                3.5,
                self.ink,
                Stroke::new(1.0, v.extreme_bg_color),
            );
        }
    }
}

fn level(plot: Rect, sample: u8) -> f32 {
    plot.bottom() - (sample as f32 / 15.0) * plot.height()
}

/// Draw transitions as steps. When one pixel covers several input samples,
/// preserve both extrema, including an isolated one-sample spike.
fn trace(plot: Rect, channel: usize, samples: &[[u8; 4]], scale: f32) -> Vec<Pos2> {
    let columns = ((plot.width() * scale) as usize).clamp(1, samples.len());
    let x = |i: usize| plot.left() + i as f32 * plot.width() / samples.len() as f32;
    let mut last = samples[0][channel];
    let mut points = vec![pos2(plot.left(), level(plot, last))];
    for col in 0..columns {
        let start = col * samples.len() / columns;
        let end = (col + 1) * samples.len() / columns;
        let (mut low, mut high) = (start, start);
        for i in start + 1..end {
            if samples[i][channel] < samples[low][channel] {
                low = i;
            }
            if samples[i][channel] > samples[high][channel] {
                high = i;
            }
        }
        for i in [low.min(high), low.max(high), end - 1] {
            let sample = samples[i][channel];
            if sample != last {
                points.push(pos2(x(i), level(plot, last)));
                points.push(pos2(x(i), level(plot, sample)));
                last = sample;
            }
        }
    }
    points.push(pos2(plot.right(), level(plot, last)));
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_single_sample_transients_even_when_zoomed_all_the_way_out() {
        let mut samples = [[8; 4]; 4096];
        samples[41][2] = 15;
        samples[42][2] = 0;
        let area = Rect::from_min_size(Pos2::ZERO, vec2(50.0, 15.0));
        let path = trace(area, 2, &samples, 1.0);
        assert_eq!(
            path.iter().map(|p| p.y.round() as u8).collect::<Vec<_>>(),
            [7, 7, 0, 0, 15, 15, 7, 7]
        );
        assert!(path.windows(2).all(|pair| pair[0].x <= pair[1].x));
        assert_eq!(trace(area, 1, &samples, 2.0).len(), 2);
    }
}
