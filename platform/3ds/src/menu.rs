//! Retained menu description and a small software renderer shared by device and previews.
//! Rendering has no emulator, filesystem or SDK dependencies; screen actions live elsewhere.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub const PAGE_ROWS: usize = 5;
const FONT: &[u8] = include_bytes!("../assets/ui-font.bin");
// Match the shared vibeEmu logo palette in Android ui/theme/Color.kt.
const BG: u32 = 0x12070b;
const PANEL: u32 = 0x1b0c12;
const TEXT: u32 = 0xffe6ee;
const MUTED: u32 = 0xf3c3d2;
const ACCENT: u32 = 0x39c6e3;
const PINK: u32 = 0xff4f8b;
const LOGO_SMALL: &[u8] = include_bytes!("../assets/logo-28.rgba");
const LOGO_LARGE: &[u8] = include_bytes!("../assets/logo-72.rgba");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    List,
    Playing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Game,
    Play,
    Save,
    Load,
    Settings,
    Camera,
    Audio,
    Back,
    Reset,
    Exit,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub icon: Icon,
}
impl Row {
    pub fn new(label: impl Into<String>, value: impl Into<String>, icon: Icon) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            icon,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub layout: Layout,
    pub title: String,
    pub subtitle: String,
    pub rows: Vec<Row>,
    pub selected: usize,
    pub notice: String,
    pub error: bool,
    pub footer: String,
}
impl View {
    /// A touch selects the same visible row used by physical/remote navigation.
    pub fn hit(&self, x: u16, y: u16) -> Option<usize> {
        if self.layout != Layout::List || !(12..308).contains(&x) || !(70..208).contains(&y) {
            return None;
        }
        let row = usize::from((y - 70) / 28);
        if (y - 70) % 28 >= 26 {
            return None;
        }
        let index = self.selected / PAGE_ROWS * PAGE_ROWS + row;
        (index < self.rows.len()).then_some(index)
    }
    pub fn render(&self) -> Canvas {
        let mut c = Canvas::new(BG);
        c.rect(0, 0, 320, 3, ACCENT);
        c.rect(220, 0, 100, 3, PINK);
        c.logo(12, 5, 28, LOGO_SMALL);
        c.text(47, 9, "vibeEmu", 1, TEXT, 160);
        c.text(246, 12, "GB / GBC", 0, MUTED, 72);
        c.text(14, 31, &self.title, 2, TEXT, 290);
        c.text(15, 56, &self.subtitle, 0, MUTED, 290);
        if self.error {
            c.round_rect(12, 76, 296, 132, 6, PANEL);
            let mut line = String::new();
            let mut y = 84;
            for word in self.notice.split_whitespace() {
                if c.text_width(&format!("{line} {word}"), 0) > 268 {
                    c.text(23, y, &line, 0, 0xffa6a0, 270);
                    line.clear();
                    y += 18;
                    if y > 184 {
                        break;
                    }
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            c.text(23, y, &line, 0, 0xffa6a0, 270);
            c.text(14, 224, "B Resume   X Menu", 0, MUTED, 290);
            return c;
        }
        if self.layout == Layout::Playing {
            c.round_rect(12, 78, 296, 100, 7, PANEL);
            c.logo(24, 92, 72, LOGO_LARGE);
            c.round_rect(112, 91, 28, 28, 7, ACCENT);
            // Center the glyph's 15×16 ink bounds (with a 5px top bearing),
            // rather than its padded 24×28 font cell, inside the 28px button.
            c.text(118, 92, "X", 2, BG, 22);
            c.text(150, 93, "Emulator menu", 1, TEXT, 152);
            c.text(112, 126, "Press X to pause", 0, MUTED, 185);
            c.text(112, 146, "Saves, display and audio", 0, MUTED, 185);
            c.round_rect(12, 184, 296, 35, 5, PANEL);
            c.text(23, 186, "D-pad / Circle Pad: move", 0, TEXT, 280);
            c.text(23, 202, "A/B, Start/Select: game controls", 0, MUTED, 280);
            c.text(14, 224, "Game Boy / Game Boy Color", 0, MUTED, 280);
            return c;
        }
        let first = self.selected / PAGE_ROWS * PAGE_ROWS;
        for (i, row) in self.rows.iter().enumerate().skip(first).take(PAGE_ROWS) {
            let y = 70 + (i - first) * 28;
            let active = i == self.selected;
            c.round_rect(12, y, 296, 26, 5, if active { 0x12313a } else { PANEL });
            if active {
                c.round_rect(12, y + 5, 3, 16, 1, ACCENT);
            }
            c.icon(21, y + 3, row.icon, if active { ACCENT } else { MUTED });
            let value_width = c.text_width(&row.value, 0).min(116);
            c.text(47, y + 3, &row.label, 1, TEXT, 248 - value_width);
            if !row.value.is_empty() {
                c.text(
                    296 - value_width,
                    y + 5,
                    &row.value,
                    0,
                    if active { ACCENT } else { MUTED },
                    value_width,
                );
            }
        }
        if self.rows.is_empty() {
            c.text(16, 98, "No games found", 1, TEXT, 285);
            c.text(16, 127, "Copy .gb / .gbc files to /roms/gb", 0, MUTED, 285);
        }
        if !self.notice.is_empty() {
            c.rect(12, 207, 296, 16, BG);
            c.text(
                15,
                207,
                &self.notice,
                0,
                if self.error { 0xffa6a0 } else { ACCENT },
                290,
            );
        }
        c.rect(0, 225, 320, 15, PANEL);
        c.text(14, 224, &self.footer, 0, MUTED, 250);
        if self.rows.len() > PAGE_ROWS {
            c.text(
                270,
                224,
                &format!(
                    "{}/{}",
                    first / PAGE_ROWS + 1,
                    self.rows.len().div_ceil(PAGE_ROWS)
                ),
                0,
                ACCENT,
                45,
            );
        }
        c
    }
}

pub struct Canvas {
    pub pixels: Vec<u32>,
}
impl Canvas {
    pub fn new(color: u32) -> Self {
        Self {
            pixels: vec![color; WIDTH * HEIGHT],
        }
    }
    fn logo(&mut self, x: usize, y: usize, size: usize, rgba: &[u8]) {
        assert_eq!(rgba.len(), size * size * 4);
        for row in 0..size {
            for column in 0..size {
                let i = (row * size + column) * 4;
                let alpha = u32::from(rgba[i + 3]);
                if x + column >= WIDTH || y + row >= HEIGHT {
                    continue;
                }
                let old = self.pixels[(y + row) * WIDTH + x + column];
                let mut color = 0;
                for (channel, shift) in [(0, 16), (1, 8), (2, 0)] {
                    color |= ((u32::from(rgba[i + channel]) * alpha
                        + ((old >> shift) & 255) * (255 - alpha)
                        + 127)
                        / 255)
                        << shift;
                }
                self.pixel(x + column, y + row, color);
            }
        }
    }
    fn pixel(&mut self, x: usize, y: usize, color: u32) {
        if x < WIDTH && y < HEIGHT {
            self.pixels[y * WIDTH + x] = color;
        }
    }
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        for yy in y..(y + h).min(HEIGHT) {
            for xx in x..(x + w).min(WIDTH) {
                self.pixel(xx, yy, color);
            }
        }
    }
    fn round_rect(&mut self, x: usize, y: usize, w: usize, h: usize, r: usize, color: u32) {
        for yy in 0..h {
            for xx in 0..w {
                let dx = r.saturating_sub(xx).max((xx + r + 1).saturating_sub(w));
                let dy = r.saturating_sub(yy).max((yy + r + 1).saturating_sub(h));
                if dx * dx + dy * dy <= r * r {
                    self.pixel(x + xx, y + yy, color);
                }
            }
        }
    }
    fn line(&mut self, x: usize, y: usize, dx: isize, dy: isize, color: u32) {
        let steps = dx.unsigned_abs().max(dy.unsigned_abs()).max(1);
        for i in 0..=steps {
            self.pixel(
                (x as isize + dx * i as isize / steps as isize) as usize,
                (y as isize + dy * i as isize / steps as isize) as usize,
                color,
            );
        }
    }
    fn icon(&mut self, x: usize, y: usize, icon: Icon, color: u32) {
        match icon {
            Icon::Play => {
                for i in 0..12 {
                    self.rect(x + 4 + i, y + 3 + i / 2, 1, 13 - i, color);
                }
            }
            Icon::Game => {
                self.round_rect(x + 2, y, 15, 20, 3, color);
                self.rect(x + 5, y + 3, 9, 8, BG);
                self.rect(x + 5, y + 14, 5, 1, BG);
                self.rect(x + 7, y + 12, 1, 5, BG);
                self.rect(x + 12, y + 14, 2, 2, BG);
            }
            Icon::Save => {
                self.round_rect(x + 2, y + 2, 16, 16, 2, color);
                self.rect(x + 5, y + 2, 9, 5, BG);
                self.rect(x + 5, y + 11, 10, 7, BG);
                self.rect(x + 7, y + 13, 6, 1, color);
            }
            Icon::Load | Icon::Back | Icon::Exit => {
                self.line(x + 3, y + 10, 13, 0, color);
                self.line(x + 3, y + 10, 5, -5, color);
                self.line(x + 3, y + 10, 5, 5, color);
                if icon != Icon::Back {
                    self.line(x + 18, y + 3, 0, 14, color);
                }
            }
            Icon::Settings => {
                for (yy, knob) in [(5, 5), (10, 12), (15, 8)] {
                    self.rect(x + 2, y + yy, 16, 1, color);
                    self.rect(x + knob, y + yy - 2, 3, 5, color);
                }
            }
            Icon::Camera => {
                self.round_rect(x + 1, y + 5, 18, 13, 2, color);
                self.rect(x + 5, y + 2, 7, 3, color);
                self.round_rect(x + 6, y + 7, 9, 9, 4, BG);
                self.round_rect(x + 8, y + 9, 5, 5, 2, color);
            }
            Icon::Audio => {
                self.rect(x + 2, y + 7, 5, 7, color);
                for i in 0..5 {
                    self.rect(x + 7 + i, y + 7 - i, 1, 7 + i * 2, color);
                }
                self.line(x + 15, y + 5, 3, 5, color);
                self.line(x + 18, y + 10, -3, 5, color);
            }
            Icon::Reset => {
                self.line(x + 4, y + 4, 12, 0, color);
                self.line(x + 16, y + 4, 0, 12, color);
                self.line(x + 16, y + 16, -12, 0, color);
                self.line(x + 4, y + 16, 0, -7, color);
                self.line(x + 4, y + 4, 4, -3, color);
                self.line(x + 4, y + 4, 4, 3, color);
            }
        }
    }
    fn font(size: usize) -> (usize, usize, usize) {
        match size {
            0 => (0, 12, 16),
            1 => (95 + 95 * 12 * 16, 16, 20),
            _ => (190 + 95 * 12 * 16 + 95 * 16 * 20, 24, 28),
        }
    }
    fn glyph(ch: char) -> usize {
        if (' '..='~').contains(&ch) {
            ch as usize - 32
        } else {
            b'?' as usize - 32
        }
    }
    fn text_width(&self, text: &str, size: usize) -> usize {
        let (base, _, _) = Self::font(size);
        text.chars()
            .map(|c| FONT[base + Self::glyph(c)] as usize)
            .sum()
    }
    fn text(&mut self, x: usize, y: usize, text: &str, size: usize, color: u32, max_width: usize) {
        let (base, w, h) = Self::font(size);
        let mut pen = x;
        for ch in text.chars() {
            let g = Self::glyph(ch);
            let advance = FONT[base + g] as usize;
            if pen + advance > x + max_width {
                break;
            }
            for yy in 0..h {
                for xx in 0..w {
                    if pen + xx >= WIDTH || y + yy >= HEIGHT || pen + xx >= x + max_width {
                        continue;
                    }
                    let a = u32::from(FONT[base + 95 + g * w * h + yy * w + xx]);
                    if a == 0 {
                        continue;
                    }
                    let old = self.pixels[(y + yy) * WIDTH + pen + xx];
                    let mut blended = 0;
                    for shift in [0, 8, 16] {
                        blended |= ((((color >> shift) & 255) * a
                            + ((old >> shift) & 255) * (255 - a)
                            + 127)
                            / 255)
                            << shift;
                    }
                    self.pixel(pen + xx, y + yy, blended);
                }
            }
            pen += advance;
        }
    }
    /// Convert to libctru's rotated RGB565 bottom surface.
    pub fn rgb565(&self, output: &mut [u16]) {
        assert_eq!(output.len(), WIDTH * HEIGHT);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let p = self.pixels[y * WIDTH + x];
                output[x * HEIGHT + (HEIGHT - 1 - y)] =
                    (((p >> 19) & 31) << 11 | ((p >> 10) & 63) << 5 | ((p >> 3) & 31)) as u16;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn touch_follows_visible_page_and_rejects_gutters() {
        let v = View {
            layout: Layout::List,
            title: "Library".into(),
            subtitle: String::new(),
            rows: (0..12)
                .map(|i| Row::new(format!("Game {i}"), "", Icon::Game))
                .collect(),
            selected: 6,
            notice: String::new(),
            error: false,
            footer: String::new(),
        };
        assert_eq!(v.hit(25, 80), Some(5));
        assert_eq!(v.hit(25, 110), Some(6));
        assert_eq!(v.hit(25, 97), None);
        assert_eq!(v.hit(319, 100), None);
        let c = v.render();
        assert_eq!(c.pixels.len(), WIDTH * HEIGHT);
        let mut out = vec![0; WIDTH * HEIGHT];
        c.rgb565(&mut out);
        assert_ne!(out[319 * 240 + 239], 0);
    }
}
