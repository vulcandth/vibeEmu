//! Pixel inspectors share the same scale choices. A fixed level is a
//! multiple of the source image, independent of the current window size.
use super::*;
use egui::{Event, MouseWheelSource, MouseWheelUnit, Response, Sense, Vec2};

const LEVELS: [&str; 17] = [
    "Fit", "1×", "2×", "3×", "4×", "5×", "6×", "7×", "8×", "9×", "10×", "11×", "12×", "13×", "14×",
    "15×", "16×",
];

#[derive(Default)]
pub struct Zoom {
    level: usize,
    remainder: f32,
    last_input: f64,
}

impl Zoom {
    pub const WIDTH: f32 = 66.;

    pub fn fixed(&self) -> Option<f32> {
        (self.level != 0).then_some(self.level as f32)
    }

    pub fn menu(&mut self, ui: &mut Ui, width: f32) -> bool {
        let choices = std::array::from_fn::<_, { LEVELS.len() }, _>(|i| (i, LEVELS[i]));
        let changed = dropdown(ui, "image zoom", width, &mut self.level, &choices)
            .on_hover_text("Zoom")
            .changed();
        if changed {
            self.remainder = 0.;
        }
        changed
    }

    fn step(&mut self, delta: f32, fit: f32, time: f64) {
        if time - self.last_input > 0.35 || self.remainder * delta < 0. {
            self.remainder = 0.;
        }
        self.last_input = time;
        self.remainder += delta;
        let steps = self.remainder.trunc();
        if steps == 0. {
            return;
        }
        self.remainder -= steps;
        let start = self
            .fixed()
            .unwrap_or_else(|| if steps > 0. { fit.floor() } else { fit.ceil() });
        let next = start + steps;
        if next < 1. && fit < 1. {
            self.level = 0;
        } else if self.level != 0 || start < LEVELS.len() as f32 - 1. || steps < 0. {
            self.level = (next as usize).clamp(1, LEVELS.len() - 1);
        }
    }

    /// Accumulate small trackpad movements. A wheel detent advances one
    /// level, even if the operating system reports several lines per tick.
    /// Scrollable inspectors keep their ordinary wheel input for scrolling.
    pub fn gesture(&mut self, ui: &Ui, fit: f32, wheel: bool) -> bool {
        if ui.ctx().current_pass_index() != 0 {
            return false;
        }
        let before = self.level;
        ui.input(|input| {
            for event in &input.events {
                let steps = match *event {
                    Event::Zoom(factor) if factor.is_finite() && factor > 0. => {
                        factor.ln() * self.fixed().unwrap_or(fit).max(4.)
                    }
                    Event::MouseWheel {
                        delta,
                        unit,
                        source,
                        modifiers,
                        ..
                    } if (wheel || modifiers.ctrl || modifiers.command) && delta.y != 0. => {
                        match (source, unit) {
                            // Don't keep zooming after the user lifts their fingers.
                            (MouseWheelSource::Momentum, _) => continue,
                            (MouseWheelSource::Wheel, _) => delta.y.signum(),
                            (_, MouseWheelUnit::Point) => delta.y / 48.,
                            _ => delta.y.signum(),
                        }
                    }
                    _ => continue,
                };
                self.step(steps, fit, input.time);
            }
        });
        before != self.level
    }
}

/// Center in source pixels. Keep it on resize, and derive the crop from
/// the available room on each axis so small images never need scrollbars.
#[derive(Default)]
pub struct ImageView {
    pub zoom: Zoom,
    center: Option<Vec2>,
}

pub struct Crop {
    pub rect: Rect,
    pub offset: Vec2,
    pub scale: f32,
    pub uv: Rect,
}

impl ImageView {
    pub fn center(&mut self, at: Vec2) {
        self.center = Some(at);
    }

    fn crop(&self, room: Rect, pixels: Vec2, scale: f32) -> Crop {
        let size = room.size().max(Vec2::ZERO).min(pixels * scale);
        let rect = Rect::from_center_size(room.center(), size);
        let visible = (size / scale).min(pixels);
        let offset = (self.center.unwrap_or(pixels * 0.5) - visible * 0.5)
            .clamp(Vec2::ZERO, pixels - visible);
        let uv = Rect::from_min_size((offset / pixels).to_pos2(), visible / pixels);
        Crop {
            rect,
            offset,
            scale,
            uv,
        }
    }

