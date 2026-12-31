//! MBC6 mapper and the Macronix MX29F008TC flash chip in Net de Get.
//!
//! - [Registers and flash commands](https://gbdev.io/pandocs/MBC6.html)
//! - [Page buffer, ID, status and protection](https://iceboy.a-singer.de/doc/np_gb_memory.html)
//!
//! Flash operations complete immediately. Their real duration is not modelled.

pub(super) const FLASH_SIZE: usize = 0x100000;
const SECTOR_SIZE: usize = 0x20000;
const PAGE_SIZE: usize = 128;

#[derive(Debug)]
pub(super) struct Mbc6 {
    // Index 0 is window A ($4000 or $A000), index 1 is window B ($6000 or $B000).
    pub(super) rom_banks: [u8; 2],
    pub(super) ram_banks: [u8; 2],
    pub(super) flash_selected: [bool; 2],
    pub(super) ram_enabled: bool,
    /// Drives the chip enable pin, /CE.
    pub(super) flash_enabled: bool,
    /// Drives the write protect pin, /WP. Only guards sector 0 and the hidden bytes.
    flash_write_enabled: bool,
    /// Nonvolatile lock inside the flash chip, in addition to /WP.
    sector0_protected: bool,
    /// Nonvolatile 256-byte region outside the 1 MiB array.
    hidden: [u8; 256],
    mode: Mode,
}

state_fields!(Mbc6 {
    rom_banks,
    ram_banks,
    flash_selected,
    ram_enabled,
    flash_enabled,
    flash_write_enabled,
    sector0_protected,
    hidden,
    mode
});

/// Every command is unlocked by writing AA to flash address $5555 and 55 to $2AAA. Erase (80),
/// control (60) and hidden read (77) repeat the unlock, so `Some(first)` holds that byte until the second.
#[derive(Debug)]
enum Mode {
    Array,
    Id,
    Hidden,
    Status,
    ExpectAa(u8),
    Expect55(Option<u8>),
    ExpectCommand(Option<u8>),
    Program {
        hidden: bool,
        last_slot: Option<u8>,
        buffer: [u8; PAGE_SIZE],
    },
}

state_enum!(Mode { Array, Id, Hidden, Status } values { ExpectAa, Expect55, ExpectCommand }
    records { Program { hidden, last_slot, buffer } });

impl Default for Mbc6 {
    fn default() -> Self {
        Self {
            rom_banks: [2, 3],
            ram_banks: [0, 1],
            flash_selected: [false; 2],
            ram_enabled: false,
            flash_enabled: false,
            flash_write_enabled: false,
            sector0_protected: false,
            hidden: [0xff; 256],
            mode: Mode::Array,
        }
    }
}

impl Mbc6 {
    /// Restore the power-on registers, keeping the nonvolatile flash state.
    pub(super) fn reset(&mut self) {
        *self = Self {
            sector0_protected: self.sector0_protected,
            hidden: self.hidden,
            ..Self::default()
        };
    }

    /// Clear the nonvolatile state that a portable save cannot store.
    pub(super) fn reset_unsaved_flash(&mut self) {
        self.hidden.fill(0xff);
        self.sector0_protected = false;
    }

    /// Check registers loaded from an untrusted save state.
    pub(super) fn valid(&self) -> bool {
        self.rom_banks.iter().all(|&bank| bank < 128)
            && self.ram_banks.iter().all(|&bank| bank < 8)
            && !matches!(self.mode, Mode::Program { last_slot: Some(slot), .. }
                if usize::from(slot) >= PAGE_SIZE)
    }

    /// Offset into a ROM of `len` bytes, or `None` outside ROM or when mapped to flash.
    pub(super) fn rom_offset(&self, addr: u16, len: usize) -> Option<usize> {
        if addr < 0x4000 {
            return Some(usize::from(addr));
        }
        if addr >= 0x8000 {
            return None;
        }
        let window = usize::from(addr >= 0x6000);
        let bank = usize::from(self.rom_banks[window]) % len.div_ceil(0x2000).max(1);
        (!self.flash_selected[window]).then_some(bank * 0x2000 + usize::from(addr & 0x1fff))
    }

    /// Offset into the flash array, or `None` outside $4000-$7FFF, disabled or unmapped.
    pub(super) fn flash_offset(&self, addr: u16) -> Option<usize> {
        if !(0x4000..0x8000).contains(&addr) {
            return None;
        }
        let window = usize::from(addr >= 0x6000);
        (self.flash_enabled && self.flash_selected[window])
            .then(|| usize::from(self.rom_banks[window]) * 0x2000 + usize::from(addr & 0x1fff))
    }

    pub(super) fn read_flash(&self, addr: u16, flash: &[u8]) -> u8 {
        let Some(offset) = self.flash_offset(addr) else {
            return 0xff;
        };
        match self.mode {
            Mode::Id => match offset & 3 {
                0 => 0xc2,                         // Macronix
                1 => 0x81,                         // MX29F008TC
                2 if offset < SECTOR_SIZE => 0xc2, // Sector 0
                2 => 0x00,                         // Sectors 1 to 7
                _ => 0xff,
            },
            Mode::Hidden => self.hidden[offset & 0xff],
            // Bit 7 is DQ7, ready. It is also high while the page buffer fills.
            // Bit 1 is DQ1, the sector 0 protection flag.
            Mode::Status | Mode::Program { .. } => 0x80 | (u8::from(self.sector0_protected) << 1),
            _ => flash.get(offset).copied().unwrap_or(0xff),
        }
    }

