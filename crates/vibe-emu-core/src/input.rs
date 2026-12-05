/// Joypad input register (P1/JOYP) and button-state tracking.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Input {
    p1: u8,
    #[serde(skip)]
    pub(crate) selected_player: usize,
    state: u8,
    #[serde(with = "crate::save_state::arrays")]
    extra_players: [u8; 3],
}

impl Input {
    pub(crate) fn buttons(&self, player: crate::gameboy::Player) -> crate::gameboy::Buttons {
        let i = player as usize;
        crate::gameboy::Buttons::from_active_low(if i == 0 {
            self.state
        } else {
            self.extra_players[i - 1]
        })
    }

    /// Create a new `Input` in the power-on state.
    pub fn new() -> Self {
        Self {
            p1: 0xCF,
            selected_player: 0,
            state: 0xFF,
            extra_players: [0xff; 3],
        }
    }

    /// Read the current P1 register value based on the selected button row.
    pub fn read(&self) -> u8 {
        if self.p1 & 0x30 == 0x30 {
            // An SGB multiplayer adapter drives the controller ID between polls.
            (self.p1 & 0xf0) | (15 - self.selected_player as u8)
        } else {
            self.read_player(self.selected_player)
        }
    }

    /// Read a zero-based SGB controller, combining selected button groups.
    pub fn read_player(&self, player: usize) -> u8 {
        let state = if player == 0 {
            self.state
        } else {
            self.extra_players.get(player - 1).copied().unwrap_or(0xff)
        };
        let mut low = 15;
        if self.p1 & 0x10 == 0 {
            low &= state & 15;
        }
        if self.p1 & 0x20 == 0 {
            low &= state >> 4;
        }
        (self.p1 & 0xf0) | low
    }

    /// Set a zero-based SGB controller's active-low button state.
    pub fn set_player_state(&mut self, player: usize, state: u8) {
        if player == 0 {
            self.state = state;
        } else if let Some(slot) = self.extra_players.get_mut(player - 1) {
            *slot = state;
        }
    }

    /// Update an SGB controller and request an interrupt when a P1 input goes low.
    /// Invalid player indices are ignored, just as in `set_player_state`.
    pub fn update_player_state(&mut self, player: usize, state: u8, if_reg: &mut u8) {
        let before = self.read();
        self.set_player_state(player, state);
        self.request_falling_edges(before, if_reg);
    }

    pub(crate) fn request_falling_edges(&self, before: u8, if_reg: &mut u8) {
        if before & !self.read() & 0x0f != 0 {
            *if_reg |= 0x10;
        }
    }

    /// Write to the P1 register (selects button row).
    pub fn write(&mut self, val: u8) {
        self.p1 = (self.p1 & 0xCF) | (val & 0x30);
    }

    /// Unconditionally overwrite the raw button state byte.
    pub fn set_state(&mut self, state: u8) {
        self.state = state;
    }

    /// Update the input state and set the joypad interrupt flag when a selected input line falls.
    ///
    /// The `state` byte uses Game Boy active-low encoding: bit = 0 means
    /// pressed. Bits 0–3 are the D-pad (right/left/up/down) and bits 4–7 are
    /// the buttons (A/B/Select/Start).
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::input::Input;
    ///
    /// let mut input = Input::new();
    /// let mut if_reg = 0u8;
    ///
    /// // Press the A button (bit 4 active-low = 0).
    /// input.update_state(0b1110_1111, &mut if_reg);
    /// assert_eq!(if_reg & 0x10, 0x10); // joypad interrupt requested
    /// ```
    pub fn update_state(&mut self, state: u8, if_reg: &mut u8) {
        self.update_player_state(0, state, if_reg);
    }
}

impl Default for Input {
    fn default() -> Self {
        Self::new()
    }
}
