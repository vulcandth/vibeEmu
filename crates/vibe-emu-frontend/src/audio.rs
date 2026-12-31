//! Change the speed of host playback without changing the emulated APU.
//! A video frame can contain more samples than a device callback consumes.
//! Convert *before* the device queue, so even at 8× its capacity is still
//! measured in real time and neither emulation nor the callback has to wait.
mod speaker;
mod tempo;

pub use speaker::CartridgeSpeaker;

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use vibe_emu_core::{
    GameBoy,
    audio_queue::{AudioConsumer, AudioProducer, audio_queue},
};

/// How to play audio above normal speed. The numeric IDs are shared with
/// the Android bridge. Desktop settings use the names.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[repr(u8)]
#[serde(rename_all = "kebab-case")]
pub enum FastForwardAudio {
    #[default]
    KeepPitch = 0,
    SpeedUp = 1,
    Mute = 2,
}

impl FastForwardAudio {
    pub fn from_id(id: u8) -> Self {
        match id {
            1 => Self::SpeedUp,
            2 => Self::Mute,
            _ => Self::KeepPitch,
        }
    }

    /// Preserve a previously enabled mute without changing normal playback.
    pub(crate) fn preference<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Setting {
            Mode(FastForwardAudio),
            Muted(bool),
        }
        Ok(match Setting::deserialize(input)? {
            Setting::Mode(mode) => mode,
            Setting::Muted(true) => Self::Mute,
            Setting::Muted(false) => Self::KeepPitch,
        })
    }
}

/// A percentage of native Game Boy time, or the fastest rate the host can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Percent(u16),
    Unlimited,
}

impl Speed {
    pub fn accelerated(self) -> bool {
        matches!(self, Self::Unlimited | Self::Percent(101..))
    }

    pub fn muted(self, mode: FastForwardAudio) -> bool {
        matches!(self, Self::Percent(..100)) || mode == FastForwardAudio::Mute && self.accelerated()
    }
}

/// The emulation thread owns both the input and the converter. The host
/// audio thread only needs the returned lock-free stereo consumer.
pub struct Playback {
    source: AudioConsumer,
    speaker: CartridgeSpeaker,
    output: AudioProducer,
    rate: Rate,
    mix: Average,
    tempo: tempo::Tempo,
}

impl Playback {
    /// Connect the APU at the output device's sample rate. Drain the returned
    /// consumer on the device thread. Reattach if the machine is replaced.
    pub fn attach(gb: &mut GameBoy, hz: u32) -> (Self, AudioConsumer) {
        let source = gb.enable_audio(hz);
        let (output, queue) = audio_queue(source.capacity_frames());
        let playback = Self {
            source,
            speaker: CartridgeSpeaker::default(),
            output,
            rate: Rate::new(hz),
            tempo: tempo::Tempo::new(hz),
            mix: Average::default(),
        };
        (playback, queue)
    }

    /// Drain a completed frame, including frames skipped by the display.
    pub fn submit(&mut self, speed: Speed, mode: FastForwardAudio, tone: Option<u8>) {
        self.speaker.trigger(tone);
        if speed.muted(mode) {
            self.discard();
        } else if speed.accelerated() {
            self.accelerate_at(speed, mode, Instant::now());
        } else {
            self.reset();
            while let Some((left, right)) = self.next_sample() {
                self.output.push_stereo(left, right);
            }
        }
    }

    /// Drain a silent frame. Do not mix samples from before and after a mute.
    pub fn discard(&mut self) {
        self.reset();
        self.speaker = CartridgeSpeaker::default();
        while self.source.pop_stereo().is_some() {}
    }

    fn next_sample(&mut self) -> Option<(i16, i16)> {
        let sample = self.source.pop_stereo()?;
        Some(self.speaker.mix(sample, self.rate.hz))
    }

    fn reset(&mut self) {
        self.rate.window = None;
        self.mix = Average::default();
        self.tempo.clear();
    }

