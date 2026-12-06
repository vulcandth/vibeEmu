// Run to a banked routine, find a WRAM write, and repeat from a checkpoint.
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    gameboy::{BankMatch, Breakpoint, FrameSource, RunStop},
    watchpoints::{Watchpoint, WatchpointTrigger},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0, 0x40]); // JP $4000.
    rom[0x4000..0x4005].copy_from_slice(&[0x3e, 42, 0xea, 0, 0xc0]); // LD A,42; LD [$C000],A.
    let mut gb = GameBoy::with_cartridge(Model::default(), Cartridge::try_from_bytes(rom)?, None)?;
    let routine = Breakpoint {
        address: 0x4000,
        bank: BankMatch::Rom(1),
    };
    let until = |gb: &mut GameBoy, breaks: &[Breakpoint]| {
        let mut remaining = 1024;
        loop {
            let result = gb.run_until(remaining, breaks);
            remaining = remaining.saturating_sub(result.dots);
            if result.stop != RunStop::Frame || remaining == 0 {
                return result.stop;
            }
        }
    };
    assert_eq!(until(&mut gb, &[routine]), RunStop::Breakpoint(routine));
    let checkpoint = gb.save_state()?;
    gb.set_watchpoints(vec![Watchpoint {
        id: 1,
        enabled: true,
        range: 0xc000..=0xc000,
        on_read: false,
        on_write: true,
        on_execute: false,
        on_jump: false,
        value_match: Some(42),
        message: None,
    }]);
    for _ in 0..2 {
        let RunStop::Watchpoint(hit) = until(&mut gb, &[]) else {
            panic!("expected WRAM write")
        };
        assert_eq!(
            (hit.trigger, hit.pc),
            (WatchpointTrigger::Write, Some(0x4002))
        );
        assert_eq!(gb.inspect().peek(0xc000), 42);
        assert_eq!(gb.frame(FrameSource::Lcd).rows().len(), 144);
        gb.load_state(&checkpoint)?;
    }
    Ok(())
}
