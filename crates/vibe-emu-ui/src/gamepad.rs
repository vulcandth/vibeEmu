//! Normalized controller input shared by the player and the live tester.
mod rumble;

use gilrs::{Axis, Button, GamepadId, Gilrs};
use serde::{Deserialize, Serialize};

const DEAD_ZONE: f32 = 0.45;

// Keep stable names on disk. "South" is the bottom face button regardless
// of whether its manufacturer labels it A, B or a symbol.
macro_rules! inputs {
    ($($name:ident => $label:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub(super) enum Input {
            $($name,)+
            LeftUp, LeftDown, LeftLeft, LeftRight,
            RightUp, RightDown, RightLeft, RightRight,
            #[serde(other)]
            Unbound,
        }

        impl Input {
            const BUTTONS: &'static [(Self, Button)] = &[$((Self::$name, Button::$name)),+];
            pub(super) const ALL: &'static [Self] = &[
                $(Self::$name,)+
                Self::LeftUp, Self::LeftDown, Self::LeftLeft, Self::LeftRight,
                Self::RightUp, Self::RightDown, Self::RightLeft, Self::RightRight,
            ];

            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)+
                    Self::LeftUp => "L stick up",
                    Self::LeftDown => "L stick down",
                    Self::LeftLeft => "L stick left",
                    Self::LeftRight => "L stick right",
                    Self::RightUp => "R stick up",
                    Self::RightDown => "R stick down",
                    Self::RightLeft => "R stick left",
                    Self::RightRight => "R stick right",
                    Self::Unbound => "Unbound",
                }
            }
        }
    };
}

inputs! {
    South => "Bottom face", East => "Right face", West => "Left face", North => "Top face",
    DPadUp => "D-pad up", DPadDown => "D-pad down", DPadLeft => "D-pad left", DPadRight => "D-pad right",
    Select => "Select", Start => "Start",
    LeftTrigger => "L bumper", RightTrigger => "R bumper",
    LeftTrigger2 => "L trigger", RightTrigger2 => "R trigger",
    LeftThumb => "L stick click", RightThumb => "R stick click", C => "C", Z => "Z",
}

#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub(super) struct Held(u32);

impl Held {
    fn hold(&mut self, key: Input) {
        self.0 |= 1 << key as u8;
    }

    pub fn contains(self, key: Input) -> bool {
        self.0 & (1 << key as u8) != 0
    }

    pub fn first_new(self, last: Self) -> Option<Input> {
        Input::ALL
            .iter()
            .copied()
            .find(|&k| self.contains(k) && !last.contains(k))
    }

    fn stick(&mut self, x: f32, y: f32, horizontal: [Input; 2], vertical: [Input; 2]) {
        // gilrs already normalizes the native Y axes to positive UP.
        for (value, [negative, positive]) in [(x, horizontal), (y, vertical)] {
            if value > DEAD_ZONE {
                self.hold(positive)
            } else if value < -DEAD_ZONE {
                self.hold(negative)
            }
        }
    }

    fn read(button: impl Fn(Button) -> bool, axis: impl Fn(Axis) -> f32) -> Self {
        use Input::*;
        let mut keys = Self::default();
        for &(key, raw) in Input::BUTTONS {
            if button(raw) {
                keys.hold(key);
            }
        }
        keys.stick(
            axis(Axis::LeftStickX),
            axis(Axis::LeftStickY),
            [LeftLeft, LeftRight],
            [LeftDown, LeftUp],
        );
        keys.stick(
            axis(Axis::RightStickX),
            axis(Axis::RightStickY),
            [RightLeft, RightRight],
            [RightDown, RightUp],
        );
        keys
    }
}

