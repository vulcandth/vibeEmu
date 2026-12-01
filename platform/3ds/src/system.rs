//! Player-selected machine identity and boot ROMs. Changes apply at reset/load.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

pub const BOOT_ROOT: &str = "sdmc:/3ds/vibe-emu/bootroms";
pub const BOOT_FAMILIES: [&str; 7] = ["DMG", "MGB", "SGB", "SGB2", "CGB", "AGB0", "AGB"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hardware {
    #[default]
    Auto,
    Dmg,
    Mgb,
    Sgb,
    Sgb2,
    Cgb,
    Agb,
}
impl Hardware {
    pub const ALL: [Self; 7] = [
        Self::Auto,
        Self::Dmg,
        Self::Mgb,
        Self::Sgb,
        Self::Sgb2,
        Self::Cgb,
        Self::Agb,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Dmg => "Game Boy",
            Self::Mgb => "Pocket / Light",
            Self::Sgb => "Super Game Boy",
            Self::Sgb2 => "Super Game Boy 2",
            Self::Cgb => "Game Boy Color",
            Self::Agb => "Advance (GB/GBC)",
        }
    }
    pub fn cycle(self, backwards: bool) -> Self {
        let i = Self::ALL.iter().position(|h| *h == self).unwrap();
        Self::ALL[(i + if backwards { 6 } else { 1 }) % 7]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemSettings {
    pub hardware: Hardware,
    pub dmg_revision: DmgRevision,
    pub cgb_revision: CgbRevision,
    /// AGB0 is the original GB-compatibility boot variant; AGB is revised.
    pub agb_original: bool,
    /// Basenames under BOOT_ROOT; None uses the core's post-boot state.
    pub boot_roms: [Option<String>; 7],
}
impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            hardware: Hardware::Auto,
            dmg_revision: DmgRevision::default(),
            cgb_revision: CgbRevision::default(),
            agb_original: false,
            boot_roms: Default::default(),
        }
    }
}
impl SystemSettings {
    pub fn cycle_dmg_revision(&mut self, backwards: bool) {
        use DmgRevision::*;
        let values = [Rev0, RevA, RevB, RevC];
        let i = values.iter().position(|v| *v == self.dmg_revision).unwrap();
        self.dmg_revision = values[(i + if backwards { 3 } else { 1 }) % 4];
    }
    pub fn cycle_cgb_revision(&mut self, backwards: bool) {
        use CgbRevision::*;
        let values = [Rev0, RevA, RevB, RevC, RevD, RevE];
        let i = values.iter().position(|v| *v == self.cgb_revision).unwrap();
        self.cgb_revision = values[(i + if backwards { 5 } else { 1 }) % 6];
    }
    pub fn validate(&self) -> io::Result<()> {
        for name in self.boot_roms.iter().flatten() {
            if name.is_empty()
                || name.len() > 200
                || name == "."
                || name == ".."
                || name.contains(['/', '\\', ':', '\0'])
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid boot ROM filename",
                ));
            }
        }
        Ok(())
    }
    pub fn model(&self, cart_cgb: bool) -> Model {
        match self.hardware {
            Hardware::Auto if cart_cgb => Model::Cgb(self.cgb_revision),
            Hardware::Auto | Hardware::Dmg => Model::Dmg(self.dmg_revision),
            Hardware::Cgb => Model::Cgb(self.cgb_revision),
            Hardware::Mgb => Model::Mgb,
            Hardware::Sgb => Model::Sgb,
            Hardware::Sgb2 => Model::Sgb2,
            Hardware::Agb if self.agb_original => Model::Agb0,
            Hardware::Agb => Model::Agb,
        }
    }
    pub fn create_machine(&self, cart: Cartridge, boot_root: &Path) -> io::Result<Box<GameBoy>> {
        self.validate()?;
        let model = self.model(cart.cgb);
        let boot = self.boot_roms[boot_index(model)]
            .as_ref()
            .map(|name| read_boot(boot_root, name, boot_index(model)))
            .transpose()?;
        let mut gb = Box::new(if boot.is_some() {
            GameBoy::new_power_on(model)
        } else {
            GameBoy::new(model)
        });
        if let Some(boot) = boot {
            gb.mmu.load_boot_rom(boot);
        }
        // AGB/MGB post-boot register values depend on the cartridge header.
        gb.load_cart(cart);
        Ok(gb)
    }
}

