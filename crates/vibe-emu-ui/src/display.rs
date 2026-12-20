//! Play and the debugger share the same picture. Keep the last uploaded
//! texture until the frame, crop or an active display filter changes.
use super::*;

#[derive(Default)]
pub(super) struct Screen {
    pixels: Vec<u32>,
    texture: Option<egui::TextureHandle>,
    uploaded: Option<Options>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Options {
    border: bool,
    filter: VideoFilterConfig,
    scale: usize,
}

impl Screen {
    pub fn new(pixels: Vec<u32>) -> Self {
        Self {
            pixels,
            ..Self::default()
        }
    }

    pub fn swap(&mut self, next: &mut Vec<u32>) {
        std::mem::swap(&mut self.pixels, next);
        self.uploaded = None;
    }

    pub fn refresh(&mut self, gb: &GameBoy) {
        gb.frame(FrameSource::Display).copy_to(&mut self.pixels);
        self.uploaded = None;
    }

    fn view(&self, border: bool) -> Picture<'_> {
        let sgb = self.pixels.len() == 256 * 224;
        // The 160 × 144 LCD is centered in the 256 × 224 SGB picture.
        let (offset, width, height) = match (sgb, border) {
            (true, true) => (0, 256, 224),
            (true, false) => (40 * 256 + 48, 160, 144),
            (false, _) => (0, 160, 144),
        };
        Picture {
            pixels: &self.pixels[offset..],
            stride: if sgb { 256 } else { 160 },
            width,
            height,
        }
    }

    fn texture(&mut self, ctx: &egui::Context, options: Options) -> &egui::TextureHandle {
        if self.uploaded != Some(options) {
            let image = self.view(options.border).image(options);
            match &mut self.texture {
                Some(tex) => tex.set(image, egui::TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "gb_framebuffer",
                        image,
                        egui::TextureOptions::NEAREST,
                    ))
                }
            }
            self.uploaded = Some(options);
        }
        self.texture.as_ref().unwrap()
    }

    #[cfg(test)]
    pub fn handle(&self) -> &egui::TextureHandle {
        self.texture.as_ref().unwrap()
    }
}

impl VibeEmuApp {
    pub(super) fn picture(&self) -> Picture<'_> {
        self.screen.view(self.ui_config.show_sgb_border)
    }

    pub(super) fn frame_dimensions(&self) -> (usize, usize) {
        self.picture().dimensions()
    }

    pub(super) fn draw_picture(&mut self, ui: &mut egui::Ui, integer: bool) -> egui::Response {
        let (width, height) = self.frame_dimensions();
        let area = ui.available_rect_before_wrap();
        let factor = desktop::fit(area.size(), (width, height), integer);
        let size = egui::vec2(width as f32 * factor, height as f32 * factor);
        let filter = self.ui_config.video_filter;
        // The nearest sampler on the texture can expand the original pixels
        // at any scale. Only per-axis interpolation and patterns need a
        // larger CPU image, sized for the pane actually showing the game.
        let scale = if filter == VideoFilterConfig::default() {
            1
        } else {
            factor.round().clamp(1.0, WindowSize::SCALES.len() as f32) as usize
        };
        let texture = self.screen.texture(
            ui.ctx(),
            Options {
                border: self.ui_config.show_sgb_border,
                filter,
                scale,
            },
        );
        ui.put(
            egui::Rect::from_center_size(area.center(), size),
            egui::Image::new(texture)
                .fit_to_exact_size(size)
                .sense(egui::Sense::click()),
        )
    }
}

/// The same cropped, unfiltered pixels feed the renderer and PNG capture.
pub(super) struct Picture<'a> {
    pixels: &'a [u32],
    stride: usize,
    width: usize,
    height: usize,
}

