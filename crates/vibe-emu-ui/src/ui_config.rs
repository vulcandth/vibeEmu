use log::warn;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vibe_emu_frontend::firmware::BootFallback;

// Older profiles skipped startup when no file was configured. Keep the
// same firmware identity so their existing save states still load.
fn legacy_boot_fallback() -> BootFallback {
    BootFallback::Skip
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SerialPeripheralKind {
    #[default]
    None,
    MobileAdapter,
    LinkCable,
    FourPlayer,
    Printer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SerialConfig {
    pub peripheral: SerialPeripheralKind,
    pub link_host: String,
    pub link_port: String,
    pub room_host: String,
    pub room_port: String,
    #[serde(flatten)]
    pub mobile: vibe_emu_mobile::MobileSettings,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            peripheral: SerialPeripheralKind::None,
            link_host: "127.0.0.1".to_string(),
            link_port: "5000".to_string(),
            room_host: String::new(),
            room_port: "5001".to_string(),
            mobile: Default::default(),
        }
    }
}

pub use vibe_emu_frontend::machine::EmulationMode;

/// Stable ordering used by boot ROM settings, loaders and validation.
pub const BOOT_MODELS: [(&str, vibe_emu_core::hardware::Model); 7] = {
    use vibe_emu_core::hardware::{CgbRevision, DmgRevision, Model};
    [
        ("DMG", Model::Dmg(DmgRevision::RevB)),
        ("MGB", Model::Mgb),
        ("SGB", Model::Sgb),
        ("SGB2", Model::Sgb2),
        ("CGB", Model::Cgb(CgbRevision::RevE)),
        ("AGB0", Model::Agb0),
        ("AGB", Model::Agb),
    ]
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AxisFilter {
    #[default]
    Nearest,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayEffect {
    #[default]
    None,
    Scanlines,
    LcdGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VideoFilterConfig {
    pub horizontal: AxisFilter,
    pub vertical: AxisFilter,
    pub effect: DisplayEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WindowSize {
    #[serde(rename = "1x")]
    X1,
    #[serde(rename = "2x")]
    #[default]
    X2,
    #[serde(rename = "3x")]
    X3,
    #[serde(rename = "4x")]
    X4,
    #[serde(rename = "5x")]
    X5,
    #[serde(rename = "6x")]
    X6,
    #[serde(rename = "fullscreen")]
    Fullscreen,
    #[serde(rename = "fullscreen-stretched")]
    FullscreenStretched,
}

impl WindowSize {
    pub const SCALES: [Self; 6] = [Self::X1, Self::X2, Self::X3, Self::X4, Self::X5, Self::X6];

    pub fn from_scale(scale: usize) -> Self {
        Self::SCALES[scale.clamp(1, Self::SCALES.len()) - 1]
    }

    pub fn is_fullscreen(self) -> bool {
        matches!(self, Self::Fullscreen | Self::FullscreenStretched)
    }

    pub fn use_integer_scaling(self) -> bool {
        !matches!(self, Self::FullscreenStretched)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    #[cfg(not(target_os = "android"))]
    pub(crate) controller: crate::gamepad::Layout,
    pub(crate) cartridge_rumble: bool,
    pub output_device: Option<String>,
    pub debugger_colors: crate::ui::highlight::Colors,
    pub disassembly_columns: crate::disassembly::Columns,
    pub exceptions: crate::exceptions::Choices,
    pub dmg_revision: u8,
    pub cgb_revision: u8,
    pub dmg_palette: Option<[u32; 4]>,
    pub cgb_colors: vibe_emu_frontend::palette::CgbColors,
    pub preferences: vibe_emu_frontend::Preferences,
    pub pinned_roms: Vec<PathBuf>,
    pub screenshot_directory: Option<PathBuf>,
    #[serde(default = "legacy_boot_fallback")]
    pub boot_fallback: BootFallback,
    pub dmg_bootrom_path: Option<PathBuf>,
    pub cgb_bootrom_path: Option<PathBuf>,
    pub mgb_bootrom_path: Option<PathBuf>,
    pub sgb_bootrom_path: Option<PathBuf>,
    pub sgb2_bootrom_path: Option<PathBuf>,
    pub agb0_bootrom_path: Option<PathBuf>,
    pub agb_bootrom_path: Option<PathBuf>,
    pub show_sgb_border: bool,
    pub recent_roms: Vec<PathBuf>,
    pub window_size: WindowSize,
    last_windowed_size: WindowSize,
    pub sound_enabled: bool,
    pub emulation_mode: EmulationMode,
    pub video_filter: VideoFilterConfig,
    pub serial: SerialConfig,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            #[cfg(not(target_os = "android"))]
            controller: Default::default(),
            cartridge_rumble: true,
            output_device: None,
            debugger_colors: crate::ui::highlight::Colors::default(),
            disassembly_columns: Default::default(),
            exceptions: Default::default(),
            dmg_revision: 2,
            cgb_revision: 5,
            dmg_palette: None,
            cgb_colors: Default::default(),
            preferences: vibe_emu_frontend::Preferences::default(),
            pinned_roms: Vec::new(),
            screenshot_directory: None,
            boot_fallback: BootFallback::BuiltIn,
            dmg_bootrom_path: None,
            cgb_bootrom_path: None,
            mgb_bootrom_path: None,
            sgb_bootrom_path: None,
            sgb2_bootrom_path: None,
            agb0_bootrom_path: None,
            agb_bootrom_path: None,
            show_sgb_border: true,
            recent_roms: Vec::new(),
            window_size: WindowSize::default(),
            last_windowed_size: WindowSize::default(),
            sound_enabled: true,
            emulation_mode: EmulationMode::default(),
            video_filter: VideoFilterConfig::default(),
            serial: SerialConfig::default(),
        }
    }
}

impl UiConfig {
    /// Preserve the last fixed scale across both fullscreen modes and restarts.
    pub fn windowed_size(&self) -> WindowSize {
        if !self.window_size.is_fullscreen() {
            self.window_size
        } else if !self.last_windowed_size.is_fullscreen() {
            self.last_windowed_size
        } else {
            WindowSize::default()
        }
    }

    pub fn play_scale(&self) -> usize {
        let size = self.windowed_size();
        WindowSize::SCALES
            .iter()
            .position(|&s| s == size)
            .unwrap_or(1)
            + 1
    }

    /// The adjacent menu choices carry the shortcuts only in windowed Play.
    pub fn adjacent_scale(&self, increase: bool) -> Option<WindowSize> {
        if self.preferences.workspace != vibe_emu_frontend::Workspace::Play
            || self.window_size.is_fullscreen()
        {
            return None;
        }
        let i = self.play_scale() - 1;
        let next = if increase { i + 1 } else { i.checked_sub(1)? };
        WindowSize::SCALES.get(next).copied()
    }

    pub fn set_window_size(&mut self, size: WindowSize) {
        self.last_windowed_size = if size.is_fullscreen() {
            self.windowed_size()
        } else {
            size
        };
        self.window_size = size;
    }

    pub fn bootrom_paths(&self) -> [Option<PathBuf>; 7] {
        [
            self.dmg_bootrom_path.clone(),
            self.mgb_bootrom_path.clone(),
            self.sgb_bootrom_path.clone(),
            self.sgb2_bootrom_path.clone(),
            self.cgb_bootrom_path.clone(),
            self.agb0_bootrom_path.clone(),
            self.agb_bootrom_path.clone(),
        ]
    }

    pub fn set_bootrom_paths(&mut self, paths: [Option<PathBuf>; 7]) {
        [
            self.dmg_bootrom_path,
            self.mgb_bootrom_path,
            self.sgb_bootrom_path,
            self.sgb2_bootrom_path,
            self.cgb_bootrom_path,
            self.agb0_bootrom_path,
            self.agb_bootrom_path,
        ] = paths;
    }
}

pub fn default_ui_config_path() -> PathBuf {
    crate::desktop::paths::config("ui.toml")
}

pub fn load_from_file(path: &PathBuf) -> UiConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return UiConfig::default(),
    };

    match toml::from_str::<UiConfig>(&text) {
        Ok(mut cfg) => {
            cfg.preferences.normalize();
            cfg
        }
        Err(e) => {
            warn!(
                "Failed to parse UI config {}: {e}; using defaults",
                path.display()
            );
            UiConfig::default()
        }
    }
}

pub fn save_to_file(path: &PathBuf, cfg: &UiConfig) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let text = toml::to_string_pretty(cfg).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{cartridge::Cartridge, hardware::Model};

    #[test]
    fn older_filter_combinations_and_custom_palettes_round_trip() {
        use vibe_emu_frontend::palette::CgbColors;
        let previous = r#"
            dmg_palette = [42, 24, 12, 6]
            [video_filter]
            horizontal = "nearest"
            vertical = "linear"
            effect = "lcd-grid"
        "#;
        let mut config: UiConfig = toml::from_str(previous).unwrap();
        assert!(config.cartridge_rumble);
        assert_eq!(config.cgb_colors, CgbColors::Unfiltered);
        assert_eq!(config.dmg_palette, Some([42, 24, 12, 6]));
        assert_eq!(config.video_filter.horizontal, AxisFilter::Nearest);
        assert_eq!(config.video_filter.vertical, AxisFilter::Linear);
        assert_eq!(config.video_filter.effect, DisplayEffect::LcdGrid);
        for mode in [CgbColors::Lcd, CgbColors::DmgPalette, CgbColors::Unfiltered] {
            config.cgb_colors = mode;
            let saved: UiConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
            assert_eq!(saved.cgb_colors, mode);
            assert_eq!(saved.video_filter, config.video_filter);
            assert_eq!(saved.dmg_palette, config.dmg_palette);
        }
    }

    #[test]
    fn fullscreen_round_trip_preserves_the_fixed_scale() {
        for (i, size) in WindowSize::SCALES.into_iter().enumerate() {
            let mut cfg: UiConfig = toml::from_str(&format!("window_size = '{}x'", i + 1)).unwrap();
            assert_eq!(cfg.window_size, size);
            cfg.set_window_size(WindowSize::Fullscreen);
            cfg.set_window_size(WindowSize::FullscreenStretched);
            let loaded: UiConfig = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
            assert_eq!(loaded.windowed_size(), size);
            assert_eq!(loaded.play_scale(), i + 1);
            assert_eq!(WindowSize::from_scale(i + 1), size);
        }
        let legacy: UiConfig = toml::from_str("window_size = 'fullscreen'").unwrap();
        assert_eq!(legacy.play_scale(), 2);
        assert_eq!(WindowSize::from_scale(0), WindowSize::X1);
        assert_eq!(WindowSize::from_scale(20), WindowSize::X6);
    }

    #[test]
    fn old_settings_and_all_model_bootroms_round_trip() {
        let mut cfg: UiConfig = toml::from_str("dmg_bootrom_path = 'old-dmg.bin'\ncgb_bootrom_path = 'old-cgb.bin'\nemulation_mode = 'force-cgb-sgb'\n").unwrap();
        assert_eq!(cfg.emulation_mode, EmulationMode::ForceCgbSgb);
        assert_eq!(
            cfg.preferences.workspace,
            vibe_emu_frontend::Workspace::Play
        );
        assert_eq!((cfg.dmg_revision, cfg.cgb_revision), (2, 5));
        assert_eq!(cfg.preferences.volume, 100);
        assert!(cfg.dmg_palette.is_none());
        assert!(cfg.show_sgb_border);
        assert_eq!(cfg.boot_fallback, BootFallback::Skip);
        assert_eq!(UiConfig::default().boot_fallback, BootFallback::BuiltIn);
        cfg.boot_fallback = BootFallback::BuiltIn;
        assert_eq!(cfg.bootrom_paths()[4], Some(PathBuf::from("old-cgb.bin")));
        assert!(cfg.sgb_bootrom_path.is_none());
        let paths = BOOT_MODELS.map(|(label, _)| Some(PathBuf::from(format!("{label}.bin"))));
        cfg.set_bootrom_paths(paths.clone());
        cfg.emulation_mode = EmulationMode::CgbInitialSgbBorder;
        cfg.show_sgb_border = false;
        let restored: UiConfig = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(restored.bootrom_paths(), paths);
        assert_eq!(restored.boot_fallback, BootFallback::BuiltIn);
        assert_eq!(restored.emulation_mode, cfg.emulation_mode);
        assert!(!restored.show_sgb_border);
    }

    #[test]
    fn room_and_direct_cable_keep_independent_endpoints() {
        let mut cfg: SerialConfig = toml::from_str("link_port = '1234'").unwrap();
        assert_eq!(cfg.room_port, "5001");
        cfg.peripheral = SerialPeripheralKind::FourPlayer;
        cfg.room_host = "game-host".into();
        cfg.room_port = "5509".into();
        let saved: SerialConfig = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(saved.peripheral, SerialPeripheralKind::FourPlayer);
        assert_eq!(saved.link_host, "127.0.0.1");
        assert_eq!(saved.link_port, "1234");
        assert_eq!(saved.room_host, "game-host");
        assert_eq!(saved.room_port, "5509");
    }

    #[test]
    fn automatic_modes_honor_both_flags_and_licensee() {
        for cgb in [false, true] {
            for sgb in [false, true] {
                for licensee in [0, 0x33] {
                    let mut rom = vec![0; 0x8000];
                    rom[0x143] = if cgb { 0x80 } else { 0 };
                    rom[0x146] = if sgb { 3 } else { 0 };
                    rom[0x14b] = licensee;
                    let cart = Cartridge::from_bytes(rom);
                    assert_eq!(
                        EmulationMode::Auto.model(Some(&cart), Default::default()),
                        Model::from_cgb_flag(cgb)
                    );
                    assert_eq!(
                        EmulationMode::AutoPreferCgb.model(Some(&cart), Default::default()),
                        if !cgb && sgb && licensee == 0x33 {
                            Model::Sgb
                        } else {
                            Model::from_cgb_flag(cgb)
                        }
                    );
                    assert_eq!(
                        EmulationMode::AutoPreferSgb.model(Some(&cart), Default::default()),
                        if sgb && licensee == 0x33 {
                            Model::Sgb
                        } else {
                            Model::from_cgb_flag(cgb)
                        }
                    );
                }
            }
        }
    }
}
