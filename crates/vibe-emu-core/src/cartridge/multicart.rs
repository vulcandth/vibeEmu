//! Multicarts switch the whole address space. Keep the original image order
//! so checksums, debugger edits and save-state identities refer to the file.
//! See [MMM01](https://gbdev.io/pandocs/MMM01.html) and
//! [M161](https://gbdev.io/pandocs/M161.html).

#[derive(Debug, Default)]
pub(super) struct M161 {
    // Writing bank zero also closes the latch.
    selected: Option<u8>,
}

state_fields!(M161 { selected });

impl M161 {
    pub(super) fn select(&mut self, value: u8) {
        self.selected.get_or_insert(value & 7);
    }

    pub(super) fn banks(&self) -> [usize; 2] {
        let base = usize::from(self.selected.unwrap_or(0) & 7) * 2;
        [base, base + 1]
    }

    pub(super) fn valid(&self) -> bool {
        self.selected.is_none_or(|bank| bank < 8)
    }

    pub(super) fn locked(&self) -> bool {
        self.selected.is_some()
    }
}

#[derive(Debug, Default)]
pub(super) struct Mmm01 {
    pub(super) menu_first: bool,
    enable: u8,
    rom: u8,
    ram: u8,
    mode: u8,
}

state_fields!(Mmm01 {
    menu_first,
    enable,
    rom,
    ram,
    mode
});

impl Mmm01 {
    pub(super) fn new(menu_first: bool) -> Self {
        Self {
            menu_first,
            ..Self::default()
        }
    }

    pub(super) fn valid(&self) -> bool {
        (self.enable | self.rom | self.ram) & 0x80 == 0 && self.mode & !0x7d == 0
    }

    fn mapped(&self) -> bool {
        self.enable & 0x40 != 0
    }

    pub(super) fn ram_enabled(&self) -> bool {
        self.enable & 0x0f == 0x0a
    }

    fn ram_mask(&self) -> u8 {
        (self.enable >> 4) & 3
    }

    fn rom_mask(&self) -> u8 {
        (self.mode >> 1) & 0x1e
    }

    fn multiplex(&self) -> bool {
        self.mode & 0x40 != 0
    }

    fn ram_low(&self) -> u8 {
        self.ram
            & if self.mode & 1 != 0 {
                3
            } else {
                self.ram_mask()
            }
    }

    pub(super) fn ram_bank(&self) -> u8 {
        let low = if self.multiplex() {
            (self.rom >> 5) & 3
        } else {
            self.ram_low()
        };
        self.ram & 0x0c | low
    }

    pub(super) fn banks(&self, count: usize) -> [usize; 2] {
        let menu = count.saturating_sub(2);
        let [mut lower, mut upper] = [menu, menu + 1];
        if self.mapped() {
            let high = usize::from(self.ram & 0x30) << 3;
            let [lo_mid, hi_mid] = if self.multiplex() {
                [self.ram_low() << 5, (self.ram & 3) << 5]
            } else {
                [self.rom & 0x60; 2]
            };
            // The menu can change the mask after writing the bank. Never
            // store the forced bit in the register itself.
            let low = self.rom & 0x1f;
            let extra = u8::from(low & !self.rom_mask() == 0);
            lower = high | usize::from(lo_mid | (low & self.rom_mask()));
            upper = high | usize::from(hi_mid | low | extra);
        }
        // Older dumps put the menu before bank zero of the first game.
        let shift = if self.menu_first { 2 } else { 0 };
        [(lower + shift) % count, (upper + shift) % count]
    }

    pub(super) fn write(&mut self, address: u16, value: u8) {
        let mapped = self.mapped();
        // The two bank masks take effect even before mapping. The remaining
        // extension bits lock together when the menu hands off to the game.
        let (reg, writable) = match address >> 13 {
            0 => (&mut self.enable, if mapped { 0x0f } else { 0x7f }),
            1 => {
                let bits = if mapped { 0x1f } else { 0x7f };
                let mask = self.rom_mask();
                (&mut self.rom, bits & !mask)
            }
            2 => {
                let bits = if mapped { 3 } else { 0x7f };
                let mask = self.ram_mask();
                (&mut self.ram, bits & !mask)
            }
            _ => {
                let mode_bit = u8::from(self.ram & 0x40 == 0);
                (&mut self.mode, mode_bit | if mapped { 0 } else { 0x7c })
            }
        };
        *reg = (*reg & !writable) | (value & writable);
    }
}

// Mani reused MBC3 type bytes. Check the identifying header fields rather
// than treating every repeated logo as a multicart. Header identifiers:
// https://github.com/lesserkuma/FlashGBX/blob/master/FlashGBX/RomFileDMG.py
pub(super) fn is_m161(data: &[u8]) -> bool {
    data.len() == 0x40000
        && data[0x147] == 0x10
        && data[0x14d] == 0x3f
        && &data[0x134..0x13e] == b"TETRIS SET"
        && matches!(data[0x13e], 0 | b' ')
}

pub(super) fn is_mmm01(data: &[u8]) -> bool {
    if data.len() < 0x150 {
        return false;
    }
    match data[0x147] {
        0x0b..=0x0d => true,
        0x11 => {
            let title = &data[0x134..0x144];
            matches!(
                (title.split(|&v| v == 0).next().unwrap(), data[0x14d]),
                (b"BOUKENJIMA2 SET", 0x00)
                    | (b"BUBBLEBOBBLE SET", 0xc6)
                    | (b"GANBARUGA SET", 0x90)
                    | (b"RTYPE 2 SET", 0x32)
            )
        }
        _ => false,
    }
}

pub(super) fn menu_at_end(data: &[u8]) -> bool {
    if data.len() <= 0x8000 || !data.len().is_multiple_of(0x8000) {
        return false;
    }
    let menu = &data[data.len() - 0x8000..];
    // Don't interpret one random byte of a normal game's data as a mapper.
    is_mmm01(menu)
        && (menu[0x104..0x134] == data[0x104..0x134]
            || menu[0x134..0x14d]
                .iter()
                .fold(0u8, |c, b| c.wrapping_sub(*b).wrapping_sub(1))
                == menu[0x14d])
}