// The first eight rows follow the joypad bit order. Each input may have a
// second binding, including the two right shoulder buttons for fast-forward.
pub(super) const ACTIONS: [&str; 9] = [
    "Right",
    "Left",
    "Up",
    "Down",
    "A",
    "B",
    "Select",
    "Start",
    "Fast-forward",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Layout(pub [[Input; 2]; ACTIONS.len()]);

impl Default for Layout {
    fn default() -> Self {
        use Input::*;
        Self([
            [DPadRight, LeftRight],
            [DPadLeft, LeftLeft],
            [DPadUp, LeftUp],
            [DPadDown, LeftDown],
            [South, Unbound],
            [East, Unbound],
            [Select, Unbound],
            [Start, Unbound],
            [RightTrigger, RightTrigger2],
        ])
    }
}

pub(super) type Slot = (usize, usize);

impl Layout {
    pub fn binding(&self, (action, alt): Slot) -> Input {
        self.0[action][alt]
    }

    pub fn conflict(&self, target: Slot, input: Input) -> Option<Slot> {
        if input == Input::Unbound {
            return None;
        }
        self.0.iter().enumerate().find_map(|(i, row)| {
            row.iter()
                .enumerate()
                .find_map(|(j, &key)| ((i, j) != target && key == input).then_some((i, j)))
        })
    }

    pub fn assign(&mut self, target: Slot, input: Input) {
        if let Some((a, b)) = self.conflict(target, input) {
            self.0[a][b] = self.binding(target);
        }
        self.0[target.0][target.1] = input;
    }

    fn apply(&self, held: Held) -> (u8, bool) {
        let down = |keys: &[Input; 2]| keys.iter().any(|&key| held.contains(key));
        let mut state = 0xff;
        for (index, row) in self.0[..8].iter().enumerate() {
            if down(row) {
                state &= !(1 << index);
            }
        }
        (state, down(&self.0[8]))
    }
}

#[derive(Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Sample {
    pub held: [Held; 4],
    pub names: [Option<String>; 4],
    pub active: usize,
}

impl Sample {
    #[cfg(test)]
    pub fn preview(keys: &[Input]) -> Self {
        let mut sample = Self::default();
        sample.names[0] = Some("Gamepad".to_owned());
        for &key in keys {
            sample.held[0].hold(key);
        }
        sample
    }

    fn first_player(&self, multiplayer: bool) -> usize {
        if multiplayer { 0 } else { self.active }
    }

    fn gameplay(&self, layout: &Layout, multiplayer: bool) -> ([u8; 4], bool) {
        let mut states = [0xff; 4];
        let (state, fast) = layout.apply(self.held[self.first_player(multiplayer)]);
        states[0] = state;
        if multiplayer {
            for (slot, held) in states.iter_mut().zip(self.held).skip(1) {
                *slot = layout.apply(held).0;
            }
        }
        (states, fast)
    }
}

pub(super) struct GamepadInput {
    rumble: rumble::Rumble,
    pending: Option<u16>,
    gilrs: Gilrs,
    active: Option<GamepadId>,
    players: [Option<GamepadId>; 4],
}

impl GamepadInput {
    pub fn try_new() -> Option<Self> {
        let gilrs = Gilrs::new().ok()?;
        Some(Self {
            rumble: Default::default(),
            pending: None,
            gilrs,
            active: None,
            players: [None; 4],
        })
    }

    pub fn connected(&self) -> bool {
        self.players.iter().any(Option::is_some)
    }

    pub fn queue_rumble(&mut self, strength: Option<u16>) {
        self.pending = strength;
    }

    pub fn stop_rumble(&mut self) {
        self.pending = None;
        self.rumble.clear();
    }

    pub fn sample(&mut self, multiplayer: bool, layout: &Layout, rumble: bool) -> ([u8; 4], bool) {
        let sample = self.poll(false);
        if rumble {
            let target = self.players[sample.first_player(multiplayer)];
            self.rumble
                .update(&mut self.gilrs, target, self.pending.take());
        } else {
            self.stop_rumble();
        }
        sample.gameplay(layout, multiplayer)
    }