pub fn boot_index(model: Model) -> usize {
    match model {
        Model::Dmg(_) => 0,
        Model::Mgb => 1,
        Model::Sgb => 2,
        Model::Sgb2 => 3,
        Model::Cgb(_) => 4,
        Model::Agb0 => 5,
        Model::Agb => 6,
    }
}

pub fn read_boot(root: &Path, name: &str, family: usize) -> io::Result<Vec<u8>> {
    let mut settings = SystemSettings::default();
    if family >= BOOT_FAMILIES.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unknown boot ROM family",
        ));
    }
    settings.boot_roms[family] = Some(name.into());
    settings.validate()?;
    let path = root.join(name);
    let size = fs::metadata(&path)?.len();
    if if family >= 4 {
        !matches!(size, 0x800 | 0x900)
    } else {
        size != 0x100
    } {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} boot ROM must be {} bytes",
                BOOT_FAMILIES[family],
                if family >= 4 { "2048 or 2304" } else { "256" }
            ),
        ));
    }
    let mut data = fs::read(path)?;
    if data.len() as u64 != size {
        return Err(io::Error::other("Boot ROM changed while reading"));
    }
    // Compact color dumps omit the unmapped cartridge-header hole.
    if data.len() == 0x800 {
        data.splice(0x100..0x100, [0; 0x100]);
    }
    Ok(data)
}

pub fn boot_catalog(root: &Path) -> io::Result<Vec<String>> {
    fs::create_dir_all(root)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && matches!(entry.metadata()?.len(), 0x100 | 0x800 | 0x900)
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let mut s = SystemSettings::default();
            s.boot_roms[0] = Some(name.clone());
            if s.validate().is_ok() {
                files.push(name);
            }
        }
    }
    files.sort_by_key(|s| s.to_lowercase());
    Ok(files)
}

/// Receive a bounded, hash-checked boot image through the private development
/// harness. Existing files are accepted only when their contents already match.
pub fn install_boot(
    root: &Path,
    name: &str,
    family: usize,
    data: &[u8],
    expected_sha256: &str,
) -> io::Result<()> {
    if family >= 7
        || (if family >= 4 {
            !matches!(data.len(), 0x800 | 0x900)
        } else {
            data.len() != 0x100
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid boot ROM size or family",
        ));
    }
    let mut s = SystemSettings::default();
    s.boot_roms[family] = Some(name.into());
    s.validate()?;
    if crate::protocol::sha256(data) != expected_sha256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Boot ROM hash mismatch",
        ));
    }
    fs::create_dir_all(root)?;
    let path = root.join(name);
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) => {
            if fs::read(&path).is_ok_and(|existing| existing == data) {
                return Ok(());
            }
            return Err(error);
        }
    };
    use std::io::Write;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    if fs::read(path)? != data {
        return Err(io::Error::other("Boot ROM readback mismatch"));
    }
    Ok(())
}

