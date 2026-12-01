//! Validated, recoverable player preferences. No emulation state is stored here.
use crate::{frontend::StateStore, video::Scale};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};
pub const ROOT: &str = "sdmc:/3ds/vibe-emu";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u8,
    pub system: crate::system::SystemSettings,
    pub scale: Scale,
    pub filter: crate::display_filter::Filter,
    pub sgb_border: bool,
    pub link_host: String,
    pub link_port: u16,
    pub volume: u8,
    pub muted: bool,
    pub mono: bool,
    pub state_slot: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            system: Default::default(),
            scale: Scale::FullHeight,
            filter: Default::default(),
            sgb_border: true,
            link_host: "192.168.1.2".into(),
            link_port: 5000,
            volume: 100,
            muted: false,
            mono: false,
            state_slot: 0,
        }
    }
}
impl Settings {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || self.volume > 100
            || self.state_slot >= 10
            || self.link_port == 0
            || self.link_host.parse::<std::net::Ipv4Addr>().is_err()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsupported or invalid settings",
            ));
        }
        self.system.validate()
    }
    pub fn load(root: &Path) -> io::Result<Self> {
        let store = StateStore::preferences(root);
        if !store.exists() {
            return Ok(Self::default());
        }
        let settings: Self = serde_json::from_slice(&store.load()?)?;
        settings.validate()?;
        Ok(settings)
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        self.validate()?;
        StateStore::preferences(root).save(&serde_json::to_vec(self)?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_preferences_migrate_and_new_choices_round_trip() {
        let old: Settings =
            serde_json::from_str(r#"{"version":1,"volume":60,"scale":"Native","state_slot":3}"#)
                .unwrap();
        assert_eq!(old.system, Default::default());
        assert_eq!(old.filter, Default::default());
        assert!(old.sgb_border);
        assert_eq!(old.volume, 60);
        assert_eq!(old.state_slot, 3);
        let mut new = old;
        new.system.hardware = crate::system::Hardware::Agb;
        new.system.agb_original = true;
        new.system.boot_roms[5] = Some("my-agb0.bin".into());
        new.filter = crate::display_filter::Filter::LcdGrid;
        new.sgb_border = false;
        new.link_host = "10.0.0.38".into();
        new.link_port = 15002;
        new.validate().unwrap();
        assert_eq!(
            new,
            serde_json::from_slice::<Settings>(&serde_json::to_vec(&new).unwrap()).unwrap()
        );
        new.link_port = 0;
        assert!(new.validate().is_err());
    }
    #[test]
    fn settings_survive_interrupted_write_and_reject_invalid_values() {
        let root = std::env::temp_dir().join(format!("vibe-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut s = Settings::load(&root).unwrap();
        s.volume = 60;
        s.scale = Scale::Native;
        s.save(&root).unwrap();
        s.volume = 30;
        s.save(&root).unwrap();
        std::fs::write(root.join("preferences-0.state"), b"partial third write").unwrap();
        assert_eq!(Settings::load(&root).unwrap(), s);
        s.volume = 101;
        assert!(s.save(&root).is_err());
        s.volume = 50;
        s.state_slot = 10;
        assert!(s.save(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
