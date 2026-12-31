//! Keep device handles on the input thread. A frame that enables the
//! motor and the next one that disables it can arrive in one gilrs tick.
use gilrs::{GamepadId, Gilrs};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Motor;

const PULSE_MS: u32 = 150;
const MIN_PULSE: Duration = Duration::from_millis(50);
const REFRESH: Duration = Duration::from_millis(90);

#[derive(Default)]
pub(super) struct Rumble {
    target: Option<GamepadId>,
    motor: Option<Motor>,
    pulse: Option<Pulse>,
}

struct Pulse {
    strength: u16,
    since: Instant,
}

#[derive(Debug, PartialEq)]
enum Action {
    Play(u16),
    Stop,
    Hold,
}

impl Pulse {
    fn next(current: &mut Option<Self>, sample: u16, now: Instant) -> Action {
        if let Some(pulse) = current {
            let age = now.duration_since(pulse.since);
            if age < MIN_PULSE || (sample == pulse.strength && age < REFRESH) {
                return Action::Hold;
            }
            if sample == 0 {
                *current = None;
                return Action::Stop;
            }
        } else if sample == 0 {
            return Action::Hold;
        }
        *current = Some(Self {
            strength: sample,
            since: now,
        });
        Action::Play(sample)
    }
}

impl Rumble {
    pub(super) fn update(
        &mut self,
        gilrs: &mut Gilrs,
        target: Option<GamepadId>,
        sample: Option<u16>,
    ) {
        if self.target.is_some() && self.target != target {
            self.clear();
        }
        let (Some(id), Some(sample)) = (target, sample) else {
            return;
        };
        match Pulse::next(&mut self.pulse, sample, Instant::now()) {
            Action::Hold => {}
            Action::Stop => {
                if let Some(motor) = &self.motor {
                    motor.stop();
                }
            }
            Action::Play(strength) => {
                // Unsupported devices need no additional work until a change
                // of controller or connection. Never route to a different pad.
                if self.target.is_none() {
                    self.target = Some(id);
                    self.motor = Motor::open(gilrs, id);
                }
                if let Some(motor) = &self.motor {
                    motor.play(strength);
                }
            }
        }
    }

    pub(super) fn clear(&mut self) {
        if self.target.is_some() {
            *self = Self::default();
        }
    }
}

impl Drop for Rumble {
    fn drop(&mut self) {
        if let Some(motor) = &self.motor {
            motor.stop();
        }
    }
}

#[cfg(not(target_os = "macos"))]
struct Motor(gilrs::ff::Effect);

#[cfg(not(target_os = "macos"))]
impl Motor {
    fn open(gilrs: &mut Gilrs, id: GamepadId) -> Option<Self> {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Ticks};
        EffectBuilder::new()
            .gamepads(&[id])
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong {
                    magnitude: u16::MAX,
                },
                ..Default::default()
            })
            .repeat(Repeat::For(Ticks::from_ms(PULSE_MS)))
            .finish(gilrs)
            .ok()
            .map(Self)
    }

    fn play(&self, strength: u16) {
        let gain = f32::from(strength) / f32::from(u16::MAX);
        let _ = self.0.set_gain(gain).and_then(|_| self.0.play());
    }

    fn stop(&self) {
        let _ = self.0.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_frame_pulses_reach_one_feedback_tick_and_sustained_rumble_renews() {
        let start = Instant::now();
        let mut pulse = None;
        let mut at =
            |ms, strength| Pulse::next(&mut pulse, strength, start + Duration::from_millis(ms));
        assert_eq!(at(0, 0), Action::Hold);
        assert_eq!(at(1, 1), Action::Play(1));
        assert_eq!(at(18, 0), Action::Hold);
        assert_eq!(at(51, 0), Action::Stop);
        assert_eq!(at(60, 0), Action::Hold);
        assert_eq!(at(80, 1000), Action::Play(1000));
        assert_eq!(at(140, 1000), Action::Hold);
        assert_eq!(at(180, 1000), Action::Play(1000));
        assert_eq!(at(240, u16::MAX), Action::Play(u16::MAX));
        assert_eq!(at(490, 0), Action::Stop);
    }
}
