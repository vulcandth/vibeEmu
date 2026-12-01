//! NDSP playback of the same 48 kHz PCM samples used by the accuracy hash.
use serde_json::{Value, json};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn vibe_audio_config(volume: u32, muted: bool, mono: bool);
    fn vibe_audio_init() -> i32;
    fn vibe_audio_write(samples: *const i16, frames: u32) -> u32;
    fn vibe_audio_finish();
    fn vibe_audio_played() -> u64;
    fn vibe_audio_submitted() -> u64;
    fn vibe_audio_underruns() -> u64;
    fn vibe_audio_queued() -> u32;
    fn vibe_audio_min_queued() -> u32;
    fn vibe_audio_pause(paused: bool);
    fn vibe_audio_exit();
}
pub struct Audio {
    measured_hash: u64,
    measured_samples: u64,
    input_samples: u64,
}
impl Audio {
    pub fn new() -> Result<Self, String> {
        let rc = unsafe { vibe_audio_init() };
        if rc < 0 {
            return Err(format!("NDSP init {rc:#x}; check sdmc:/3ds/dspfirm.cdc"));
        }
        Ok(Self {
            measured_hash: 0xcbf29ce484222325,
            measured_samples: 0,
            input_samples: 0,
        })
    }
    pub fn configure(&self, volume: u8, muted: bool, mono: bool) {
        unsafe {
            vibe_audio_config(u32::from(volume), muted, mono);
        }
    }
    pub fn write(&mut self, pcm: &[i16], measured: bool) -> Result<(), String> {
        assert_eq!(pcm.len() % 2, 0);
        let started = Instant::now();
        let mut offset = 0;
        while offset < pcm.len() {
            let frames = unsafe {
                vibe_audio_write(pcm[offset..].as_ptr(), ((pcm.len() - offset) / 2) as u32)
            } as usize;
            if frames > (pcm.len() - offset) / 2 {
                return Err("invalid audio queue count".into());
            }
            for pair in pcm[offset..offset + frames * 2].as_chunks::<2>().0 {
                if measured {
                    let packed = u32::from(pair[0] as u16) | (u32::from(pair[1] as u16) << 16);
                    self.measured_hash =
                        (self.measured_hash ^ u64::from(packed)).wrapping_mul(0x100000001b3);
                    self.measured_samples += 1;
                }
                self.input_samples += 1;
            }
            offset += frames * 2;
            if offset < pcm.len() {
                if started.elapsed() > Duration::from_secs(2) {
                    return Err("NDSP queue stalled".into());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(())
    }
    pub fn pause(&self, paused: bool) {
        unsafe {
            vibe_audio_pause(paused);
        }
    }
    pub fn begin_finish(&self) {
        unsafe {
            vibe_audio_finish();
        }
    }
    pub fn finish(&self) -> Result<(), String> {
        unsafe {
            vibe_audio_finish();
        }
        let start = Instant::now();
        while unsafe { vibe_audio_queued() } != 0 {
            if start.elapsed() > Duration::from_secs(2) {
                return Err("NDSP drain stalled".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
    pub fn stats(&self) -> Value {
        unsafe {
            json!({"backend":"ndsp","rate":48000,"channels":2,
            "input_samples":self.input_samples,"submitted_samples":vibe_audio_submitted(),
            "played_samples":vibe_audio_played(),"queued_samples":vibe_audio_queued(),
            "underruns":vibe_audio_underruns(),"minimum_queued_after_first_second":vibe_audio_min_queued(),"measured_samples":self.measured_samples,
            "measured_pcm_hash":format!("{:016x}",self.measured_hash)})
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            vibe_audio_exit();
        }
    }
}
