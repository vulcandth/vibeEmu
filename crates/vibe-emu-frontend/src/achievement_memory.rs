//! Passive, bank-independent reads for RetroAchievements and libretro.
//!
//! Addresses follow the GB and GBC maps in the
//! [rcheevos console definitions](https://github.com/RetroAchievements/rcheevos/blob/v12.5.0/src/rcheevos/consoleinfo.c).
//! In particular, $D000 always reads WRAM bank 1, even when the CPU has
//! switched in another bank. Reads never change the cartridge or bus state.
use vibe_emu_core::{GameBoy, cartridge::MbcType, debug::Region, gameboy::BankMatch};

/// First of six additional 4 KiB WRAM banks on color hardware.
pub const EXTRA_WORK: usize = 0x10000;
/// First of fifteen additional 8 KiB cartridge RAM banks.
pub const EXTRA_SAVE: usize = 0x16000;
/// One past the highest address in either achievement map.
pub const END: usize = 0x34000;

/// Read consecutive bytes up to the first unavailable address. Returns the
/// byte count, leaving any unread tail of the destination untouched.
/// The echo region aliases the fixed achievement banks. I/O uses passive
/// debugger reads. No mapped bank, ROM or RAM is created for an absent chip.
pub fn read(gb: &GameBoy, mut address: usize, mut output: &mut [u8]) -> usize {
    let before = output.len();
    let view = gb.inspect();
    let mbc6 = view.mapper().is_some_and(|m| m.kind == MbcType::Mbc6);
    while !output.is_empty() && address < END {
        let (region, offset) = match address {
            // MBC6 maps 8 KiB ROM or flash banks into $4000-$7FFF.
            0x4000..=0x7fff if mbc6 => match view.rom_mapping(address as u16) {
                Some(BankMatch::Rom(bank)) => (
                    Region::Rom(bank / 2),
                    usize::from(bank % 2) * 0x2000 + (address & 0x1fff),
                ),
                _ => {
                    output[0] = view.peek(address as u16);
                    output = &mut output[1..];
                    address += 1;
                    continue;
                }
            },
            0..=0x7fff => match view.rom_mapping(address as u16) {
                Some(BankMatch::Rom(bank)) => (Region::Rom(bank), address & 0x3fff),
                Some(BankMatch::Boot) => {
                    // The cartridge header interrupts the CGB boot overlay.
                    output[0] = view.peek(address as u16);
                    output = &mut output[1..];
                    address += 1;
                    continue;
                }
                _ => break,
            },
            0x8000..=0x9fff => (Region::VideoRam(0), address - 0x8000),
            0xa000..=0xbfff => (Region::CartridgeRam(0), address - 0xa000),
            0xc000..=0xfdff => {
                let offset = address & 0x1fff;
                (Region::WorkRam((offset >> 12) as u8), offset & 0xfff)
            }
            0xfe00..=0xfe9f => (Region::Oam, address - 0xfe00),
            0xfea0..=0xff7f | 0xffff => {
                let n = output.len().min(if address == 0xffff {
                    1
                } else {
                    0xff80 - address
                });
                view.read(address as u16, &mut output[..n]);
                output = &mut output[n..];
                address += n;
                continue;
            }
            0xff80..=0xfffe => (Region::HighRam, address - 0xff80),
            EXTRA_WORK..EXTRA_SAVE => (
                Region::WorkRam(2 + ((address - EXTRA_WORK) >> 12) as u8),
                address & 0xfff,
            ),
            _ => (
                Region::CartridgeRam(1 + ((address - EXTRA_SAVE) >> 13) as u8),
                address & 0x1fff,
            ),
        };
        let Some(bytes) = view.region(region).and_then(|bank| bank.get(offset..)) else {
            break;
        };
        let mut n = output.len().min(bytes.len());
        if mbc6 && (0x4000..0x8000).contains(&address) {
            n = n.min(0x2000 - (address & 0x1fff));
        } else if address < 0x200 && view.boot_mapped() {
            // Reading through the header may enter the second CGB boot window.
            n = n.min(0x200 - address);
        } else if address < 0xfe00 {
            n = n.min(0xfe00 - address);
        }
        if n == 0 {
            break;
        }
        output[..n].copy_from_slice(&bytes[..n]);
        output = &mut output[n..];
        address += n;
    }
    before - output.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{Cartridge, Model, cartridge::BatteryClock};

    #[test]
    fn physical_banks_survive_switching_and_reads_can_cross_boundaries() {
        let mut bytes = vec![0; 0x8000];
        bytes[0x143] = 0x80;
        bytes[0x147] = 0x1b;
        bytes[0x149] = 4;
        // Enable RAM and map bank 1 via CPU writes to the MBC5.
        bytes[0x100..0x10a].copy_from_slice(&[0x3e, 10, 0xea, 0, 0, 0x3e, 1, 0xea, 0, 0x40]);
        let mut gb = GameBoy::new(Model::from_cgb_flag(true));
        gb.load_cart(Cartridge::try_from_bytes(bytes).unwrap());
        for (region, offset, value) in [
            (Region::WorkRam(0), 4095, 3),
            (Region::WorkRam(1), 0, 4),
            (Region::WorkRam(1), 0xdff, 9),
            (Region::WorkRam(2), 0, 5),
            (Region::WorkRam(7), 0, 6),
            (Region::Oam, 0, 10),
            (Region::CartridgeRam(0), 0, 11),
            (Region::CartridgeRam(1), 0, 12),
            (Region::CartridgeRam(15), 8191, 13),
        ] {
            gb.edit().write_region(region, offset, &[value]).unwrap();
        }
        gb.edit().write(0xff70, 7).unwrap();
        for _ in 0..4 {
            gb.step();
        }
        assert_eq!(gb.inspect().peek(0xa000), 12);
        assert_eq!(gb.inspect().peek(0xd000), 6);
        for (addr, expected) in [(0xcfff, [3, 4]), (0xefff, [3, 4]), (0xfdff, [9, 10])] {
            let mut out = [0; 2];
            assert_eq!(read(&gb, addr, &mut out), 2);
            assert_eq!(out, expected);
        }
        for (addr, expected) in [(0x10000, 5), (0x15000, 6), (0xa000, 11), (0x16000, 12)] {
            let mut byte = [0];
            assert_eq!(read(&gb, addr, &mut byte), 1);
            assert_eq!(byte, [expected]);
        }
        let mut end = [0, 17];
        assert_eq!(read(&gb, END - 1, &mut end), 1);
        assert_eq!(end, [13, 17]);
        assert_eq!(gb.inspect().wram_bank(), 7);
    }

    #[test]
    fn mbc6_reads_cross_from_unpatched_rom_into_flash() {
        let mut bytes = vec![0; 0x8000];
        bytes[0x147] = 0x20;
        bytes[0x3fff] = 0x37;
        // Select flash for $6000, map ROM bank 1 at $4000, then enable flash.
        bytes[0x100..0x10d].copy_from_slice(&[
            0x3e, 8, 0xea, 0, 0x38, 0x3e, 1, 0xea, 0, 0x20, 0xea, 0, 0x0c,
        ]);
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::try_from_bytes(bytes).unwrap());
        gb.import_sav(&vec![0x5a; 0x108000], BatteryClock::Emulated)
            .unwrap();
        gb.set_cheats(&["00F-FFA".parse().unwrap()]);
        for (instructions, flash) in [(4, 0xff), (1, 0x5a)] {
            for _ in 0..instructions {
                gb.step();
            }
            let mut out = [0; 2];
            assert_eq!(read(&gb, 0x5fff, &mut out), 2);
            assert_eq!(out, [0x37, flash]);
        }
        assert_eq!(gb.inspect().peek(0x5fff), 0); // Game Genie patch.
    }

    #[test]
    fn absent_banks_and_out_of_range_requests_stop_cleanly() {
        let gb = GameBoy::new(Model::from_cgb_flag(false));
        let mut out = [55; 4];
        for at in [0, 0xa000, EXTRA_WORK, EXTRA_SAVE, END, usize::MAX] {
            assert_eq!(read(&gb, at, &mut out), 0);
            assert_eq!(out, [55; 4]);
        }
        assert_eq!(read(&gb, 0xfffe, &mut out), 2);
        assert_eq!(out[2..], [55; 2]);
    }
}