    fn accelerate_at(&mut self, speed: Speed, mode: FastForwardAudio, now: Instant) {
        if !self.rate.continuous(speed, now) {
            self.reset();
        }
        let percent = self.rate.sample(speed, self.source.len(), now);
        if mode == FastForwardAudio::KeepPitch {
            self.mix = Average::default();
            while let Some(sample) = self.next_sample() {
                self.tempo.push(sample, percent, |(left, right)| {
                    self.output.push_stereo(left, right);
                });
            }
        } else {
            self.tempo.clear();
            while let Some(sample) = self.next_sample() {
                if let Some((left, right)) = self.mix.push(sample, percent) {
                    self.output.push_stereo(left, right);
                }
            }
        }
    }
}

struct Rate {
    hz: u32,
    window: Option<Window>,
}

struct Window {
    target: Speed,
    start: Instant,
    frames: usize,
    percent: u16,
}

impl Rate {
    fn new(hz: u32) -> Self {
        Self { hz, window: None }
    }

    fn continuous(&self, target: Speed, now: Instant) -> bool {
        self.window.as_ref().is_some_and(|w| {
            w.target == target && now.duration_since(w.start) <= Duration::from_millis(300)
        })
    }

    // Use the requested rate at paced speeds. A machine may run slower
    // than the requested cap. Unlimited mode has no known rate at all.
    fn sample(&mut self, target: Speed, frames: usize, now: Instant) -> u16 {
        let cap = match target {
            Speed::Percent(percent) => percent,
            Speed::Unlimited => u16::MAX,
        };
        if self.continuous(target, now)
            && let Some(w) = &mut self.window
        {
            w.frames += frames;
            let elapsed = now.duration_since(w.start);
            if elapsed >= Duration::from_millis(100) {
                let played = elapsed.as_secs_f64() * f64::from(self.hz);
                let measured = (100.0 * w.frames as f64 / played).round() as u16;
                // Ignore small scheduling variations at a fixed speed.
                w.percent = if measured >= cap - cap / 20 {
                    cap
                } else {
                    measured.max(100)
                };
                w.start = now;
                w.frames = 0;
            }
            return w.percent;
        }
        // At start or after a pause we have no timing history. Start
        // unlimited at a provisional 4× rate for one window.
        let percent = if target == Speed::Unlimited { 400 } else { cap };
        self.window = Some(Window {
            target,
            start: now,
            frames: 0,
            percent,
        });
        percent
    }
}

/// Integrate both channels across each output sample instead of just
/// skipping input samples. A sample spans 100 units, so fractional rates
/// such as 125% keep their phase across video frames without rounding drift.
#[derive(Default)]
struct Average {
    width: u16,
    used: i32,
    left: i32,
    right: i32,
}

