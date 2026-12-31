//! [MBC6](https://gbdev.io/pandocs/MBC6.html) and its MX29F008 flash.
//! Command addresses are *chip* addresses. Two different CPU windows can
//! participate in one unlock sequence.

pub(super) const SRAM: usize = 32 * 1024;
const SECTOR: usize = 128 * 1024;
const FLASH: usize = SECTOR * 8;
pub(super) const HIDDEN: usize = SRAM + FLASH;
const PROTECT: usize = HIDDEN + 256;
pub(super) const STORAGE: usize = PROTECT + 1;
const PAGE: usize = 128;

/// Active MBC6 mappings. In each pair index 0 is window A and 1 is B.
///
/// ```
/// use vibe_emu_core::Cartridge;
/// let mut rom = vec![0; 0x8000];
/// rom[0x147] = 0x20;
/// let cart = Cartridge::try_from_bytes(rom)?;
/// let map = cart.mbc6_mapping().unwrap();
/// assert_eq!(map.pages, [2, 3]);
/// assert_eq!(map.ram, [0, 1]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mbc6Mapping {
    /// Effective 8 KiB page numbers for $4000 and $6000.
    pub pages: [u8; 2],
    /// True for windows that select the flash chip instead of ROM.
    pub flash: [bool; 2],
    /// Selected 4 KiB SRAM bank numbers for $A000 and $B000.
    pub ram: [u8; 2],
    /// Whether the flash chip responds to reads and writes.
    pub flash_enabled: bool,
}

#[derive(Debug)]
pub(super) struct Mbc6 {
    pub(super) ram_enabled: bool,
    rom: [u8; 2],
    ram: [u8; 2],
    flash: [bool; 2],
    enabled: bool,
    writable: bool,
    command: Command,
    page: [u8; PAGE],
}

state_fields!(Mbc6 {
    ram_enabled,
    rom,
    ram,
    flash,
    enabled,
    writable,
    command,
    page
});

