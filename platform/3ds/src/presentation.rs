//! Native display worker with bounded, ordered framebuffer ownership.
use std::time::{Duration, Instant};
unsafe extern "C" {
    fn vibe_present_init(warmup: u32) -> i32;
    fn vibe_present_acquire(slot: *mut i32) -> *mut u8;
    fn vibe_present_queue(slot: u32, frame: u32, offset: u32, bytes: u32);
    fn vibe_present_finish();
    fn vibe_present_pause(paused: bool);
    fn vibe_present_count() -> u32;
    fn vibe_present_late_frames() -> u32;
    fn vibe_present_worst_late() -> u64;
    fn vibe_present_fps() -> f64;
    fn vibe_present_exit();
}
pub struct Presenter {
    pub draw_ms: f64,
    pub scale: crate::video::Scale,
    pub filter: crate::display_filter::Filter,
    pub sgb_border: bool,
    renderer: crate::display_filter::Renderer,
    viewport: Vec<u32>,
    buffer_scales: Vec<(usize, crate::video::Scale, usize)>,
    last_submitted: Option<usize>,
    wait_ms: f64,
    pub measured: u64,
    warmup: u64,
}
impl Presenter {
    pub fn new(warmup: u64) -> Result<Self, String> {
        let rc = unsafe { vibe_present_init(warmup as u32) };
        if rc < 0 {
            return Err(format!("display worker init: {rc}"));
        }
        Ok(Self {
            draw_ms: 0.0,
            scale: crate::video::Scale::Native,
            filter: Default::default(),
            sgb_border: true,
            renderer: Default::default(),
            viewport: Vec::new(),
            buffer_scales: Vec::with_capacity(16),
            last_submitted: None,
            wait_ms: 0.0,
            measured: 0,
            warmup,
        })
    }
    pub fn push(&mut self, frame: u64, pixels: &[u32]) -> Result<(), String> {
        let start = Instant::now();
        let mut slot = 0;
        let pointer = loop {
            let pointer = unsafe { vibe_present_acquire(&mut slot) };
            if !pointer.is_null() {
                break pointer;
            }
            if start.elapsed() > Duration::from_secs(2) {
                return Err("display queue stalled".into());
            }
            std::thread::sleep(Duration::from_micros(500));
        };
        if frame > self.warmup {
            self.wait_ms += start.elapsed().as_secs_f64() * 1000.0;
        }
        let start = Instant::now();
        let pixels = if !self.sgb_border && pixels.len() == 256 * 224 {
            self.viewport.resize(160 * 144, 0);
            for (y, row) in self
                .viewport
                .as_chunks_mut::<160>()
                .0
                .iter_mut()
                .enumerate()
            {
                row.copy_from_slice(&pixels[(y + 40) * 256 + 48..(y + 40) * 256 + 208]);
            }
            &self.viewport
        } else {
            pixels
        };
        // Acquire transfers this exact LINEAR allocation exclusively to the
        // producer. Queue relinquishes it until the worker releases scanout.
        let destination =
            unsafe { std::slice::from_raw_parts_mut(pointer, crate::video::TOP_BYTES) };
        let previous = self
            .buffer_scales
            .iter_mut()
            .find(|(p, _, _)| *p == pointer as usize);
        let changed = previous
            .as_ref()
            .is_none_or(|(_, scale, len)| *scale != self.scale || *len != pixels.len());
        if let Some((_, scale, len)) = previous {
            *scale = self.scale;
            *len = pixels.len();
        } else {
            self.buffer_scales
                .push((pointer as usize, self.scale, pixels.len()));
        }
        if changed {
            destination.fill(0);
        }
        self.renderer
            .draw(pixels, destination, self.scale, self.filter);
        let (offset, bytes) = if changed {
            (0, crate::video::TOP_BYTES)
        } else {
            let (width, _) = crate::video::output_dimensions(pixels, self.scale);
            ((400 - width) / 2 * 240 * 3, width * 240 * 3)
        };
        unsafe {
            vibe_present_queue(slot as u32, frame as u32, offset as u32, bytes as u32);
        }
        self.last_submitted = Some(pointer as usize);
        if frame > self.warmup {
            self.draw_ms += start.elapsed().as_secs_f64() * 1000.0;
            self.measured += 1;
        }
        Ok(())
    }
    /// Hash the actual last submitted BGR surface only on a harness capture.
    /// The native worker only reads these allocations; they remain allocated
    /// until this presenter is dropped, and `&self` excludes a producer write.
    pub fn submitted_hash(&self) -> Option<String> {
        self.last_submitted.map(|pointer| {
            let bytes = unsafe {
                std::slice::from_raw_parts(pointer as *const u8, crate::video::TOP_BYTES)
            };
            crate::protocol::sha256(bytes)
        })
    }
    pub fn pause(&self, paused: bool) {
        unsafe {
            vibe_present_pause(paused);
        }
    }
    pub fn finish(&self, frames: u64) -> Result<(), String> {
        unsafe {
            vibe_present_finish();
        }
        let start = Instant::now();
        while u64::from(unsafe { vibe_present_count() }) < frames {
            if start.elapsed() > Duration::from_secs(2) {
                return Err("display drain stalled".into());
            }
            std::thread::sleep(Duration::from_micros(500));
        }
        Ok(())
    }
    pub fn stats(&self) -> serde_json::Value {
        unsafe {
            serde_json::json!({"presentation_wait_ms":self.wait_ms,"presented_frames":vibe_present_count(),"presentation_fps":vibe_present_fps(),
            "pacing_late_frames":vibe_present_late_frames(),"pacing_worst_late_ms":vibe_present_worst_late() as f64*1000.0/268123480.0})
        }
    }
}
impl Drop for Presenter {
    fn drop(&mut self) {
        unsafe {
            vibe_present_exit();
        }
    }
}