/// Preserve the SGB1's faster emulation/audio clock while presenting at the
/// ordinary GB cadence, which fits the physical 60 Hz LCD. Never skip core work.
#[derive(Default)]
pub struct DisplayCadence {
    remainder: u32,
}
impl DisplayCadence {
    pub fn present(&mut self, model: Model) -> bool {
        self.remainder += model.clock_hz() - 4_194_304;
        if self.remainder >= model.clock_hz() {
            self.remainder -= model.clock_hz();
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cart(cgb: bool) -> Cartridge {
        let mut rom = vec![0; 32768];
        rom[0x143] = if cgb { 0x80 } else { 0 };
        Cartridge::from_bytes(rom)
    }
    #[test]
    fn all_hardware_families_revisions_and_header_dependent_boot() {
        let mut s = SystemSettings::default();
        for h in Hardware::ALL {
            s.hardware = h;
            for cgb in [false, true] {
                let mut gb = s.create_machine(cart(cgb), Path::new("unused")).unwrap();
                let mut expected = GameBoy::new(s.model(cgb));
                expected.load_cart(cart(cgb));
                assert_eq!(
                    gb.capture_boot_handoff_snapshot(),
                    expected.capture_boot_handoff_snapshot()
                );
            }
        }
        for _ in 0..12 {
            s.cycle_dmg_revision(false);
            s.cycle_cgb_revision(false);
            s.hardware = Hardware::Auto;
            assert_eq!(
                s.create_machine(cart(false), Path::new("unused"))
                    .unwrap()
                    .model,
                Model::Dmg(s.dmg_revision)
            );
            assert_eq!(
                s.create_machine(cart(true), Path::new("unused"))
                    .unwrap()
                    .model,
                Model::Cgb(s.cgb_revision)
            );
        }
        s.hardware = Hardware::Agb;
        s.agb_original = true;
        assert_eq!(
            s.create_machine(cart(false), Path::new("unused"))
                .unwrap()
                .model,
            Model::Agb0
        );
    }
    #[test]
    fn boot_mapping_validation_and_sgb_cadence() {
        let root = std::env::temp_dir().join(format!("vibe-boot-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut data = vec![0x42; 0x800];
        data[0x100] = 0x93;
        fs::write(root.join("color.bin"), data).unwrap();
        let full = read_boot(&root, "color.bin", 4).unwrap();
        assert_eq!(full.len(), 0x900);
        assert_eq!(full[0x200], 0x93);
        assert_eq!(full[0x100], 0);
        assert!(read_boot(&root, "color.bin", 0).is_err());
        assert!(read_boot(&root, "../color.bin", 4).is_err());
        let mut s = SystemSettings::default();
        s.boot_roms[4] = Some("color.bin".into());
        let gb = s.create_machine(cart(true), &root).unwrap();
        assert!(gb.mmu.boot_mapped);
        assert_eq!(gb.cpu.pc, 0);
        fs::remove_file(root.join("color.bin")).unwrap();
        assert!(s.create_machine(cart(true), &root).is_err());
        // Execute a self-authored boot stub; verify it really ran before unmapping.
        let mut boot = vec![0; 256];
        boot[..5].copy_from_slice(&[0x06, 0x5a, 0xc3, 0xfc, 0]);
        boot[252..].copy_from_slice(&[0x3e, 1, 0xe0, 0x50]);
        let digest = crate::protocol::sha256(&boot);
        assert!(install_boot(&root, "dmg.bin", 0, &boot, "wrong").is_err());
        install_boot(&root, "dmg.bin", 0, &boot, &digest).unwrap();
        install_boot(&root, "dmg.bin", 0, &boot, &digest).unwrap();
        let other = vec![0xff; 256];
        assert!(
            install_boot(
                &root,
                "dmg.bin",
                0,
                &other,
                &crate::protocol::sha256(&other)
            )
            .is_err()
        );
        s.boot_roms[0] = Some("dmg.bin".into());
        let mut gb = s.create_machine(cart(false), &root).unwrap();
        for _ in 0..4 {
            gb.cpu.step(&mut gb.mmu);
        }
        assert_eq!(gb.cpu.b, 0x5a);
        assert_eq!(gb.cpu.pc, 0x100);
        assert!(!gb.mmu.boot_mapped);
        fs::remove_dir_all(root).unwrap();
        for model in [Model::Sgb, Model::Sgb2, Model::Agb] {
            let mut c = DisplayCadence::default();
            let frames = 100_000u64;
            let presented = (0..frames).filter(|_| c.present(model)).count() as u64;
            assert_eq!(
                presented,
                (frames * 4_194_304).div_ceil(u64::from(model.clock_hz()))
            );
        }
    }
}
