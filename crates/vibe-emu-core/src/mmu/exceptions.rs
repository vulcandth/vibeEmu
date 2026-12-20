//! Classify the CPU strobe while the bus and PPU still have the same owners.
//! This path is cold or absent when the debugger has no exception rules.
use super::{Mmu, OamDmaAccess};
use crate::watchpoints::{Exception, WatchpointTrigger};

impl Mmu {
    #[inline(never)]
    pub(super) fn check_bus(&mut self, address: u16, value: u8, write: bool) {
        let trigger = if write {
            WatchpointTrigger::Write
        } else {
            WatchpointTrigger::Read
        };
        if self.dma_cycles > 0 {
            match self.oam_dma_access(address) {
                OamDmaAccess::Independent => {}
                conflict => {
                    // A CGB cartridge DMA can redirect WRAM to another bank.
                    // Only mark a byte actually written, in its physical bank.
                    if write && let OamDmaAccess::WorkRam(bank) = conflict {
                        self.watchpoints.ram_write(0xd000 | (address & 0xfff), bank);
                    }
                    self.watchpoints
                        .exception(Exception::OamDmaConflict, trigger, address, value);
                    return;
                }
            }
        }

        let fast = self.key1 & 0x80 != 0;
        let kind = match address {
            0x0000..=0x7fff
                if write
                    && self
                        .cart
                        .as_ref()
                        .is_some_and(|c| c.unusual_mapper_write(address, value)) =>
            {
                Some(Exception::MapperWrite)
            }
            0x8000..=0x9fff => {
                let accessible = if write {
                    self.ppu.vram_write_accessible()
                } else {
                    self.ppu.vram_read_accessible_at_speed(fast)
                };
                (!accessible).then_some(Exception::BlockedVram)
            }
            0xa000..=0xbfff
                if self
                    .cart
                    .as_ref()
                    .is_some_and(|c| c.external_window_locked(write)) =>
            {
                Some(Exception::LockedRam)
            }
            0xe000..=0xfdff => Some(Exception::EchoRam),
            0xfe00..=0xfe9f => {
                let accessible = if write {
                    self.ppu.oam_write_accessible_at_speed(fast)
                } else {
                    self.ppu.oam_read_accessible_at_speed(fast)
                };
                if !accessible {
                    self.watchpoints
                        .exception(Exception::BlockedOam, trigger, address, value);
                    return;
                }
                None
            }
            0xff00
                if write
                    && self
                        .ppu
                        .sgb
                        .as_ref()
                        .is_some_and(|sgb| sgb.starts_packet(value)) =>
            {
                Some(Exception::SgbPacket)
            }
            // Mode 1 is authoritative even on the last VBlank line, when
            // LY has already advanced to zero before the first visible dot.
            0xff40
                if write && value & 0x80 == 0 && self.ppu.lcd_enabled() && self.ppu.mode() != 1 =>
            {
                Some(Exception::LcdOffOutsideVBlank)
            }
            _ => None,
        };
        if let Some(kind) = kind {
            self.watchpoints.exception(kind, trigger, address, value);
        }
        if write {
            self.watchpoints.ram_write(address, self.wram_bank);
        } else if self.watchpoints.ram_unwritten(address, self.wram_bank) {
            self.watchpoints
                .exception(Exception::UninitializedRam, trigger, address, value);
        }
    }
}
