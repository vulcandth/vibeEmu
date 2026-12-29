mod output;
use cpal::traits::DeviceTrait;
pub use output::{Device, Playback, Status};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc,
};
use vibe_emu_core::audio_queue::AudioConsumer;
use vibe_emu_frontend::{Preferences, audio::FastForwardAudio};

pub struct OutputControls {
    enabled: AtomicBool,
    volume: AtomicU8,
    mono: AtomicBool,
    fast_forward: AtomicU8,
    suppressed: AtomicBool,
}

impl Default for OutputControls {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(true),
            volume: AtomicU8::new(100),
            mono: AtomicBool::new(false),
            fast_forward: AtomicU8::new(FastForwardAudio::default() as u8),
            suppressed: AtomicBool::new(false),
        }
    }
}

impl OutputControls {
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    fn silent(&self) -> bool {
        !self.enabled()
            || self.suppressed.load(Ordering::Relaxed)
            || self.volume.load(Ordering::Relaxed) == 0
    }

    /// Silence playback during a pause or a muted speed change.
    /// Samples are still consumed and emulated APU state is never changed.
    pub fn suppress(&self, suppressed: bool) {
        self.suppressed.store(suppressed, Ordering::Relaxed);
    }

    pub fn set(&self, preferences: &Preferences) {
        self.volume
            .store(preferences.volume.min(100), Ordering::Relaxed);
        self.mono.store(preferences.mono, Ordering::Relaxed);
        self.fast_forward
            .store(preferences.fast_forward_audio as u8, Ordering::Relaxed);
    }

    fn fast_forward(&self) -> FastForwardAudio {
        FastForwardAudio::from_id(self.fast_forward.load(Ordering::Relaxed))
    }

    fn process(&self, left: i16, right: i16) -> (i16, i16) {
        let (mut l, mut r) = (i32::from(left), i32::from(right));
        if self.mono.load(Ordering::Relaxed) {
            l = (l + r) / 2;
            r = l;
        }
        let volume = i32::from(self.volume.load(Ordering::Relaxed));
        ((l * volume / 100) as i16, (r * volume / 100) as i16)
    }
}

// A late emulated frame used to cut the waveform straight to zero.
// Blend from the last output on either edge of a gap, including a gap
// shorter than the fade itself. Never hold back or replay queued audio.
#[derive(Default)]
struct GapRamp {
    last: (i16, i16),
    from: (i16, i16),
    remaining: i32,
    missing: bool,
}

impl GapRamp {
    // Two thirds of a millisecond at 48 kHz.
    const FRAMES: i32 = 32;

    fn next(&mut self, sample: Option<(i16, i16)>) -> (i16, i16) {
        if sample.is_none() != self.missing {
            self.missing = sample.is_none();
            self.from = self.last;
            self.remaining = Self::FRAMES;
        }
        let target = sample.unwrap_or_default();
        self.last = if self.remaining == 0 {
            target
        } else {
            self.remaining -= 1;
            let mix = |from: i16, to: i16| {
                let a = i32::from(from) * self.remaining;
                let b = i32::from(to) * (Self::FRAMES - self.remaining);
                ((a + b) / Self::FRAMES) as i16
            };
            (mix(self.from.0, target.0), mix(self.from.1, target.1))
        };
        self.last
    }
}

// The callback takes ownership of the queue only when CPAL has opened
// and started the device. A failed switch leaves the old queue intact.
struct Feed {
    inbox: mpsc::Receiver<AudioConsumer>,
    gap: GapRamp,
    queue: Option<AudioConsumer>,
    controls: Arc<OutputControls>,
}

impl Feed {
    fn channel(controls: Arc<OutputControls>) -> (mpsc::SyncSender<AudioConsumer>, Self) {
        let (send, inbox) = mpsc::sync_channel(1);
        let feed = Self {
            inbox,
            gap: GapRamp::default(),
            queue: None,
            controls,
        };
        (send, feed)
    }

    fn fill<T: cpal::SizedSample + cpal::FromSample<i16>>(
        &mut self,
        data: &mut [T],
        channels: usize,
    ) {
        if self.queue.is_none() {
            self.queue = self.inbox.try_recv().ok();
        }
        let Some(queue) = &self.queue else {
            data.fill(T::EQUILIBRIUM);
            return;
        };
        if self.controls.silent() {
            // A deliberate mute takes effect immediately. Do not replay a
            // fast-forward tail when playback returns to 1×.
            self.gap = GapRamp::default();
            for _ in 0..queue.len() {
                queue.pop_stereo();
            }
            data.fill(T::EQUILIBRIUM);
            return;
        }
        for frame in data.chunks_exact_mut(channels) {
            let (l, r) = self.gap.next(queue.pop_stereo());
            let (l, r) = self.controls.process(l, r);
            if channels == 1 {
                frame[0] = T::from_sample(((i32::from(l) + i32::from(r)) / 2) as i16);
            } else {
                frame[0] = T::from_sample(l);
                frame[1] = T::from_sample(r);
                frame[2..].fill(T::EQUILIBRIUM);
            }
        }
    }

