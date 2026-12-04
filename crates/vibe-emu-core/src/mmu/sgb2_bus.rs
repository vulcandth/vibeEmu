/// One CPU memory cycle as routed to the SGB2 cartridge connector.
#[derive(Clone, Copy, Debug)]
pub struct Sgb2BusCycle {
    pub(crate) address: u16,
    pub(crate) value: u8,
    pub(crate) write: bool,
}

/// Cartridge connector signals at a half master-clock period. Undriven
/// address and data lines have no specified digital value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sgb2BusPins {
    /// Driven value of A0–A14. These lines float during a VRAM access.
    pub address_low_15: Option<u16>,
    /// Level of A15, which doubles as the cartridge ROM select.
    pub a15: bool,
    /// Driven D0–D7 value during the valid data interval.
    pub data: Option<u8>,
    /// Level of the cartridge clock.
    pub clk: bool,
    /// The active-low read line is asserted.
    pub rd_low: bool,
    /// The active-low write line is asserted.
    pub wr_low: bool,
    /// The external RAM chip-select line is asserted.
    pub mreq_low: bool,
}

impl Sgb2BusCycle {
    pub(crate) fn uses_external_data(self) -> bool {
        matches!(self.address, 0..=0x7fff | 0xa000..=0xfdff)
    }

    /// Sample a CPU memory cycle from the rising edge of the cartridge
    /// clock. Each of its four master-clock periods has two halves.
    pub fn pins_at(self, half: u8) -> Option<Sgb2BusPins> {
        if half >= 8 {
            return None;
        }
        let selected = half >= 2;
        let external = self.uses_external_data();
        let writing = self.write && external;
        let data_valid = external && if writing { half >= 4 } else { selected };
        Some(Sgb2BusPins {
            address_low_15: (half > 0 && !(0x8000..=0x9fff).contains(&self.address))
                .then_some(self.address & 0x7fff),
            a15: !selected || self.address >= 0x8000,
            data: data_valid.then_some(self.value),
            clk: half < 4,
            rd_low: !writing || half == 0,
            wr_low: writing && (4..7).contains(&half),
            mreq_low: selected && (0xa000..=0xfdff).contains(&self.address),
        })
    }
}
