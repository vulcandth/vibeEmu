//! Inspect staged copies without installing them, attaching a save path or
//! advancing the current game. The library uses the same mapper and battery
//! validation as normal play.
use serde_json::{Value, json};
use std::path::Path;
use vibe_emu_core::cartridge::{BatteryClock, Cartridge};

pub(crate) fn inspect(rom: &Path, save: Option<&Path>) -> Result<Value, String> {
    let bytes = std::fs::read(rom).map_err(|_| "Could not read this game")?;
    let mut cart = Cartridge::try_from_bytes(bytes).map_err(|error| error.to_string())?;
    if let Some(path) = save {
        let bytes = std::fs::read(path).map_err(|_| "Could not read the battery save")?;
        check_save(&mut cart, &bytes)?;
    }

    Ok(json!({
        "title": cart.title(),
        "cgb": cart.supports_cgb(),
        "sgb": cart.supports_sgb(),
        "battery": cart.has_battery() || cart.has_rtc(),
        "rtc": cart.has_rtc(),
        "ram": cart.ram().len(),
    }))
}

fn check_save(cart: &mut Cartridge, bytes: &[u8]) -> Result<(), String> {
    if !cart.has_battery() && !cart.has_rtc() {
        return Err("This game does not use a battery save".into());
    }
    if bytes.is_empty() {
        return Err("The selected save is empty".into());
    }
    // File-backed cartridges also accept raw RAM with a separate .rtc.
    // Reject truncated files even though the loader can pad legacy saves.
    if cart.has_rtc() && cart.has_battery() && bytes.len() == cart.ram().len() {
        return Ok(());
    }
    cart.import_sav(bytes, BatteryClock::Emulated)
        .map_err(|error| format!("The save does not match this game. {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn cartridge(kind: u8) -> Cartridge {
        let mut image = vec![0; 0x8000];
        image[0x147] = kind;
        image[0x149] = 2;
        Cartridge::try_from_bytes(image).unwrap()
    }

    #[test]
    fn only_accepts_complete_battery_data_for_the_target() {
        let mut plain = cartridge(3);
        let ram = vec![0x55; 8192];
        assert!(check_save(&mut cartridge(0), &ram).is_err());
        assert!(check_save(&mut plain, &[]).is_err());
        assert!(check_save(&mut plain, &ram[..8191]).is_err());
        assert!(check_save(&mut plain, &ram).is_ok());
        let mut timer = cartridge(0x10);
        let clocked = timer.export_sav(SystemTime::UNIX_EPOCH).unwrap();
        assert!(check_save(&mut timer, &ram).is_ok());
        assert!(check_save(&mut timer, &clocked).is_ok());
        assert!(check_save(&mut timer, &clocked[..clocked.len() - 1]).is_err());
        assert!(check_save(&mut plain, &clocked).is_err());
    }
}
