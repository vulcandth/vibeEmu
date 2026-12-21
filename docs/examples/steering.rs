//! Trace Cloudrise's first steering decision with vibe-emu-core 0.1.0.
//! Run beside Cloudrise.gb and its matching Cloudrise.sym. No save files are opened.
use std::{error::Error, fs};
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    gameboy::{BankMatch, Breakpoint, Button, Buttons, Player, RunStop},
    hardware::CgbRevision,
    watchpoints::Watchpoint,
};

// These three demo symbols all live in bank 00. Use the correct ROM bank
// when adapting a breakpoint for a banked game.
fn address(symbols: &str, name: &str) -> u16 {
    for line in symbols.lines() {
        let mut fields = line.split_whitespace();
        if let (Some(location), Some(label)) = (fields.next(), fields.next())
            && label == name
            && let Some(hex) = location.strip_prefix("00:")
        {
            return u16::from_str_radix(hex, 16).expect("bad symbol address");
        }
    }
    panic!("missing bank 00 symbol {name}");
}

fn run_to(gb: &mut GameBoy, address: u16) -> RunStop {
    let target = Breakpoint {
        address,
        bank: BankMatch::Rom(0),
    };
    let mut left = 60 * 70_224; // Bound the wait even when the LCD is off.
    loop {
        let result = gb.run_until(left, &[target]);
        left = left.saturating_sub(result.dots);
        match result.stop {
            RunStop::Frame if left > 0 => continue,
            stop => return stop,
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let symbols = fs::read_to_string("Cloudrise.sym")?;
    let steer = address(&symbols, "Steer");
    let draw = address(&symbols, "DrawBalloon");
    let x = address(&symbols, "wX");
    let cart = Cartridge::try_from_bytes(fs::read("Cloudrise.gb")?)?;
    let mut gb = GameBoy::with_cartridge(Model::Cgb(CgbRevision::RevE), cart, None)?;

    let stop = run_to(&mut gb, steer);
    assert!(matches!(stop, RunStop::Breakpoint(_)), "{stop:?}");
    let start = gb.save_state()?;
    let before = gb.inspect().peek(x);
    gb.set_watchpoints(vec![Watchpoint {
        id: 1,
        enabled: true,
        range: x..=x,
        on_write: true,
        on_read: false,
        on_execute: false,
        on_jump: false,
        value_match: None,
        message: None,
    }]);

    // No direction pressed. The game should reach DrawBalloon without writing wX.
    let stop = run_to(&mut gb, draw);
    assert!(matches!(stop, RunStop::Breakpoint(_)), "{stop:?}");
    assert_eq!(gb.inspect().peek(x), before);
    println!("Neutral   wX (${x:04X})   {before} -> {before}   no write");

    // Replay the same poll with Right held. Stop on the first write.
    gb.load_state(&start)?;
    gb.set_buttons(Player::One, Buttons::default().with(Button::Right, true));
    let stop = run_to(&mut gb, draw);
    let RunStop::Watchpoint(hit) = stop else {
        panic!("expected a write before DrawBalloon, got {stop:?}");
    };
    let pc = hit.pc.expect("an instruction wrote wX");
    let after = gb.inspect().peek(x);
    println!("Right     wX (${x:04X})   {before} -> {after}   write at 00:{pc:04X}");
    assert_eq!(after, before + 1);
    Ok(())
}
