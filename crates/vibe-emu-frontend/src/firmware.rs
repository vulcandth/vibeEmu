//! Startup firmware shared by the desktop and Android players.
//!
//! The core takes an optional byte vector. Keeping this choice in the
//! players leaves library users and the hardware accuracy harness in
//! control of exactly which image, if any, to run.

use serde::{Deserialize, Serialize};
use vibe_emu_core::{
    gameboy::{BootRomError, normalize_boot_rom},
    hardware::{CgbRevision, DmgRevision, Model},
};

/// What to do when a console has no user-provided boot ROM.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BootFallback {
    /// Run the original vibeEmu animation for the selected hardware.
    #[default]
    BuiltIn,
    /// Start at the cartridge entry point with simulated power-up state.
    Skip,
}

impl BootFallback {
    /// Select an image for one console, including a separate SGB border donor.
    ///
    /// A configured file always wins. An invalid file is an error so a game
    /// can never silently start with different firmware than the player chose.
    pub fn resolve(
        self,
        model: Model,
        file: Option<Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, BootRomError> {
        match (file, self) {
            (Some(bytes), _) => normalize_boot_rom(model, bytes).map(Some),
            (None, Self::BuiltIn) => Ok(Some(built_in(model).to_vec())),
            (None, Self::Skip) => Ok(None),
        }
    }
}

/// Original RGBDS firmware. Revisions with identical startup behavior
/// share an image. Color images include the $0100–$01ff cartridge gap.
pub const fn built_in(model: Model) -> &'static [u8] {
    match model {
        Model::Dmg(DmgRevision::Rev0) => include_bytes!("../firmware/prebuilt/dmg0.bin"),
        Model::Dmg(_) => include_bytes!("../firmware/prebuilt/dmg.bin"),
        Model::Mgb => include_bytes!("../firmware/prebuilt/mgb.bin"),
        Model::Sgb => include_bytes!("../firmware/prebuilt/sgb.bin"),
        Model::Sgb2 => include_bytes!("../firmware/prebuilt/sgb2.bin"),
        Model::Cgb(CgbRevision::Rev0) => include_bytes!("../firmware/prebuilt/cgb0.bin"),
        Model::Cgb(_) => include_bytes!("../firmware/prebuilt/cgb.bin"),
        Model::Agb0 => include_bytes!("../firmware/prebuilt/agb0.bin"),
        Model::Agb => include_bytes!("../firmware/prebuilt/agb.bin"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BootFallback::{BuiltIn, Skip};

    // These checks never execute the firmware. The separate check_firmware
    // example exercises startup with the project's own Cloudrise cartridge.
    #[test]
    fn external_images_take_precedence_and_errors_are_visible() {
        for fallback in [BuiltIn, Skip] {
            assert!(fallback.resolve(Model::Sgb, Some(vec![0; 257])).is_err());
            let file = vec![0x35; 256];
            assert_eq!(
                fallback.resolve(Model::Mgb, Some(file.clone())).unwrap(),
                Some(file)
            );
            let color = fallback
                .resolve(Model::Agb, Some(vec![42; 2048]))
                .unwrap()
                .unwrap();
            assert_eq!(&color[..256], &[42; 256]);
            assert_eq!(&color[256..512], &[0; 256]);
            assert_eq!(&color[512..], &[42; 1792]);
        }
    }

    #[test]
    fn layouts_leave_the_cartridge_header_visible() {
        for model in [
            Model::Dmg(DmgRevision::Rev0),
            Model::Dmg(DmgRevision::RevB),
            Model::Mgb,
            Model::Sgb,
            Model::Sgb2,
            Model::Cgb(CgbRevision::Rev0),
            Model::Cgb(CgbRevision::RevE),
            Model::Agb0,
            Model::Agb,
        ] {
            assert_eq!(Skip.resolve(model, None).unwrap(), None);
            let bytes = BuiltIn.resolve(model, None).unwrap().unwrap();
            assert_eq!(bytes, built_in(model));
            assert_eq!(&bytes[254..256], &[0xe0, 0x50]);
            assert_eq!(bytes.len(), if model.is_cgb() { 2304 } else { 256 });
            if model.is_cgb() {
                assert_eq!(&bytes[256..512], &[0; 256]);
            }
        }
    }
}
