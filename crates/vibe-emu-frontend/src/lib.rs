//! Shared frontend preferences, firmware, save states and network link play.
//! Applications own the windows and machines, and opt in to each service.
pub mod achievement_memory;
pub mod audio;
pub mod cheats;
pub mod firmware;
pub mod image;
pub mod input;
pub mod machine;
pub mod network_link;
pub mod palette;
pub mod prints;
pub mod states;
pub mod storage;

use serde::{Deserialize, Serialize};

/// Player version supplied by a packaging workflow or the Android app.
/// Local Cargo builds fall back to the calling crate's version.
pub const PACKAGED_VERSION: Option<&str> = option_env!("VIBEEMU_APP_VERSION");

/// Desktop workspaces share one emulation session.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Workspace {
    #[default]
    Play,
    Develop,
}

/// Actions available through menus, keyboard shortcuts, and controllers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenRom,
    ReloadRom,
    CloseRom,
    TogglePause,
    Reset,
    Screenshot,
    SaveStates,
    Cheats,
    QuickSave,
    QuickLoad,
    UndoLoad,
    ToggleMute,
    ToggleFullscreen,
    PictureOnly,
    IncreaseScale,
    DecreaseScale,
    ToggleMenu,
    Settings,
    Help,
    About,
    Play,
    Develop,
    Quit,
    RunNoBreak,
    StepInto,
    StepOver,
    StepOut,
    StepFrame,
    RunToCursor,
    RunToCursorNoBreak,
    JumpToCursor,
    CallCursor,
    JumpStack,
    ToggleBreakpoint,
    EditBreakpoint,
    GoToAddress,
    FindMemory,
    ReloadSymbols,
}

impl Action {
    /// Commands belonging to the desktop debugger.
    pub const fn is_debugger(self) -> bool {
        matches!(
            self,
            Self::RunNoBreak
                | Self::StepInto
                | Self::StepOver
                | Self::StepOut
                | Self::StepFrame
                | Self::RunToCursor
                | Self::RunToCursorNoBreak
                | Self::JumpToCursor
                | Self::CallCursor
                | Self::JumpStack
                | Self::ToggleBreakpoint
                | Self::EditBreakpoint
                | Self::GoToAddress
                | Self::FindMemory
                | Self::ReloadSymbols
        )
    }
    /// Whether this action needs a ROM that has finished loading.
    pub const fn requires_game(self) -> bool {
        self.is_debugger()
            || matches!(
                self,
                Self::ReloadRom
                    | Self::CloseRom
                    | Self::TogglePause
                    | Self::Reset
                    | Self::PictureOnly
                    | Self::Screenshot
                    | Self::SaveStates
                    | Self::Cheats
                    | Self::QuickSave
                    | Self::QuickLoad
                    | Self::UndoLoad
            )
    }

    /// Check whether the current session accepts the action. Opening a ROM
    /// only requires the previous load to have finished.
    pub const fn available(self, loaded: bool, loading: bool) -> bool {
        if matches!(self, Self::OpenRom) {
            !loading
        } else {
            !self.requires_game() || (loaded && !loading)
        }
    }
}

/// Settings sections in the order shown by the desktop app.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    #[default]
    General,
    System,
    Video,
    Audio,
    Controls,
    Capture,
    Peripherals,
    Files,
    Developer,
    Exceptions,
}

/// Input pages use the same search terms for filtering and navigation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ControlsPage {
    #[default]
    Keyboard,
    Controller,
}

impl ControlsPage {
    fn matches(self, query: &str) -> bool {
        let terms = match self {
            Self::Keyboard => "keyboard keybind shortcut hotkey",
            Self::Controller => {
                "controller gamepad joypad button stick d-pad trigger test cartridge rumble vibration"
            }
        };
        query.split_whitespace().all(|word| {
            let word = word.to_lowercase();
            "controls input binding rebind remap".contains(&word) || terms.contains(&word)
        })
    }

    /// Leave the current page alone for searches such as "input" that
    /// describe both pages, or searches outside the Controls section.
    pub fn for_search(query: &str) -> Option<Self> {
        match (
            Self::Keyboard.matches(query),
            Self::Controller.matches(query),
        ) {
            (true, false) => Some(Self::Keyboard),
            (false, true) => Some(Self::Controller),
            _ => None,
        }
    }
}

