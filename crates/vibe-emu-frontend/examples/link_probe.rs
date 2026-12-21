//! Loopback-only player for the RGBDS fixture in scripts/check_link_cable.py.
//! Print the byte count and received bytes from the cartridge's WRAM.
use std::{
    env, fs, io, thread,
    time::{Duration, Instant},
};

use vibe_emu_core::{
    Cartridge, GameBoy,
    gameboy::{FrameSource, RunStop},
    hardware::Model,
};
use vibe_emu_frontend::network_link::{Cable, Request, Status};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().collect::<Vec<_>>();
    let [_, mode, port, path] = args.as_slice() else {
        return Err("Usage: link_probe listen|connect PORT test-cartridge.gb".into());
    };
    let port = port.parse::<u16>()?;
    let request = match mode.as_str() {
        "listen" => Request::Listen(([127, 0, 0, 1], port).into()),
        "connect" => Request::Connect {
            host: "127.0.0.1".into(),
            port,
        },
        _ => return Err("Choose listen or connect".into()),
    };

    // Run without a boot image. The fixture advertises CGB for fast serial.
    let rom = fs::read(path)?;
    let color = rom.get(0x143).is_some_and(|flag| flag & 0x80 != 0);
    let mut game = Box::new(GameBoy::new(Model::from_cgb_flag(color)));
    game.load_cart(Cartridge::try_from_bytes(rom)?);
    let mut cable = Cable::default();
    let mut clock = None;
    cable.start(request, false);
    let deadline = Instant::now() + Duration::from_secs(12);
    let frame_time = Duration::from_secs_f64(70224.0 / f64::from(game.model().clock_hz()));
    let mut next_frame = Instant::now();
    while Instant::now() < deadline {
        cable.poll(&mut game, &mut clock);
        match cable.status() {
            Status::Error(message) => return Err(io::Error::other(message.clone()).into()),
            Status::Disconnected => break,
            Status::Connected { peer_paused: false } => {}
            _ => {
                thread::sleep(Duration::from_millis(1));
                next_frame = Instant::now();
                continue;
            }
        }
        thread::sleep(next_frame.saturating_duration_since(Instant::now()));
        next_frame = next_frame.max(Instant::now() - frame_time) + frame_time;
        if clock.as_ref().is_some_and(|link| link.waiting_for_reply()) {
            continue;
        }
        let frame = game.frame(FrameSource::Display).number();
        while game.frame(FrameSource::Display).number() == frame {
            let slice = game.run_until_frame(140448);
            if !matches!(slice.stop, RunStop::Serial | RunStop::Frame) || slice.dots == 0 {
                return Err(format!("Unexpected stop {:?}", slice.stop).into());
            }
            clock
                .as_mut()
                .expect("connected cable")
                .advance(&mut game, slice.dots);
        }
        if game.inspect().peek(0xc000) == 8 {
            // The last reply may be waiting for the peer's next display frame.
            thread::sleep(frame_time * 4);
            break;
        }
    }
    let bytes = std::array::from_fn::<_, 9, _>(|i| game.inspect().peek(0xc000 + i as u16));
    cable.disconnect(&mut game, &mut clock);
    for byte in bytes {
        print!("{byte:02x}");
    }
    println!();
    if bytes[0] != 8 {
        return Err("The cartridge did not receive all eight bytes".into());
    }
    Ok(())
}
