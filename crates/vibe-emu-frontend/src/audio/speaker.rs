//! The HuC-3 has its own speaker. Mix it in the player so the core's APU
//! channels, registers, filters and monitoring data remain independent.
//! The patterns approximate the hardware observations in
//! [the HuC-3 hardware tests](https://gbdev.gg8.se/forums/viewtopic.php?id=744).

/// An optional cartridge alert, clocked by the host's audio sample queue.
#[derive(Default)]
pub struct CartridgeSpeaker {
    tone: Option<u8>,
    elapsed: u64,
}

impl CartridgeSpeaker {
    /// Start a new request or continue the previous alert across frames.
    pub fn trigger(&mut self, request: Option<u8>) {
        if let Some(id) = request {
            self.tone = Some(id);
            self.elapsed = 0;
        }
    }

    /// Add the same alert to both output channels, with a short envelope
    /// at each edge of the pulse.
    pub fn mix(&mut self, sample: (i16, i16), hz: u32) -> (i16, i16) {
        let Some(id) = self.tone else { return sample };
        let rate = u64::from(hz.max(1));
        let ms = self.elapsed * 1000 / rate;
        // Ring, low beeps, rapid beeps, and a two-tone doorbell.
        let (frequency, period, length, count): (u64, u64, u64, u64) = match id {
            0 => (
                if (ms / 40).is_multiple_of(2) {
                    1300
                } else {
                    1660
                },
                650,
                400,
                2,
            ),
            1 => (310, 350, 200, 3),
            2 => (1800, 130, 95, 12),
            _ => (if ms < 330 { 880 } else { 660 }, 330, 315, 2),
        };
        if ms >= period * count {
            self.tone = None;
            return sample;
        }
        let phase = (self.elapsed * frequency) % rate;
        self.elapsed += 1;
        let within = ms % period;
        let ramp = within.min(length.saturating_sub(within)).min(5) as i16;
        let pulse = if phase * 2 < rate { 460 } else { -460 } * ramp;
        (
            sample.0.saturating_add(pulse),
            sample.1.saturating_add(pulse),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_are_distinct_bounded_and_finish_at_different_sample_rates() {
        for hz in [32_000, 48_000] {
            let mut speaker = CartridgeSpeaker::default();
            assert_eq!(speaker.mix((87, -9), hz), (87, -9));
            let mut effects = Vec::new();
            for id in 0..4 {
                speaker.trigger(Some(id));
                let mut effect = Vec::new();
                for _ in 0..2 * hz {
                    let sample = speaker.mix((0, 0), hz);
                    assert_eq!(sample.0, sample.1);
                    effect.push(sample.0);
                }
                assert!(speaker.tone.is_none());
                assert!(effect.iter().any(|&v| v > 0));
                assert!(!effects.contains(&effect));
                effects.push(effect);
            }
            speaker.trigger(Some(0));
            for _ in 0..hz / 50 {
                let (left, right) = speaker.mix((i16::MAX, i16::MIN), hz);
                assert!(left > 0 && right < 0);
            }
        }
    }
}