impl SettingsCategory {
    /// All sections in display order.
    pub const ALL: [Self; 10] = [
        Self::General,
        Self::System,
        Self::Video,
        Self::Audio,
        Self::Controls,
        Self::Capture,
        Self::Peripherals,
        Self::Files,
        Self::Developer,
        Self::Exceptions,
    ];

    /// Display name used both in navigation and in search.
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::System => "System & Boot",
            Self::Video => "Video & Colors",
            Self::Audio => "Audio",
            Self::Controls => "Controls",
            Self::Capture => "Capture",
            Self::Peripherals => "Peripherals",
            Self::Files => "Files",
            Self::Developer => "Developer",
            Self::Exceptions => "Exceptions",
        }
    }

    /// Match every word against the section name or its keywords, ignoring
    /// case. An empty search matches every section.
    pub fn matches(self, query: &str) -> bool {
        let keywords = match self {
            Self::General => {
                "theme appearance dark light focus pause status fullscreen speed fast forward fast-forward unlimited uncapped interface scale zoom background"
            }
            Self::System => {
                "model hardware revision boot rom startup firmware animation built-in skip bios reset reload cgb dmg sgb agb mgb"
            }
            Self::Video => {
                "palette game boy color cgb dmg monochrome shades unfiltered sampling filter border lcd grid screen effect scanlines sgb nearest neighbor horizontal vertical blur bilinear"
            }
            Self::Audio => {
                "sound mute volume mono stereo device output system default headphones speakers fast-forward speed up keep pitch"
            }
            Self::Controls => {
                return ControlsPage::Keyboard.matches(query)
                    || ControlsPage::Controller.matches(query);
            }
            Self::Capture => "screenshot png capture directory folder",
            Self::Peripherals => {
                "serial printer gallery link cable four player room dmg-07 dmg07 mobile adapter network dns relay"
            }
            Self::Files => {
                "recent pinned rom files directory settings configuration save states path folders"
            }
            Self::Developer => {
                "debugger symbols watchpoint syntax color highlight disassembly columns address bank prefix instruction bytes hex value hints vram workspace"
            }
            Self::Exceptions => {
                "debugger break on breakpoint pause source ld b,b opcode halt bug cpu invalid inaccessible vram oam dma lcd vblank inc dec echo uninitialized wram hram locked ram mbc mapper cartridge sgb transfer packet"
            }
        };
        let haystack = format!("{} {keywords}", self.label()).to_lowercase();
        query
            .split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }
}

/// Color scheme. `System` follows the platform preference.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Persistent interface, playback and input settings. Missing fields take
/// their default values. Call [`Self::normalize`] after deserialization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub version: u32,
    pub workspace: Workspace,
    pub theme: Theme,
    pub ui_scale: f32,
    pub pause_on_focus_loss: bool,
    /// Count elapsed wall time when restoring a state with a cartridge RTC.
    pub keep_clock_running_on_load: bool,
    pub background_controllers: bool,
    pub volume: u8,
    pub mono: bool,
    /// Audio above normal speed, including unlimited fast-forward.
    /// Older settings with `mute_fast_forward = true` retain their mute.
    #[serde(
        alias = "mute_fast_forward",
        deserialize_with = "audio::FastForwardAudio::preference"
    )]
    pub fast_forward_audio: audio::FastForwardAudio,
    pub speed_percent: u16,
    pub fast_forward_percent: u16,
    /// Run without a pacing deadline only while fast-forward is held.
    /// The saved percentage remains available when the limit is restored.
    pub fast_forward_unlimited: bool,
    pub show_status: bool,
    pub double_click_fullscreen: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            workspace: Workspace::Play,
            theme: Theme::System,
            ui_scale: 1.0,
            pause_on_focus_loss: false,
            keep_clock_running_on_load: true,
            background_controllers: false,
            volume: 100,
            mono: false,
            fast_forward_audio: audio::FastForwardAudio::default(),
            speed_percent: 100,
            fast_forward_percent: 200,
            fast_forward_unlimited: false,
            show_status: true,
            double_click_fullscreen: true,
        }
    }
}

impl Preferences {
    /// Clamp the UI scale to 0.75–2.5 (or reset a nonfinite scale to 1),
    /// volume to 100%, speed to 1–400% and fast-forward to 100–1000%.
    pub fn normalize(&mut self) {
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.75, 2.5)
        } else {
            1.0
        };
        self.volume = self.volume.min(100);
        self.speed_percent = self.speed_percent.clamp(1, 400);
        self.fast_forward_percent = self.fast_forward_percent.clamp(100, 1000);
    }
}

