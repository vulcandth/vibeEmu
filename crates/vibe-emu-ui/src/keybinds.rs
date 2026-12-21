use eframe::egui::Key;
use log::{info, warn};
use std::path::{Path, PathBuf};

pub fn default_keybinds_path() -> PathBuf {
    crate::desktop::paths::config("keybinds.toml")
}

/// The same rows describe the Controls page, the profile and gameplay input.
/// Keying by action preserves explicit shared bindings from existing files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebindTarget {
    Joypad(u8),
    Pause,
    FastForward,
    Screenshot,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub target: RebindTarget,
    pub label: &'static str,
    setting: &'static str,
    pub key: Option<Key>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBindings {
    pub rows: [Binding; 12],
}

impl Default for KeyBindings {
    fn default() -> Self {
        use RebindTarget::*;
        let rows = [
            (Joypad(0x04), "Up", "up", Some(Key::ArrowUp)),
            (Joypad(0x10), "A", "a", Some(Key::A)),
            (Joypad(0x08), "Down", "down", Some(Key::ArrowDown)),
            (Joypad(0x20), "B", "b", Some(Key::S)),
            (Joypad(0x02), "Left", "left", Some(Key::ArrowLeft)),
            (Joypad(0x40), "Select", "select", Some(Key::Tab)),
            (Joypad(0x01), "Right", "right", Some(Key::ArrowRight)),
            (Joypad(0x80), "Start", "start", Some(Key::Enter)),
            (Pause, "Pause / resume", "pause", Some(Key::P)),
            (Screenshot, "Screenshot", "screenshot", Some(Key::F12)),
            (
                FastForward,
                "Fast-forward",
                "fast_forward",
                Some(Key::Space),
            ),
            (Quit, "Quit", "quit", None),
        ]
        .map(|(target, label, setting, key)| Binding {
            target,
            label,
            setting,
            key,
        });
        Self { rows }
    }
}

impl KeyBindings {
    pub fn load_from_file(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    warn!(
                        "Failed to read keybinds file {}: {error}; using defaults",
                        path.display()
                    );
                }
                return Self::default();
            }
        };
        let mut bindings = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                warn!("Expected name = value in {}:{}", path.display(), n + 1);
                continue;
            };
            let Some(binding) = bindings
                .rows
                .iter_mut()
                .find(|row| row.setting == name.trim())
            else {
                warn!("Unknown binding '{name}' in {}:{}", path.display(), n + 1);
                continue;
            };
            let value = value.trim();
            if value.eq_ignore_ascii_case("Unbound") {
                binding.key = None;
            } else if let Some(key) = parse_key(value) {
                binding.key = Some(key);
            } else {
                warn!("Unknown key '{value}' in {}:{}", path.display(), n + 1);
            }
        }
        bindings
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        use std::fmt::Write as _;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = String::from("# vibeEmu keybinds configuration\n\n");
        for row in self.rows {
            if row.target == RebindTarget::Quit && row.key.is_none() {
                continue;
            }
            let value = row.key.map_or("Unbound", Key::name);
            writeln!(text, "{} = {value}", row.setting).unwrap();
        }
        std::fs::write(path, text)?;
        info!("Saved keybinds to {}", path.display());
        Ok(())
    }

    pub fn key(&self, target: RebindTarget) -> Option<Key> {
        self.rows.iter().find(|r| r.target == target)?.key
    }

    pub fn assign(&mut self, target: RebindTarget, key: Option<Key>) {
        if let Some(row) = self.rows.iter_mut().find(|r| r.target == target) {
            row.key = key;
        }
    }

    fn joypad_mask(&self, matches: impl Fn(Key) -> bool) -> u8 {
        let mut buttons = 0;
        for binding in &self.rows {
            if let RebindTarget::Joypad(mask) = binding.target
                && binding.key.is_some_and(&matches)
            {
                buttons |= mask;
            }
        }
        buttons
    }

    pub fn joypad_state(&self, input: &eframe::egui::InputState) -> u8 {
        !self.joypad_mask(|key| input.key_down(key))
    }

    /// A whole tap can arrive in one egui pass. Preserve its edges, including
    /// keys shared between two game buttons in an older bindings file.
    pub fn joypad_event(&self, state: u8, event: &eframe::egui::Event) -> u8 {
        let eframe::egui::Event::Key {
            key,
            pressed,
            modifiers,
            repeat: false,
            ..
        } = event
        else {
            return state;
        };
        if crate::shortcuts::command_modified(*modifiers) {
            return state;
        }
        let mask = self.joypad_mask(|k| k == *key);
        if *pressed {
            state & !mask
        } else {
            state | mask
        }
    }

    pub fn escape_quits(&self) -> bool {
        self.key(RebindTarget::Quit) == Some(Key::Escape)
    }
}

