mod run;
pub use run::*;
mod play;
pub use play::*;

#[cfg(test)]
use crate::apu::ApuBootSnapshot;
use crate::{cpu::Cpu, hardware::Model, mmu::Mmu};

use crate::cartridge::Cartridge;

#[cfg(test)]
/// CPU register snapshot for boot-handoff parity checks.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CpuBootSnapshot {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub pc: u16,
    pub sp: u16,
    pub ime: bool,
    pub halted: bool,
    pub stopped: bool,
    pub double_speed: bool,
}

#[cfg(test)]
/// End-to-end machine snapshot captured at boot-ROM handoff.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BootHandoffSnapshot {
    pub model: Model,
    pub cpu: CpuBootSnapshot,
    pub boot_mapped: bool,
    pub if_reg: u8,
    pub ie_reg: u8,
    pub dot_div: u16,
    pub timer_div: u16,
    pub timer_tima: u8,
    pub timer_tma: u8,
    pub timer_tac: u8,
    pub wram_bank: usize,
    pub wram: [[u8; 0x1000]; 8],
    pub hram: [u8; 0x7F],
    pub ppu_vram_bank: usize,
    pub ppu_vram: [[u8; 0x2000]; 2],
    pub ppu_oam: [u8; 0xA0],
    pub ppu_mode: u8,
    pub ppu_mode_clock: u16,
    pub io: [u8; 0x80],
    pub apu: ApuBootSnapshot,
}

/// One emulated console, including its cartridge and connected devices.
///
/// Use [`Self::with_cartridge`] to start a game or [`Self::new`] for an empty
/// machine. Advance it with [`Self::step`] or [`Self::run_until_frame`]. Each
/// machine keeps its own clock, input, observers and watchpoints.
#[derive(Debug)]
pub struct GameBoy {
    /// CPU core.
    pub(crate) cpu: Cpu,
    /// Keep device storage on the heap so returning the machine through a
    /// fallible constructor also fits on a Windows main-thread stack.
    pub(crate) mmu: Box<Mmu>,
    /// Hardware model and revision of the emulated system.
    pub(crate) model: Model,
}

impl GameBoy {
    #[cfg(test)]
    /// Captures a machine snapshot used to compare boot-ROM handoff parity.
    #[doc(hidden)]
    pub(crate) fn capture_boot_handoff_snapshot(&mut self) -> BootHandoffSnapshot {
        let io = self.mmu.debug_io_snapshot();

        BootHandoffSnapshot {
            model: self.model,
            cpu: CpuBootSnapshot {
                a: self.cpu.a,
                f: self.cpu.f,
                b: self.cpu.b,
                c: self.cpu.c,
                d: self.cpu.d,
                e: self.cpu.e,
                h: self.cpu.h,
                l: self.cpu.l,
                pc: self.cpu.pc,
                sp: self.cpu.sp,
                ime: self.cpu.ime,
                halted: self.cpu.halted,
                stopped: self.cpu.stopped,
                double_speed: self.cpu.double_speed,
            },
            boot_mapped: self.mmu.boot_mapped,
            if_reg: self.mmu.if_reg,
            ie_reg: self.mmu.ie_reg,
            dot_div: self.mmu.dot_div,
            timer_div: self.mmu.timer.div,
            timer_tima: self.mmu.timer.tima,
            timer_tma: self.mmu.timer.tma,
            timer_tac: self.mmu.timer.tac,
            wram_bank: self.mmu.wram_bank,
            wram: self.mmu.wram,
            hram: self.mmu.hram,
            ppu_vram_bank: self.mmu.ppu.vram_bank,
            ppu_vram: self.mmu.ppu.vram,
            ppu_oam: self.mmu.ppu.oam,
            ppu_mode: self.mmu.ppu.mode(),
            ppu_mode_clock: self.mmu.ppu.mode_clock(),
            io,
            apu: self.mmu.apu.debug_boot_snapshot(),
        }
    }

    /// Creates a machine in the post-boot state for the given hardware model.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::gameboy::GameBoy;
    /// use vibe_emu_core::hardware::{Model, DmgRevision, CgbRevision};
    ///
    /// let dmg = GameBoy::new(Model::Dmg(DmgRevision::default()));
    /// let cgb = GameBoy::new(Model::Cgb(CgbRevision::default()));
    /// assert!(dmg.model().is_dmg());
    /// assert!(cgb.model().is_cgb());
    /// ```
    pub fn new(model: Model) -> Self {
        Self {
            cpu: Cpu::new(model),
            mmu: Box::new(Mmu::new(model)),
            model,
        }
    }

    /// Create an empty machine at power-on with the program counter at zero.
    ///
    /// Power-on values are approximate. To install a boot image, use
    /// [`Self::from_boot_rom`] or [`Self::with_cartridge`]. To skip boot,
    /// prefer [`Self::new`].
    pub fn new_power_on(model: Model) -> Self {
        Self {
            cpu: Cpu::new_power_on(),
            mmu: Box::new(Mmu::new_power_on(model)),
            model,
        }
    }

