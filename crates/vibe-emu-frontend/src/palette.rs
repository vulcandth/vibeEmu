//! Monochrome display colors for the desktop and Android players.
//! Each shade is an opaque 24-bit RGB value, ordered from light to dark.

pub type Palette = [u32; 4];

/// Original Game Boy green, matching a new core machine.
pub const CLASSIC: Palette = [0x9bbc0f, 0x8bac0f, 0x306230, 0x0f380f];
/// Cooler green, previously the Android "neutral" setting.
pub const LCD_GREEN: Palette = [0xe0f8d0, 0x88c070, 0x346856, 0x081820];
pub const GREYSCALE: Palette = [0xffffff, 0xaaaaaa, 0x555555, 0];

/// Sunset shades used in the Cloudrise palette editor example.
pub const SUNSET: Palette = [0xffe8b0, 0xf48b79, 0x7c5c94, 0x142749];

/// Preset order also supplies the IDs for Android's PaletteChoice.
pub const PRESETS: [(&str, Palette); 4] = [
    ("Classic", CLASSIC),
    ("LCD green", LCD_GREEN),
    ("Greyscale", GREYSCALE),
    ("Sunset", SUNSET),
];

/// Divide each sRGB channel into thirds, rounding down like the desktop editor.
pub fn interpolate(light: u32, dark: u32) -> Palette {
    let blend = |step: u32| {
        [16, 8, 0]
            .into_iter()
            .map(|shift| {
                let a = (light >> shift) & 255;
                let b = (dark >> shift) & 255;
                ((a * (3 - step) + b * step) / 3) << shift
            })
            .sum()
    };
    [light, blend(1), blend(2), dark]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_matches_the_core_palette() {
        let machine = vibe_emu_core::gameboy::GameBoy::default();
        assert_eq!(CLASSIC, machine.inspect().dmg_palette());
    }

    #[test]
    fn interpolation_uses_each_channel_and_preserves_both_endpoints() {
        assert_eq!(interpolate(0xffffff, 0), GREYSCALE);
        assert_eq!(
            interpolate(0xff00fe, 0x00ff00),
            [0xff00fe, 0xaa55a9, 0x55aa54, 0x00ff00]
        );
        assert_eq!(interpolate(0x451209, 0x451209), [0x451209; 4]);
    }
}