/// Use readable direction names even if an arrow glyph is missing.
pub fn caption(key: Key) -> &'static str {
    match key {
        Key::ShiftLeft => "Left Shift",
        Key::ShiftRight => "Right Shift",
        Key::ArrowUp => "Up arrow",
        Key::ArrowDown => "Down arrow",
        Key::ArrowLeft => "Left arrow",
        Key::ArrowRight => "Right arrow",
        k => k.symbol_or_name(),
    }
}

fn parse_key(raw: &str) -> Option<Key> {
    match raw {
        "ShiftLeft" | "LShift" => Some(Key::ShiftLeft),
        "ShiftRight" | "RShift" => Some(Key::ShiftRight),
        _ => Key::from_name(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accepted_key_has_a_stable_profile_name() {
        for &key in Key::ALL {
            let binding = key;
            assert_eq!(parse_key(binding.name()), Some(binding));
        }
        assert_eq!(parse_key("a"), Some(Key::A));
        assert_eq!(parse_key("LShift"), Some(Key::ShiftLeft));
    }

    #[test]
    fn left_and_right_shift_bindings_survive_restart_and_drive_distinct_buttons() {
        let profile = crate::test_profile();
        let path = profile.path().join("bindings.toml");
        let mut bindings = KeyBindings::default();
        bindings.assign(RebindTarget::Joypad(0x40), Some(Key::ShiftLeft));
        bindings.assign(RebindTarget::Joypad(0x80), Some(Key::ShiftRight));
        bindings.assign(RebindTarget::FastForward, Some(Key::ShiftRight));
        bindings.save_to_file(&path).unwrap();
        let restored = KeyBindings::load_from_file(&path);
        assert_eq!(
            restored.key(RebindTarget::Joypad(0x40)),
            Some(Key::ShiftLeft)
        );
        assert_eq!(
            restored.key(RebindTarget::Joypad(0x80)),
            Some(Key::ShiftRight)
        );
        assert_eq!(
            restored.key(RebindTarget::FastForward),
            Some(Key::ShiftRight)
        );
        let mut input = eframe::egui::InputState::default();
        input.keys_down.insert(Key::ShiftLeft);
        assert_eq!(restored.joypad_state(&input), 0xbf);
        input.keys_down.insert(Key::ShiftRight);
        assert_eq!(restored.joypad_state(&input), 0x3f);
        input.keys_down.remove(&Key::ShiftLeft);
        assert_eq!(restored.joypad_state(&input), 0x7f);
        input.keys_down.clear();
        assert_eq!(restored.joypad_state(&input), 0xff);
        assert_eq!(restored.key(RebindTarget::Joypad(0x10)), Some(Key::A));
    }

    #[test]
    fn escape_menu_default_and_explicit_legacy_quit_survive_round_trip() {
        let profile = crate::test_profile();
        let path = profile.path().join("bindings.toml");
        KeyBindings::default().save_to_file(&path).unwrap();
        assert!(
            KeyBindings::load_from_file(&path)
                .key(RebindTarget::Quit)
                .is_none()
        );
        std::fs::write(&path, "a = Q\nquit = Escape\n").unwrap();
        let bindings = KeyBindings::load_from_file(&path);
        assert!(bindings.key(RebindTarget::Quit).is_some());
        assert_eq!(bindings.key(RebindTarget::Quit), Some(Key::Escape));
        assert_eq!(bindings.key(RebindTarget::Joypad(0x10)), Some(Key::Q));
        bindings.save_to_file(&path).unwrap();
        assert!(
            KeyBindings::load_from_file(&path)
                .key(RebindTarget::Quit)
                .is_some()
        );
    }
}
