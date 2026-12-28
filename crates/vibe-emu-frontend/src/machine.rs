//! Cartridge selection and startup shared by the desktop and Android players.
//!
//! File handling stays in the calling player. Only the selected console and,
//! when needed, the temporary Super Game Boy read their startup images.

use serde::{Deserialize, Serialize};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

/// Hardware preference before inspecting a game's CGB and SGB flags.
/// The serialized names are part of the desktop settings format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum EmulationMode {
    /// Use DMG or CGB, even for cartridges with Super Game Boy enhancements.
    #[default]
    Auto,
    /// Prefer color over SGB, then fall back to DMG.
    AutoPreferCgb,
    /// Prefer SGB over color, then fall back to DMG.
    AutoPreferSgb,
    ForceDmg,
    ForceCgb,
    /// Run the color game while accepting live Super Game Boy commands.
    ForceCgbSgb,
    /// Use the first border from a separate SGB boot, then run the color game.
    CgbInitialSgbBorder,
    ForceMgb,
    ForceSgb,
    ForceSgb2,
    ForceAgb0,
    ForceAgb,
}

/// Compact hardware name for save-state rows and compatibility messages.
pub fn model_label(model: Model) -> String {
    match model {
        Model::Dmg(rev) => format!("DMG-{}", format!("{rev:?}").trim_start_matches("Rev")),
        Model::Cgb(rev) => format!("CGB-{}", format!("{rev:?}").trim_start_matches("Rev")),
        other => format!("{other:?}").to_uppercase(),
    }
}

/// Build the text previewed and copied by both players. Pass the packaged
/// app version and a renderer name, never a device name or a GPU driver dump.
/// The machine contributes only its actual model, even in automatic mode.
pub fn troubleshooting(version: &str, renderer: &str, model: Option<Model>) -> String {
    use std::env::consts::{ARCH, OS};
    let platform = match OS {
        "android" => "Android",
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    let model = model.map_or_else(|| "No game loaded".to_owned(), model_label);
    let core = vibe_emu_core::VERSION;
    format!(
        "vibeEmu {version}\nvibe-emu-core {core}\n{platform} ({ARCH})\nRenderer: {renderer}\nModel: {model}"
    )
}

/// Revisions for the two console families with selectable hardware timing.
/// Android historically used the core defaults (DMG-C and CGB-E). The desktop
/// passes its saved indices, including its own default DMG-B.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Revisions {
    pub dmg: DmgRevision,
    pub cgb: CgbRevision,
}

impl Revisions {
    /// Decode saved menu indices. Preserve the desktop's handling of an
    /// out-of-range index by selecting the last revision of that family.
    pub const fn from_indices(dmg: u8, cgb: u8) -> Self {
        Self {
            dmg: match dmg {
                0 => DmgRevision::Rev0,
                1 => DmgRevision::RevA,
                2 => DmgRevision::RevB,
                _ => DmgRevision::RevC,
            },
            cgb: match cgb {
                0 => CgbRevision::Rev0,
                1 => CgbRevision::RevA,
                2 => CgbRevision::RevB,
                3 => CgbRevision::RevC,
                4 => CgbRevision::RevD,
                _ => CgbRevision::RevE,
            },
        }
    }
}

/// Which boot override to use when a launch involves two machines.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BootTarget {
    Game,
    Border,
}

/// A ready machine. A game without a usable SGB border still runs in color.
pub struct Startup {
    pub machine: Box<GameBoy>,
    pub border_missing: bool,
}

impl EmulationMode {
    /// Decode the Android preference and JNI protocol. The numbers predate
    /// the desktop menu order and must stay stable across app updates.
    pub const fn from_android_id(id: i32) -> Self {
        match id {
            1 => Self::ForceDmg,
            2 => Self::ForceCgb,
            3 => Self::ForceMgb,
            4 => Self::ForceSgb,
            5 => Self::ForceSgb2,
            6 => Self::ForceAgb0,
            7 => Self::ForceAgb,
            8 => Self::ForceCgbSgb,
            9 => Self::CgbInitialSgbBorder,
            10 => Self::AutoPreferCgb,
            11 => Self::AutoPreferSgb,
            _ => Self::Auto,
        }
    }

    /// Choose the console, using the cartridge parser's interpretation of
    /// the header, including the licensee check required for SGB support.
    pub fn model(self, cart: Option<&Cartridge>, revisions: Revisions) -> Model {
        let color = cart.is_some_and(Cartridge::supports_cgb);
        let enhanced = cart.is_some_and(Cartridge::supports_sgb);
        match self {
            Self::AutoPreferSgb if enhanced => Model::Sgb,
            Self::AutoPreferCgb if enhanced && !color => Model::Sgb,
            Self::Auto | Self::AutoPreferCgb | Self::AutoPreferSgb if color => {
                Model::Cgb(revisions.cgb)
            }
            Self::Auto | Self::AutoPreferCgb | Self::AutoPreferSgb | Self::ForceDmg => {
                Model::Dmg(revisions.dmg)
            }
            Self::ForceCgb | Self::ForceCgbSgb | Self::CgbInitialSgbBorder => {
                Model::Cgb(revisions.cgb)
            }
            Self::ForceMgb => Model::Mgb,
            Self::ForceSgb => Model::Sgb,
            Self::ForceSgb2 => Model::Sgb2,
            Self::ForceAgb0 => Model::Agb0,
            Self::ForceAgb => Model::Agb,
        }
    }

