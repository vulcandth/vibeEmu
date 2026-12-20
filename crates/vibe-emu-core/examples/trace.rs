// Inspect a scroll write and the next completed LCD line.
use std::sync::mpsc;
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    debug::{TraceEvent, WriteOrigin},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rom = vec![0; 32 * 1024];
    // LD A,3 / LDH [SCX],A / JR to itself
    rom[0x100..0x106].copy_from_slice(&[0x3e, 3, 0xe0, 0x43, 0x18, 0xfe]);
    let mut gb = GameBoy::with_cartridge(Model::default(), Cartridge::try_from_bytes(rom)?, None)?;

    // The callback runs on the emulation thread. Filter before saving a record.
    let (tx, rx) = mpsc::sync_channel(1);
    gb.set_trace_observer(Some(Box::new(move |event| {
        if let TraceEvent::Write(write) = event
            && write.address == 0xff43
        {
            // Keep just the first matching write without waiting for a reader.
            let _ = tx.try_send(write);
        }
    })));
    gb.step();
    gb.step();
    gb.set_trace_observer(None);

    let write = rx.try_recv()?;
    assert_eq!(write.origin, WriteOrigin::Cpu { pc: Some(0x102) });
    assert_eq!((write.previous, write.value), (0, 3));
    assert_eq!(gb.inspect().peek(0xff43), 3);
    if let Some((line, dot)) = write.lcd_position {
        println!("SCX changed on line {line}, dot {dot}");
    }

    // Poll at instruction boundaries. The post-boot LCD can start in VBlank.
    let timing = (0..512)
        .find_map(|_| {
            gb.step();
            gb.inspect().line_timing()
        })
        .expect("a visible HBlank");
    let (line, dot) = gb.inspect().lcd_position().unwrap();
    assert_eq!(timing.line, line);
    assert!(dot >= timing.hblank);
    let source = if timing.reconstructed {
        "reconstructed"
    } else {
        "FIFO"
    };
    println!(
        "Line {line} starts output at dot {} ({source})",
        timing.pixels[0]
    );
    Ok(())
}
