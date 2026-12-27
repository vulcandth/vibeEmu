//! Repeatable Polished Crystal 3.2.3 and 3.3.0 indoor movement workloads.
//! See the [benchmark guide](https://github.com/vulcandth/vibeEmu/blob/main/docs/PERFORMANCE_WORKFLOW.md)
//! for setup, inputs and measurement limits.
use std::{env, error::Error, fs, time::Instant};
use vibe_emu_core::gameboy::{Buttons, Player};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().collect();
    if args.len() < 2 || args.len() > 5 {
        let program = args.first().map_or("profile_polished_room", String::as_str);
        return Err(
            format!("usage: {program} ROM [frames=1800] [warmup=300] [audio|silent]").into(),
        );
    }
    let frames: u64 = args.get(2).map_or(Ok(1800), |s| s.parse())?;
    let warmup: u64 = args.get(3).map_or(Ok(300), |s| s.parse())?;
    if frames == 0 {
        return Err("frames must be positive".into());
    }
    let audio = match args.get(4).map(String::as_str).unwrap_or("audio") {
        "audio" => true,
        "silent" => false,
        _ => return Err("output must be audio or silent".into()),
    };
    // The longer introduction in 3.3.0 needs another 300 frames of input.
    // Keep the existing 3.2.3 sequence independent of the warmup duration.
    let menu_frame = match env::var("VIBE_PERF_ROOM_VERSION").as_deref() {
        Ok("3.2.3") | Err(env::VarError::NotPresent) => 6000,
        Ok("3.3.0") => 6300,
        _ => return Err("VIBE_PERF_ROOM_VERSION must be 3.2.3 or 3.3.0".into()),
    };
    let movement = menu_frame + 120;
    let rom = fs::read(&args[1])?;
    let model = if rom.get(0x143).is_some_and(|flag| flag & 0x80 != 0) {
        Model::Cgb(Default::default())
    } else {
        Model::Dmg(Default::default())
    };
    let mut gb = GameBoy::new(model);
    // Loading bytes avoids save files and wall-clock RTC synchronization.
    gb.load_cart(Cartridge::from_bytes(rom));
    let consumer = audio.then(|| gb.enable_audio(48_000));
    let mut video_hash = 0xcbf29ce484222325u64;
    let mut audio_hash = video_hash;
    let mut samples = 0u64;
    let mut elapsed = std::time::Duration::ZERO;
    let mut dots = 0;
    for frame in 0..warmup + frames {
        // Active-low input. Allow 480 frames of movement before timing.
        let buttons = if frame < 3000 {
            if frame % 120 < 2 { 0x7f } else { 0xff }
        } else if frame < menu_frame {
            if frame % 600 < 2 {
                0x7f
            } else if frame % 30 < 2 {
                0xef
            } else {
                0xff
            }
        } else if frame < movement {
            if frame < menu_frame + 6 { 0x7f } else { 0xff }
        } else {
            [0xfe, 0xf7, 0xfd, 0xfb][((frame - movement) / 90 % 4) as usize]
        };
        gb.set_buttons(Player::One, Buttons::from_active_low(buttons));
        let start_dots = gb.elapsed_dots();
        let start = Instant::now();
        // Fixed dot budgets also work with the LCD disabled. Carry instruction
        // overshoot forward so every run executes the same amount of hardware time.
        let target = (frame + 1) * 70_224;
        while gb.elapsed_dots() < target {
            gb.run_unlinked((target - gb.elapsed_dots()).min(4096));
        }
        if frame % 1200 == 1199
            && let Ok(directory) = env::var("VIBE_PERF_SCREENSHOTS")
        {
            let mut ppm = b"P6\n160 144\n255\n".to_vec();
            for &pixel in gb.inspect().lcd_pixels() {
                ppm.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8]);
            }
            fs::write(format!("{directory}/frame-{}.ppm", frame + 1), ppm)?;
        }
        if frame >= warmup {
            elapsed += start.elapsed();
            dots += gb.elapsed_dots() - start_dots;
            for &pixel in gb.inspect().lcd_pixels() {
                video_hash = (video_hash ^ u64::from(pixel)).wrapping_mul(0x100000001b3);
            }
        }
        if let Some(consumer) = &consumer {
            while let Some((left, right)) = consumer.pop_stereo() {
                if frame >= warmup {
                    let packed = u32::from(left as u16) | (u32::from(right as u16) << 16);
                    audio_hash = (audio_hash ^ u64::from(packed)).wrapping_mul(0x100000001b3);
                    samples += 1;
                }
            }
        }
    }
    let seconds = elapsed.as_secs_f64();
    println!(
        "model={model:?} frames={frames} warmup={warmup} audio={audio} seconds={seconds:.6} fps={:.2} realtime={:.2}x dots={dots} video={video_hash:016x} audio_hash={audio_hash:016x} samples={samples} pc={:04x}",
        frames as f64 / seconds,
        dots as f64 / 4_194_304.0 / seconds,
        gb.inspect().cpu().pc,
    );
    Ok(())
}
