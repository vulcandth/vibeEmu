//! Development launcher state and the checked Rosalina handoff.
use crate::{
    network,
    protocol::{Artifact, DEVICE_ROOT, LAUNCHER_PATH, Release},
};
use serde::{Deserialize, Serialize};
use std::{ffi::CString, fs, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct InstallState {
    pub confirmed: Option<Release>,
    pub previous: Option<Release>,
    pub pending: Option<Ticket>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Ticket {
    pub deployment_id: u64,
    pub release: Release,
}

pub fn read_state() -> Result<InstallState, String> {
    let path = Path::new(DEVICE_ROOT).join("state.json");
    // FAT replacement is not an atomic POSIX overwrite on this SDK. Recover
    // the last complete state if power was lost between removal and rename.
    let previous = path.with_extension("previous");
    match fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    {
        Some(state) => Ok(state),
        None if previous.exists() => {
            serde_json::from_slice(&fs::read(previous).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        }
        None if !path.exists() => Ok(InstallState::default()),
        None => Err("invalid install state and no recovery copy".into()),
    }
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let data = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("part");
    fs::write(&temporary, data).map_err(|e| e.to_string())?;
    fs::File::open(&temporary)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    if path.exists() {
        let previous = path.with_extension("previous");
        let old = fs::read(path).map_err(|e| e.to_string())?;
        fs::write(&previous, &old).map_err(|e| e.to_string())?;
        fs::File::open(&previous)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        if fs::read(&previous).map_err(|e| e.to_string())? != old {
            return Err("state backup verification failed".into());
        }
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    fs::rename(temporary, path).map_err(|e| e.to_string())
}
pub fn save_state(state: &InstallState) -> Result<(), String> {
    write_json(&Path::new(DEVICE_ROOT).join("state.json"), state)
}
pub fn cache(artifact: &Artifact) -> Result<(), String> {
    let root = Path::new(DEVICE_ROOT);
    if artifact.read(root).is_ok() {
        return Ok(());
    }
    let data = network::get_object(
        env!("VIBE3DS_SERVER")
            .parse()
            .map_err(|_| "invalid server")?,
        env!("VIBE3DS_TOKEN"),
        artifact,
    )?;
    artifact.store(root, &data)
}
pub fn prepare_launch(path: &str, argument: Option<&str>) -> Result<(), String> {
    unsafe extern "C" {
        fn vibe_prepare_launch(
            path: *const std::ffi::c_char,
            argument: *const std::ffi::c_char,
        ) -> i32;
    }
    let path = CString::new(path).map_err(|_| "invalid path")?;
    let argument = argument
        .map(CString::new)
        .transpose()
        .map_err(|_| "invalid argument")?;
    let code = unsafe {
        vibe_prepare_launch(
            path.as_ptr(),
            argument.as_ref().map_or(std::ptr::null(), |a| a.as_ptr()),
        )
    };
    if code < 0 {
        Err(format!("Rosalina handoff: {code:#x}"))
    } else {
        Ok(())
    }
}
pub fn return_to_launcher() -> Result<(), String> {
    prepare_launch(LAUNCHER_PATH, None)
}

pub fn activate(ticket: Ticket) -> Result<(), String> {
    ticket.release.validate()?;
    for artifact in [
        &ticket.release.executable,
        &ticket.release.config,
        &ticket.release.rom,
        &ticket.release.input,
    ] {
        cache(artifact)?;
    }
    crate::protocol::Bundle::load(Path::new(DEVICE_ROOT), ticket.release.clone())?;
    let executable = ticket.release.executable.read(Path::new(DEVICE_ROOT))?;
    if !executable.starts_with(b"3DSX") {
        return Err("payload is not a 3DSX executable".into());
    }
    let mut state = read_state()?;
    state.pending = Some(ticket.clone());
    save_state(&state)?;
    write_json(&Path::new(DEVICE_ROOT).join("run.json"), &ticket)?;
    prepare_launch(
        ticket
            .release
            .executable
            .path(Path::new(DEVICE_ROOT))?
            .to_str()
            .ok_or("invalid executable path")?,
        Some("--managed"),
    )
}
pub fn confirm(ticket: &Ticket) -> Result<(), String> {
    let mut state = read_state()?;
    if state.pending.as_ref().map(|p| p.deployment_id) != Some(ticket.deployment_id) {
        return Err("deployment was not pending".into());
    }
    if state.confirmed.as_ref().map(|r| &r.executable) != Some(&ticket.release.executable) {
        state.previous = state.confirmed.take();
    }
    state.confirmed = Some(ticket.release.clone());
    state.pending = None;
    save_state(&state)
}
