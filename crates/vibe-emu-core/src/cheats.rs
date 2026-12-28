//! Game Boy Game Genie and GameShark codes.
//!
//! Parse individual codes with [`str::parse`], then give the complete active
//! list to [`GameBoy::set_cheats`]. Names, groups and persistence belong to the host.
//! See [Pan Docs](https://gbdev.io/pandocs/Shark_Cheats.html) for the wire formats
//! and [pret's guide](https://github.com/pret/pokecrystal/wiki/Discovering-GameShark-cheat-codes)
//! for the banked GameShark variants.

use std::{fmt, num::NonZeroU32, str::FromStr};

use crate::{GameBoy, mmu::Mmu};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    // Retain the middle check digit even though the comparison uses only G and I.
    Genie(Option<u16>),
    Shark(u8),
}

/// A validated Game Genie ROM substitution or GameShark RAM write.
///
/// Game Genie accepts six or nine hexadecimal digits with optional hyphens
/// between groups of three. GameShark accepts eight hexadecimal digits in
/// `type, value, address low, address high` order. Formatting restores the
/// conventional uppercase spelling.
///
/// ```
/// use vibe_emu_core::cheats::CheatCode;
///
/// let code: CheatCode = "010238cd".parse().unwrap();
/// assert_eq!(code.address(), 0xcd38);
/// assert_eq!(code.value(), 2);
/// assert_eq!(code.to_string(), "010238CD");
/// let rom: CheatCode = "aa100f".parse().unwrap();
/// assert_eq!(rom.address(), 0x0100);
/// assert_eq!(rom.to_string(), "AA1-00F");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheatCode {
    address: u16,
    value: u8,
    kind: Kind,
}

/// Why a single code cannot be installed. The message never includes user input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeError(&'static str);

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for CodeError {}

impl FromStr for CheatCode {
    type Err = CodeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.trim();
        let format = CodeError("Enter a Game Genie or GameShark code.");
        let mut digits = [0u8; 9];
        let mut count = 0;
        let hyphens = input.contains('-');
        if hyphens && !matches!(input.len(), 7 | 11) {
            return Err(CodeError("Use groups of three digits for Game Genie."));
        }
        for (index, ch) in input.bytes().enumerate() {
            if hyphens && matches!(index, 3 | 7) {
                if ch != b'-' {
                    return Err(CodeError("Use groups of three digits for Game Genie."));
                }
                continue;
            }
            *digits.get_mut(count).ok_or(format)? = (ch as char)
                .to_digit(16)
                .ok_or(CodeError("Use hexadecimal digits 0–9 and A–F."))?
                as u8;
            count += 1;
        }
        let byte = |i: usize| digits[i] << 4 | digits[i + 1];
        match count {
            6 | 9 => {
                let address = u16::from_be_bytes([(digits[5] ^ 15) << 4 | digits[2], byte(3)]);
                if address >= 0x8000 {
                    return Err(CodeError("Game Genie must target ROM ($0000–$7FFF)."));
                }
                let suffix = (count == 9).then(|| u16::from(byte(6)) << 4 | u16::from(digits[8]));
                Ok(Self {
                    address,
                    value: byte(0),
                    kind: Kind::Genie(suffix),
                })
            }
            8 => {
                let address = u16::from_le_bytes([byte(4), byte(6)]);
                let kind = byte(0);
                match kind {
                    0x01 if !matches!(address, 0xa000..=0xdfff | 0xff80..=0xfffe) => {
                        return Err(CodeError(
                            "GameShark must target cartridge RAM, work RAM or high RAM.",
                        ));
                    }
                    0x80..=0x8f if !(0xa000..=0xbfff).contains(&address) => {
                        return Err(CodeError("Banked cartridge RAM uses $A000–$BFFF."));
                    }
                    0x90..=0x97 if !(0xc000..=0xdfff).contains(&address) => {
                        return Err(CodeError("Banked work RAM uses $C000–$DFFF."));
                    }
                    0x01 | 0x80..=0x8f | 0x90..=0x97 => {}
                    _ => {
                        return Err(CodeError(
                            "Supported GameShark types are 01, 80–8F and 90–97.",
                        ));
                    }
                }
                Ok(Self {
                    address,
                    value: byte(2),
                    kind: Kind::Shark(kind),
                })
            }
            _ => Err(format),
        }
    }
}

impl fmt::Display for CheatCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Genie(suffix) => {
                let encoded = (self.address ^ 0xf000).rotate_left(4);
                write!(
                    f,
                    "{:02X}{:X}-{:03X}",
                    self.value,
                    encoded >> 12,
                    encoded & 0xfff
                )?;
                if let Some(check) = suffix {
                    write!(f, "-{check:03X}")?;
                }
                Ok(())
            }
            Kind::Shark(kind) => write!(
                f,
                "{kind:02X}{:02X}{:04X}",
                self.value,
                self.address.swap_bytes()
            ),
        }
    }
}

