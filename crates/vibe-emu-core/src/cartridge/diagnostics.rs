//! Conservative development warnings, separate from mapper emulation. A
//! mirrored ROM bank or masked register value can be intentional.
use super::{Cartridge, MbcState, Tpp1Mapping};

impl Cartridge {
    pub(crate) fn external_window_locked(&self, write: bool) -> bool {
        match self.mbc_state {
            // TPP1 also maps controls and clock registers into this window.
            MbcState::Tpp1 { mapping, .. } => write && matches!(mapping, Tpp1Mapping::SramReadOnly),
            MbcState::HuC1(_) => false,
            MbcState::HuC3(ref m) => match m.banks.mode {
                0 | 0xc => write,
                0xa | 0xd | 0xe => false,
                0xb => !write,
                _ => true,
            },
            MbcState::NoMbc | MbcState::Unknown => false,
            _ => !self.ram_enabled(),
        }
    }

    /// Flag common ROM development mistakes before the mapper masks bits.
    /// Derive limits from the loaded banks, preserving valid RTC, multicart,
    /// and rumble selections.
    pub(crate) fn unusual_mapper_write(&self, address: u16, value: u8) -> bool {
        let roms = self.rom.len().div_ceil(0x4000);
        let rams = self.ram.len().div_ceil(0x2000).max(1);
        let n = usize::from(value);
        let unusual_enable = !matches!(value, 0 | 0x0a);
        match &self.mbc_state {
            MbcState::NoMbc => {
                // Some reusable initialization code selects ROMX bank 1
                // unconditionally, even on a two-bank cartridge.
                (address, value) != (0x2000, 1)
            }
            MbcState::Mbc1 { multicart, .. } => {
                let group = if *multicart { 16 } else { 32 };
                match address {
                    0..=0x1fff => unusual_enable,
                    0x2000..=0x3fff => n >= roms.min(group),
                    0x4000..=0x5fff => n >= roms.div_ceil(group).max(rams).min(4),
                    _ => value > 1,
                }
            }
            MbcState::Mbc2 { .. } => {
                if address > 0x3fff {
                    true
                } else if address & 0x100 == 0 {
                    unusual_enable
                } else {
                    n >= roms.min(16)
                }
            }
            MbcState::Mbc3 { .. } | MbcState::Mbc30 { .. } => match address {
                0..=0x1fff => unusual_enable,
                0x2000..=0x3fff => n >= roms,
                0x4000..=0x5fff => n >= rams && !(self.has_rtc() && (8..=12).contains(&value)),
                _ => !self.has_rtc() || value > 1,
            },
            MbcState::Mbc5 { .. } => match address {
                0..=0x1fff => unusual_enable,
                0x2000..=0x2fff => n >= roms,
                0x3000..=0x3fff => value > 1 || (n << 8) >= roms,
                0x4000..=0x5fff => {
                    let rumble = matches!(self.rom.get(0x147), Some(0x1c..=0x1e));
                    (if rumble { n & !8 } else { n }) >= rams
                }
                _ => true,
            },
            MbcState::Tpp1 { .. } => {
                address > 0x3fff
                    || match address & 3 {
                        0 => n >= roms,
                        1 => (n << 8) >= roms,
                        2 => n >= rams,
                        _ => !matches!(
                            value,
                            0 | 2 | 3 | 5 | 0x10 | 0x11 | 0x14 | 0x18 | 0x19 | 0x20..=0x23
                        ),
                    }
            }
            MbcState::Mbc6(_) => match address {
                0..=0x03ff => unusual_enable,
                0x0400..=0x0bff => value > 7,
                0x0c00..=0x1000 => value > 1,
                0x1001..=0x1fff => true,
                0x2000..=0x27ff | 0x3000..=0x37ff => value > 127,
                0x2800..=0x2fff | 0x3800..=0x3fff => !matches!(value, 0 | 8),
                _ => false, // flash command or page data
            },
            MbcState::Mbc7(_) => match address {
                0..=0x1fff => unusual_enable,
                0x2000..=0x3fff => n >= roms.min(128),
                0x4000..=0x5fff => !matches!(value, 0 | 0x40),
                _ => true,
            },
            MbcState::Mmm01(_) => value > 0x7f,
            MbcState::M161(m) => m.locked() || n >= roms.div_ceil(2).min(8),
            MbcState::HuC1(_) | MbcState::HuC3(_) => match address {
                0..=0x1fff => !matches!(value, 0 | 0xa..=0xe),
                0x2000..=0x3fff => n >= roms,
                0x4000..=0x5fff => n >= rams.min(4),
                _ => value > 1,
            },
            MbcState::Unknown => false,
        }
    }
}
