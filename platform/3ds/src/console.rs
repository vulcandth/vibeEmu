use crate::benchmark::Session;
use ctru::{
    prelude::*,
    services::{
        gfx::{Screen, Swap},
        soc::Soc,
    },
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

static ROM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/benchmark.gbc"));

struct VideoOutput {
    initialized: [usize; 2],
}
impl VideoOutput {
    fn draw(&mut self, gfx: &Gfx, pixels: &[u32]) {
        use vibe_emu_3ds::video::{TOP_BYTES, UPDATE_BYTES, UPDATE_OFFSET, blit_bgr8};
        let mut screen = gfx.top_screen.borrow_mut();
        let buffer = screen.raw_framebuffer();
        assert_eq!(buffer.width * buffer.height * 3, TOP_BYTES);
        // The screen borrow owns this writable back buffer until swap. The SDK
        // provides exactly TOP_BYTES of BGR8 memory in the default 2D mode.
        let bytes = unsafe { std::slice::from_raw_parts_mut(buffer.ptr, TOP_BYTES) };
        let first_use = !self.initialized.contains(&(buffer.ptr as usize));
        if first_use {
            bytes.fill(0);
            let slot = self
                .initialized
                .iter_mut()
                .find(|p| **p == 0)
                .expect("unexpected third framebuffer");
            *slot = buffer.ptr as usize;
        }
        blit_bgr8(pixels, bytes);
        // Only the game's columns change after each buffer's first use. The
        // console service already flushes its own bottom-screen text updates.
        let (offset, length) = if first_use {
            (0, TOP_BYTES)
        } else {
            (UPDATE_OFFSET, UPDATE_BYTES)
        };
        unsafe {
            let _ = ctru_sys::GSPGPU_FlushDataCache(buffer.ptr.add(offset).cast(), length as u32);
        }
        screen.swap_buffers();
    }
}

pub(crate) fn bottom_text(message: &str) {
    use std::{fmt::Write as _, io::Write as _};
    let lines: Vec<_> = message.lines().collect();
    let mut text = String::new();
    for row in 0..30 {
        // No newline-triggered full-screen flushes, and no second RefCell borrow.
        let line: String = lines
            .get(row)
            .unwrap_or(&"")
            .chars()
            .filter(|c| !c.is_control())
            .take(39)
            .collect();
        write!(text, "\x1b[{};1H{line:<39}", row + 1).unwrap();
    }
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(text.as_bytes()).unwrap();
    stdout.flush().unwrap();
    let (mut width, mut height) = (0u16, 0u16);
    unsafe {
        let pointer = ctru_sys::gfxGetFramebuffer(
            ctru_sys::GFX_BOTTOM,
            ctru_sys::GFX_LEFT,
            &mut width,
            &mut height,
        );
        let _ = ctru_sys::GSPGPU_FlushDataCache(
            pointer.cast(),
            u32::from(width) * u32::from(height) * 2,
        );
    }
}

pub(crate) fn bottom_graphics(gfx: &Gfx, canvas: &vibe_emu_3ds::menu::Canvas) {
    // Console owns the Rust bottom-screen borrow for panic fallback. Use its
    // existing RGB565 surface without borrowing it a second time or touching top GSP.
    gfx.wait_for_vblank();
    unsafe {
        let (mut width, mut height) = (0u16, 0u16);
        let ptr = ctru_sys::gfxGetFramebuffer(
            ctru_sys::GFX_BOTTOM,
            ctru_sys::GFX_LEFT,
            &mut width,
            &mut height,
        );
        assert_eq!(usize::from(width) * usize::from(height), 320 * 240);
        canvas.rgb565(std::slice::from_raw_parts_mut(ptr.cast::<u16>(), 320 * 240));
        let _ = ctru_sys::GSPGPU_FlushDataCache(ptr.cast(), 320 * 240 * 2);
    }
}

// Maxima include setup frames, where a rare platform stall can empty audio.
fn record_phase(maxima: &mut [(f64, u64); 5], phase: usize, start: Instant, frame: u64) {
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    if ms > maxima[phase].0 {
        maxima[phase] = (ms, frame);
    }
}

fn load_managed()
-> Result<Option<(vibe_emu_3ds::device::Ticket, vibe_emu_3ds::protocol::Bundle)>, String> {
    use std::{fs, path::Path};
    use vibe_emu_3ds::{
        device,
        protocol::{Bundle, DEVICE_ROOT},
    };
    if !std::env::args().any(|a| a == "--managed") {
        return Ok(None);
    }
    let ticket: device::Ticket = serde_json::from_slice(
        &fs::read(Path::new(DEVICE_ROOT).join("run.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if ticket.release.build != env!("VIBE3DS_BUILD") {
        return Err("payload build identity mismatch".into());
    }
    let own_path = std::env::args().next().ok_or("missing executable path")?;
    ticket
        .release
        .executable
        .verify(&fs::read(own_path).map_err(|e| e.to_string())?)?;
    let bundle = Bundle::load(Path::new(DEVICE_ROOT), ticket.release.clone())?;
    let response = vibe_emu_3ds::network::post_json(
        env!("VIBE3DS_SERVER").parse().unwrap(),
        env!("VIBE3DS_TOKEN"),
        "startup",
        &json!({"deployment_id":ticket.deployment_id,"release":ticket.release,"launch_mode":"3dsx"}),
    )?;
    if response["accepted"] != true {
        return Err("host did not accept startup identity".into());
    }
    device::confirm(&ticket)?;
    Ok(Some((ticket, bundle)))
}

pub fn run() {
    use vibe_emu_3ds::{playback::Audio, protocol::Presentation, telemetry::Worker};
    let gfx = Gfx::new().expect("graphics");
    let mut hid = Hid::new().expect("input");
    let apt = Apt::new().expect("application service");
    let _console = Console::new(gfx.bottom_screen.borrow_mut());
    ctru::set_panic_hook(true);
    bottom_text("");
    let mut new_model = false;
    unsafe {
        let _ = ctru_sys::APT_CheckNew3DS(&mut new_model);
        ctru_sys::osSetSpeedupEnable(true);
    }
    let (soc, mut network) = match Soc::new() {
        Ok(soc) => (Some(soc), "waiting".to_string()),
        Err(error) => (None, format!("SOC init: {error}")),
    };
    let ip = soc
        .as_ref()
        .map(|s| s.host_address().to_string())
        .unwrap_or_default();
    let managed = match load_managed() {
        Ok(value) => value,
        Err(error) => {
            println!("Managed startup failed: {error}");
            if vibe_emu_3ds::device::return_to_launcher().is_ok() {
                return;
            }
            panic!("{error}");
        }
    };
    if managed.as_ref().is_none_or(|(_, b)| {
        matches!(
            b.config.workload.as_str(),
            "play" | "frontend_test" | "frontend_scaled"
        )
    }) {
        crate::frontend_ctru::run(
            &gfx,
            &mut hid,
            &apt,
            managed.as_ref(),
            ROM,
            new_model,
            soc.as_ref().map(|_| ip.as_str()),
        );
        return;
    }
    let rom = managed.as_ref().map_or(ROM, |(_, b)| b.rom.as_slice());
    let rom_sha256: String = Sha256::digest(rom)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let presentation = managed
        .as_ref()
        .map_or(Presentation::Native, |(_, b)| b.config.presentation);
    let paced = matches!(presentation, Presentation::Vblank);
    let mut session = if let Some((_, b)) = &managed {
        Session::new(rom, &b.config.workload, b.config.frames, b.config.warmup)
    } else {
        Session::new(rom, "intro", 600, 300)
    };
    let mut playback_error = None;
    let mut audio = if paced {
        match Audio::new() {
            Ok(a) => Some(a),
            Err(e) => {
                playback_error = Some(e);
                None
            }
        }
    } else {
        None
    };
    // Declared after SOC, so its Drop joins the worker before SOC is shut down.
    let mut worker = if paced {
        match Worker::new(
            env!("VIBE3DS_SERVER").parse().unwrap(),
            env!("VIBE3DS_TOKEN").into(),
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                playback_error = Some(format!("telemetry thread: {e}"));
                None
            }
        }
    } else {
        None
    };
    let mut pcm = Vec::with_capacity(2048);
    let mut video = VideoOutput {
        initialized: [0; 2],
    };
    let mut presenter = if paced {
        match vibe_emu_3ds::presentation::Presenter::new(session.warmup) {
            Ok(p) => Some(p),
            Err(e) => {
                playback_error = Some(e);
                None
            }
        }
    } else {
        None
    };
    let boot_id = unsafe { ctru_sys::svcGetSystemTick() };
    let mut run_number = 1u64;
    let mut run_id = format!("{boot_id}-{run_number}");
    let mut report = session.report();
    let mut updated = Instant::now() - Duration::from_secs(3);
    let mut bottom_state = String::new();
    let mut bottom_draws = 0u64;
    let mut pause_start = None;

    let mut speedup = true;
    let mut paused = playback_error.is_some();
    let mut command_ack = 0;
    let mut final_sent = false;
    let mut report_frozen = false;
    let mut audio_drained = false;
    let mut screenshot_sent = false;
    let mut queued_complete = false;
    let mut network_last_ms = 0.0_f64;
    let mut network_max_ms = 0.0_f64;
    let mut network_total_ms = 0.0_f64;
    let mut network_calls = 0u64;
    let mut presentation_ms = 0.0_f64;
    let mut presentation_frames = 0u64;
    let mut pending_response = None;
    let mut phase_maxima = [(0.0, 0); 5];
    let mut services_ms = 0.0;
    let mut audio_write_ms = 0.0;
    let mut telemetry_main_ms = 0.0;
    loop {
        let services_start = Instant::now();
        if !apt.main_loop() {
            break;
        }
        let mut measured_step = false;
        let mut restart = None;
        if let Some(reply) = worker.as_mut().and_then(Worker::poll) {
            network_last_ms = reply.elapsed.as_secs_f64() * 1000.0;
            network_max_ms = network_max_ms.max(network_last_ms);
            network_total_ms += network_last_ms;
            network_calls += 1;
            match reply.result {
                Ok(response) => {
                    network = "connected (worker)".into();
                    screenshot_sent |= queued_complete;
                    pending_response = Some(response);
                }
                Err(error) => network = error,
            }
        }
        if let Some(response) = pending_response.take() {
            if playback_error.is_some() && managed.is_some() {
                vibe_emu_3ds::device::return_to_launcher().expect("return after playback error");
                return;
            }
            if let Some(command) = response.get("command") {
                let id = command["id"].as_u64().unwrap_or(0);
                if id > command_ack {
                    command_ack = id;
                    match command["action"].as_str().unwrap_or("") {
                        "return_launcher" if managed.is_some() => {
                            vibe_emu_3ds::device::return_to_launcher().expect("return to launcher");
                            return;
                        }
                        "intro" if managed.is_none() => restart = Some("intro".to_string()),
                        "room" if managed.is_none() => restart = Some("room".to_string()),
                        "pause" => paused = true,
                        "resume" => paused = false,
                        "speed_on" | "speed_off" if managed.is_none() => {
                            speedup = command["action"] == "speed_on";
                            unsafe { ctru_sys::osSetSpeedupEnable(speedup) };
                            restart = Some(session.workload.clone());
                        }
                        _ => {}
                    }
                }
            }
        }
        hid.scan_input();
        let keys = hid.keys_down();
        if keys.contains(KeyPad::START) {
            if managed.is_some() {
                vibe_emu_3ds::device::return_to_launcher().expect("return to launcher");
            }
            break;
        }
        if managed.is_none() && keys.contains(KeyPad::A) {
            restart = Some("intro".into());
        }
        if managed.is_none() && keys.contains(KeyPad::B) {
            restart = Some("room".into());
        }
        if keys.contains(KeyPad::X) {
            paused = !paused;
        }
        if paused && pause_start.is_none() {
            pause_start = Some(Instant::now());
            if let Some(a) = &audio {
                a.pause(true);
            }
            if let Some(p) = &presenter {
                p.pause(true);
            }
        } else if !paused && pause_start.take().is_some() {
            if let Some(a) = &audio {
                a.pause(false);
            }
            if let Some(p) = &presenter {
                p.pause(false);
            }
        }
        if !paused && !session.complete() && playback_error.is_none() {
            let measured = session.frame >= session.warmup;
            measured_step = measured;
            if measured {
                services_ms += services_start.elapsed().as_secs_f64() * 1000.0;
            }
            let buttons = managed.as_ref().map_or_else(
                || {
                    if session.workload == "room" {
                        crate::benchmark::room_buttons(session.frame)
                    } else {
                        0xff
                    }
                },
                |(_, b)| b.input[session.frame as usize],
            );
            record_phase(&mut phase_maxima, 0, services_start, session.frame);
            let step_start = Instant::now();
            session.step_with_audio(buttons, audio.as_ref().map(|_| &mut pcm));
            record_phase(&mut phase_maxima, 1, step_start, session.frame);
            let audio_start = Instant::now();
            if let Some(a) = &mut audio
                && let Err(e) = a.write(&pcm, measured)
            {
                playback_error = Some(e);
                paused = true;
            }
            record_phase(&mut phase_maxima, 2, audio_start, session.frame);
            let present_start = Instant::now();
            if measured {
                audio_write_ms += audio_start.elapsed().as_secs_f64() * 1000.0;
            }
            if let Some(p) = &mut presenter {
                if let Err(e) = p.push(session.frame, session.display_pixels()) {
                    playback_error = Some(e);
                    paused = true;
                }
                if session.complete() {
                    if let Some(a) = &audio {
                        a.begin_finish();
                    }
                    if let Err(e) = p.finish(session.frame) {
                        playback_error = Some(e);
                    }
                }
                presentation_ms = p.draw_ms;
                presentation_frames = p.measured;
            } else {
                let draw_start = Instant::now();
                if !matches!(presentation, Presentation::Off) {
                    video.draw(&gfx, session.display_pixels());
                }
                if measured {
                    presentation_ms += draw_start.elapsed().as_secs_f64() * 1000.0;
                    presentation_frames += 1;
                }
            }
            if !session.complete() {
                record_phase(&mut phase_maxima, 3, present_start, session.frame);
            }
        }

        if session.complete() && !report_frozen {
            report = session.report();
            report_frozen = true;
        }
        if session.complete() && !audio_drained {
            if let Some(a) = &audio
                && let Err(e) = a.finish()
            {
                playback_error = Some(e);
            }
            audio_drained = true;
        }
        let telemetry_start = Instant::now();
        let due = updated.elapsed()
            >= Duration::from_millis(
                managed
                    .as_ref()
                    .map_or(1000, |(_, b)| b.config.telemetry_ms),
            )
            || (session.complete() && !final_sent);
        if due && !worker.as_ref().is_some_and(Worker::pending) {
            if !report_frozen {
                report = session.report();
            }
            let bottom = playback_error
                .as_deref()
                .or_else(|| {
                    (!network.starts_with("connected") && network != "waiting")
                        .then_some(network.as_str())
                })
                .unwrap_or("");
            if bottom != bottom_state {
                bottom_text(bottom);
                bottom_state = bottom.to_owned();
                bottom_draws += 1;
            }
            if soc.is_some() {
                let mut payload = json!({"build":env!("VIBE3DS_BUILD"),"run_id":run_id,"rom_sha256":rom_sha256,"device_ip":ip,"new_model":new_model,"speedup_requested":speedup,"paused":paused,"command_ack":command_ack,"network_last_ms":network_last_ms,"network_max_ms":network_max_ms,"network_total_ms":network_total_ms,"network_calls":network_calls,"presentation_ms_total":presentation_ms,"presentation_frames":presentation_frames,"report":report,
                    "bottom_draws":bottom_draws,"bottom_mode":if bottom_state.is_empty(){"blank"}else{"error"},"phase_maxima_ms_frame":phase_maxima,"services_ms":services_ms,"audio_write_ms":audio_write_ms,"telemetry_main_ms":telemetry_main_ms,"paced":paced,"audio_playback":audio.as_ref().map(Audio::stats),"playback_error":playback_error});
                if let Some(p) = &presenter {
                    for (key, value) in p.stats().as_object().unwrap() {
                        payload[key] = value.clone();
                    }
                }
                payload["launch_mode"] = if managed.is_some() {
                    "managed_3dsx"
                } else {
                    "standalone"
                }
                .into();
                if let Some((ticket, bundle)) = &managed {
                    payload["deployment_id"] = ticket.deployment_id.into();
                    payload["config_sha256"] = ticket.release.config.sha256.clone().into();
                    payload["input_sha256"] = ticket.release.input.sha256.clone().into();
                    payload["executable_sha256"] = ticket.release.executable.sha256.clone().into();
                    payload["run_config"] = serde_json::to_value(&bundle.config).unwrap();
                }
                if session.complete() && !screenshot_sent {
                    let mut hex = String::with_capacity(160 * 144 * 6);
                    for pixel in session.display_pixels() {
                        use std::fmt::Write;
                        write!(hex, "{:06x}", pixel & 0xffffff).unwrap();
                    }
                    payload["frame_rgb_hex"] = hex.into();
                }
                if let Some(w) = &mut worker {
                    queued_complete = session.complete();
                    w.submit(payload);
                } else {
                    let start = Instant::now();
                    match vibe_emu_3ds::network::exchange(
                        env!("VIBE3DS_SERVER").parse().unwrap(),
                        env!("VIBE3DS_TOKEN"),
                        &payload,
                    ) {
                        Ok(response) => {
                            network = "connected".into();
                            screenshot_sent = session.complete();
                            pending_response = Some(response);
                        }
                        Err(e) => network = e,
                    }
                    network_last_ms = start.elapsed().as_secs_f64() * 1000.0;
                    network_max_ms = network_max_ms.max(network_last_ms);
                    network_total_ms += network_last_ms;
                    network_calls += 1;
                }
            }
            if session.complete() {
                final_sent = true;
            }
            updated = Instant::now();
        }
        if !paused && !session.complete() {
            record_phase(&mut phase_maxima, 4, telemetry_start, session.frame);
        }
        if measured_step {
            telemetry_main_ms += telemetry_start.elapsed().as_secs_f64() * 1000.0;
        }
        if let Some(workload) = restart {
            session = Session::new(
                ROM,
                &workload,
                600,
                if workload == "room" { 6600 } else { 300 },
            );
            run_number += 1;
            run_id = format!("{boot_id}-{run_number}");
            final_sent = false;
            report_frozen = false;
            audio_drained = false;
            screenshot_sent = false;
            network_last_ms = 0.0;
            network_max_ms = 0.0;
            network_total_ms = 0.0;
            network_calls = 0;
            presentation_ms = 0.0;
            presentation_frames = 0;
            paused = false;
        }
        if paused || session.complete() {
            gfx.wait_for_vblank();
        }
    }
}
