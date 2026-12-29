//! Short, waveform-aligned overlaps for pitch-preserving fast-forward.
//!
//! Copy a block of original samples, skip ahead in emulated time, and
//! overlap the next block at a similar point on the waveform. Both stereo
//! channels must take the same step, even if one channel is silent.

type Frame = (i16, i16);

pub(super) struct Tempo {
    hop: usize,
    window: Vec<Frame>,
    previous: Vec<Frame>,
    length: usize,
    overlap: usize,
    skip: usize,
    fraction: usize,
}

impl Tempo {
    pub(super) fn new(hz: u32) -> Self {
        // Emit 12 ms at a time and blend the first 7 ms of each join.
        // Compare a full 19 ms, including the preceding block, so a bass
        // pulse can still be matched when its 7 ms continuation is silent.
        let hop = (hz as usize * 12 / 1_000).max(1);
        let overlap = (hz as usize * 7 / 1_000).max(1);
        // One hop of history, a ±1 hop search and one output block.
        let length = 4 * hop + overlap;
        Self {
            hop,
            window: Vec::with_capacity(length),
            previous: Vec::with_capacity(hop + overlap),
            length,
            overlap,
            skip: 0,
            fraction: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.skip = 0;
        self.fraction = 0;
        self.window.clear();
        self.previous.clear();
    }

    pub(super) fn push(&mut self, sample: Frame, percent: u16, mut emit: impl FnMut(Frame)) {
        debug_assert!(percent >= 100);
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.window.push(sample);
        let first = self.previous.is_empty();
        // The first block has no earlier samples to match. Count that
        // missing hop in both the fill target and the first advance.
        let missing = if first { self.hop } else { 0 };
        if self.window.len() < self.length - missing {
            return;
        }

        let start = if first { 0 } else { self.join() + self.hop };
        let block = &self.window[start..start + self.hop + self.overlap];
        let tail = self.previous.get(self.hop..).unwrap_or_default();
        for (index, (&(l, r), &(x, y))) in tail.iter().zip(block).enumerate() {
            let a = (index + 1) as i64;
            let n = (self.overlap + 1) as i64;
            let fade =
                |old: i16, new: i16| ((i64::from(old) * (n - a) + i64::from(new) * a) / n) as i16;
            emit((fade(l, x), fade(r, y)));
        }
        for &frame in &block[tail.len()..self.hop] {
            emit(frame);
        }
        self.previous.clear();
        self.previous.extend_from_slice(block);

        // Advance from the nominal position, not the winning offset. This
        // prevents a strong periodic tone from pulling the tempo off target.
        let advance = self.hop * usize::from(percent) + self.fraction;
        let step = advance / 100 - missing;
        self.fraction = advance % 100;
        self.skip = step.saturating_sub(self.window.len());
        let keep = self.window.len().saturating_sub(step);
        if keep > 0 {
            self.window.copy_within(step.., 0);
        }
        self.window.truncate(keep);
    }

    fn join(&self) -> usize {
        let center = self.hop;
        // Silent and exactly repeating blocks already align at the
        // preferred position. Avoid a full search on each quiet frame.
        if self.previous[..] == self.window[center..center + self.previous.len()] {
            return center;
        }
        let mut winner = center;
        let mut best = u64::MAX;
        // Bound the samples compared per candidate even at 192 kHz.
        // Squared distances fit in u64 for full-scale, opposing samples.
        let stride = (self.previous.len() / 128).max(1);
        for offset in 0..=self.hop * 2 {
            let mut error = 0;
            for i in (0..self.previous.len()).step_by(stride) {
                let (a, b) = self.previous[i];
                let (x, y) = self.window[offset + i];
                let dx = i64::from(a) - i64::from(x);
                let dy = i64::from(b) - i64::from(y);
                error += (dx * dx + dy * dy) as u64;
                if error > best {
                    break;
                }
            }
            if error < best || (error == best && offset.abs_diff(center) < winner.abs_diff(center))
            {
                winner = offset;
                best = error;
            }
        }
        winner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_forward_preserves_pitch_at_both_device_rates() {
        for (hz, percent, frequency) in [
            (44_100, 125, 440.0),
            (48_000, 150, 220.0),
            (44_100, 200, 880.0),
            (48_000, 300, 440.0),
            (48_000, 800, 110.0),
            (44_100, 3_517, 262.0),
        ] {
            let mut tempo = Tempo::new(hz);
            let mut prev = 0;
            let mut cycles = 0;
            let mut samples = 0u32;
            for i in 0..(hz * u32::from(percent) / 100) {
                let phase = f64::from(i) * std::f64::consts::TAU * frequency / f64::from(hz);
                let value = (phase.sin() * 16_000.) as i16;
                tempo.push((value, -value), percent, |(left, right)| {
                    assert_eq!(left, -right);
                    cycles += u32::from(prev < 0 && left >= 0);
                    prev = left;
                    samples += 1;
                });
            }
            let measured = f64::from(hz) * f64::from(cycles) / f64::from(samples);
            assert!(samples.abs_diff(hz) <= 3 * tempo.hop as u32);
            assert!(
                (measured - frequency).abs() < 2.0,
                "{percent}%: {measured} Hz"
            );
        }
    }

    #[test]
    fn narrow_pulses_keep_their_period_when_the_other_channel_is_silent() {
        // One short pulse every 18 ms. An overlap alone can fall entirely
        // inside the quiet part of an eighth-duty wave.
        for hz in [44_100, 48_000] {
            let mut tempo = Tempo::new(hz);
            let mut last = 0;
            let mut samples = 0;
            let mut pulses = 0;
            for index in 0..hz * 4 {
                let value = if index * 55 % hz < hz / 8 {
                    28_000
                } else {
                    -4_000
                };
                tempo.push((0, value), 400, |(left, right)| {
                    assert_eq!(left, 0);
                    pulses += u32::from(last < 0 && right >= 0);
                    samples += 1;
                    last = right;
                });
            }
            let frequency = f64::from(pulses * hz) / f64::from(samples);
            assert!((frequency - 55.).abs() < 2., "{hz}: {frequency} Hz");
        }
    }

    #[test]
    fn output_is_bounded_and_reset_drops_the_previous_tail_and_pending_skip() {
        let mut tempo = Tempo::new(44_100);
        let input = (i16::MAX, i16::MIN);
        for percent in [100, 101, 125, 200, 400, 800, 1_000, 4_093, u16::MAX] {
            tempo.clear();
            let mut emitted = 0usize;
            for _ in 0..132_300 {
                tempo.push(input, percent, |out| {
                    assert_eq!(out, input);
                    emitted += 1;
                });
            }
            let expected = 132_300 * 100 / usize::from(percent);
            assert!(emitted.abs_diff(expected) <= tempo.length);
            assert!(tempo.window.len() < tempo.length);
            assert!(tempo.previous.len() <= tempo.hop + tempo.overlap);
        }
        tempo.clear();
        let mut quiet = 0;
        for _ in 0..tempo.length {
            tempo.push((0, 0), 200, |out| {
                assert_eq!(out, (0, 0));
                quiet += 1;
            });
        }
        assert_eq!(quiet, tempo.hop);
    }
}
