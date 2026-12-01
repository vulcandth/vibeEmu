//! Shared deterministic workload used by the host reference and the console.
use serde::Serialize;
use std::time::{Duration, Instant};
use vibe_emu_core::{
    audio_queue::AudioConsumer, cartridge::Cartridge, gameboy::GameBoy, hardware::Model,
};

pub const DOTS: u64 = 70_224;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

pub fn room_buttons(frame: u64) -> u8 {
    if frame < 3000 {
        if frame % 120 < 2 { 0x7f } else { 0xff }
    } else if frame < 6000 {
        if frame % 600 < 2 {
            0x7f
        } else if frame % 30 < 2 {
            0xef
        } else {
            0xff
        }
    } else if frame < 6120 {
        if frame < 6006 { 0x7f } else { 0xff }
    } else {
        [0xfe, 0xf7, 0xfd, 0xfb][((frame - 6120) / 90 % 4) as usize]
    }
}

#[derive(Serialize, Clone)]
pub struct Report {
    pub workload: String,
    pub phase: String,
    pub frame: u64,
    pub warmup: u64,
    pub frames: u64,
    pub measured: u64,
    pub core_seconds: f64,
    pub core_fps: f64,
    pub realtime: f64,
    /// Includes hashing, drawing and telemetry; not a paced gameplay FPS claim.
    pub instrumented_wall_fps: f64,
    pub p95_core_ms: f64,
    pub worst_core_ms: f64,
    pub missed_core_deadlines: u64,
    pub dots: u64,
    pub video: String,
    /// Hash of completed images submitted to presentation, separate from the
    /// historical fixed-dot framebuffer observations used for core comparison.
    pub display_video: String,
    pub audio_hash: String,
    pub samples: u64,
    pub pc: String,
    pub housekeeping_ms: f64,
    pub audio_rate: u32,
    pub audio_mode: &'static str,
}

pub struct Session {
    pub gb: Box<GameBoy>,
    pub workload: String,
    pub frame: u64,
    pub warmup: u64,
    pub frames: u64,
    pub link: Option<vibe_emu_link::driver::Driver>,
    consumer: AudioConsumer,
    live: bool,
    target_cycles: u64,
    frame_in_progress: bool,
    frame_elapsed: Duration,
    elapsed: Duration,
    wall_start: Option<Instant>,
    frame_ms: Vec<f64>,
    dots: u64,
    video: u64,
    display_video: u64,
    completed_pixels: Box<[u32]>,
    audio: u64,
    samples: u64,
    housekeeping: Duration,
}

impl Session {
    pub fn new(rom: &[u8], workload: &str, frames: u64, warmup: u64) -> Self {
        Self::from_cartridge(
            Cartridge::from_bytes(rom.to_vec()),
            workload,
            frames,
            warmup,
            false,
        )
    }
    #[cfg(test)]
    pub fn live(cart: Cartridge) -> Self {
        Self::from_cartridge(cart, "play", u64::MAX, 0, true)
    }
    fn from_cartridge(
        cart: Cartridge,
        workload: &str,
        frames: u64,
        warmup: u64,
        live: bool,
    ) -> Self {
        let model = if cart.rom.get(0x143).is_some_and(|f| f & 0x80 != 0) {
            Model::Cgb(Default::default())
        } else {
            Model::Dmg(Default::default())
        };
        let mut gb = Box::new(GameBoy::new(model));
        gb.load_cart(cart);
        Self::from_machine(gb, workload, frames, warmup, live)
    }
    #[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
    pub fn live_configured(
        cart: Cartridge,
        settings: &vibe_emu_3ds::system::SystemSettings,
        boot_root: &std::path::Path,
    ) -> std::io::Result<Self> {
        Ok(Self::from_machine(
            settings.create_machine(cart, boot_root)?,
            "play",
            u64::MAX,
            0,
            true,
        ))
    }
    fn from_machine(
        mut gb: Box<GameBoy>,
        workload: &str,
        frames: u64,
        warmup: u64,
        live: bool,
    ) -> Self {
        let completed_pixels =
            vec![0xffffff; gb.mmu.ppu.display_framebuffer().len()].into_boxed_slice();
        let consumer = gb.mmu.apu.enable_output(48_000);
        Self {
            gb,
            workload: workload.into(),
            frame: 0,
            warmup,
            frames,
            consumer,
            link: None,
            live,
            target_cycles: 0,
            frame_in_progress: false,
            frame_elapsed: Duration::ZERO,
            elapsed: Duration::ZERO,
            wall_start: None,
            frame_ms: Vec::new(),
            dots: 0,
            video: FNV_OFFSET,
            display_video: FNV_OFFSET,
            completed_pixels,
            audio: FNV_OFFSET,
            samples: 0,
            housekeeping: Duration::ZERO,
        }
    }
    pub fn complete(&self) -> bool {
        !self.live && self.frame >= self.warmup + self.frames
    }
    #[cfg(not(target_os = "horizon"))]
    pub fn step(&mut self) {
        let buttons = if self.workload == "room" {
            room_buttons(self.frame)
        } else {
            0xff
        };
        self.step_with_buttons(buttons);
    }
    #[cfg(not(target_os = "horizon"))]
    pub fn step_with_buttons(&mut self, buttons: u8) {
        self.step_with_audio(buttons, None);
    }
    #[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
    pub fn frame_in_progress(&self) -> bool {
        self.frame_in_progress
    }