impl Average {
    #[inline]
    fn push(&mut self, (left, right): (i16, i16), percent: u16) -> Option<(i16, i16)> {
        debug_assert!(percent >= 100);
        if percent != self.width {
            *self = Self {
                width: percent,
                ..Self::default()
            };
        }
        // i16 samples × at most u16::MAX units fit in i32.
        let (left, right) = (i32::from(left), i32::from(right));
        let width = i32::from(percent);
        let n = (width - self.used).min(100);
        self.left += n * left;
        self.right += n * right;
        self.used += n;
        if self.used < width {
            return None;
        }
        let output = ((self.left / width) as i16, (self.right / width) as i16);
        self.used = 100 - n;
        self.left = self.used * left;
        self.right = self.used * right;
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerated_frames_fit_between_callbacks_and_normal_audio_is_exact() {
        let (emulator, source) = audio_queue(1_920);
        let (output, device) = audio_queue(1_920);
        let mut playback = Playback {
            source,
            speaker: CartridgeSpeaker::default(),
            output,
            rate: Rate::new(48_000),
            tempo: tempo::Tempo::new(48_000),
            mix: Average::default(),
        };
        let now = Instant::now();
        // Eight 800-sample frames arrive in one 1/60 s device interval.
        // Each group of eight input frames must yield one stereo average.
        for _ in 0..8 {
            for n in 0..800 {
                assert!(emulator.push_stereo(2 * n, -2 * n));
            }
            playback.accelerate_at(Speed::Percent(800), FastForwardAudio::SpeedUp, now);
        }
        assert_eq!(device.len(), 800);
        for _ in 0..8 {
            for n in 0..100 {
                let sample = 16 * n + 7;
                assert_eq!(device.pop_stereo(), Some((sample, -sample)));
            }
        }
        emulator.push_stereo(123, -456);
        playback.submit(Speed::Percent(200), FastForwardAudio::SpeedUp, None);
        assert!(device.is_empty());
        emulator.push_stereo(456, -789);
        playback.discard();
        assert!(device.is_empty());
        emulator.push_stereo(20, -48);
        playback.submit(Speed::Percent(200), FastForwardAudio::SpeedUp, None);
        assert!(device.is_empty());
        emulator.push_stereo(-1, 2);
        playback.submit(Speed::Percent(100), FastForwardAudio::KeepPitch, None);
        assert_eq!(device.pop_stereo(), Some((-1, 2)));
        assert!(device.is_empty());
    }

    #[test]
    fn mute_and_mode_changes_drop_partial_blocks() {
        let (emulator, source) = audio_queue(1_920);
        let (output, device) = audio_queue(1_920);
        let mut playback = Playback {
            source,
            speaker: CartridgeSpeaker::default(),
            output,
            rate: Rate::new(48_000),
            mix: Average::default(),
            tempo: tempo::Tempo::new(48_000),
        };
        let speed = Speed::Percent(200);
        let now = Instant::now();
        for mode in [FastForwardAudio::Mute, FastForwardAudio::SpeedUp] {
            for _ in 0..800 {
                emulator.push_stereo(1, 2);
            }
            playback.accelerate_at(speed, FastForwardAudio::KeepPitch, now);
            assert!(device.is_empty());
            emulator.push_stereo(7, 7);
            playback.submit(speed, mode, None);
            assert!(device.is_empty());
            for _ in 0..3 {
                for _ in 0..800 {
                    emulator.push_stereo(3, 4);
                }
                playback.accelerate_at(speed, FastForwardAudio::KeepPitch, now);
            }
            assert!(!device.is_empty());
            while let Some(sample) = device.pop_stereo() {
                assert_eq!(sample, (3, 4));
            }
            playback.discard();
        }
    }

    #[test]
    fn fractional_samples_are_shared_across_intervals() {
        let mut mix = Average::default();
        assert_eq!(mix.push((30, -30), 150), None);
        assert_eq!(mix.push((60, -60), 150), Some((40, -40)));
        assert_eq!(mix.push((90, -90), 150), Some((80, -80)));
        assert_eq!(mix.push((90, -90), 200), None);
        assert_eq!(mix.push((1, 2), 100), Some((1, 2)));
    }

    #[test]
    fn channel_levels_and_duration_are_preserved_at_every_ratio() {
        let sample = (i16::MIN, i16::MAX);
        for rate in [100, 101, 125, 150, 200, 400, 800, 1000, 4093, u16::MAX] {
            let mut mix = Average::default();
            let mut count = 0;
            for _ in 0..65_535 {
                if let Some(output) = mix.push(sample, rate) {
                    assert_eq!(output, sample);
                    count += 1;
                }
            }
            assert_eq!(count, 6_553_500 / u32::from(rate));
        }
    }

    #[test]
    fn unlimited_and_unattainable_rates_follow_the_machine() {
        let mut rate = Rate::new(48_000);
        let start = Instant::now();
        for (target, actual, expected) in [
            (Speed::Unlimited, 1670, 1670),
            (Speed::Percent(800), 340, 340),
            (Speed::Percent(400), 398, 400),
        ] {
            rate.sample(target, 880, start);
            assert_eq!(
                rate.sample(target, 48 * actual, start + Duration::from_millis(100)),
                expected
            );
        }
    }

    #[test]
    fn mute_preference_only_applies_above_normal_speed() {
        for speed in [Speed::Unlimited, Speed::Percent(101), Speed::Percent(800)] {
            assert!(!speed.muted(FastForwardAudio::KeepPitch));
            assert!(speed.muted(FastForwardAudio::Mute));
        }
        for pref in [
            FastForwardAudio::KeepPitch,
            FastForwardAudio::SpeedUp,
            FastForwardAudio::Mute,
        ] {
            assert!(!Speed::Percent(100).muted(pref));
            assert!(Speed::Percent(50).muted(pref));
        }
    }
}