    fn stream<T: cpal::SizedSample + cpal::FromSample<i16>>(
        mut self,
        device: &cpal::Device,
        config: cpal::StreamConfig,
        failed: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, cpal::Error> {
        let channels = config.channels as usize;
        device.build_output_stream(
            config,
            move |data: &mut [T], _| {
                // The WASAPI callback runs on its own thread, separate from
                // the worker that opens the device.
                #[cfg(windows)]
                crate::playback_priority::set_active(!self.controls.silent());
                self.fill(data, channels);
            },
            move |e| {
                // A late buffer is recoverable. Reopening on every underrun
                // makes the dropout worse on a heavily loaded machine.
                if should_restart(e.kind()) {
                    failed.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
    }
}

fn should_restart(error: cpal::ErrorKind) -> bool {
    !matches!(
        error,
        cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_both_channels_for_mono_hardware_and_clear_surround_speakers() {
        let (send, mut feed) = Feed::channel(Arc::new(OutputControls::default()));
        let mut silent = [1u16; 6];
        feed.fill(&mut silent, 6);
        assert_eq!(silent, [32768; 6]);
        let (producer, consumer) = vibe_emu_core::audio_queue::audio_queue(16);
        send.send(consumer).unwrap();
        producer.push_stereo(20, 80);
        let mut mono = [0i16; 1];
        feed.fill(&mut mono, 1);
        assert_eq!(mono, [50]);
        producer.push_stereo(-16384, 8192);
        let mut surround = [1f32; 6];
        feed.fill(&mut surround, 6);
        assert_eq!(surround, [-0.5, 0.25, 0., 0., 0., 0.]);
        feed.fill(&mut surround, 6);
        assert_ne!(surround[0], 0.0);
        feed.controls.set_enabled(false);
        for _ in 0..8 {
            producer.push_stereo(22, 90);
        }
        feed.fill(&mut mono, 1);
        assert_eq!(mono, [0]);
        feed.controls.set_enabled(true);
        producer.push_stereo(100, 100);
        feed.fill(&mut mono, 1);
        assert_eq!(mono, [100]);
        feed.controls.suppress(true);
        for _ in 0..8 {
            producer.push_stereo(333, -444);
        }
        feed.fill(&mut mono, 1);
        assert_eq!(mono, [0]);
        feed.controls.suppress(false);
        producer.push_stereo(42, 42);
        feed.fill(&mut mono, 1);
        assert_eq!(mono, [42]);
    }

    #[test]
    fn short_and_long_audio_gaps_have_no_hard_cut_or_added_delay() {
        let (send, mut feed) = Feed::channel(Arc::new(OutputControls::default()));
        let (producer, consumer) = vibe_emu_core::audio_queue::audio_queue(128);
        send.send(consumer).unwrap();
        let mut out = [0i16; 2];
        for gap in [1, 11, 32, 100] {
            let mut previous = [i16::MAX, i16::MIN];
            // A healthy stream, even at full scale, must pass through exactly.
            for sample in [[0, 1], [i16::MIN, i16::MAX], previous] {
                assert!(producer.push_stereo(sample[0], sample[1]));
                feed.fill(&mut out, 2);
                assert_eq!(out, sample);
            }
            for i in 0..gap + GapRamp::FRAMES {
                if i >= gap {
                    assert!(producer.push_stereo(i16::MIN, i16::MAX));
                }
                feed.fill(&mut out, 2);
                for channel in 0..2 {
                    assert!(out[channel].abs_diff(previous[channel]) <= 2048);
                }
                if (GapRamp::FRAMES - 1..gap).contains(&i) {
                    assert_eq!(out, [0, 0]);
                }
                previous = out;
            }
            assert_eq!(out, [i16::MIN, i16::MAX]);
        }
    }

    #[test]
    fn a_transient_underrun_keeps_the_device_open() {
        use cpal::ErrorKind::*;
        assert!(!should_restart(Xrun));
        assert!(!should_restart(RealtimeDenied));
        for failure in [
            DeviceChanged,
            StreamInvalidated,
            DeviceNotAvailable,
            BackendError,
        ] {
            assert!(should_restart(failure));
        }
    }

    #[test]
    fn gain_mono_and_suppression_do_not_overflow_or_change_preferences() {
        let controls = OutputControls::default();
        assert_eq!(controls.process(i16::MAX, i16::MIN), (i16::MAX, i16::MIN));
        controls.set(&Preferences {
            volume: 50,
            ..Preferences::default()
        });
        assert_eq!(controls.fast_forward(), FastForwardAudio::KeepPitch);
        assert_eq!(controls.process(12000, -8000), (6000, -4000));
        controls.set(&Preferences {
            mono: true,
            fast_forward_audio: FastForwardAudio::SpeedUp,
            ..Preferences::default()
        });
        assert_eq!(controls.fast_forward(), FastForwardAudio::SpeedUp);
        assert_eq!(controls.process(i16::MAX, i16::MAX), (i16::MAX, i16::MAX));
        assert_eq!(controls.process(12000, -8000), (2000, 2000));
        controls.suppress(true);
        assert!(controls.silent());
        assert!(controls.enabled());
        controls.suppress(false);
        assert!(!controls.silent());
        assert_eq!(controls.process(12000, -8000), (2000, 2000));
    }
}