    pub(super) fn write(&mut self, addr: u16, value: u8, flash: &mut [u8]) {
        match addr {
            // SRAM enable. Only $0A enables it.
            0x0000..=0x03ff => self.ram_enabled = value == 0x0a,
            // 4 KiB SRAM banks for $A000 and $B000.
            0x0400..=0x07ff => self.ram_banks[0] = value & 7,
            0x0800..=0x0bff => self.ram_banks[1] = value & 7,
            // Flash chip enable, /CE.
            0x0c00..=0x0fff => self.flash_enabled = value & 1 != 0,
            // Flash write enable, /WP. Independent of /CE.
            0x1000..=0x13ff => self.flash_write_enabled = value & 1 != 0,
            // 8 KiB ROM or flash banks for $4000 and $6000.
            0x2000..=0x27ff => self.rom_banks[0] = value & 0x7f,
            0x3000..=0x37ff => self.rom_banks[1] = value & 0x7f,
            // Window source. Pan Docs only defines $00 for ROM and $08 for flash.
            0x2800..=0x2fff | 0x3800..=0x3fff if matches!(value, 0x00 | 0x08) => {
                self.flash_selected[usize::from(addr >= 0x3800)] = value == 0x08;
            }
            0x4000..=0x7fff => {
                if let Some(offset) = self.flash_offset(addr) {
                    self.flash_write(offset, value, flash);
                }
            }
            _ => {}
        }
    }

    fn sector0_writable(&self) -> bool {
        self.flash_write_enabled && !self.sector0_protected
    }

    /// Decode one flash bus write. `offset` is the physical address after banking.
    fn flash_write(&mut self, offset: usize, value: u8, flash: &mut [u8]) {
        if matches!(self.mode, Mode::Program { .. }) {
            return self.write_program_buffer(offset, value, flash);
        }
        // Command addresses only decode A14 to A0.
        self.mode = match (&self.mode, offset & 0x7fff, value) {
            (_, _, 0xf0) => Mode::Array,

            // Unlock sequence.
            (Mode::Array | Mode::Status, 0x5555, 0xaa) => Mode::Expect55(None),
            (Mode::ExpectAa(first), 0x5555, 0xaa) => Mode::Expect55(Some(*first)),
            (Mode::Expect55(first), 0x2aaa, 0x55) => Mode::ExpectCommand(*first),

            // Single commands, and the first byte of double commands.
            (Mode::ExpectCommand(None), 0x5555, 0x90) => Mode::Id,
            (Mode::ExpectCommand(None), 0x5555, 0xa0) => Self::program(false),
            (Mode::ExpectCommand(None), 0x5555, 0x60 | 0x77 | 0x80) => Mode::ExpectAa(value),

            // 80, 30 erases the addressed sector. 80, 10 erases the chip.
            (Mode::ExpectCommand(Some(0x80)), _, 0x30) => {
                let start = offset - offset % SECTOR_SIZE;
                if (start != 0 || self.sector0_writable())
                    && let Some(sector) = flash.get_mut(start..start + SECTOR_SIZE)
                {
                    sector.fill(0xff);
                }
                Mode::Status
            }
            (Mode::ExpectCommand(Some(0x80)), 0x5555, 0x10) => {
                let start = if self.sector0_writable() {
                    0
                } else {
                    SECTOR_SIZE
                };
                if let Some(tail) = flash.get_mut(start..) {
                    tail.fill(0xff);
                }
                Mode::Status
            }

            // 60, 20 protects sector 0 and 60, 40 unprotects it. The chip accepts
            // any address in sector 0 here, not only $5555, per the iceboy notes.
            (Mode::ExpectCommand(Some(0x60)), _, 0x20 | 0x40)
                if self.flash_write_enabled && offset < SECTOR_SIZE =>
            {
                self.sector0_protected = value == 0x20;
                Mode::Status
            }
            // 60, 04 erases the hidden bytes. 60, E0 programs them. 77, 77 reads them.
            (Mode::ExpectCommand(Some(0x60)), 0x5555, 0x04) if self.flash_write_enabled => {
                self.hidden.fill(0xff);
                Mode::Status
            }
            (Mode::ExpectCommand(Some(0x60)), 0x5555, 0xe0) if self.flash_write_enabled => {
                Self::program(true)
            }
            (Mode::ExpectCommand(Some(0x77)), 0x5555, 0x77) => Mode::Hidden,

            // Stay in these modes until F0 (or, from status, a new unlock above).
            // Anything else cancels an incomplete command.
            (Mode::Id | Mode::Hidden | Mode::Status, _, _) => return,
            _ => Mode::Array,
        };
    }

    fn program(hidden: bool) -> Mode {
        Mode::Program {
            hidden,
            last_slot: None,
            buffer: [0xff; PAGE_SIZE],
        }
    }

    /// Fill the page buffer. Writing the same slot twice in a row ends the load:
    /// F0 aborts, any other value programs the page that this write addresses.
    fn write_program_buffer(&mut self, offset: usize, value: u8, flash: &mut [u8]) {
        let sector0_writable = self.sector0_writable();
        let Mode::Program {
            hidden,
            last_slot,
            buffer,
        } = &mut self.mode
        else {
            return;
        };
        let slot = offset % PAGE_SIZE;
        if *last_slot != Some(slot as u8) {
            buffer[slot] = value;
            *last_slot = Some(slot as u8);
            return;
        }
        if value == 0xf0 {
            self.mode = Mode::Array;
            return;
        }
        let page = offset - slot;
        let destination = if *hidden {
            self.flash_write_enabled
                .then(|| &mut self.hidden[page & 0xff..])
        } else if page >= SECTOR_SIZE || sector0_writable {
            flash.get_mut(page..)
        } else {
            None
        };
        // Programming clears bits. Only an erase can set them again.
        for (byte, data) in destination.into_iter().flatten().zip(buffer) {
            *byte &= *data;
        }
        self.mode = Mode::Status;
    }
}