impl Picture<'_> {
    pub fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn pixels(&self) -> impl Iterator<Item = u32> + '_ {
        self.pixels
            .chunks(self.stride)
            .take(self.height)
            .flat_map(|row| row[..self.width].iter().copied())
    }

    fn pixel(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * self.stride + x]
    }

    fn image(&self, options: Options) -> egui::ColorImage {
        let scale = options.scale;
        let filter = options.filter;
        let (src_width, src_height) = self.dimensions();
        if scale == 1 && filter.effect == DisplayEffect::None {
            let pixels = self.pixels().map(desktop::rgb).collect();
            return egui::ColorImage::new([src_width, src_height], pixels);
        }
        let out_width = src_width * scale;
        let out_height = src_height * scale;

        let horizontal_linear = filter.horizontal == AxisFilter::Linear && scale > 1;
        let vertical_linear = filter.vertical == AxisFilter::Linear && scale > 1;

        let mut pixels = Vec::with_capacity(out_width * out_height);
        for out_y in 0..out_height {
            let src_y = out_y / scale;
            let sub_y = out_y % scale;
            let src_y_next = (src_y + 1).min(src_height - 1);

            for out_x in 0..out_width {
                let src_x = out_x / scale;
                let sub_x = out_x % scale;
                let src_x_next = (src_x + 1).min(src_width - 1);

                let top_left = self.pixel(src_x, src_y);
                let top_right = self.pixel(src_x_next, src_y);
                let bottom_left = self.pixel(src_x, src_y_next);
                let bottom_right = self.pixel(src_x_next, src_y_next);

                let top = if horizontal_linear {
                    Self::lerp_rgb(top_left, top_right, sub_x, scale)
                } else {
                    top_left
                };
                let bottom = if horizontal_linear {
                    Self::lerp_rgb(bottom_left, bottom_right, sub_x, scale)
                } else {
                    bottom_left
                };

                let rgb = if vertical_linear {
                    Self::lerp_rgb(top, bottom, sub_y, scale)
                } else {
                    top
                };

                let rgb = Self::apply_display_effect(rgb, filter.effect, out_x, out_y);
                pixels.push(desktop::rgb(rgb));
            }
        }
        egui::ColorImage::new([out_width, out_height], pixels)
    }

    fn lerp_rgb(a: u32, b: u32, t_num: usize, t_den: usize) -> u32 {
        if t_den == 0 || t_num == 0 {
            return a;
        }
        if t_num >= t_den {
            return b;
        }

        let t_num_u32 = t_num as u32;
        let t_den_u32 = t_den as u32;
        let inv = t_den_u32 - t_num_u32;

        let r = ((((a >> 16) & 0xFF) * inv + ((b >> 16) & 0xFF) * t_num_u32 + (t_den_u32 / 2))
            / t_den_u32) as u8;
        let g = ((((a >> 8) & 0xFF) * inv + ((b >> 8) & 0xFF) * t_num_u32 + (t_den_u32 / 2))
            / t_den_u32) as u8;
        let blue =
            (((a & 0xFF) * inv + (b & 0xFF) * t_num_u32 + (t_den_u32 / 2)) / t_den_u32) as u8;

        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(blue)
    }

    fn darken_rgb(rgb: u32, factor: u16) -> u32 {
        let factor = factor.min(256);
        let r = ((((rgb >> 16) & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        let g = ((((rgb >> 8) & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        let blue = (((rgb & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(blue)
    }

    fn apply_display_effect(rgb: u32, effect: DisplayEffect, x: usize, y: usize) -> u32 {
        match effect {
            DisplayEffect::None => rgb,
            DisplayEffect::Scanlines => {
                if y % 2 == 1 {
                    Self::darken_rgb(rgb, 205)
                } else {
                    rgb
                }
            }
            DisplayEffect::LcdGrid => {
                let odd_x = x % 2 == 1;
                let odd_y = y % 2 == 1;
                let factor = if odd_x && odd_y {
                    190
                } else if odd_x || odd_y {
                    225
                } else {
                    256
                };
                Self::darken_rgb(rgb, factor)
            }
        }
    }
}
