//! Player input shared by desktop, Android and libretro.
//! Keep virtual tilt in the players. Core users can drive the sensor and
//! joypad independently, as on a physical cartridge.

use vibe_emu_core::{
    GameBoy,
    cartridge::MapperKind,
    gameboy::{Buttons, Player},
};

/// Only motion cartridges need host sensor or analog stick samples.
pub fn uses_tilt(gb: &GameBoy) -> bool {
    gb.cartridge()
        .is_some_and(|c| c.mapper_kind() == MapperKind::Mbc7)
}

/// Send a live button edge, including virtual tilt for the first player.
pub fn set_buttons(gb: &mut GameBoy, player: Player, buttons: Buttons) {
    gb.set_buttons(player, buttons);
    if player == Player::One {
        set_tilt(gb, [0.0; 2]);
    }
}

/// Reconcile host input without triggering a joypad interrupt on load.
pub fn restore_buttons(gb: &mut GameBoy, player: Player, buttons: Buttons) {
    gb.restore_buttons(player, buttons);
    if player == Player::One {
        set_tilt(gb, [0.0; 2]);
    }
}

/// Supply a motion sample in g, positive right and down. Any held direction
/// overrides both axes so a controller remains usable on a tilted phone.
pub fn set_tilt(gb: &mut GameBoy, sample: [f32; 2]) {
    if !uses_tilt(gb) {
        return;
    }
    let pad = !gb.inspect().buttons(Player::One).active_low() & 0x0f;
    let [x, y] = if pad == 0 {
        sample
    } else {
        let bit = |i: u32| f32::from((pad >> i) & 1);
        [bit(0) - bit(1), bit(3) - bit(2)]
    };
    gb.set_cartridge_tilt(x, y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{Cartridge, Model, gameboy::Button};

    #[test]
    fn a_d_pad_overrides_motion_without_replacing_live_joypad_input() {
        // Open the sensor port, then repeatedly erase and latch.
        let mut rom = vec![0; 0x8000];
        rom[0x147] = 0x22;
        rom[0x100..0x116].copy_from_slice(&[
            0x3e, 10, 0xea, 0, 0, 0x3e, 0x40, 0xea, 0, 0x40, 0x3e, 0x55, 0xea, 0, 0xa0, 0x3e, 0xaa,
            0xea, 0x10, 0xa0, 0x18, 0xf4,
        ]);
        let mut gb =
            GameBoy::with_cartridge(Model::default(), Cartridge::from_bytes(rom), None).unwrap();
        let latch = |gb: &mut GameBoy| {
            for _ in 0..5 {
                gb.step();
            }
            let read = |a| u16::from_le_bytes([gb.inspect().peek(a), gb.inspect().peek(a + 16)]);
            [read(0xa020), read(0xa040)]
        };
        for _ in 0..4 {
            gb.step();
        }
        let keys = Buttons::default()
            .with(Button::Right, true)
            .with(Button::Up, true);
        set_buttons(&mut gb, Player::One, keys);
        set_tilt(&mut gb, [-0.5, 0.25]);
        set_buttons(&mut gb, Player::Two, Buttons::default());
        assert_eq!(gb.inspect().buttons(Player::One), keys);
        assert_eq!(latch(&mut gb), [0x8160, 0x8240]);
        restore_buttons(&mut gb, Player::One, Buttons::default());
        assert_eq!(latch(&mut gb), [0x81d0; 2]);
        set_tilt(&mut gb, [-0.5, 0.25]);
        assert_eq!(latch(&mut gb), [0x8208, 0x81b4]);
    }
}
