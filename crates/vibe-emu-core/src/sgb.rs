//! Super Game Boy host: JOYP packets, colorization, borders and controller multiplexing.
//!
//! Transfers consume the LCD's final two-bit shades, including BGP/OBP mapping,
//! scroll, window and sprites. They must not read tile RAM directly.

/// Width of the SNES output, including the SGB border.
pub const WIDTH: usize = 256;
/// Height of the visible SNES output.
pub const HEIGHT: usize = 224;

/// An observable event in the SGB background transfer, timestamped in LCD
/// dots from the first VRAM request of the scanline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SgbLcdEvent {
    /// Start of a two-dot VRAM read (13-bit address on the VRAM chip).
    VramRead {
        /// Dot on which the address starts driving the VRAM bus.
        dot: u16,
        /// Address within the 8 KiB VRAM chip.
        address: u16,
    },
    /// The first LCD clock pulse, with the opposite polarity to a shift.
    StartClock(u16),
    /// An LCD shift clock for a subsequent pixel.
    ShiftClock(u16),
}

/// A game-supplied border, independent of the SGB command host and game state.
#[derive(Debug, Clone)]
pub struct SgbBorder {
    tiles: [u8; 8192],
    map: [u16; 1024],
    palettes: [u16; 64],
    backdrop: u16,
}

state_fields!(SgbBorder {
    tiles,
    map,
    palettes,
    backdrop
});

#[derive(Debug, Clone, Copy)]
enum Transfer {
    Palettes,
    Tiles(usize),
    Border,
    Attributes,
}

state_enum!(Transfer { Palettes, Border, Attributes } values { Tiles });

/// SNES-side state shared by SGB and SGB2.
#[derive(Debug)]
pub struct Sgb {
    command: [u8; 112],
    bit: usize,
    // Older snapshots sampled data on the falling edge and stored pulse=false
    // after consuming it. Suppress a second sample on their first release.
    data_pending: bool,
    receiving: bool,
    stop: bool,
    joyp: u8,
    enabled: bool,
    borrowed_border: bool,
    players: u8,
    player_mask: u8,
    player: u8,
    mask: u8,
    palettes: [[u16; 4]; 4],
    palette_ram: [u8; 4096],
    attributes: [u8; 360],
    attribute_files: [u8; 4050],
    tiles: [u8; 8192],
    border_map: [u16; 1024],
    border_palettes: [u16; 64],
    border_enabled: bool,
    pending_border: Option<Box<SgbBorder>>,
    border_animation: u8,
    transfer: Option<(Transfer, u8)>,
    screen: [u8; 160 * 144],
    displayed: [u8; 160 * 144],
    native_screen: Option<Vec<u32>>,
    native_displayed: Option<Vec<u32>>,
    output: Vec<u32>,
    unsupported: u32,
}

state_fields!(Sgb {
    command, bit, data_pending | "pulse", receiving, stop, joyp, enabled, borrowed_border,
    players, player_mask, player, mask, palettes, palette_ram, attributes, attribute_files,
    tiles, border_map, border_palettes, border_enabled, pending_border = default,
    border_animation = default, transfer = default, screen, displayed, native_screen = default,
    native_displayed = default, output, unsupported,
});

impl Default for Sgb {
    fn default() -> Self {
        Self {
            command: [0; 112],
            bit: 0,
            data_pending: false,
            receiving: false,
            stop: false,
            joyp: 0x30,
            enabled: true,
            borrowed_border: false,
            players: 1,
            player_mask: 0,
            player: 0,
            mask: 0,
            palettes: [[0x67bf, 0x265b, 0x10b5, 0x2866]; 4],
            palette_ram: [0; 4096],
            attributes: [0; 360],
            attribute_files: [0; 4050],
            tiles: [0; 8192],
            border_map: [0; 1024],
            border_palettes: [0; 64],
            border_enabled: false,
            pending_border: None,
            border_animation: 0,
            transfer: None,
            screen: [0; 160 * 144],
            displayed: [0; 160 * 144],
            native_screen: None,
            native_displayed: None,
            output: vec![0; WIDTH * HEIGHT],
            unsupported: 0,
        }
    }
}

