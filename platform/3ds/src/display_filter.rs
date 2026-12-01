//! Presentation-only filters matching the desktop presets. Core pixels stay exact.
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
const fn axis<const SOURCE: usize, const TARGET: usize>() -> [Axis; TARGET] {
    let mut result = [Axis {
        first: 0,
        second: 0,
        weight: 0,
    }; TARGET];
    let mut i = 0;
    while i < TARGET {
        let numerator = i * SOURCE;
        let first = numerator / TARGET;
        result[i] = Axis {
            first,
            second: if first + 1 < SOURCE { first + 1 } else { first },
            weight: ((numerator % TARGET) * 65536 / TARGET) as u32,
        };
        i += 1;
    }
    result
}
#[inline(always)]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    if a == b {
        return a;
    }
    let t = t as i32;
    let channel = |shift: u32| {
        let a = ((a >> shift) & 255u32) as i32;
        let b = ((b >> shift) & 255u32) as i32;
        (a + (((b - a) * t + 32768) >> 16)) as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

/// Fixed-size filter kernels preserve exact sampling without frame-loop
/// allocation, division, or per-pixel filter selection.
#[derive(Default)]
pub struct Renderer {
    _private: (),
}
impl Renderer {
    pub fn draw(&mut self, pixels: &[u32], destination: &mut [u8], scale: Scale, filter: Filter) {
        if filter == Filter::Nearest {
            video::blit_scaled(pixels, destination, scale);
            return;
        }
        match (video::source_dimensions(pixels), scale) {
            ((160, 144), Scale::Native) => {
                dispatch::<160, 144, 160, 144>(pixels, destination, filter)
            }
            ((160, 144), Scale::FullHeight) => {
                dispatch::<160, 144, 267, 240>(pixels, destination, filter)
            }
            ((256, 224), Scale::Native) => {
                dispatch::<256, 224, 256, 224>(pixels, destination, filter)
            }
            ((256, 224), Scale::FullHeight) => {
                dispatch::<256, 224, 274, 240>(pixels, destination, filter)
            }
            _ => unreachable!(),
        }
    }
}

fn dispatch<const SW: usize, const SH: usize, const W: usize, const H: usize>(
    pixels: &[u32],
    destination: &mut [u8],
    filter: Filter,
) {
    match filter {
        Filter::HorizontalBlur => draw::<SW, SH, W, H, 1>(pixels, destination),
        Filter::Bilinear => draw::<SW, SH, W, H, 2>(pixels, destination),
        Filter::Scanlines => draw::<SW, SH, W, H, 3>(pixels, destination),
        Filter::LcdGrid => draw::<SW, SH, W, H, 4>(pixels, destination),
        Filter::Nearest => unreachable!(),
    }
}

fn draw<const SW: usize, const SH: usize, const W: usize, const H: usize, const FILTER: u8>(
    pixels: &[u32],
    destination: &mut [u8],
) {
    assert_eq!(pixels.len(), SW * SH);
    assert_eq!(destination.len(), video::TOP_BYTES);
    let (prefix, words, suffix) = unsafe { destination.align_to_mut::<u32>() };
    assert!(prefix.is_empty() && suffix.is_empty());
    let rows = &const { axis::<SH, H>() };
    let columns = &const { axis::<SW, W>() };
    let mut horizontal = [0u32; SH];
    let mut previous = None;
    for (x, column) in columns.iter().enumerate() {
        let start = ((x + (400 - W) / 2) * 240 * 3 + (240 - H) / 2 * 3) / 4;
        if FILTER == 3 && previous == Some(column.first) {
            words.copy_within(start - 180..start - 180 + H * 3 / 4, start);
            continue;
        }
        previous = Some(column.first);
        if FILTER <= 2 {
            for (y, rgb) in horizontal.iter_mut().enumerate() {
                let first = pixels[y * SW + column.first];
                *rgb = if column.weight != 0 {
                    mix(first, pixels[y * SW + column.second], column.weight)
                } else {
                    first
                };
            }
        }
        let sample = |y: usize| {
            let row = rows[y];
            let rgb = if FILTER <= 2 {
                let upper = horizontal[row.first];
                if FILTER == 2 && row.weight != 0 {
                    mix(upper, horizontal[row.second], row.weight)
                } else {
                    upper
                }
            } else {
                pixels[row.first * SW + column.first]
            };
            let factor = if FILTER == 3 && y % 2 == 1 {
                205
            } else if FILTER == 4 && x % 2 == 1 && y % 2 == 1 {
                190
            } else if FILTER == 4 && (x % 2 == 1 || y % 2 == 1) {
                225
            } else {
                return rgb;
            };
            // Red/blue occupy independent 16-bit lanes at these weights.
            (((rgb & 0xff00ff) * factor + 0x800080) >> 8 & 0xff00ff)
                | (((rgb & 0xff00) * factor + 0x8000) >> 8 & 0xff00)
        };
        // Four BGR pixels use three aligned stores into uncached LINEAR memory.
        for group in 0..H / 4 {
            let y = H - 1 - group * 4;
            let (a, b, c, d) = (sample(y), sample(y - 1), sample(y - 2), sample(y - 3));
            let offset = start + group * 3;
            words[offset] = ((a & 0xffffff) | b << 24).to_le();
            words[offset + 1] = ((b >> 8 & 0xffff) | c << 16).to_le();
            words[offset + 2] = ((c >> 16 & 0xff) | d << 8).to_le();
        }
    }
}

#[cfg(test)]
#[path = "display_filter_reference.rs"]
mod reference;
#[cfg(test)]
mod tests {
    #[test]
    fn optimized_filters_match_scalar_oracle_for_every_pixel() {
        for (w, h) in [(160, 144), (256, 224)] {
            let pixels: Vec<u32> = (0..w * h as u32)
                .map(|p| p.wrapping_mul(0x713594f7))
                .collect();
            for scale in [super::Scale::Native, super::Scale::FullHeight] {
                let mut actual = super::Renderer::default();
                let mut expected = super::reference::Renderer::default();
                for (filter, oracle_filter) in super::Filter::ALL
                    .into_iter()
                    .zip(super::reference::Filter::ALL)
                {
                    let mut a = vec![0x5a; super::video::TOP_BYTES];
                    let mut b = a.clone();
                    actual.draw(&pixels, &mut a, scale, filter);
                    expected.draw(&pixels, &mut b, scale, oracle_filter);
                    assert_eq!(a, b, "{w}x{h} {scale:?} {filter:?}");
                }
            }
        }
    }

    use super::*;
    fn pixel(dest: &[u8], x: usize, y: usize) -> u32 {
        let i = ((66 + x) * 240 + 239 - y) * 3;
        u32::from(dest[i]) | u32::from(dest[i + 1]) << 8 | u32::from(dest[i + 2]) << 16
    }
    #[test]
    fn filters_have_distinct_sampling_and_desktop_effect_strengths_without_changing_core_pixels() {
        let mut source = vec![0; 160 * 144];
        for y in 0..144 {
            source[y * 160 + 1] |= 0xff;
        }
        for x in 0..160 {
            source[160 + x] |= 0xff0000;
        }
        let original = source.clone();
        let mut renderer = Renderer::default();
        let mut dest = vec![0; video::TOP_BYTES];
        renderer.draw(&source, &mut dest, Scale::FullHeight, Filter::Nearest);
        assert_eq!(pixel(&dest, 1, 1), 0);
        renderer.draw(
            &source,
            &mut dest,
            Scale::FullHeight,
            Filter::HorizontalBlur,
        );
        assert_eq!(pixel(&dest, 1, 1), 0x99);
        renderer.draw(&source, &mut dest, Scale::FullHeight, Filter::Bilinear);
        assert_eq!(pixel(&dest, 1, 1), 0x990099);
        assert_eq!(source, original);
        source.fill(0xffffff);
        renderer.draw(&source, &mut dest, Scale::FullHeight, Filter::Scanlines);
        assert_eq!(pixel(&dest, 0, 0), 0xffffff);
        assert_eq!(pixel(&dest, 0, 1), 0xcccccc);
        renderer.draw(&source, &mut dest, Scale::FullHeight, Filter::LcdGrid);
        assert_eq!(pixel(&dest, 0, 0), 0xffffff);
        assert_eq!(pixel(&dest, 1, 0), 0xe0e0e0);
        assert_eq!(pixel(&dest, 1, 1), 0xbdbdbd);
        assert!(dest[..66 * 240 * 3].iter().all(|b| *b == 0));
    }
}
