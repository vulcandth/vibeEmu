//! Exact RGB presentation with nearest-neighbor scaling on the rotated top LCD.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scale {
    Native,
    #[default]
    FullHeight,
}
impl Scale {
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Original",
            Self::FullHeight => "Full height",
        }
    }
}

pub const TOP_BYTES: usize = 400 * 240 * 3;
pub const UPDATE_OFFSET: usize = 120 * 240 * 3;
pub const UPDATE_BYTES: usize = 160 * 240 * 3;

/// Copy every RGB bit, preserving the border and ignoring only the unused alpha.
/// Columns are contiguous on the physical framebuffer, unlike emulator rows.
pub fn blit_bgr8(pixels: &[u32], destination: &mut [u8]) {
    blit::<160, 144, 160, 144>(pixels, destination);
}

/// Fit 267×240 (rounded 10:9), centered without cropping; never blend GB colors.
/// The caller clears borders when changing scale or reusing a differently sized surface.
pub fn blit_scaled(pixels: &[u32], destination: &mut [u8], scale: Scale) {
    if pixels.len() == 256 * 224 {
        match scale {
            Scale::Native => blit::<256, 224, 256, 224>(pixels, destination),
            Scale::FullHeight => blit::<256, 224, 274, 240>(pixels, destination),
        }
        return;
    }
    match scale {
        Scale::Native => blit::<160, 144, 160, 144>(pixels, destination),
        Scale::FullHeight => blit::<160, 144, 267, 240>(pixels, destination),
    }
}

/// Completed SGB images include the 256×224 border; GB/GBC are 160×144.
pub fn source_dimensions(pixels: &[u32]) -> (usize, usize) {
    match pixels.len() {
        23040 => (160, 144),
        57344 => (256, 224),
        _ => panic!("Unknown completed framebuffer dimensions"),
    }
}

pub fn output_dimensions(pixels: &[u32], scale: Scale) -> (usize, usize) {
    let (w, h) = source_dimensions(pixels);
    match scale {
        Scale::Native => (w, h),
        Scale::FullHeight => ((w * 240 + h / 2) / h, 240),
    }
}

const fn scaled_rows<const SW: usize, const SH: usize, const H: usize>() -> [usize; 240] {
    let mut rows = [0; 240];
    let mut y = 0;
    while y < 240 {
        rows[y] = y * SH / H * SW;
        y += 1;
    }
    rows
}
#[inline(always)]
fn source_row<const SW: usize, const SH: usize, const H: usize>(y: usize) -> usize {
    if H == SH {
        y * SW
    } else {
        (const { scaled_rows::<SW, SH, H>() })[y]
    }
}

// Separate monomorphizations keep runtime integer division out of both paths.
// Native rendering also avoids the scaled-row lookup and repeated-column copy.
fn blit<const SW: usize, const SH: usize, const W: usize, const H: usize>(
    pixels: &[u32],
    destination: &mut [u8],
) {
    assert_eq!(pixels.len(), SW * SH);
    assert_eq!(destination.len(), TOP_BYTES);
    // LINEAR framebuffer memory is word-aligned. Packing four BGR pixels into
    // three words avoids twelve individual byte stores, without quantization.
    let (prefix, words, suffix) = unsafe { destination.align_to_mut::<u32>() };
    assert!(prefix.is_empty() && suffix.is_empty());
    let left = (400 - W) / 2;
    let bottom = (240 - H) / 2;
    let mut previous_x = None;
    for x in 0..W {
        let start = ((x + left) * 240 * 3 + bottom * 3) / 4;
        let sx = x * SW / W;
        // Nearest scaling repeats 107 columns. Copy their already packed BGR
        // bytes instead of rereading and repacking the same GB pixels.
        if W != SW && previous_x == Some(sx) {
            words.copy_within(start - 180..start - 180 + H * 3 / 4, start);
            continue;
        }
        previous_x = Some(sx);
        for group in 0..H / 4 {
            let row = H - 1 - group * 4;
            let a = pixels[source_row::<SW, SH, H>(row) + sx];
            let b = pixels[source_row::<SW, SH, H>(row - 1) + sx];
            let c = pixels[source_row::<SW, SH, H>(row - 2) + sx];
            let d = pixels[source_row::<SW, SH, H>(row - 3) + sx];
            let offset = start + group * 3;
            words[offset] = ((a & 0xffffff) | (b << 24)).to_le();
            words[offset + 1] = (((b >> 8) & 0xffff) | (c << 16)).to_le();
            words[offset + 2] = (((c >> 16) & 0xff) | (d << 8)).to_le();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sgb_border_and_viewport_map_every_pixel_in_both_sizes() {
        let pixels: Vec<u32> = (0..256 * 224u32)
            .map(|p| p.wrapping_mul(0x71359) & 0xffffff)
            .collect();
        for scale in [Scale::Native, Scale::FullHeight] {
            let mut dest = vec![0; TOP_BYTES];
            blit_scaled(&pixels, &mut dest, scale);
            let (w, h) = output_dimensions(&pixels, scale);
            let (left, top) = ((400 - w) / 2, (240 - h) / 2);
            for x in 0..400 {
                for y in 0..240 {
                    let offset = (x * 240 + 239 - y) * 3;
                    let actual = u32::from(dest[offset])
                        | u32::from(dest[offset + 1]) << 8
                        | u32::from(dest[offset + 2]) << 16;
                    let expected = if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
                        pixels[(y - top) * 224 / h * 256 + (x - left) * 256 / w]
                    } else {
                        0
                    };
                    assert_eq!(actual, expected, "{scale:?} {x},{y}");
                }
            }
        }
    }

    #[test]
    fn full_height_maps_every_pixel_without_cropping_or_blending() {
        let source: Vec<u32> = (0..160 * 144).map(|p| p as u32).collect();
        let mut dest = vec![0; TOP_BYTES];
        blit_scaled(&source, &mut dest, Scale::FullHeight);
        for x in 0..400 {
            for y in 0..240 {
                let offset = (x * 240 + 239 - y) * 3;
                let actual = u32::from(dest[offset])
                    | u32::from(dest[offset + 1]) << 8
                    | u32::from(dest[offset + 2]) << 16;
                let expected = if (66..333).contains(&x) {
                    source[y * 144 / 240 * 160 + (x - 66) * 160 / 267]
                } else {
                    0
                };
                assert_eq!(actual, expected, "pixel {x},{y}");
            }
        }
    }
    #[test]
    fn rotated_copy_matches_every_original_pixel_and_preserves_borders() {
        let pixels: Vec<u32> = (0..160 * 144)
            .map(|i| (i as u32).wrapping_mul(0x17834597))
            .collect();
        let mut actual = vec![0x5a; TOP_BYTES];
        let mut expected = actual.clone();
        for y in 0..144 {
            for x in 0..160 {
                let pixel = pixels[y * 160 + x];
                let offset = ((x + 120) * 240 + 239 - (y + 48)) * 3;
                expected[offset..offset + 3].copy_from_slice(&[
                    pixel as u8,
                    (pixel >> 8) as u8,
                    (pixel >> 16) as u8,
                ]);
                assert!(offset >= UPDATE_OFFSET);
                assert!(offset + 3 <= UPDATE_OFFSET + UPDATE_BYTES);
            }
        }
        blit_bgr8(&pixels, &mut actual);
        assert_eq!(actual, expected);
    }
}