impl Default for Mbc6 {
    fn default() -> Self {
        Self {
            ram_enabled: false,
            rom: [2, 3],
            ram: [0, 1],
            flash: [false; 2],
            enabled: false,
            writable: false,
            command: Command::Read,
            page: [0xff; PAGE],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sequence {
    Normal,
    Erase,
    Special,
    Hidden,
}

state_enum!(Sequence {
    Normal,
    Erase,
    Special,
    Hidden
});

#[derive(Debug, Clone, Copy)]
enum Command {
    Read,
    Identify,
    Hidden,
    Status,
    Unlock(Sequence),
    Second(Sequence),
    Execute(Sequence),
    Program { hidden: bool, base: u32, count: u8 },
}

state_enum!(Command { Read, Identify, Hidden, Status }
    values { Unlock, Second, Execute }
    records { Program { hidden, base, count } }
);

impl Mbc6 {
    pub(super) fn valid(&self) -> bool {
        self.rom.iter().all(|&n| n < 128)
            && self.ram.iter().all(|&n| n < 8)
            && match self.command {
                Command::Program {
                    hidden,
                    base,
                    count,
                } => {
                    let size = if hidden { 256 } else { FLASH };
                    (base as usize).is_multiple_of(PAGE)
                        && (base as usize) < size
                        && usize::from(count) <= PAGE
                }
                _ => true,
            }
    }

    fn window(addr: u16) -> usize {
        usize::from((addr >> 13) & 1)
    }

    pub(super) fn ram_bank(&self, addr: u16) -> u8 {
        self.ram[usize::from((addr >> 12) & 1)]
    }

    fn ram_index(&self, addr: u16) -> usize {
        usize::from(self.ram_bank(addr)) * 0x1000 + usize::from(addr & 0xfff)
    }

    pub(super) fn read_ram(&self, addr: u16, storage: &[u8]) -> u8 {
        if self.ram_enabled {
            storage[self.ram_index(addr)]
        } else {
            0xff
        }
    }

    fn rom_page(&self, window: usize, size: usize) -> usize {
        usize::from(self.rom[window]) % size.div_ceil(0x2000).max(1)
    }

    pub(super) fn mapping(&self, size: usize) -> Mbc6Mapping {
        Mbc6Mapping {
            pages: std::array::from_fn(|i| {
                if self.flash[i] {
                    self.rom[i]
                } else {
                    self.rom_page(i, size) as u8
                }
            }),
            flash: self.flash,
            ram: self.ram,
            flash_enabled: self.enabled,
        }
    }

    pub(super) fn rom_offset(&self, addr: u16, size: usize) -> Option<usize> {
        if addr < 0x4000 {
            return Some(usize::from(addr));
        }
        let window = Self::window(addr);
        if self.flash[window] {
            return None;
        }
        let bank = self.rom_page(window, size);
        Some(bank * 0x2000 + usize::from(addr & 0x1fff))
    }

    fn flash_address(&self, addr: u16) -> usize {
        usize::from(self.rom[Self::window(addr)]) * 0x2000 + usize::from(addr & 0x1fff)
    }

    pub(super) fn read_flash(&self, addr: u16, storage: &[u8]) -> u8 {
        if !self.enabled {
            return 0xff;
        }
        let chip = self.flash_address(addr);
        match self.command {
            Command::Identify => match chip & 15 {
                0 => 0xc2,
                1 => 0x81,
                _ => 0xff,
            },
            Command::Hidden => storage[HIDDEN + (chip & 255)],
            Command::Status => 0x80 | (u8::from(storage[PROTECT] == 1) << 1),
            _ => storage[SRAM + chip],
        }
    }

    pub(super) fn write(&mut self, addr: u16, value: u8, storage: &mut [u8]) {
        match addr {
            0..=0x03ff => self.ram_enabled = value & 15 == 10,
            0x0400..=0x07ff => self.ram[0] = value & 7,
            0x0800..=0x0bff => self.ram[1] = value & 7,
            0x0c00..=0x0fff => self.enabled = value & 1 != 0,
            0x1000 => self.writable = value & 1 != 0,
            0x2000..=0x3fff => {
                let which = usize::from((addr >> 12) & 1);
                if addr & 0x800 == 0 {
                    self.rom[which] = value & 0x7f;
                } else {
                    self.flash[which] = value & 8 != 0;
                }
            }
            0x4000..=0x7fff if self.enabled && self.flash[Self::window(addr)] => {
                let chip = self.flash_address(addr);
                self.command = self.issue(chip, value, storage);
            }
            0xa000..=0xbfff if self.ram_enabled => storage[self.ram_index(addr)] = value,
            _ => {}
        }
    }

    fn issue(&mut self, chip: usize, value: u8, storage: &mut [u8]) -> Command {
        use Command::*;
        use Sequence::{Erase, Normal, Special};
        let unprotected = self.writable && storage[PROTECT] != 1;
        // A page can contain $F0 data. A reset instead of the final confirm
        // must discard the entire buffered page, including after a state load.
        if let Program {
            hidden,
            mut base,
            count,
        } = self.command
        {
            let at = if hidden { chip & 255 } else { chip };
            let n = usize::from(count);
            if n < PAGE {
                if n == 0 {
                    base = at as u32;
                }
                if at != base as usize + n || !(base as usize).is_multiple_of(PAGE) {
                    return Read;
                }
                self.page[n] = value;
                return Program {
                    hidden,
                    base,
                    count: count + 1,
                };
            }
            if value == 0xf0 || at != base as usize + PAGE - 1 {
                return Read;
            }
            let allowed = if hidden {
                self.writable
            } else {
                at >= SECTOR || unprotected
            };
            if allowed {
                let start = (if hidden { HIDDEN } else { SRAM }) + base as usize;
                for (dest, byte) in storage[start..start + PAGE].iter_mut().zip(self.page) {
                    *dest &= byte;
                }
            }
            return Status;
        }
        if value == 0xf0 {
            return Read;
        }
        let unlock = chip == 0x5555;
        match (self.command, value) {
            (Read, 0xaa) if unlock => Second(Normal),
            (Unlock(seq), 0xaa) if unlock => Second(seq),
            (Second(seq), 0x55) if chip == 0x2aaa => Execute(seq),
            (Execute(Normal), 0x90) if unlock => Identify,
            (Execute(Normal), 0x80) if unlock => Unlock(Erase),
            (Execute(Normal), 0x60) if unlock => Unlock(Special),
            (Execute(Normal), 0x77) if unlock => Unlock(Sequence::Hidden),
            (Execute(Sequence::Hidden), 0x77) if unlock => Hidden,
            (Execute(Normal), 0xa0) if unlock => Program {
                hidden: false,
                base: 0,
                count: 0,
            },
            (Execute(Special), 0xe0) if unlock && self.writable => Program {
                hidden: true,
                base: 0,
                count: 0,
            },
            (Execute(Special), 0x04) if unlock && self.writable => {
                storage[HIDDEN..PROTECT].fill(0xff);
                Status
            }
            (Execute(Special), 0x20 | 0x40) if unlock && self.writable => {
                storage[PROTECT] = u8::from(value == 0x20);
                Status
            }
            (Execute(Erase), 0x30) => {
                let first = chip / SECTOR * SECTOR;
                if first != 0 || unprotected {
                    storage[SRAM + first..SRAM + first + SECTOR].fill(0xff);
                }
                Status
            }
            (Execute(Erase), 0x10) if unlock => {
                let first = if unprotected { 0 } else { SECTOR };
                storage[SRAM + first..HIDDEN].fill(0xff);
                Status
            }
            (Identify | Status | Hidden, _) => self.command,
            _ => Read,
        }
    }
}
