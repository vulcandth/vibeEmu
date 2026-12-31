use super::{Cartridge, MbcState};

// MBC5 games pulse the motor to vary its strength. Sample in the cartridge
// clock domain so even pulses between two video frames contribute. These
// counters belong to the host, not the mapper registers in a save state.
#[derive(Debug, Default)]
pub(super) struct Rumble {
    dots: u64,
    thirds: u64,
}

impl Rumble {
    pub(super) fn step(&mut self, dots: u32, level: u8) {
        self.dots += u64::from(dots);
        self.thirds += u64::from(dots) * u64::from(level);
    }

    fn take(&mut self) -> u16 {
        let sample = std::mem::take(self);
        if sample.thirds == 0 {
            return 0;
        }
        // Round up so a short pulse survives conversion to a host sample.
        (u128::from(sample.thirds) * u128::from(u16::MAX / 3)).div_ceil(u128::from(sample.dots))
            as u16
    }
}

impl Cartridge {
    /// Whether the cartridge has an MBC5 or TPP1 rumble motor.
    /// Use [`crate::GameBoy::take_rumble`] to drive a host device.
    pub fn has_rumble(&self) -> bool {
        self.motor_level().is_some()
    }

    // MBC5 and single-speed TPP1 have only off and full power.
    pub(super) fn motor_level(&self) -> Option<u8> {
        match &self.mbc_state {
            MbcState::Mbc5 { ram_bank, .. } if matches!(self.cart_type, 0x1c..=0x1e) => {
                Some(if ram_bank & 8 != 0 { 3 } else { 0 })
            }
            MbcState::Tpp1 {
                has_rumble: true,
                has_multi_rumble,
                rumble_speed,
                ..
            } => Some(if !has_multi_rumble && *rumble_speed != 0 {
                3
            } else {
                *rumble_speed & 3
            }),
            _ => None,
        }
    }
}

impl crate::GameBoy {
    /// Take the time-averaged cartridge motor strength since the previous call.
    ///
    /// Returns zero if the motor was off, no emulated time passed, or the
    /// cartridge lacks a motor. Full power is [`u16::MAX`]. MBC5 pulses are
    /// weighted by their duration. TPP1's three speeds map to one, two and
    /// three thirds of full power. Single-speed motors run at full power.
    ///
    /// Call once per frame, even when host vibration is disabled. Stop the
    /// host motor on pause or unload. Reading clears the measurement without
    /// changing the emulated motor switch. Save states retain that switch
    /// and discard the pending measurement on load.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model};
    ///
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0x1c; // MBC5 with rumble
    /// // Set bit 3 at $4000, then loop with the motor on.
    /// rom[0x100..0x107].copy_from_slice(&[0x3e, 8, 0xea, 0, 0x40, 0x18, 0xfe]);
    /// let cart = Cartridge::try_from_bytes(rom)?;
    /// assert!(cart.has_rumble());
    /// let mut gb = GameBoy::with_cartridge(Model::default(), cart, None)?;
    /// gb.run_until_frame(140_448);
    /// assert!(gb.take_rumble() > 0);
    /// gb.run_until_frame(140_448);
    /// assert_eq!(gb.take_rumble(), u16::MAX);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn take_rumble(&mut self) -> u16 {
        self.mmu.cart.as_mut().map_or(0, |cart| cart.rumble.take())
    }
}