    pub fn interact(&mut self, ui: &mut Ui, room: Rect, pixels: Vec2) -> (Crop, Response) {
        let fit = (room.size() / pixels).min_elem().max(0.01);
        let scale = self.zoom.fixed().unwrap_or(fit);
        let mut crop = self.crop(room, pixels, scale);
        let response = ui.interact(crop.rect, ui.next_auto_id(), Sense::click_and_drag());
        let center = crop.offset + crop.rect.size() / (2. * scale);
        self.center(center);
        if let Some(pos) = response.hover_pos()
            && self.zoom.gesture(ui, fit, true)
        {
            // Zoom about the pointer, including when the old image was
            // smaller than the pane and one axis first starts to clip.
            let next = self.zoom.fixed().unwrap_or(fit);
            let anchor = pos - room.center();
            self.center(center + anchor * (scale.recip() - next.recip()));
            crop = self.crop(room, pixels, next);
            ui.ctx().request_repaint();
        } else if response.dragged() {
            self.center(center - response.drag_delta() / scale);
            crop = self.crop(room, pixels, scale);
        }
        ui.advance_cursor_after_rect(room);
        (crop, response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_integer_is_reachable_and_fit_can_be_smaller_than_one() {
        let mut zoom = Zoom::default();
        for n in 1..=16 {
            zoom.step(1., 0.5, 0.);
            assert_eq!(zoom.fixed(), Some(n as f32));
        }
        zoom.step(1., 0.5, 0.);
        assert_eq!(zoom.fixed(), Some(16.));
        for _ in 0..16 {
            zoom.step(-1., 0.5, 0.);
        }
        assert_eq!(zoom.fixed(), None);
        zoom.step(0.75, 2.5, 1.);
        zoom.step(0.25, 2.5, 1.1);
        assert_eq!(zoom.fixed(), Some(3.));
        zoom.step(-1., 2.5, 1.2);
        assert_eq!(zoom.fixed(), Some(2.));
    }

    #[test]
    fn wheel_and_trackpad_keep_the_same_source_pixel_under_the_pointer() {
        let ctx = egui::Context::default();
        let mut view = ImageView::default();
        let room = Rect::from_min_size(egui::pos2(20., 20.), vec2(912., 308.));
        let pointer = room.center() + vec2(180., -60.);
        let mut draw = |events| {
            let mut result = None;
            let input = egui::RawInput {
                screen_rect: Some(room.expand(20.)),
                events,
                ..Default::default()
            };
            let mut frame = ctx.run_ui(input, |ui| {
                let (crop, _) = view.interact(ui, room, vec2(456., 154.));
                let pixel = crop.offset + (pointer - crop.rect.min) / crop.scale;
                result = Some((crop.scale, pixel));
            });
            frame.textures_delta.clear();
            result.unwrap()
        };
        let (fit, pixel) = draw(vec![Event::PointerMoved(pointer)]);
        assert_eq!(fit, 2.);
        let wheel = |lines| Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0., lines),
            phase: egui::TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        for (event, expected) in [
            (wheel(3.), 3.),
            (Event::Zoom(1.30), 4.),
            (Event::Zoom(1. / 1.30), 3.),
            (wheel(-1.), 2.),
        ] {
            let (scale, at) = draw(vec![event]);
            assert_eq!(scale, expected);
            assert!((pixel - at).length() < 0.001);
        }
    }

    #[test]
    fn panning_is_bounded_even_when_just_one_axis_overflows() {
        let pixels = vec2(456., 154.);
        let room = Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 308.));
        let mut view = ImageView::default();
        view.center(pixels);
        let crop = view.crop(room, pixels, 2.);
        assert_eq!(crop.offset, vec2(6., 0.));
        assert_eq!(crop.uv.max, egui::pos2(1., 1.));
        view.center(-pixels);
        assert_eq!(view.crop(room, pixels, 16.).offset, Vec2::ZERO);
    }
}
