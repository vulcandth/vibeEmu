//! Display colors for the desktop and Android players.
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
    ("Grayscale", GREYSCALE),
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

/// Display treatment for the Game Boy Color LCD. The values are stable
/// Android IDs. Desktop preferences use the kebab-case names.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CgbColors {
    #[default]
    Unfiltered = 0,
    Lcd = 1,
    DmgPalette = 2,
}

impl CgbColors {
    pub fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Lcd,
            2 => Self::DmgPalette,
            _ => Self::Unfiltered,
        }
    }

    /// Apply the color treatment to LCD pixels in display order. A game
    /// running in CGB mode can use an SGB border, including a static one.
    /// The 160 × 144 screen starts at (48, 40) in the 256 × 224 picture.
    pub fn pixels(
        self,
        cgb: bool,
        shades: Palette,
        bordered: bool,
        pixels: impl Iterator<Item = u32>,
    ) -> impl Iterator<Item = u32> {
        let transform = self.transform(cgb, shades);
        pixels.enumerate().map(move |(i, pixel)| {
            if bordered && (!(40..184).contains(&(i / 256)) || !(48..208).contains(&(i % 256))) {
                pixel
            } else {
                transform(pixel)
            }
        })
    }

    fn transform(self, cgb: bool, shades: Palette) -> impl Fn(u32) -> u32 + Copy {
        let mode = if cgb { self } else { Self::Unfiltered };
        let table = if mode == Self::Lcd { &LCD[..] } else { &[] };
        move |rgb| match mode {
            Self::Unfiltered => rgb,
            Self::Lcd => {
                // Reverse the PPU's five-to-eight bit expansion.
                let index = ((rgb >> 9) & 0x7c00) | ((rgb >> 6) & 0x3e0) | ((rgb >> 3) & 31);
                table[index as usize]
            }
            Self::DmgPalette => {
                // Rec. 709 luma weights scaled to 256. Quantize the source,
                // even if the user's four shades are inverted or identical.
                let y = 54 * (rgb >> 16 & 255) + 183 * (rgb >> 8 & 255) + 19 * (rgb & 255);
                shades[3 - (y >> 14) as usize]
            }
        }
    }
}

// An approximation of the GBC's display. Its
// reflective LCD has a raised black point, a warm white point and
// overlapping primaries, especially green and blue. See the display research
// at https://bgb.bircd.org/reality/ and https://gbcc.dev/technology/.
// Generate all 32³ entries once. No curve work in the per-pixel loop.
static LCD: std::sync::LazyLock<Box<[u32]>> = std::sync::LazyLock::new(|| {
    (0..32768u32)
        .map(|rgb| {
            let light = |channel: u32| {
                let x = (channel & 31) as f64 / 31.0;
                // Soften the two ends of the ramp before mixing emitted light.
                let level = x * (0.60 + 0.40 * x * (3.0 - 2.0 * x));
                level * level
            };
            let r = light(rgb >> 10);
            let g = light(rgb >> 5);
            let b = light(rgb);
            let channel = |black: f64, white: f64, light: f64| {
                (black * black + light * (white * white - black * black))
                    .sqrt()
                    .round() as u32
            };
            let red = channel(32., 245., 0.76 * r + 0.21 * g + 0.03 * b);
            let green = channel(35., 243., 0.10 * r + 0.62 * g + 0.28 * b);
            let blue = channel(40., 225., 0.04 * r + 0.10 * g + 0.86 * b);
            red << 16 | green << 8 | blue
        })
        .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_cgb_displays_change_and_unfiltered_is_the_default() {
        let pixel = 0x7d49e5;
        assert_eq!(CgbColors::default().transform(true, CLASSIC)(pixel), pixel);
        assert_eq!(CgbColors::from_id(-1), CgbColors::Unfiltered);
        for mode in [CgbColors::Unfiltered, CgbColors::Lcd, CgbColors::DmgPalette] {
            assert_eq!(CgbColors::from_id(mode as i32), mode);
            assert_eq!(mode.transform(false, CLASSIC)(pixel), pixel);
        }
    }

    #[test]
    fn cgb_filters_leave_the_sgb_border_and_monochrome_games_intact() {
        let source = 0x102030;
        for cgb in [false, true] {
            let image = CgbColors::DmgPalette
                .pixels(cgb, SUNSET, true, std::iter::repeat_n(source, 256 * 224))
                .collect::<Vec<_>>();
            assert_eq!(
                image.iter().filter(|&&px| px != source).count(),
                if cgb { 160 * 144 } else { 0 }
            );
            for i in [40 * 256 + 48, 183 * 256 + 207] {
                assert_eq!(image[i], if cgb { SUNSET[3] } else { source });
            }
            for i in [
                39 * 256 + 48,
                40 * 256 + 47,
                184 * 256 + 207,
                183 * 256 + 208,
            ] {
                assert_eq!(image[i], source);
            }
        }
    }

    #[test]
    fn four_shades_follow_luma_even_for_an_inverted_palette() {
        let palette = [0, 0x22, 0x33, 0xffffff];
        let convert = CgbColors::DmgPalette.transform(true, palette);
        for intensity in 0..=255u32 {
            assert_eq!(
                convert(intensity * 0x010101),
                palette[3 - (intensity / 64) as usize]
            );
        }
        assert_eq!(convert(0x00ff00), palette[1]);
        assert_eq!(convert(0xffff00), palette[0]);
        assert_eq!(convert(0x0000ff), palette[3]);
        assert_eq!(convert(0xff00ff), palette[2]);
    }

    #[test]
    fn lcd_uses_the_full_15_bit_range_and_preserves_channel_order() {
        let convert = CgbColors::Lcd.transform(true, CLASSIC);
        let expand = |v: u32| (v << 3) | (v >> 2);
        for r in 0..32 {
            for g in 0..32 {
                for b in 0..32 {
                    let index = r << 10 | g << 5 | b;
                    assert_eq!(
                        convert(expand(r) << 16 | expand(g) << 8 | expand(b)),
                        LCD[index as usize]
                    );
                }
            }
        }
        assert_eq!(convert(0), 0x202328);
        assert_eq!(convert(0xffffff), 0xf5f3e1);
        for shift in [0, 8, 16] {
            let mut previous = 0;
            for v in 0..32 {
                let y = (convert(expand(v) * 0x010101) >> shift) & 255;
                assert!(y >= previous);
                previous = y;
            }
            let primary = convert(255 << shift);
            assert!((primary >> shift & 255) > 170);
        }
        assert!((convert(255) >> 8 & 255) > (convert(0xff0000) >> 8 & 255));
    }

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