    pub fn poll(&mut self, names: bool) -> Sample {
        while let Some(ev) = self.gilrs.next_event() {
            // Stick drift, releases and connection notices must not steal the
            // active slot while a different player is holding a button.
            use gilrs::EventType;
            match ev.event {
                EventType::ButtonPressed(..) => self.active = Some(ev.id),
                EventType::AxisChanged(axis, v, _)
                    if matches!(
                        axis,
                        Axis::LeftStickX | Axis::LeftStickY | Axis::RightStickX | Axis::RightStickY
                    ) && v.abs() > DEAD_ZONE =>
                {
                    self.active = Some(ev.id)
                }
                // A change to the device list can make a previously ambiguous
                // controller identifiable (or the reverse) on macOS.
                EventType::Connected => self.rumble.clear(),
                EventType::Disconnected => {
                    self.rumble.clear();
                    if self.active == Some(ev.id) {
                        self.active = None;
                    }
                }
                _ => {}
            }
        }
        for slot in &mut self.players {
            if slot.is_some_and(|id| !self.gilrs.gamepad(id).is_connected()) {
                *slot = None
            }
        }
        for (id, _) in self.gilrs.gamepads().filter(|(_, gp)| gp.is_connected()) {
            if !self.players.contains(&Some(id))
                && let Some(slot) = self.players.iter_mut().find(|s| s.is_none())
            {
                *slot = Some(id);
            }
        }
        let active = self
            .active
            .and_then(|id| self.players.iter().position(|p| *p == Some(id)))
            .or_else(|| self.players.iter().position(Option::is_some))
            .unwrap_or(0);
        let mut sample = Sample {
            active,
            ..Sample::default()
        };
        for (i, id) in self.players.iter().enumerate() {
            let Some(id) = id else { continue };
            let gp = self.gilrs.gamepad(*id);
            if names {
                sample.names[i] = Some(gp.name().to_owned())
            }
            sample.held[i] = Held::read(
                |button| gp.button_data(button).is_some_and(|data| data.is_pressed()),
                |axis| gp.axis_data(axis).map_or(0., |data| data.value()),
            );
        }
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_config::UiConfig;
    use Input::*;

    fn sample(x: f32, y: f32, buttons: &[Button]) -> Held {
        Held::read(
            |key| buttons.contains(&key),
            |axis| match axis {
                Axis::LeftStickX => x,
                Axis::LeftStickY => y,
                _ => 0.,
            },
        )
    }

    #[test]
    fn stick_agrees_with_dpad_including_diagonals() {
        let layout = Layout::default();
        for (x, y, dpad, expected) in [
            (1., 0., Button::DPadRight, 0xfe),
            (-1., 0., Button::DPadLeft, 0xfd),
            (0., 1., Button::DPadUp, 0xfb),
            (0., -1., Button::DPadDown, 0xf7),
        ] {
            assert_eq!(layout.apply(sample(x, y, &[])), (expected, false));
            assert_eq!(layout.apply(sample(0., 0., &[dpad])), (expected, false));
        }
        assert_eq!(
            layout.apply(sample(DEAD_ZONE, -DEAD_ZONE, &[])),
            (255, false)
        );
        assert_eq!(layout.apply(sample(-0.6, 0.6, &[])), (0xf9, false));
        assert_eq!(
            layout.apply(sample(0.6, -0.6, &[Button::South])),
            (0xe6, false)
        );
    }

    #[test]
    fn a_capture_uses_an_edge_and_swap_preserves_the_alternate() {
        let mut layout = Layout::default();
        let held = sample(0., 0., &[Button::South]);
        assert_eq!(held.first_new(held), None);
        assert_eq!(held.first_new(Held::default()), Some(South));
        assert_eq!(layout.conflict((5, 0), South), Some((4, 0)));
        layout.assign((5, 0), South);
        assert_eq!(layout.binding((4, 0)), East);
        assert_eq!(layout.apply(held), (0xdf, false));
        layout.assign((5, 1), RightTrigger);
        assert_eq!(
            layout.apply(sample(0., 0., &[Button::RightTrigger])),
            (0xdf, false)
        );
        assert_eq!(
            layout.apply(sample(0., 0., &[Button::RightTrigger2])),
            (0xff, true)
        );
        layout.assign((5, 1), Unbound);
        assert_eq!(
            layout.apply(sample(0., 0., &[Button::RightTrigger])),
            (0xff, false)
        );
        let legacy: UiConfig = toml::from_str("sound_enabled = false").unwrap();
        assert_eq!(legacy.controller, Layout::default());
        let mut config = legacy;
        config.controller = layout;
        let saved: UiConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(saved.controller, layout);
        assert!(!saved.sound_enabled);
    }

    #[test]
    fn disconnect_releases_buttons_and_speed_without_reassigning_multiplayer() {
        let active = sample(0., 1., &[Button::RightTrigger2]);
        let layout = Layout::default();
        let mut s = Sample {
            active: 1,
            ..Sample::default()
        };
        s.held[1] = active;
        assert_eq!(s.gameplay(&layout, false), ([0xfb, 255, 255, 255], true));
        assert_eq!(s.gameplay(&layout, true), ([255, 0xfb, 255, 255], false));
        s.held[1] = Held::default();
        for multiplayer in [false, true] {
            assert_eq!(s.gameplay(&layout, multiplayer), ([255; 4], false));
        }
    }
}