impl Sgb {
    pub(crate) fn validate_state(&self) -> bool {
        (!self.borrowed_border || (self.native_screen.is_some() && self.native_displayed.is_some()))
            && self.bit <= 896
            && matches!(self.players, 1 | 2 | 4)
            && self.player_mask < 4
            && self.player < 4
            && self.mask <= 3
            && self.output.len() == WIDTH * HEIGHT
            && self
                .native_screen
                .as_ref()
                .is_none_or(|v| v.len() == 160 * 144)
            && self
                .native_displayed
                .as_ref()
                .is_none_or(|v| v.len() == 160 * 144)
            && self.attributes.iter().all(|&v| v < 4)
            && self
                .screen
                .iter()
                .chain(self.displayed.iter())
                .all(|&v| v < 4)
            && self
                .transfer
                .is_none_or(|(t, _)| !matches!(t, Transfer::Tiles(n) if n != 0 && n != 4096))
    }
}

impl Sgb {
    /// Configure command acceptance from the SGB flag and new licensee marker.
    pub fn set_cartridge_header(&mut self, rom: &[u8]) {
        self.enabled =
            !self.borrowed_border && rom.get(0x146) == Some(&3) && rom.get(0x14b) == Some(&0x33);
    }

    /// Whether JOYP is connected to an SGB host. A borrowed border is display only.
    pub fn is_command_host(&self) -> bool {
        !self.borrowed_border
    }

    /// Snapshot the border currently installed in SNES video memory.
    pub fn border(&self) -> Option<SgbBorder> {
        self.border_enabled.then(|| SgbBorder {
            tiles: self.tiles,
            map: self.border_map,
            palettes: self.border_palettes,
            backdrop: self.palettes[0][0],
        })
    }

    pub(crate) fn from_border(border: SgbBorder, screen: &[u32; 160 * 144]) -> Self {
        let mut sgb = Self {
            tiles: border.tiles,
            border_map: border.map,
            border_palettes: border.palettes,
            border_enabled: true,
            borrowed_border: true,
            enabled: false,
            // Before the first LCD frame (including LCD-off boot time), keep
            // the recipient's native image instead of SGB palette color zero.
            native_screen: Some(screen.to_vec()),
            native_displayed: Some(screen.to_vec()),
            ..Self::default()
        };
        sgb.palettes[0][0] = border.backdrop;
        sgb.render();
        sgb
    }

    /// Number of controllers requested by the game (one, two or four).
    pub fn player_count(&self) -> u8 {
        self.players
    }

    /// Zero-based controller currently selected on JOYP.
    pub fn current_player(&self) -> usize {
        usize::from(self.player)
    }

    #[cfg(test)]
    /// Controller identification returned when neither JOYP button group is selected.
    pub fn controller_id(&self) -> u8 {
        0x0f - self.player
    }

    /// Bit mask of command IDs requiring unsupported SNES facilities.
    pub fn unsupported_commands(&self) -> u32 {
        self.unsupported
    }

    /// The complete 256 by 224 RGB output, with the GB image at (48, 40).
    pub fn framebuffer(&self) -> &[u32] {
        &self.output
    }

    /// A reset pulse alone is also a common controller scan. The first
    /// data pulse following reset and release identifies a packet.
    pub(crate) fn starts_packet(&self, value: u8) -> bool {
        self.enabled
            && self.receiving
            && !self.stop
            && self.bit.is_multiple_of(128)
            && self.joyp == 0x30
            && matches!(value & 0x30, 0x10 | 0x20)
    }

    /// Accept a write to the Game Boy JOYP selection lines.
    pub fn write_joyp(&mut self, value: u8) {
        let value = value & 0x30;
        if !self.enabled {
            self.joyp = value;
            return;
        }
        let previous = self.joyp;
        self.joyp = value;
        if value == 0 {
            // Both lines low reset the current packet. Earlier complete packets
            // of a multi-packet command are already buffered by the receiver.
            if self.receiving {
                let start = self.bit.saturating_sub(usize::from(self.stop)) / 128 * 128;
                self.command[start / 8..].fill(0);
                self.bit = start;
            }
            self.receiving = false;
            self.stop = false;
        } else if value == 0x30 && previous != 0x30 {
            if previous == 0 {
                self.receiving = true;
            } else if self.receiving && self.data_pending {
                // Sample the data lines when both return high. The 129th
                // strobe commits the packet regardless of the stop bit's value.
                if self.stop {
                    self.receiving = false;
                    self.stop = false;
                    let header = self.command[0];
                    let boot_packet = header & 0xf1 == 0xf1;
                    if boot_packet || self.bit >= usize::from(header & 7) * 128 {
                        if !boot_packet && header & 7 != 0 {
                            self.execute();
                        }
                        self.bit = 0;
                        self.command.fill(0);
                    }
                } else if self.bit < self.command.len() * 8 {
                    if previous == 0x10 {
                        self.command[self.bit / 8] |= 1 << (self.bit % 8);
                    }
                    self.bit += 1;
                    self.stop = self.bit.is_multiple_of(128);
                }
            }
        }
        self.data_pending = matches!(value, 0x10 | 0x20);
        // P15 also clocks the controller counter, including during transfers.
        if value & 0x20 != 0 && previous & 0x20 == 0 {
            self.update_player_counter(true);
        }
    }