    /// Advance one frame, or yield a partial frame while cable data is in flight.
    /// A false return preserves the target and input for the next call. Generated
    /// PCM is still drained exactly once; presentation must wait for true.
    pub fn step_with_audio(&mut self, buttons: u8, mut output: Option<&mut Vec<i16>>) -> bool {
        if let Some(samples) = output.as_mut() {
            samples.clear();
        }
        if self.complete() {
            return false;
        }
        let measured = self.frame >= self.warmup;
        if measured && self.wall_start.is_none() {
            self.wall_start = Some(Instant::now());
        }
        if !self.frame_in_progress {
            self.gb
                .mmu
                .input
                .update_state(buttons, &mut self.gb.mmu.if_reg);
            self.target_cycles += DOTS;
            self.frame_in_progress = true;
            self.frame_elapsed = Duration::ZERO;
        }
        if let Some(link) = &mut self.link {
            link.poll(&mut self.gb);
        }
        let before = self.gb.cpu.cycles;
        let target = self.target_cycles;
        let start = Instant::now();
        while self.gb.cpu.cycles < target {
            let budget = (target - self.gb.cpu.cycles).min(u64::from(u16::MAX)) as u16;
            if let Some(link) = &mut self.link {
                if !link.run_for_dots(&mut self.gb, budget) {
                    break;
                }
            } else {
                self.gb.cpu.run_for_dots(&mut self.gb.mmu, budget);
            }
            // The fixed-dot budget is not synchronized to LCD phase: games
            // restart the LCD, and state restores can land mid-scanline. Retain
            // the complete image BEFORE running any dots of the following frame.
            // Copying the working framebuffer after the budget would splice two
            // frames at the current LY, even with a perfectly synchronized LCD.
            if self.gb.mmu.ppu.frame_ready() {
                self.completed_pixels
                    .copy_from_slice(self.gb.mmu.ppu.display_framebuffer());
            }
            // run_for_dots returns when a PPU frame becomes ready. This
            // fixed-dot harness consumes that notification before continuing;
            // leaving it set degenerates subsequent calls to one instruction.
            self.gb.mmu.ppu.clear_frame_flag();
        }
        let duration = start.elapsed();
        self.frame_elapsed += duration;
        let finished = self.gb.cpu.cycles >= target;
        let housekeeping_start = Instant::now();
        if measured {
            self.elapsed += duration;
            if finished {
                let ms = self.frame_elapsed.as_secs_f64() * 1000.0;
                if self.live && self.frame_ms.len() == 600 {
                    self.frame_ms[self.frame as usize % 600] = ms;
                } else {
                    self.frame_ms.push(ms);
                }
            }
            self.dots += self.gb.cpu.cycles - before;
        }
        // Interactive play has no deterministic reference stream. Keep exact
        // frame copies and PCM, but reserve the two full-image rolling hashes
        // for finite verification runs. Explicit captures still hash pixels.
        if finished && measured && !self.live {
            for &pixel in self.gb.mmu.ppu.framebuffer() {
                self.video = (self.video ^ u64::from(pixel)).wrapping_mul(FNV_PRIME);
            }
            for &pixel in self.completed_pixels.iter() {
                self.display_video =
                    (self.display_video ^ u64::from(pixel)).wrapping_mul(FNV_PRIME);
            }
        }
        // Drain every frame, including warmup, to avoid queue overflow. APU
        // generation/filtering stays exact; the frontend may also play these
        // same samples. Hashing is independent of speaker buffering.
        while let Some((left, right)) = self.consumer.pop_stereo() {
            if let Some(samples) = output.as_mut() {
                samples.extend_from_slice(&[left, right]);
            }
            if measured {
                let packed = u32::from(left as u16) | (u32::from(right as u16) << 16);
                self.audio = (self.audio ^ u64::from(packed)).wrapping_mul(FNV_PRIME);
                self.samples += 1;
            }
        }
        if measured {
            self.housekeeping += housekeeping_start.elapsed();
        }
        if finished {
            self.frame += 1;
            self.frame_in_progress = false;
        }
        finished
    }
    #[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
    pub fn restore(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.gb.load_state(bytes)?;
        self.target_cycles = self.gb.cpu.cycles;
        self.frame_in_progress = false;
        self.frame_elapsed = Duration::ZERO;
        // A core save contains the working image, potentially mid-frame. Never
        // expose it as a completed image or retain pixels from the old timeline.
        self.completed_pixels.fill(0xffffff);
        Ok(())
    }
    /// Latest complete LCD image, retained while the next image is being drawn.
    #[cfg_attr(not(target_os = "horizon"), allow(dead_code))]
    pub fn display_pixels(&self) -> &[u32] {
        &self.completed_pixels
    }
    pub fn report(&self) -> Report {
        let mut times = self.frame_ms.clone();
        times.sort_by(f64::total_cmp);
        let n = times.len();
        let seconds = self.elapsed.as_secs_f64();
        let measured = self.frame.saturating_sub(self.warmup);
        Report {
            workload: self.workload.clone(),
            phase: if self.live {
                "interactive"
            } else if self.complete() {
                "complete"
            } else if self.frame < self.warmup {
                "warmup"
            } else {
                "measuring"
            }
            .into(),
            frame: self.frame,
            warmup: self.warmup,
            frames: self.frames,
            measured,
            core_seconds: seconds,
            core_fps: if seconds > 0.0 {
                measured as f64 / seconds
            } else {
                0.0
            },
            realtime: if seconds > 0.0 {
                self.dots as f64 / f64::from(self.gb.model.clock_hz()) / seconds
            } else {
                0.0
            },
            instrumented_wall_fps: self.wall_start.map_or(0.0, |t| {
                measured as f64 / t.elapsed().as_secs_f64().max(1e-9)
            }),
            p95_core_ms: if n == 0 {
                0.0
            } else {
                times[(n * 95).div_ceil(100) - 1]
            },
            worst_core_ms: times.last().copied().unwrap_or(0.0),
            missed_core_deadlines: times
                .iter()
                .filter(|&&ms| ms > DOTS as f64 / f64::from(self.gb.model.clock_hz()) * 1000.0)
                .count() as u64,
            dots: self.dots,
            video: if self.live {
                "not_measured_live".into()
            } else {
                format!("{:016x}", self.video)
            },
            display_video: if self.live {
                "not_measured_live".into()
            } else {
                format!("{:016x}", self.display_video)
            },
            audio_hash: format!("{:016x}", self.audio),
            samples: self.samples,
            pc: format!("{:04x}", self.gb.cpu.pc),
            housekeeping_ms: self.housekeeping.as_secs_f64() * 1000.0,
            audio_rate: 48_000,
            audio_mode: "exact_generated_and_hashed",
        }
    }
}