    /// Enable the optional SGB command host on the selected hardware.
    /// On CGB this creates a fictional CGB + SGB hybrid: CGB CPU/PPU timing and
    /// colors with SGB borders, masks and multiplayer. Reset preserves the mode.
    pub fn enable_sgb_extensions(&mut self) {
        self.mmu.ppu.enable_sgb_extensions();
        if let Some(cart) = &self.mmu.cart {
            self.mmu
                .ppu
                .sgb
                .as_mut()
                .unwrap()
                .set_cartridge_header(cart.header_data());
        }
        self.mmu.sync_joypad_player();
    }

    /// Run an isolated SGB startup and retain only its first completed border.
    ///
    /// Requires Color hardware and a cartridge with [SGB support](Cartridge::supports_sgb).
    /// Monochrome games keep the colors selected by the CGB at startup.
    /// The main machine keeps its CPU state, RAM, saves, RTC and boot ROM.
    /// The donor has no save paths, audio output, input or serial connection.
    /// Supply an SGB boot image in `boot_rom` or pass `None` to skip it.
    /// A 600-frame limit matches SameBoy's border-borrowing window. The dot
    /// budget also bounds broken ROMs that never reach a frame boundary.
    /// Returns false for an ineligible ROM, timeout or CPU fault.
    ///
    /// Adapted from SameBoy v1.0.2, Core/gb.c (GB_borrow_sgb_border).
    /// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    pub fn borrow_sgb_border(&mut self, boot_rom: Option<&[u8]>, max_frames: u32) -> bool {
        let Some(cart) = self.mmu.cart.as_ref() else {
            return false;
        };
        if !self.model.is_cgb() || !cart.supports_sgb() {
            return false;
        }
        let mut donor_cart = Cartridge::from_bytes(cart.rom.clone());
        donor_cart.ram.clone_from(&cart.ram);
        let mut donor = if let Some(boot) = boot_rom {
            let mut donor = Self::new_power_on(Model::Sgb);
            donor.mmu.load_boot_rom(boot.to_vec());
            donor
        } else {
            Self::new(Model::Sgb)
        };
        donor.load_cart(donor_cart);
        let deadline = u64::from(max_frames) * 70_224;
        while donor.cpu.cycles < deadline {
            let before = donor.cpu.cycles;
            donor.cpu.run_for_dots(&mut donor.mmu, 4096);
            if donor.cpu.faulted || donor.cpu.cycles == before {
                return false;
            }
            if donor.mmu.ppu.frame_ready() {
                donor.mmu.ppu.clear_frame_flag();
                if let Some(border) = donor.mmu.ppu.sgb.as_ref().and_then(|sgb| sgb.border()) {
                    self.mmu.ppu.set_sgb_border(border);
                    self.mmu.sync_joypad_player();
                    return true;
                }
            }
        }
        false
    }

    /// Load a cartridge and apply header-dependent CPU state when skipping boot.
    /// Replacing a running cartridge keeps CPU and device clocks. Flush a file-backed
    /// battery before replacement. Construct a fresh machine to start a new game.
    /// [Cheats](Self::set_cheats) belong to the cartridge and do not transfer
    /// to its replacement.
    pub fn load_cart(&mut self, cart: Cartridge) {
        if !self.mmu.boot_mapped && self.cpu.pc == 0x100 && self.cpu.cycles == 0 {
            if self.model == Model::Mgb {
                self.cpu.f = if cart.header_data().get(0x14d) == Some(&0) {
                    0x80
                } else {
                    0xb0
                };
            }
            if self.model.is_cgb() && !cart.cgb {
                let boot = crate::cgb_boot::BootColorization::from_header(cart.header_data());
                let checksum = boot.checksum;
                // CGB leaves the title checksum in B and clears A with XOR.
                // The AGB boot ROM follows that instruction with INC B.
                self.cpu.b = checksum;
                if self.model.is_agb() {
                    self.cpu.b = checksum.wrapping_add(1);
                    self.cpu.f = (if self.cpu.b == 0 { 0x80 } else { 0 })
                        | (if checksum & 0xf == 0xf { 0x20 } else { 0 });
                }
                self.cpu.d = 0;
                self.cpu.e = 8;
                let hl: u16 = if boot.logo_tilemap_entry().is_some() {
                    0x991a
                } else {
                    0x007c
                };
                self.cpu.h = (hl >> 8) as u8;
                self.cpu.l = hl as u8;
            }
        }
        self.mmu.load_cart(cart);
    }

    /// Reset to the post-boot state, keeping the cartridge powered and the
    /// boot image unmapped. Use [`Self::reset_power_on`] to reset the mapper
    /// and run an installed boot ROM. Use [`Self::restart_game`] to restart
    /// with the startup method selected by the host.
    ///
    /// Both resets retain audio output, the monitor mix, the link port,
    /// observers for CPU, trace and serial events, watchpoints and exception
    /// rules. They clear sample history and restart unwritten RAM tracking
    /// if enabled. A live Super Game Boy host starts fresh. A borrowed
    /// [border](Self::borrow_sgb_border) stays on the display.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::gameboy::GameBoy;
    /// use vibe_emu_core::cartridge::Cartridge;
    /// use vibe_emu_core::hardware::Model;
    ///
    /// let mut gb = GameBoy::new(Model::default());
    /// gb.load_cart(Cartridge::from_bytes(vec![0u8; 0x8000]));
    /// gb.step();
    ///
    /// gb.reset();
    ///
    /// assert_eq!(gb.inspect().cpu().pc, 0x0100); // PC restored to post-boot entry point
    /// assert!(gb.cartridge().is_some()); // cartridge preserved
    /// ```
    pub fn reset(&mut self) {
        self.restart(false);
    }

    /// Reset to the power-on state, preserving cartridge and boot ROM.
    ///
    /// This resets bank selection, RAM enable and mapper control registers,
    /// retaining SRAM and RTC contents. The CPU starts at address zero, with
    /// the boot ROM mapped if present. Host connections survive as in [`Self::reset`].
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model};
    ///
    /// let cart = Cartridge::try_from_bytes(vec![0; 0x8000])?;
    /// let boot = vec![0; 0x100]; // A stand-in for a DMG boot image.
    /// let mut gb = GameBoy::with_cartridge(Model::default(), cart, Some(boot))?;
    /// gb.reset();
    /// assert!(!gb.inspect().boot_mapped());
    /// assert_eq!(gb.inspect().cpu().pc, 0x100);
    /// gb.reset_power_on();
    /// assert!(gb.inspect().boot_mapped());
    /// assert_eq!(gb.inspect().cpu().pc, 0);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn reset_power_on(&mut self) {
        self.power_cycle(true);
    }

    /// Restart a game with the same startup choice as [`Self::with_cartridge`].
    ///
    /// This resets the cartridge mapper and preserves battery RAM and the
    /// real-time clock. With a boot ROM installed, execution starts at zero
    /// with the overlay mapped, as in [`Self::reset_power_on`]. Otherwise
    /// execution starts at the post-boot entry point `$0100`. In both
    /// cases host connections survive as in [`Self::reset`].
    ///
    /// Use [`Self::reset`] for a soft reset that retains the active banks.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model};
    ///
    /// let mut rom = vec![0; 0x10000];
    /// rom[0x147] = 0x19; // MBC5
    /// rom[0x148] = 1; // 64 KiB
    /// rom[0x4000] = 1;
    /// rom[0x8000] = 2;
    /// // LD A, 2 / LD [$2000], A selects ROM bank 2.
    /// rom[0x100..0x105].copy_from_slice(&[0x3e, 2, 0xea, 0, 0x20]);
    /// let cart = Cartridge::try_from_bytes(rom)?;
    /// let mut gb = GameBoy::with_cartridge(Model::default(), cart, None)?;
    /// gb.step();
    /// gb.step();
    /// assert_eq!(gb.inspect().peek(0x4000), 2);
    /// gb.restart_game();
    /// assert_eq!(gb.inspect().cpu().pc, 0x0100);
    /// assert_eq!(gb.inspect().peek(0x4000), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn restart_game(&mut self) {
        self.power_cycle(self.has_boot_rom());
    }

    fn power_cycle(&mut self, run_boot: bool) {
        if let Some(cart) = self.mmu.cart.as_mut() {
            cart.power_cycle();
        }
        self.restart(run_boot);
    }

    fn restart(&mut self, run_boot: bool) {
        // Discard host feedback from the previous run, even on a warm reset.
        self.take_rumble();
        // Keep the replacement MMU boxed throughout. Moving its full contents
        // into an existing allocation can overflow a 1 MiB debug-build stack.
        let mut next = if run_boot {
            Self::new_power_on(self.model)
        } else {
            Self::new(self.model)
        };
        next.mmu.take_host_state(&mut self.mmu);
        next.mmu.serial.connect(self.mmu.serial.take_port());
        next.mmu.watchpoints.reset_ram_history();
        next.mmu.ppu.copy_dmg_lcd_settings(&self.mmu.ppu);
        // Restart a live host even if it has drawn a border. Only a borrowed
        // border is a persistent display setting on the recipient machine.
        let sgb = self.mmu.ppu.sgb.as_deref();
        if sgb.is_some_and(crate::sgb::Sgb::is_command_host) {
            next.enable_sgb_extensions();
        } else if let Some(border) = sgb.and_then(crate::sgb::Sgb::border) {
            next.mmu.ppu.set_sgb_border(border);
        }
        if let Some(cart) = self.mmu.cart.take() {
            next.load_cart(cart);
        }
        if let Some(boot) = self.mmu.boot_rom.take() {
            if run_boot {
                next.mmu.load_boot_rom(boot);
            } else {
                next.mmu.boot_rom = Some(boot);
            }
        }
        *self = next;
    }
}

impl Default for GameBoy {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

#[cfg(test)]
#[path = "../tests/unit/gameboy/tests.rs"]
mod tests;
