//! Optional host-side tap on the four inputs to the APU mixer.

use super::Apu;
use std::collections::VecDeque;

const HISTORY: usize = 4096;

/// A view of the input to each DAC at the output sampling rate, before NR51,
/// NR50, filtering or host muting. Channel order is pulse 1, pulse 2, wave, noise.
/// Control fields describe the current instant. [`Self::samples`] borrows
/// the recent history. See [`crate::GameBoy::set_audio_monitor`] for an example.
#[derive(Clone, Copy, Debug)]
pub struct AudioMonitor<'a> {
    /// Samples per emulated second. A rate of zero suspends capture.
    pub sample_rate: u32,
    /// Current 11-bit timer reload values for the two pulses and the wave.
    /// Includes the effect of sweep on pulse 1.
    pub period_values: [u16; 3],
    /// Envelope levels and the maximum wave sample after the NR32 shift.
    pub levels: [u8; 4],
    /// Active pulse duty codes from 0 (12.5%) through 3 (75%).
    pub duty: [u8; 2],
    /// Noise shift register in the core's internal polarity.
    pub noise_lfsr: u16,
    /// Channels omitted from the host mix.
    pub muted: [bool; 4],
    history: &'a VecDeque<[u8; 4]>,
}

impl<'a> AudioMonitor<'a> {
    /// Up to 4,096 digital samples (0–15 per channel), oldest first.
    /// Use `.next_back()` for the latest sample or `.len()` for the current count.
    /// A muted or unrouted channel remains visible. The history also advances
    /// without an audio device and when the stereo queue is full.
    pub fn samples(self) -> impl ExactSizeIterator<Item = [u8; 4]> + DoubleEndedIterator + 'a {
        self.history.iter().copied()
    }
}

// The ordinary filter continues to advance even while listening to a subset
// of channels. Its state is part of the existing save format. Keeping this
// second filter on the host makes muting invisible to states and restores.
#[derive(Default)]
struct Filter {
    input: f32,
    output: f32,
    steady: bool,
}

impl Filter {
    fn apply(&mut self, sample: i16, coefficient: f32) -> i16 {
        Apu::filter_sample(
            sample,
            coefficient,
            &mut self.input,
            &mut self.output,
            &mut self.steady,
        )
    }
}

pub(super) struct Capture {
    history: VecDeque<[u8; 4]>,
    muted: [bool; 4],
    pub(super) routes: u8,
    filters: [Filter; 2],
}

impl Capture {
    fn new() -> Self {
        Self {
            history: VecDeque::with_capacity(HISTORY),
            muted: [false; 4],
            routes: 0xff,
            filters: Default::default(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.history.clear();
        self.reset_filters();
    }

    pub(super) fn reset_filters(&mut self) {
        self.filters = Default::default();
    }

    pub(super) fn push(&mut self, sample: [u8; 4]) {
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(sample);
    }

    pub(super) fn filter(&mut self, (left, right): (i16, i16), coefficient: f32) -> (i16, i16) {
        (
            self.filters[0].apply(left, coefficient),
            self.filters[1].apply(right, coefficient),
        )
    }
}

impl Apu {
    pub(crate) fn set_monitor(&mut self, muted: Option<[bool; 4]>) {
        let Some(muted) = muted else {
            self.monitor = None;
            return;
        };
        let capture = self.monitor.get_or_insert_with(|| Box::new(Capture::new()));
        if capture.muted != muted {
            capture.muted = muted;
            capture.routes = 0xff;
            for (channel, mute) in muted.into_iter().enumerate() {
                if mute {
                    capture.routes &= !(0x11 << channel);
                }
            }
            capture.reset_filters();
        }
    }

    pub(crate) fn monitor(&self) -> Option<AudioMonitor<'_>> {
        let capture = self.monitor.as_ref()?;
        Some(AudioMonitor {
            sample_rate: self.sample_rate,
            period_values: [
                self.ch1.sample_length,
                self.ch2.sample_length,
                self.ch3.sample_length,
            ],
            levels: [
                self.ch1.envelope.volume,
                self.ch2.envelope.volume,
                15 >> self.ch3.shift,
                self.ch4.current_volume,
            ],
            duty: [self.ch1.duty, self.ch2.duty],
            noise_lfsr: self.ch4.lfsr,
            muted: capture.muted,
            history: &capture.history,
        })
    }
}