    /// Start a game or an empty console with a caller-supplied firmware resolver.
    ///
    /// Resolve the donor only for a dual-mode game that can actually supply a
    /// border. Missing a border is harmless. A bad firmware file is an error.
    /// Run this on the player's loader thread, which has room for a second machine.
    pub fn start(
        self,
        cart: Option<Cartridge>,
        revisions: Revisions,
        mut firmware: impl FnMut(Model, BootTarget) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<Startup, String> {
        let model = self.model(cart.as_ref(), revisions);
        let needs_border = self == Self::CgbInitialSgbBorder
            && cart
                .as_ref()
                .is_some_and(|c| c.supports_cgb() && c.supports_sgb());
        let boot = firmware(model, BootTarget::Game)?;
        // Avoid moving large machine values across the window or JNI boundary.
        let mut machine = match cart {
            Some(cart) => {
                Box::new(GameBoy::with_cartridge(model, cart, boot).map_err(|e| e.to_string())?)
            }
            None => Box::new(GameBoy::from_boot_rom(model, boot).map_err(|e| e.to_string())?),
        };
        if self == Self::ForceCgbSgb {
            machine.enable_sgb_extensions();
        }
        let border_missing = if needs_border {
            let donor = firmware(Model::Sgb, BootTarget::Border)?;
            !machine.borrow_sgb_border(donor.as_deref(), 600)
        } else {
            false
        };
        Ok(Startup {
            machine,
            border_missing,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_only_identifies_the_build_renderer_and_model() {
        let report = troubleshooting("0.0.1-preview.6", "OpenGL", Some(Model::Sgb2));
        let lines: Vec<_> = report.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "vibeEmu 0.0.1-preview.6");
        assert_eq!(
            lines[1],
            format!("vibe-emu-core {}", vibe_emu_core::VERSION)
        );
        assert!(lines[2].ends_with(&format!("({})", std::env::consts::ARCH)));
        assert_eq!(&lines[3..], ["Renderer: OpenGL", "Model: SGB2"]);
        assert!(troubleshooting("0.0.1", "Canvas", None).ends_with("No game loaded"));
    }

    fn cartridge(cgb: bool, sgb: bool, licensee: u8) -> Cartridge {
        let mut rom = vec![0; 0x8000];
        rom[0x100..=0x101].copy_from_slice(&[0x18, 0xfe]);
        rom[0x143] = if cgb { 0x80 } else { 0 };
        rom[0x146] = if sgb { 3 } else { 0 };
        rom[0x14b] = licensee;
        Cartridge::from_bytes(rom)
    }

    #[test]
    fn automatic_modes_honor_both_flags_licensee_and_revisions() {
        for cgb in [false, true] {
            for sgb in [false, true] {
                for licensee in [0, 0x33] {
                    let cart = cartridge(cgb, sgb, licensee);
                    let enhanced = sgb && licensee == 0x33;
                    let revisions = Revisions::from_indices(1, 4);
                    let select = |mode: EmulationMode| mode.model(Some(&cart), revisions);
                    let native = if cgb {
                        Model::Cgb(CgbRevision::RevD)
                    } else {
                        Model::Dmg(DmgRevision::RevA)
                    };
                    assert_eq!(select(EmulationMode::Auto), native);
                    assert_eq!(
                        select(EmulationMode::AutoPreferCgb),
                        if !cgb && enhanced { Model::Sgb } else { native }
                    );
                    assert_eq!(
                        select(EmulationMode::AutoPreferSgb),
                        if enhanced { Model::Sgb } else { native }
                    );
                }
            }
        }
    }

    #[test]
    fn firmware_resolver_receives_the_actual_revision() {
        let revisions = Revisions::from_indices(0, 0);
        for (id, model) in [
            (1, Model::Dmg(DmgRevision::Rev0)),
            (2, Model::Cgb(CgbRevision::Rev0)),
            (3, Model::Mgb),
            (4, Model::Sgb),
            (5, Model::Sgb2),
            (6, Model::Agb0),
            (7, Model::Agb),
            (8, Model::Cgb(CgbRevision::Rev0)),
            (9, Model::Cgb(CgbRevision::Rev0)),
        ] {
            let started = EmulationMode::from_android_id(id)
                .start(None, revisions, |m, role| {
                    assert_eq!((m, role), (model, BootTarget::Game));
                    Ok(None)
                })
                .unwrap();
            assert_eq!(started.machine.model(), model);
            assert!(!started.border_missing);
        }
        assert_eq!(Revisions::from_indices(255, 255), Revisions::default());
    }

    #[test]
    fn only_dual_mode_border_capture_loads_a_separate_sgb_boot() {
        for cgb in [false, true] {
            for sgb in [false, true] {
                let mut calls = Vec::new();
                let result = EmulationMode::CgbInitialSgbBorder.start(
                    Some(cartridge(cgb, sgb, 0x33)),
                    Revisions::default(),
                    |m, target| {
                        calls.push((m, target));
                        if target == BootTarget::Border {
                            Err("missing donor".into())
                        } else {
                            Ok(None)
                        }
                    },
                );
                assert_eq!(calls[0], (Model::Cgb(CgbRevision::RevE), BootTarget::Game));
                if cgb && sgb {
                    assert_eq!(calls[1], (Model::Sgb, BootTarget::Border));
                    assert_eq!(result.err().as_deref(), Some("missing donor"));
                } else {
                    assert_eq!(calls.len(), 1);
                    assert!(!result.unwrap().border_missing);
                }
            }
        }
    }
}