    // Model the ICD's two enabled counter bits as a ripple counter. A P15
    // rising edge toggles Q0. A falling Q0 clocks Q1, including when MLT_REQ
    // clears Q0 while Q1 stays enabled. SameSuite exercises this transition
    // from all four prior player IDs and clocks P15 again after the change.
    fn update_player_counter(&mut self, p15_rise: bool) {
        let old_low = self.player & 1;
        let low = (old_low ^ u8::from(p15_rise)) & self.player_mask & 1;
        let carry = old_low & !low;
        let high = (self.player ^ (carry << 1)) & self.player_mask & 2;
        self.player = high | low;
    }

    fn execute(&mut self) {
        let c = self.command;
        let len = usize::from(c[0] & 7) * 16;
        match c[0] >> 3 {
            id @ 0..=3 => {
                let (a, b) = [(0, 1), (2, 3), (0, 3), (1, 2)][usize::from(id)];
                for palette in &mut self.palettes {
                    palette[0] = word(&c, 1);
                }
                for n in 1..4 {
                    self.palettes[a][n] = word(&c, 1 + n * 2);
                    self.palettes[b][n] = word(&c, 7 + n * 2);
                }
            }
            4 => {
                for block in c[2..len].as_chunks::<6>().0.iter().take(usize::from(c[1])) {
                    let control = block[0] & 7;
                    let inside = block[1] & 3;
                    let outside = (block[1] >> 4) & 3;
                    let edge = match control {
                        1 => inside,
                        4 => outside,
                        _ => (block[1] >> 2) & 3,
                    };
                    let [left, top, right, bottom] =
                        [block[2] & 31, block[3] & 31, block[4] & 31, block[5] & 31];
                    for y in 0..18u8 {
                        for x in 0..20u8 {
                            let palette = if x < left || x > right || y < top || y > bottom {
                                (control & 4 != 0).then_some(outside)
                            } else if x == left || x == right || y == top || y == bottom {
                                (control & 2 != 0 || control == 1 || control == 4).then_some(edge)
                            } else {
                                (control & 1 != 0).then_some(inside)
                            };
                            if let Some(palette) = palette {
                                self.attributes[usize::from(y) * 20 + usize::from(x)] = palette;
                            }
                        }
                    }
                }
            }
            5 => {
                for &line in c[2..len].iter().take(usize::from(c[1])) {
                    let coordinate = usize::from(line & 31);
                    let palette = (line >> 5) & 3;
                    if line & 0x80 != 0 {
                        if coordinate < 18 {
                            self.attributes[coordinate * 20..coordinate * 20 + 20].fill(palette);
                        }
                    } else if coordinate < 20 {
                        for y in 0..18 {
                            self.attributes[y * 20 + coordinate] = palette;
                        }
                    }
                }
            }
            6 => {
                for y in 0..18 {
                    for x in 0..20 {
                        let coordinate = if c[1] & 0x40 != 0 { y } else { x };
                        self.attributes[y * 20 + x] = match coordinate.cmp(&usize::from(c[2] & 31))
                        {
                            std::cmp::Ordering::Less => (c[1] >> 2) & 3,
                            std::cmp::Ordering::Equal => (c[1] >> 4) & 3,
                            std::cmp::Ordering::Greater => c[1] & 3,
                        };
                    }
                }
            }
            7 => {
                let (mut x, mut y) = (usize::from(c[1]).min(19), usize::from(c[2]).min(17));
                let count = usize::from(word(&c, 3)).min(360).min((len - 6) * 4);
                for n in 0..count {
                    self.attributes[y * 20 + x] = (c[6 + n / 4] >> (6 - (n % 4) * 2)) & 3;
                    if c[5] & 1 != 0 {
                        y += 1;
                        if y == 18 {
                            y = 0;
                            x += 1;
                            if x == 20 {
                                break;
                            }
                        }
                    } else {
                        x += 1;
                        if x == 20 {
                            x = 0;
                            y += 1;
                            if y == 18 {
                                break;
                            }
                        }
                    }
                }
            }
            0x0a => {
                for n in 0..4 {
                    let offset = usize::from(word(&c, 1 + n * 2) & 511) * 8;
                    for color in 0..4 {
                        self.palettes[n][color] = word(&self.palette_ram, offset + color * 2);
                    }
                }
                let backdrop = self.palettes[0][0];
                for palette in &mut self.palettes {
                    palette[0] = backdrop;
                }
                if c[9] & 0x80 != 0 {
                    self.load_attributes(c[9] & 63);
                }
                if c[9] & 0x40 != 0 {
                    self.mask = 0;
                }
            }
            0x0b => self.transfer = Some((Transfer::Palettes, 3)),
            0x0e => {
                if c[1] & 4 != 0 {
                    self.enabled = false;
                }
            }
            0x11 => {
                self.players = match c[1] & 3 {
                    0 => 1,
                    1 => 2,
                    _ => 4,
                };
                self.player_mask = c[1] & 3;
                self.update_player_counter(false);
            }
            0x13 => self.transfer = Some((Transfer::Tiles(usize::from(c[1] & 1) * 4096), 3)),
            0x14 => self.transfer = Some((Transfer::Border, 3)),
            0x15 => self.transfer = Some((Transfer::Attributes, 3)),
            0x16 => {
                self.load_attributes(c[1] & 63);
                if c[1] & 0x40 != 0 {
                    self.mask = 0;
                }
            }
            0x17 => self.mask = c[1] & 3,
            // BIOS patches and menu controls have no effect on this host implementation.
            0x0c | 0x0f | 0x19 => {}
            id => self.unsupported |= 1 << id,
        }
    }