/// Cancel opposite directions in an active-high button mask. Bits 0–1
/// represent the horizontal pair and bits 2–3 the vertical pair. The
/// four action buttons pass through unchanged.
///
/// ```
/// use vibe_emu_frontend::neutralize_opposites;
///
/// // Keep A and Up when Left and Right are pressed together.
/// assert_eq!(neutralize_opposites(0b0001_0111), 0b0001_0100);
/// ```
pub const fn neutralize_opposites(mut state: u8) -> u8 {
    if state & 3 == 3 {
        state &= !3;
    }
    if state & 12 == 12 {
        state &= !12;
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_forward_audio_preserves_saved_mute_and_round_trips_all_modes() {
        use audio::FastForwardAudio::*;
        for (muted, expected) in [(true, Mute), (false, KeepPitch)] {
            let old = format!("mute_fast_forward = {muted}\nvolume = 17");
            let p: Preferences = toml::from_str(&old).unwrap();
            assert_eq!(p.fast_forward_audio, expected);
            assert_eq!(p.volume, 17);
        }
        for mode in [KeepPitch, SpeedUp, Mute] {
            let p = Preferences {
                fast_forward_audio: mode,
                ..Preferences::default()
            };
            let text = toml::to_string(&p).unwrap();
            assert!(!text.contains("mute_fast_forward"));
            assert_eq!(toml::from_str::<Preferences>(&text).unwrap(), p);
            assert_eq!(audio::FastForwardAudio::from_id(mode as u8), mode);
        }
    }

    #[test]
    fn migrations_and_invalid_preferences() {
        let mut p: Preferences =
            toml::from_str("volume = 250\nspeed_percent = 0\nui_scale = nan").unwrap();
        p.normalize();
        assert_eq!(p.workspace, Workspace::Play);
        assert!(!p.fast_forward_unlimited);
        assert!(p.keep_clock_running_on_load);
        p.keep_clock_running_on_load = false;
        p.fast_forward_unlimited = true;
        assert_eq!(p.fast_forward_audio, audio::FastForwardAudio::KeepPitch);
        p.fast_forward_audio = audio::FastForwardAudio::SpeedUp;
        assert_eq!((p.volume, p.speed_percent, p.ui_scale), (100, 1, 1.0));
        assert_eq!(
            toml::from_str::<Preferences>(&toml::to_string(&p).unwrap()).unwrap(),
            p
        );
    }
    #[test]
    fn input_and_command_boundaries() {
        assert_eq!(neutralize_opposites(0xff), 0xf0);
        assert_eq!(neutralize_opposites(0x95), 0x95);
        assert!(!Action::Reset.available(false, false));
        assert!(!Action::Cheats.available(false, false));
        assert!(!Action::Cheats.available(true, true));
        assert!(Action::Cheats.available(true, false));
        assert!(!Action::OpenRom.available(true, true));
        assert!(Action::Settings.available(false, true));
        assert!(SettingsCategory::System.matches("boot model"));
        assert!(SettingsCategory::General.matches("FAST-forward speed"));
        for option in [
            "Vertical blur",
            "Game Boy Color LCD",
            "Unfiltered",
            "Screen effect",
            "LCD grid",
        ] {
            assert!(SettingsCategory::Video.matches(option), "{option}");
        }
        for option in ["Fast-forward", "Keep pitch", "Speed up audio", "Mute"] {
            assert!(SettingsCategory::Audio.matches(option), "{option}");
        }
        assert!(SettingsCategory::Controls.matches("gamepad stick"));
        for query in ["test CONTROLLER", "Cartridge rumble", "vibration"] {
            assert!(SettingsCategory::Controls.matches(query));
            assert_eq!(
                ControlsPage::for_search(query),
                Some(ControlsPage::Controller)
            );
        }
        assert_eq!(
            ControlsPage::for_search("shortcut"),
            Some(ControlsPage::Keyboard)
        );
        assert_eq!(ControlsPage::for_search("remap"), None);
        assert!(SettingsCategory::Audio.matches("output device"));
        assert!(SettingsCategory::Peripherals.matches("four player"));
        assert!(SettingsCategory::Peripherals.matches("DMG-07 room"));
        assert!(SettingsCategory::Developer.matches("syntax color"));
        assert!(SettingsCategory::Exceptions.matches("break on VRAM"));
        assert!(SettingsCategory::Files.matches("save states"));
        assert!(!SettingsCategory::Audio.matches("boot"));
    }
}
