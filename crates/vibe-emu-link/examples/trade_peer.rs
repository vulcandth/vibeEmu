//! Controllable desktop peer for reproducing a real cartridge's cable session.
//! --rom ROM --state STATE --output DIR [--port PORT] [--connect HOST]
//! Write `ID resume`, `ID pause`, `ID input HEX FRAMES`, or `ID quit` to
//! DIR/command.txt. DIR/status.json and frame.bmp expose the running machine.
//! `ID memory HEX LENGTH` writes a bounded read-only memory.json observation.
//! The input state/ROM are read-only; this tool never writes battery files.
use std::{
    env, fs,
    io::Write,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, save_state};
use vibe_emu_link::{LinkCommand, driver::Driver};

fn bitmap(path: &Path, pixels: &[u32], width: usize, height: usize) {
    let mut bytes = vec![0u8; 54 + width * height * 3];
    bytes[..2].copy_from_slice(b"BM");
    let size = bytes.len() as u32;
    bytes[2..6].copy_from_slice(&size.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    bytes[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    for (p, dst) in pixels.iter().zip(bytes[54..].as_chunks_mut::<3>().0) {
        dst.copy_from_slice(&[*p as u8, (p >> 8) as u8, (p >> 16) as u8]);
    }
    fs::write(path.with_extension("tmp"), bytes).unwrap();
    fs::rename(path.with_extension("tmp"), path).unwrap();
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let value = |flag| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let root = Path::new(value("--output").expect("--output DIR"));
    fs::create_dir_all(root).unwrap();
    let bytes = fs::read(value("--state").expect("--state STATE")).unwrap();
    let model = save_state::metadata(&bytes).unwrap().model;
    let mut gb = Box::new(GameBoy::new(model));
    gb.load_cart(Cartridge::from_bytes(
        fs::read(value("--rom").expect("--rom ROM")).unwrap(),
    ));
    gb.load_state(&bytes).unwrap();
    let audio = gb.mmu.apu.enable_output(48_000);
    let mut link = Driver::new();
    link.command(LinkCommand::NotifyPause);
    let port = value("--port").map_or(15023, |s| s.parse().unwrap());
    link.command(if let Some(host) = value("--connect") {
        LinkCommand::Connect {
            host: host.clone(),
            port,
        }
    } else {
        LinkCommand::Listen { port }
    });
    let mut trace = fs::File::create(root.join("serial.jsonl")).unwrap();
    gb.mmu.serial.take_output();
    gb.mmu.serial.take_sb_output();
    let mut paused = true;
    let mut command = 0u64;
    let mut input = (0xff, 0u64);
    let mut frame = 0u64;
    let mut target = gb.cpu.cycles;
    let mut frame_in_progress = false;
    let mut deadline = Instant::now();
    let start = Instant::now();
    let mut reported = start - Duration::from_secs(1);
    let mut core = Duration::ZERO;
    let mut active_dots = 0u64;
    let mut calls = 0u64;
    let mut completed = gb.mmu.ppu.display_framebuffer().to_vec();
    loop {
        if let Ok(text) = fs::read_to_string(root.join("command.txt")) {
            let words: Vec<_> = text.split_whitespace().collect();
            if let Some(id) = words.first().and_then(|s| s.parse::<u64>().ok())
                && id > command
                && words.len() >= 2
            {
                command = id;
                match words[1] {
                    "quit" => break,
                    "pause" => {
                        paused = true;
                        link.command(LinkCommand::NotifyPause);
                    }
                    "resume" => {
                        paused = false;
                        deadline = Instant::now();
                        link.command(LinkCommand::NotifyResume);
                    }
                    "input" if words.len() == 4 => {
                        input = (
                            u8::from_str_radix(words[2], 16).unwrap(),
                            words[3].parse::<u64>().unwrap().min(600),
                        );
                    }
                    "memory" if words.len() == 4 => {
                        let address = u16::from_str_radix(words[2], 16).unwrap();
                        let length = words[3].parse::<u32>().unwrap();
                        assert!((1..=256).contains(&length));
                        assert!(u32::from(address) + length <= 65536);
                        let data: Vec<_> = (u32::from(address)..u32::from(address) + length)
                            .map(|a| gb.mmu.peek_byte(a as u16))
                            .collect();
                        fs::write(root.join("memory.json"), format!(
                            "{{\"address\":{address},\"data\":{data:?},\"pc\":{},\"sp\":{},\"cycles\":{},\"wram_bank\":{}}}",
                            gb.cpu.pc, gb.cpu.sp, gb.cpu.cycles, gb.mmu.wram_bank,
                        )).unwrap();
                    }
                    _ => panic!("invalid command"),
                }
            }
        }
        link.poll(&mut gb);
        if !paused {
            if !frame_in_progress {
                let buttons = if input.1 > 0 {
                    input.1 -= 1;
                    input.0
                } else {
                    0xff
                };
                gb.mmu.input.update_state(buttons, &mut gb.mmu.if_reg);
                target += 70224;
                frame_in_progress = true;
            }
            let begin = Instant::now();
            while gb.cpu.cycles < target {
                let before = gb.cpu.cycles;
                let active = gb.mmu.serial.transfer_active();
                if !link.run_for_dots(&mut gb, (target - before).min(65535) as u16) {
                    break;
                }
                calls += 1;
                if active {
                    active_dots += gb.cpu.cycles - before;
                }
                if gb.mmu.ppu.frame_ready() {
                    completed.copy_from_slice(gb.mmu.ppu.display_framebuffer());
                }
                gb.mmu.ppu.clear_frame_flag();
            }
            while audio.pop_stereo().is_some() {}
            core += begin.elapsed();
            let finished = gb.cpu.cycles >= target;
            if finished {
                frame += 1;
                frame_in_progress = false;
            }
            let sent = gb.mmu.serial.take_output();
            let writes = gb.mmu.serial.take_sb_output();
            if !sent.is_empty() || !writes.is_empty() {
                writeln!(trace, "{{\"seconds\":{},\"frame\":{frame},\"sent\":{sent:?},\"sb_writes\":{writes:?}}}",start.elapsed().as_secs_f64()).unwrap();
            }
            if finished {
                deadline += Duration::from_secs_f64(70224.0 / f64::from(model.clock_hz()));
                if let Some(delay) = deadline.checked_duration_since(Instant::now()) {
                    thread::sleep(delay);
                } else if deadline.elapsed() > Duration::from_millis(100) {
                    deadline = Instant::now();
                }
            } else {
                thread::sleep(Duration::from_millis(1));
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
        if reported.elapsed() >= Duration::from_millis(250) {
            let bank = gb.mmu.cart.as_ref().unwrap().current_rom_bank();
            let status = format!(
                "{{\"frame\":{frame},\"cycles\":{},\"pc\":{},\"bank\":{bank},\"command_ack\":{command},\"paused\":{paused},\"connected\":{},\"remote_paused\":{},\"status\":{:?},\"core_seconds\":{},\"active_dots\":{active_dots},\"runner_calls\":{calls},\"sc\":{},\"sb\":{}}}",
                gb.cpu.cycles,
                gb.cpu.pc,
                link.connected(),
                link.remote_paused(),
                link.status,
                core.as_secs_f64(),
                gb.mmu.serial.read(0xff02),
                gb.mmu.serial.read(0xff01)
            );
            fs::write(root.join("status.tmp"), status).unwrap();
            fs::rename(root.join("status.tmp"), root.join("status.json")).unwrap();
            let (w, h) = gb.mmu.ppu.display_dimensions();
            bitmap(&root.join("frame.bmp"), &completed, w, h);
            reported = Instant::now();
        }
    }
}