    fn load_attributes(&mut self, file: u8) {
        if file > 44 {
            return;
        }
        for n in 0..360 {
            self.attributes[n] =
                (self.attribute_files[usize::from(file) * 90 + n / 4] >> (6 - n % 4 * 2)) & 3;
        }
    }

    pub(crate) fn capture_line(&mut self, y: usize, pixels: &mut [u32], native_color: bool) {
        if native_color || self.borrowed_border {
            self.native_screen.get_or_insert_with(|| vec![0; 160 * 144]);
        } else {
            self.native_screen = None;
        }
        for (x, pixel) in pixels.iter_mut().enumerate() {
            self.capture_pixel(y * 160 + x, *pixel);
            *pixel &= 0xffffff;
        }
    }

    pub(crate) fn capture_pixel(&mut self, index: usize, pixel: u32) {
        self.screen[index] = (pixel >> 24) as u8 & 3;
        if let Some(screen) = &mut self.native_screen {
            screen[index] = pixel & 0xffffff;
        }
    }

    pub(crate) fn finish_lcd_off_frame(&mut self, screen: &[u32; 160 * 144]) {
        if self.borrowed_border {
            // A real SGB holds its last LCD image when the GB LCD stops.
            // A borrowed border must instead follow the recipient CGB's blank
            // framebuffer, including during boot and between scene changes.
            self.native_screen.as_mut().unwrap().copy_from_slice(screen);
            self.native_displayed
                .as_mut()
                .unwrap()
                .copy_from_slice(screen);
        }
        self.finish_frame(false);
    }

