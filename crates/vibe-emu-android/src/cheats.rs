use super::EmulatorHandle;
use serde_json::{Value, json};
use vibe_emu_frontend::cheats;

impl EmulatorHandle {
    pub(crate) fn cheat_operation(&mut self, request: &str) -> Result<Value, String> {
        if !self
            .achievements
            .rules()
            .allows(vibe_emu_frontend::Action::Cheats)
        {
            return Err("Cheats are disabled in Hardcore mode.".into());
        }
        if self.gb.cartridge().is_none() {
            return Err("Open a game first.".into());
        }
        let invalid = "Invalid cheat request.";
        let data = serde_json::from_str::<Value>(request).map_err(|_| invalid)?;
        match data["op"].as_str() {
            Some("list") => self.cheats.synchronize(&self.gb),
            Some("check") => {
                let codes = data["codes"].as_str().ok_or(invalid)?;
                return Ok(json!(cheats::describe(&self.gb, codes)?));
            }
            Some("reload") => self.cheats.reload(&mut self.gb)?,
            _ => {
                let edit = serde_json::from_value(data).map_err(|_| invalid)?;
                self.cheats.change(&mut self.gb, edit)?;
            }
        }
        Ok(json!({"list": self.cheats.list(), "problem": self.cheats.problem()}))
    }
}