#[cfg(test)]
#[path = "../../../crates/vibe-emu-core/tests/common/sgb_rom.rs"]
mod sgb_fixture;
#[cfg(test)]
mod tests {
    #[test]
    fn transport_yield_preserves_partial_frame_input_pcm_and_accounting() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        use vibe_emu_core::serial::{LinkPort, SerialTransferClock};
        struct Reply(Arc<AtomicBool>);
        impl LinkPort for Reply {
            fn transfer(&mut self, _: u8) -> u8 {
                0x34
            }
            fn try_transfer_with_clock(&mut self, _: u8, _: SerialTransferClock) -> Option<u8> {
                self.0.load(Ordering::Acquire).then_some(0x34)
            }
        }
        let mut rom = vec![0; 32768];
        // Generate PCM before arming the cable, then loop without further I/O.
        rom[0x800..0x80b].copy_from_slice(&[0x3e, 0x55, 0xe0, 1, 0x3e, 0x81, 0xe0, 2, 0xc3, 8, 8]);
        let (mut actual, mut reference) = (
            Session::new(&rom, "test", 4, 0),
            Session::new(&rom, "test", 4, 0),
        );
        let available = Arc::new(AtomicBool::new(false));
        actual
            .gb
            .mmu
            .serial
            .connect(Box::new(Reply(available.clone())));
        reference
            .gb
            .mmu
            .serial
            .connect(Box::new(Reply(Arc::new(AtomicBool::new(true)))));
        // The driver accepts any asynchronous core endpoint; no socket timing
        // is involved in this exact guest-state/PCM regression test.
        actual.link = Some(vibe_emu_link::driver::Driver::new());
        let mut chunk = Vec::new();
        assert!(!actual.step_with_audio(0xef, Some(&mut chunk)));
        let mut pcm = chunk.clone();
        assert!(!pcm.is_empty());
        assert!(actual.frame_in_progress());
        assert_eq!(actual.frame, 0);
        let (cycles, dots, samples) = (actual.gb.cpu.cycles, actual.dots, actual.samples);
        for _ in 0..8 {
            assert!(!actual.step_with_audio(0xff, Some(&mut chunk)));
            assert!(chunk.is_empty());
            assert_eq!(
                (actual.gb.cpu.cycles, actual.dots, actual.samples),
                (cycles, dots, samples)
            );
            assert_eq!(actual.frame, 0);
        }
        available.store(true, Ordering::Release);
        assert!(actual.step_with_audio(0xff, Some(&mut chunk)));
        pcm.extend_from_slice(&chunk);
        let mut expected = Vec::new();
        assert!(reference.step_with_audio(0xef, Some(&mut expected)));
        assert_eq!(pcm, expected);
        assert!(!actual.frame_in_progress());
        assert!(
            actual.gb.capture_boot_handoff_snapshot()
                == reference.gb.capture_boot_handoff_snapshot()
        );
        assert_eq!(
            (
                actual.frame,
                actual.dots,
                actual.samples,
                actual.audio,
                actual.video
            ),
            (
                reference.frame,
                reference.dots,
                reference.samples,
                reference.audio,
                reference.video
            )
        );
        assert_eq!(actual.display_pixels(), reference.display_pixels());
        assert!(actual.step_with_audio(0xff, Some(&mut chunk)));
        assert!(reference.step_with_audio(0xff, Some(&mut expected)));
        assert_eq!(chunk, expected);
    }

    #[test]
    fn live_play_skips_video_hashes_without_changing_pixels_or_pcm() {
        let mut rom = vec![0; 32768];
        rom[0x100..0x103].copy_from_slice(&[0xc3, 0, 1]);
        let mut live = Session::live(Cartridge::from_bytes(rom.clone()));
        let mut verified = Session::new(&rom, "test", 40, 0);
        let mut expected_video = FNV_OFFSET;
        let mut expected_display = FNV_OFFSET;
        for _ in 0..40 {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            live.step_with_audio(0xff, Some(&mut a));
            verified.step_with_audio(0xff, Some(&mut b));
            assert_eq!(a, b);
            assert_eq!(
                live.gb.capture_boot_handoff_snapshot(),
                verified.gb.capture_boot_handoff_snapshot()
            );
            assert_eq!(live.display_pixels(), verified.display_pixels());
            for &pixel in verified.gb.mmu.ppu.framebuffer() {
                expected_video = (expected_video ^ u64::from(pixel)).wrapping_mul(FNV_PRIME);
            }
            for &pixel in verified.display_pixels() {
                expected_display = (expected_display ^ u64::from(pixel)).wrapping_mul(FNV_PRIME);
            }
        }
        assert_eq!(live.video, FNV_OFFSET);
        assert_eq!(live.display_video, FNV_OFFSET);
        assert_eq!(live.report().video, "not_measured_live");
        assert_eq!(live.report().display_video, "not_measured_live");
        assert_eq!(verified.video, expected_video);
        assert_eq!(verified.display_video, expected_display);
        assert_ne!(verified.video, FNV_OFFSET);
        assert_eq!(live.report().audio_hash, verified.report().audio_hash);
        assert_eq!(live.report().samples, verified.report().samples);
    }
    #[test]
    fn selected_sgb_session_retains_complete_border() {
        use vibe_emu_3ds::system::{Hardware, SystemSettings};
        use vibe_emu_core::cartridge::Cartridge;
        for hardware in [Hardware::Sgb, Hardware::Sgb2] {
            let settings = SystemSettings {
                hardware,
                ..Default::default()
            };
            let mut session = super::Session::live_configured(
                Cartridge::from_bytes(super::sgb_fixture::initial_border_rom()),
                &settings,
                std::path::Path::new("unused-with-skip-boot"),
            )
            .unwrap();
            for _ in 0..120 {
                session.step_with_buttons(0xff);
            }
            assert_eq!(session.display_pixels().len(), 256 * 224);
            assert_eq!(
                session.display_pixels(),
                session.gb.mmu.ppu.display_framebuffer()
            );
            assert_eq!(session.display_pixels()[0], 0x00ff00);
            let state = session.gb.save_state().unwrap();
            session.restore(&state).unwrap();
            session.step_with_buttons(0xff);
            assert_eq!(session.display_pixels()[0], 0x00ff00);
        }
    }
    use super::*;
    #[test]
    fn presentation_retains_vblank_image_when_budget_ends_mid_frame() {
        let mut rom = vec![0; 32768];
        // Toggle background color zero during VBlank, then wait for LY=0.
        // Every image is a solid color; a mixed image is necessarily torn.
        let program = [
            0xf0, 0x44, 0xfe, 144, 0xc2, 0x00, 0x01, 0xf0, 0x47, 0xee, 0x03, 0xe0, 0x47, 0xf0,
            0x44, 0xfe, 0, 0xc2, 0x0d, 0x01, 0xc3, 0x00, 0x01,
        ];
        rom[0x100..0x100 + program.len()].copy_from_slice(&program);
        let mut session = Session::live(Cartridge::from_bytes(rom.clone()));
        let mut reference = Session::live(Cartridge::from_bytes(rom));
        reference.gb.mmu.write_byte(0xff40, 0);
        for address in 0x8000..0xa000 {
            reference.gb.mmu.write_byte(address, 0);
        }
        reference.gb.mmu.write_byte(0xff47, 0xe4);
        reference.gb.mmu.write_byte(0xff40, 0x91);
        // Start the fixed budget roughly 3/4 of the way down the visible LCD,
        // like a game that restarted LCD timing or a mid-frame state restore.
        while reference.gb.cpu.cycles < 50_000 {
            reference.gb.cpu.step(&mut reference.gb.mmu);
            reference.gb.mmu.ppu.clear_frame_flag();
        }
        session
            .restore(&reference.gb.save_state().unwrap())
            .unwrap();
        let mut completed = vec![0xffffff; 160 * 144];
        let mut mixed_observations = 0;
        for _ in 0..8 {
            session.step_with_buttons(0xff);
            // Independent instruction stepping observes each real LCD frame,
            // without using the session's capture or bounded-runner logic.
            while reference.gb.cpu.cycles < session.gb.cpu.cycles {
                reference.gb.cpu.step(&mut reference.gb.mmu);
                if reference.gb.mmu.ppu.frame_ready() {
                    completed.copy_from_slice(reference.gb.mmu.ppu.framebuffer());
                    reference.gb.mmu.ppu.clear_frame_flag();
                }
            }
            assert_eq!(reference.gb.cpu.cycles, session.gb.cpu.cycles);
            assert!(completed.iter().all(|p| *p == completed[0]));
            assert_eq!(session.display_pixels(), completed);
            let working = session.gb.mmu.ppu.framebuffer();
            if working.iter().any(|p| *p != working[0]) {
                mixed_observations += 1;
                assert_ne!(session.display_pixels(), working);
            }
        }
        assert!(mixed_observations >= 6, "fixture must expose the old tear");
        let saved = session.gb.save_state().unwrap();
        session.restore(&saved).unwrap();
        assert!(session.display_pixels().iter().all(|p| *p == 0xffffff));
    }
    #[test]
    fn live_restore_rebases_cycles_and_bounds_metrics() {
        let mut rom = vec![0; 32768];
        rom[0x100..0x103].copy_from_slice(&[0xc3, 0, 1]);
        let mut live = Session::live(Cartridge::from_bytes(rom));
        for _ in 0..3 {
            live.step_with_buttons(0xff);
        }
        let checkpoint = live.gb.save_state().unwrap();
        let cycles = live.gb.cpu.cycles;
        let mut expected = Vec::new();
        live.step_with_audio(0xef, Some(&mut expected));
        let expected_video = live.gb.mmu.ppu.framebuffer().to_vec();
        for _ in 0..605 {
            live.step_with_buttons(0xff);
        }
        assert_eq!(live.frame_ms.len(), 600);
        assert_eq!(live.report().measured, live.frame);
        live.restore(&checkpoint).unwrap();
        let mut actual = Vec::new();
        live.step_with_audio(0xef, Some(&mut actual));
        assert!(live.gb.cpu.cycles - cycles >= DOTS);
        assert!(live.gb.cpu.cycles - cycles < DOTS + 24);
        assert_eq!(actual, expected);
        assert_eq!(live.gb.mmu.ppu.framebuffer().as_slice(), expected_video);
        assert!(!live.complete());
    }
    #[test]
    fn quick_load_preserves_frame_phase_and_exact_continuation() {
        let mut rom = vec![0; 32768];
        // A varying instruction mix makes frame budgets sometimes overshoot.
        let program = [0x21, 0, 0xc0, 0x34, 0x7e, 0xe6, 15, 0x20, 1, 0, 0xc3, 3, 1];
        rom[0x100..0x100 + program.len()].copy_from_slice(&program);
        let mut reference = Session::live(Cartridge::from_bytes(rom.clone()));
        let mut restored = Session::live(Cartridge::from_bytes(rom));
        for frame in 0..40 {
            let buttons = if frame % 3 == 0 { 0xef } else { 0xff };
            let checkpoint = reference.gb.save_state().unwrap();
            restored.restore(&checkpoint).unwrap();
            let (mut a, mut b) = (Vec::new(), Vec::new());
            reference.step_with_audio(buttons, Some(&mut a));
            restored.step_with_audio(buttons, Some(&mut b));
            assert_eq!(
                restored.gb.cpu.cycles, reference.gb.cpu.cycles,
                "frame {frame}"
            );
            assert_eq!(a, b, "audio at frame {frame}");
            assert_eq!(
                serde_json::to_value(&restored.gb).unwrap(),
                serde_json::to_value(&reference.gb).unwrap(),
                "machine at frame {frame}"
            );
        }
    }
    #[test]
    fn speaker_samples_preserve_exact_reference_and_channel_order() {
        let mut rom = vec![0; 32768];
        // Enable and route pulse channel 1 to both speakers, then loop forever.
        let program = [
            0x3e, 0x80, 0xe0, 0x26, 0x3e, 0x77, 0xe0, 0x24, 0x3e, 0x11, 0xe0, 0x25, 0x3e, 0x80,
            0xe0, 0x11, 0x3e, 0xf3, 0xe0, 0x12, 0x3e, 0x00, 0xe0, 0x13, 0x3e, 0x87, 0xe0, 0x14,
            0x18, 0xfe,
        ];
        rom[0x100..0x100 + program.len()].copy_from_slice(&program);
        let mut reference = Session::new(&rom, "test", 30, 3);
        let mut speaker = Session::new(&rom, "test", 30, 3);
        let mut pcm = Vec::new();
        let mut hash = FNV_OFFSET;
        let mut samples = 0;
        let mut audible = false;
        while !speaker.complete() {
            reference.step_with_buttons(0xff);
            let measured = speaker.frame >= speaker.warmup;
            speaker.step_with_audio(0xff, Some(&mut pcm));
            assert!(!speaker.gb.mmu.ppu.frame_ready());
            assert_eq!(pcm.len() % 2, 0);
            audible |= pcm.iter().any(|sample| *sample != 0);
            if measured {
                for pair in pcm.as_chunks::<2>().0 {
                    let packed = u32::from(pair[0] as u16) | (u32::from(pair[1] as u16) << 16);
                    hash = (hash ^ u64::from(packed)).wrapping_mul(FNV_PRIME);
                    samples += 1;
                }
            }
        }
        assert!(audible);
        let a = reference.report();
        let b = speaker.report();
        assert_eq!(
            (&a.video, &a.audio_hash, a.samples, a.dots, &a.pc),
            (&b.video, &b.audio_hash, b.samples, b.dots, &b.pc)
        );
        assert_eq!(format!("{hash:016x}"), a.audio_hash);
        assert_eq!(samples, a.samples);
    }
}