    pub(crate) fn finish_frame(&mut self, lcd_enabled: bool) {
        if lcd_enabled {
            if let Some((kind, remaining)) = self.transfer {
                if remaining > 1 {
                    self.transfer = Some((kind, remaining - 1));
                } else {
                    self.transfer = None;
                    let mut data = [0u8; 4096];
                    for tile in 0..256 {
                        for y in 0..8 {
                            for x in 0..8 {
                                let shade =
                                    self.screen[(tile / 20 * 8 + y) * 160 + tile % 20 * 8 + x];
                                data[tile * 16 + y * 2] |= (shade & 1) << (7 - x);
                                data[tile * 16 + y * 2 + 1] |= ((shade >> 1) & 1) << (7 - x);
                            }
                        }
                    }
                    match kind {
                        Transfer::Palettes => self.palette_ram = data,
                        Transfer::Tiles(offset) => self.pending_border().tiles
                            [offset..offset + 4096]
                            .copy_from_slice(&data),
                        Transfer::Attributes => self.attribute_files.copy_from_slice(&data[..4050]),
                        Transfer::Border => {
                            let border = self.pending_border();
                            for (n, entry) in border.map.iter_mut().enumerate() {
                                *entry = word(&data, n * 2);
                            }
                            for (n, entry) in border.palettes.iter_mut().enumerate() {
                                *entry = word(&data, 2048 + n * 2);
                            }
                            // The SNES BIOS starts its border transition on PCT_TRN.
                            // SameBoy measured about 105 frames on SGB2, with the
                            // graphics copied to VRAM at the midpoint of the fade.
                            self.border_animation = 105;
                        }
                    }
                }
            }
            if self.mask != 1 {
                self.displayed = self.screen;
                self.native_displayed.clone_from(&self.native_screen);
            }
        }
        // Adapted from SameBoy v1.0.2, Core/sgb.c (GB_sgb_render, PCT_TRN border latch).
        // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
        if self.border_animation > 0 {
            self.border_animation -= 1;
            if self.border_animation == 32
                && let Some(border) = self.pending_border.take()
            {
                self.tiles = border.tiles;
                self.border_map = border.map;
                self.border_palettes = border.palettes;
                self.border_enabled = true;
            }
        }
        self.render();
    }

    fn pending_border(&mut self) -> &mut SgbBorder {
        self.pending_border.get_or_insert_with(|| {
            Box::new(SgbBorder {
                tiles: self.tiles,
                map: self.border_map,
                palettes: self.border_palettes,
                backdrop: self.palettes[0][0],
            })
        })
    }

    fn render(&mut self) {
        // Adapted from SameBoy v1.0.2, Core/sgb.c (GB_sgb_render and convert_rgb15_with_fade).
        // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
        let fade = u16::from(
            self.border_animation
                .min(64u8.saturating_sub(self.border_animation)),
        );
        let border_colors = self.border_palettes.map(|color| {
            let channel = |shift: u32| ((color >> shift) & 31).saturating_sub(fade);
            rgb(channel(0) | channel(5) << 5 | channel(10) << 10)
        });
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let in_game = (48..208).contains(&x) && (40..184).contains(&y);
                let mut color = self.palettes[0][0];
                if in_game {
                    let (gx, gy) = (x - 48, y - 40);
                    color = match self.mask {
                        2 => 0,
                        3 => self.palettes[0][0],
                        _ => {
                            self.palettes[usize::from(self.attributes[gy / 8 * 20 + gx / 8])]
                                [usize::from(self.displayed[gy * 160 + gx])]
                        }
                    };
                }
                let mut pixel = rgb(color);
                if in_game
                    && self.mask <= 1
                    && let Some(screen) = &self.native_displayed
                {
                    pixel = screen[(y - 40) * 160 + x - 48];
                }
                if self.border_enabled {
                    let entry = self.border_map[y / 8 * 32 + x / 8];
                    let tx = if entry & 0x4000 != 0 {
                        7 - x % 8
                    } else {
                        x % 8
                    };
                    let ty = if entry & 0x8000 != 0 {
                        7 - y % 8
                    } else {
                        y % 8
                    };
                    let tile = usize::from(entry & 255) * 32;
                    let mut index = 0;
                    for plane in 0..4 {
                        index |= ((self.tiles[tile + ty * 2 + (plane / 2) * 16 + plane % 2]
                            >> (7 - tx))
                            & 1)
                            << plane;
                    }
                    // The border layer covers the GB window even with priority bit zero.
                    // Tiles 256..1023 are not part of the SGB character allocation.
                    if index != 0 && entry & 0x300 == 0 {
                        pixel =
                            border_colors[usize::from((entry >> 10) & 3) * 16 + usize::from(index)];
                    }
                }
                self.output[y * WIDTH + x] = pixel;
            }
        }
    }
}

fn word(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn rgb(color: u16) -> u32 {
    let expand = |v: u16| u32::from((v & 31) << 3 | (v & 31) >> 2);
    (expand(color) << 16) | (expand(color >> 5) << 8) | expand(color >> 10)
}

#[cfg(test)]
#[path = "../tests/unit/sgb/tests.rs"]
mod tests;