impl CheatCode {
    /// CPU address affected by this code.
    pub fn address(self) -> u16 {
        self.address
    }

    /// Replacement byte. MBC2 stores only its low nibble.
    pub fn value(self) -> u8 {
        self.value
    }

    /// Whether this substitutes ROM reads (Game Genie) instead of writing RAM (GameShark).
    pub fn is_game_genie(self) -> bool {
        matches!(self.kind, Kind::Genie(_))
    }

    /// Original byte required by a nine-digit Game Genie code, if present.
    pub fn compare(self) -> Option<u8> {
        match self.kind {
            Kind::Genie(Some(check)) => {
                let pair = ((check >> 4) & 0xf0) | (check & 0xf);
                Some((pair as u8).rotate_right(2) ^ 0xba)
            }
            _ => None,
        }
    }

    /// Explicit physical RAM bank, or `None` for a code that follows the mapping.
    /// Work RAM at $C000–$CFFF always selects bank 0. At $D000–$DFFF, bank 0 means 1.
    pub fn bank(self) -> Option<u8> {
        match self.kind {
            Kind::Shark(0x01) | Kind::Genie(_) => None,
            Kind::Shark(kind) => Some(match self.address {
                0xc000..=0xcfff => 0,
                0xd000..=0xdfff => (kind & 7).max(1),
                _ => kind & 15,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Rule {
    code: CheatCode,
    limit: Option<NonZeroU32>,
}

// Indexed by CPU page, not physical ROM offset. MBC1 can map another bank
// into the lower window, and MBC5 can map bank 0 into either window.
#[derive(Debug, Default)]
pub(crate) struct Cheats {
    pages: Option<Box<[Vec<Rule>; 128]>>,
    writes: Vec<Rule>,
    elapsed: u32,
    next: Option<NonZeroU32>,
}

impl Cheats {
    #[inline]
    pub(crate) fn read(&self, address: u16, original: u8) -> u8 {
        let Some(pages) = &self.pages else {
            return original;
        };
        Self::substitute(&pages[usize::from(address >> 8)], address, original)
    }

    // Keep the comparison loop out of the normal instruction fetch path.
    #[inline(never)]
    fn substitute(page: &[Rule], address: u16, original: u8) -> u8 {
        page.iter()
            .rev()
            .map(|rule| rule.code)
            .find(|code| {
                code.address == address && code.compare().is_none_or(|byte| byte == original)
            })
            .map_or(original, |code| code.value)
    }

    fn insert(&mut self, code: CheatCode, limit: Option<NonZeroU32>) {
        let rules = if code.is_game_genie() {
            let pages = self
                .pages
                .get_or_insert_with(|| Box::new(std::array::from_fn(|_| Vec::new())));
            &mut pages[usize::from(code.address >> 8)]
        } else {
            &mut self.writes
        };
        rules.push(Rule { code, limit });
        if let Some(end) = limit {
            self.next = Some(self.next.map_or(end, |next| next.min(end)));
        }
    }

    // Sweep only at a deadline. No per-read clock checks, allocations or
    // host callbacks, including when one host draw covers many VBlanks.
    fn finish_frame(&mut self) {
        let Some(end) = self.next else { return };
        self.elapsed += 1;
        if self.elapsed < end.get() {
            return;
        }
        let mut next = None;
        let mut keep = |rule: &Rule| {
            if let Some(limit) = rule.limit {
                if limit == end {
                    return false;
                }
                next = Some(next.map_or(limit, |other: NonZeroU32| other.min(limit)));
            }
            true
        };
        self.writes.retain(&mut keep);
        if let Some(pages) = &mut self.pages {
            for page in &mut **pages {
                page.retain(&mut keep);
            }
            if pages.iter().all(Vec::is_empty) {
                self.pages = None;
            }
        }
        self.next = next;
    }
}

impl GameBoy {
    /// Replace all active cheats on the inserted cartridge. An empty slice
    /// disables cheats. With no cartridge this does nothing.
    ///
    /// Game Genie substitutes mapped cartridge reads, including debugger peeks,
    /// without editing [`crate::Cartridge::rom`] or the boot image. GameShark
    /// writes once on entry to VBlank while the game is running. It does not
    /// emulate the adapter's CPU overhead. Disabled cheats stop future writes
    /// but do not reverse past changes to RAM or battery saves.
    ///
    /// For automatic shutoff, use [`Self::set_cheats_with_limits`].
    /// Codes run in list order. The last matching code wins. All comparisons
    /// use the underlying ROM byte. Codes survive reset and [`Self::load_state`]
    /// but are never embedded in a save state or carried to a new cartridge.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy};
    ///
    /// let mut gb = GameBoy::default();
    /// gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    /// gb.set_cheats(&["AA1-00F".parse().unwrap()]);
    /// assert_eq!(gb.inspect().peek(0x0100), 0xaa);
    /// assert_eq!(gb.cartridge().unwrap().rom()[0x0100], 0);
    /// gb.set_cheats(&[]);
    /// assert_eq!(gb.inspect().peek(0x0100), 0);
    /// ```
    pub fn set_cheats(&mut self, codes: &[CheatCode]) {
        self.replace_cheats(codes.iter().map(|&code| (code, None)));
    }

    /// Like [`Self::set_cheats`], with an optional frame limit per code.
    ///
    /// A limit of one keeps a Game Genie rule active until the next in-game
    /// VBlank and applies a GameShark write exactly once, at that VBlank.
    /// All codes due on the same frame run before any of them expire.
    /// `None` leaves the code on. Time spent paused, in startup firmware or
    /// with the LCD off does not count. A reset or state load does not rewind
    /// a limit. Replacing the list starts the supplied limits from zero.
    ///
    /// ```
    /// use std::num::NonZeroU32;
    /// use vibe_emu_core::{Cartridge, GameBoy};
    ///
    /// let mut gb = GameBoy::with_cartridge(
    ///     Default::default(), Cartridge::from_bytes(vec![0; 0x8000]), None,
    /// ).unwrap();
    /// gb.set_cheats_with_limits(&[
    ///     ("AA1-01F".parse().unwrap(), NonZeroU32::new(1)),
    ///     ("015923C1".parse().unwrap(), NonZeroU32::new(1)),
    /// ]);
    /// assert_eq!(gb.inspect().peek(0x101), 0xaa);
    /// gb.run_until_frame(80_000);
    /// assert_eq!(gb.cheat_frames_elapsed(), 1);
    /// assert_eq!(gb.inspect().peek(0x101), 0);
    /// assert_eq!(gb.inspect().peek(0xc123), 0x59);
    /// ```
    pub fn set_cheats_with_limits(&mut self, codes: &[(CheatCode, Option<NonZeroU32>)]) {
        self.replace_cheats(codes.iter().copied());
    }

    fn replace_cheats(&mut self, codes: impl Iterator<Item = (CheatCode, Option<NonZeroU32>)>) {
        if let Some(cart) = &mut self.mmu.cart {
            let mut cheats = Cheats::default();
            for (code, limit) in codes {
                cheats.insert(code, limit);
            }
            cart.cheats = cheats;
        }
    }

    /// In-game VBlanks counted by the current [limited codes](Self::set_cheats_with_limits).
    /// Stops at the largest limit. Returns zero for an empty or unlimited
    /// list, before the first counted VBlank, or without a cartridge.
    pub fn cheat_frames_elapsed(&self) -> u32 {
        self.cartridge().map_or(0, |cart| cart.cheats.elapsed)
    }
}

impl Mmu {
    // Frame delivery also advances with the LCD off. That is not a VBlank.
    // Only a real edge counts, even when IF is already set or no host consumes frames.
    pub(crate) fn apply_vblank_cheats(&mut self) {
        if self.boot_mapped || !self.ppu.lcd_enabled() {
            return;
        }
        let cgb = self.ppu.is_cgb_native_mode();
        let Some(cart) = self.cart.as_mut() else {
            return;
        };
        for i in 0..cart.cheats.writes.len() {
            let code = cart.cheats.writes[i].code;
            let address = code.address;
            let mut bank = self.wram_bank;
            match address {
                0xa000..=0xbfff => {
                    cart.write_cheat_ram(address, code.bank(), code.value);
                    continue;
                }
                0xc000..=0xcfff => self.wram[0][usize::from(address & 0xfff)] = code.value,
                0xd000..=0xdfff => {
                    if let Some(selected) = code.bank() {
                        bank = usize::from(selected);
                        if bank > 1 && !cgb {
                            continue;
                        }
                    }
                    self.wram[bank][usize::from(address & 0xfff)] = code.value;
                }
                0xff80..=0xfffe => self.hram[usize::from(address - 0xff80)] = code.value,
                _ => unreachable!("validated GameShark address"),
            }
            self.watchpoints.ram_write(address, bank);
        }
        cart.cheats.finish_frame();
    }
}

#[cfg(test)]
#[path = "../tests/unit/cheats.rs"]
mod tests;
