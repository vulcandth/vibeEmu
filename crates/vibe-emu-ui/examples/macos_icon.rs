//! Build the backed macOS icon for both the Finder bundle and the running
//! application. The transparent logo used by the welcome screen stays separate.
use std::{fs::File, io, path::Path};
use vibe_emu_frontend::image::{read_icon, write_png};

const SIZE: usize = 1024;
const SAMPLES: usize = 4;
const AREA: u32 = (SAMPLES * SAMPLES) as u32;
const FACE: usize = 824;
const RADIUS: usize = 190;
const CANVAS: usize = SIZE * SAMPLES;
const LOGO: usize = 512;
const TEXEL: usize = 5;

fn inside(x: usize, y: usize) -> bool {
    // Distance to the nearest point of the rounded rectangle's inner square.
    let corner = ((SIZE - FACE) / 2 + RADIUS) * SAMPLES;
    let distance = |p: usize| corner.saturating_sub(p.min(CANVAS - 1 - p));
    distance(x).pow(2) + distance(y).pow(2) <= (SAMPLES * RADIUS).pow(2)
}

fn sample(logo: &[u8], x: usize, y: usize) -> [u8; 4] {
    let margin = (CANVAS - LOGO * TEXEL) / 2;
    let coord = |p: usize| {
        p.checked_sub(margin)
            .map(|v| v / TEXEL)
            .filter(|&v| v < LOGO)
    };
    match (coord(x), coord(y)) {
        (Some(x), Some(y)) => logo.as_chunks::<4>().0[y * LOGO + x],
        _ => [0; 4],
    }
}

fn main() -> io::Result<()> {
    let gfx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gfx");
    let logo = read_icon(include_bytes!("../../../gfx/vibeEmu_512px.png"), 512)
        .filter(|i| (i.width, i.height) == (512, 512))
        .expect("expected the 512 px player logo");
    let mut output = vec![0; SIZE * SIZE * 4];
    for (i, pixel) in output.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // The 824 px face has a 100 px clear margin on each side.
        // At 4× coverage each logo texel occupies exactly 5×5 samples.
        let x = i % SIZE;
        let y = i / SIZE;
        let background = [42u32, 56, 83].map(|c| c - y as u32 * 32 / SIZE as u32);
        let mut rgb = [0u32; 3];
        let mut coverage = 0;
        for sy in y * SAMPLES..(y + 1) * SAMPLES {
            for sx in x * SAMPLES..(x + 1) * SAMPLES {
                if !inside(sx, sy) {
                    continue;
                }
                coverage += 1;
                let [r, g, b, a] = sample(&logo.rgba, sx, sy);
                let a = u32::from(a);
                for ((sum, bg), fg) in rgb.iter_mut().zip(background).zip([r, g, b]) {
                    *sum += bg * (255 - a) + u32::from(fg) * a;
                }
            }
        }
        if coverage > 0 {
            for (out, sum) in pixel.iter_mut().zip(rgb) {
                *out = ((sum + coverage * 127) / (coverage * 255)) as u8;
            }
            pixel[3] = ((coverage * 255 + AREA / 2) / AREA) as u8;
        }
    }
    write_png(
        File::create(gfx.join("app_icons/macos.png"))?,
        SIZE as u32,
        SIZE as u32,
        png::ColorType::Rgba,
        &output,
    )
}
