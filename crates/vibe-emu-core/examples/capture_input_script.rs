//! Capture selected frames from the exact active-low input files used on 3DS.
use std::{env, error::Error, fs, io::BufWriter, path::Path};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().collect();
    if args.len() < 5 {
        return Err("usage: capture_input_script ROM INPUT_BYTES OUTPUT_DIR FRAME...".into());
    }
    let rom = fs::read(&args[1])?;
    let input = fs::read(&args[2])?;
    let frames: Vec<usize> = args[4..]
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    if frames.iter().any(|&f| f == 0 || f > input.len()) {
        return Err("capture frames must be in 1..=input length".into());
    }
    fs::create_dir_all(&args[3])?;
    let model = if rom.get(0x143).is_some_and(|f| f & 0x80 != 0) {
        Model::Cgb(Default::default())
    } else {
        Model::Dmg(Default::default())
    };
    let mut gb = GameBoy::new(model);
    // Never load battery files or synchronize RTC to the host wall clock.
    gb.mmu.load_cart(Cartridge::from_bytes(rom));
    let audio = gb.mmu.apu.enable_output(48_000);
    for (index, buttons) in input.into_iter().enumerate() {
        gb.mmu.input.update_state(buttons, &mut gb.mmu.if_reg);
        let frame = index + 1;
        let target = frame as u64 * 70_224;
        let started = std::time::Instant::now();
        while gb.cpu.cycles < target {
            gb.cpu.run_for_dots(
                &mut gb.mmu,
                (target - gb.cpu.cycles).min(u64::from(u16::MAX)) as u16,
            );
            // Consume the runner's frame notification before the next batch.
            gb.mmu.ppu.clear_frame_flag();
        }
        let core_ms = started.elapsed().as_secs_f64() * 1000.0;
        while audio.pop_stereo().is_some() {}
        if frames.contains(&frame) {
            println!(
                "frame={frame} core_ms={core_ms:.3} pc={:04x} lcdc={:02x} double_speed={} halted={} stopped={}",
                gb.cpu.pc,
                gb.mmu.ppu.read_reg(0xff40),
                gb.cpu.double_speed,
                gb.cpu.halted,
                gb.cpu.stopped
            );
            let path = Path::new(&args[3]).join(format!("frame-{frame}.png"));
            let mut encoder = png::Encoder::new(BufWriter::new(fs::File::create(path)?), 160, 144);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let pixels: Vec<u8> = gb
                .mmu
                .ppu
                .framebuffer()
                .iter()
                .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8])
                .collect();
            encoder.write_header()?.write_image_data(&pixels)?;
        }
    }
    Ok(())
}
