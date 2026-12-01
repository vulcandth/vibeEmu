//! Content-addressed deployment data shared by the host and the console.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const MAX_OBJECT_BYTES: usize = 16 * 1024 * 1024;
pub const DEVICE_ROOT: &str = "sdmc:/3ds/vibe-emu-dev";
pub const LAUNCHER_PATH: &str = "sdmc:/3ds/vibe-emu-dev/launcher.3dsx";

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub sha256: String,
    pub bytes: usize,
}
impl Artifact {
    pub fn validate(&self) -> Result<(), String> {
        if self.bytes == 0
            || self.bytes > MAX_OBJECT_BYTES
            || self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err("invalid artifact digest or size".into());
        }
        Ok(())
    }
    pub fn path(&self, root: &Path) -> Result<PathBuf, String> {
        self.validate()?;
        Ok(root.join("objects").join(&self.sha256))
    }
    pub fn verify(&self, data: &[u8]) -> Result<(), String> {
        self.validate()?;
        if data.len() != self.bytes || sha256(data) != self.sha256 {
            return Err("artifact SHA-256/length mismatch".into());
        }
        Ok(())
    }
    pub fn read(&self, root: &Path) -> Result<Vec<u8>, String> {
        let data = fs::read(self.path(root)?).map_err(|e| e.to_string())?;
        self.verify(&data)?;
        Ok(data)
    }
    pub fn store(&self, root: &Path, data: &[u8]) -> Result<(), String> {
        self.verify(data)?;
        let path = self.path(root)?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let temporary = path.with_extension("part");
        fs::write(&temporary, data).map_err(|e| e.to_string())?;
        fs::File::open(&temporary)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        // A corrupt cached object may already occupy the digest path. The
        // verified staged object is complete before replacing those bad bytes.
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        fs::rename(temporary, path).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub build: String,
    pub executable: Artifact,
    pub config: Artifact,
    pub rom: Artifact,
    pub input: Artifact,
}
impl Release {
    pub fn validate(&self) -> Result<(), String> {
        if self.build.is_empty()
            || self.build.len() > 96
            || !self
                .build
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err("invalid build identifier".into());
        }
        for item in [&self.executable, &self.config, &self.rom, &self.input] {
            item.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunConfig {
    pub workload: String,
    pub frames: u64,
    pub warmup: u64,
    pub presentation: Presentation,
    pub telemetry_ms: u64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presentation {
    Native,
    Vblank,
    Off,
}
impl RunConfig {
    pub fn validate(&self, input_len: usize) -> Result<(), String> {
        if self.workload.is_empty()
            || self.workload.len() > 32
            || !self
                .workload
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            || self.frames == 0
            || self.frames > 36000
            || self.warmup > 36000
            || !(250..=10000).contains(&self.telemetry_ms)
            || self.frames + self.warmup != input_len as u64
        {
            return Err("invalid workload parameters or input-script length".into());
        }
        Ok(())
    }
}

pub struct Bundle {
    pub release: Release,
    pub config: RunConfig,
    pub rom: Vec<u8>,
    pub input: Vec<u8>,
}
impl Bundle {
    pub fn load(root: &Path, release: Release) -> Result<Self, String> {
        release.validate()?;
        let config: RunConfig =
            serde_json::from_slice(&release.config.read(root)?).map_err(|e| e.to_string())?;
        let rom = release.rom.read(root)?;
        let input = release.input.read(root)?;
        config.validate(input.len())?;
        Ok(Self {
            release,
            config,
            rom,
            input,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_corruption_and_path_traversal() {
        let data = b"known payload";
        let a = Artifact {
            sha256: sha256(data),
            bytes: data.len(),
        };
        assert!(a.verify(data).is_ok());
        assert!(a.verify(b"other payload").is_err());
        assert!(
            Artifact {
                sha256: "../escape".into(),
                ..a
            }
            .path(Path::new("/tmp"))
            .is_err()
        );
    }
    #[test]
    fn input_script_covers_the_exact_bounded_run() {
        let mut c = RunConfig {
            workload: "room".into(),
            frames: 600,
            warmup: 6600,
            presentation: Presentation::Native,
            telemetry_ms: 1000,
        };
        assert!(c.validate(7200).is_ok());
        assert!(c.validate(7199).is_err());
        c.telemetry_ms = 0;
        assert!(c.validate(7200).is_err());
    }
}
