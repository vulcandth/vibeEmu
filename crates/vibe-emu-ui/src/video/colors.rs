//! Palette usage colors and the matching legend.
use super::model::Source;

pub(super) const GRAY: [u32; 4] = [0x00FFFFFF, 0x00AAAAAA, 0x00555555, 0x00000000];
pub(super) const UNUSED: [u32; 4] = [0x00282C34, 0x00353A44, 0x00454C58, 0x00586270];
// Matches palettes.png in the repo root: BG row first, OBJ row second, palettes 0-7.
const VRAM_TILE_BG_USAGE_SWATCHES: [u32; 8] = [
    0x00A1B0C0, 0x00E51D4E, 0x008BE71B, 0x002E96FE, 0x00FEE01D, 0x00F48334, 0x0046F1F1, 0x00DE35EE,
];
const VRAM_TILE_OBJ_USAGE_SWATCHES: [u32; 8] = [
    0x00536272, 0x008D0F05, 0x001CB22E, 0x004605CC, 0x00FE79A9, 0x009B6528, 0x00499A91, 0x007C1E5F,
];

pub(super) fn swatch(source: Source, palette: usize) -> u32 {
    match source {
        Source::Bg => VRAM_TILE_BG_USAGE_SWATCHES[palette],
        Source::Obj => VRAM_TILE_OBJ_USAGE_SWATCHES[palette],
    }
}

pub(super) fn shade(swatch: u32, color_idx: usize) -> u32 {
    let (red, green, blue) = rgb_components(swatch);
    let (hue, lightness, saturation) = rgb_to_hsl(red, green, blue);
    let target_lightness = match color_idx {
        0 => 0.92,
        1 => lightness,
        2 => lightness * 0.62,
        _ => lightness * 0.33,
    }
    .clamp(0.0, 1.0);
    let (red, green, blue) = hsl_to_rgb(hue, target_lightness, saturation);
    rgb_color(red, green, blue)
}

fn rgb_components(color: u32) -> (f32, f32, f32) {
    (
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    )
}

fn rgb_color(red: f32, green: f32, blue: f32) -> u32 {
    let red = (red.clamp(0.0, 1.0) * 255.0).round() as u32;
    let green = (green.clamp(0.0, 1.0) * 255.0).round() as u32;
    let blue = (blue.clamp(0.0, 1.0) * 255.0).round() as u32;
    (red << 16) | (green << 8) | blue
}

fn rgb_to_hsl(red: f32, green: f32, blue: f32) -> (f32, f32, f32) {
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let lightness = (max + min) * 0.5;
    let delta = max - min;

    if delta <= f32::EPSILON {
        return (0.0, lightness, 0.0);
    }

    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if (max - red).abs() <= f32::EPSILON {
        ((green - blue) / delta).rem_euclid(6.0)
    } else if (max - green).abs() <= f32::EPSILON {
        ((blue - red) / delta) + 2.0
    } else {
        ((red - green) / delta) + 4.0
    } / 6.0;

    (hue, lightness, saturation)
}

fn hsl_to_rgb(hue: f32, lightness: f32, saturation: f32) -> (f32, f32, f32) {
    if saturation <= f32::EPSILON {
        return (lightness, lightness, lightness);
    }

    let q = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let p = 2.0 * lightness - q;

    (
        hue_to_rgb(p, q, hue + 1.0 / 3.0),
        hue_to_rgb(p, q, hue),
        hue_to_rgb(p, q, hue - 1.0 / 3.0),
    )
}

fn hue_to_rgb(p: f32, q: f32, hue: f32) -> f32 {
    let hue = hue.rem_euclid(1.0);
    if hue < 1.0 / 6.0 {
        p + (q - p) * 6.0 * hue
    } else if hue < 0.5 {
        q
    } else if hue < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - hue) * 6.0
    } else {
        p
    }
}
