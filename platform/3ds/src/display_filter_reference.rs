//! Frozen scalar filter oracle. Compiled only by display-filter tests.
use crate::video::{self, Scale};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    Nearest,
    HorizontalBlur,
    Bilinear,
    Scanlines,
    LcdGrid,
}
#[allow(dead_code)]
impl Filter {
    pub const ALL: [Self; 5] = [
        Self::Nearest,
        Self::HorizontalBlur,
        Self::Bilinear,
        Self::Scanlines,
        Self::LcdGrid,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Nearest => "Nearest",
            Self::HorizontalBlur => "Horizontal blur",
            Self::Bilinear => "Bilinear",
            Self::Scanlines => "Scanlines",
            Self::LcdGrid => "LCD grid",
        }
    }
    pub fn cycle(self, backwards: bool) -> Self {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap();
        Self::ALL[(i + if backwards { 4 } else { 1 }) % 5]
    }
}

#[derive(Clone, Copy)]
struct Axis {
    first: usize,
    second: usize,
    weight: u32,
}
fn axis(source: usize, target: usize, stride: usize) -> Vec<Axis> {
    (0..target)
        .map(|i| {
            let numerator = i * source;
            let first = numerator / target;
            Axis {
                first: first * stride,
                second: (first + 1).min(source - 1) * stride,
                weight: ((numerator % target) * 65536 / target) as u32,
            }
        })
        .collect()
}
#[inline]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let inv = 65536 - t;
    let r = (((a >> 16) & 255) * inv + ((b >> 16) & 255) * t + 32768) >> 16;
    let g = (((a >> 8) & 255) * inv + ((b >> 8) & 255) * t + 32768) >> 16;
    let blue = ((a & 255) * inv + (b & 255) * t + 32768) >> 16;
    r << 16 | g << 8 | blue
}

/// Sampling maps are rebuilt only when dimensions change; no frame-loop division
/// or allocation is needed for optional linear sampling.
#[derive(Default)]
pub struct Renderer {
    dimensions: Option<(usize, usize, usize, usize)>,
    columns: Vec<Axis>,
    rows: Vec<Axis>,
}
impl Renderer {
    pub fn draw(&mut self, pixels: &[u32], destination: &mut [u8], scale: Scale, filter: Filter) {
        let (sw, sh) = video::source_dimensions(pixels);
        let (w, h) = video::output_dimensions(pixels, scale);
        let (left, top) = ((400 - w) / 2, (240 - h) / 2);
        assert_eq!(destination.len(), video::TOP_BYTES);
        if !matches!(filter, Filter::HorizontalBlur | Filter::Bilinear) || (w == sw && h == sh) {
            video::blit_scaled(pixels, destination, scale);
        } else {
            if self.dimensions != Some((sw, sh, w, h)) {
                self.columns = axis(sw, w, 1);
                self.rows = axis(sh, h, sw);
                self.dimensions = Some((sw, sh, w, h));
            }
            for (x, column) in self.columns.iter().enumerate() {
                for (y, row) in self.rows.iter().enumerate() {
                    let upper = mix(
                        pixels[row.first + column.first],
                        pixels[row.first + column.second],
                        column.weight,
                    );
                    let rgb = if filter == Filter::Bilinear && row.weight != 0 {
                        let lower = mix(
                            pixels[row.second + column.first],
                            pixels[row.second + column.second],
                            column.weight,
                        );
                        mix(upper, lower, row.weight)
                    } else {
                        upper
                    };
                    let offset = ((x + left) * 240 + 239 - y - top) * 3;
                    destination[offset..offset + 3].copy_from_slice(&[
                        rgb as u8,
                        (rgb >> 8) as u8,
                        (rgb >> 16) as u8,
                    ]);
                }
            }
        }
        if matches!(filter, Filter::Scanlines | Filter::LcdGrid) {
            for x in 0..w {
                for y in 0..h {
                    let factor = match filter {
                        Filter::Scanlines if y % 2 == 1 => 205,
                        Filter::LcdGrid if x % 2 == 1 && y % 2 == 1 => 190,
                        Filter::LcdGrid if x % 2 == 1 || y % 2 == 1 => 225,
                        _ => continue,
                    };
                    let offset = ((x + left) * 240 + 239 - y - top) * 3;
                    for channel in &mut destination[offset..offset + 3] {
                        *channel = ((u32::from(*channel) * factor + 128) >> 8) as u8;
                    }
                }
            }
        }
    }
}
