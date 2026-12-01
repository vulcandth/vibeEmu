#[cfg(not(target_os = "horizon"))]
fn main() {
    println!("The development launcher runs on the Nintendo 3DS.");
}

#[cfg(target_os = "horizon")]
fn main() {
    use ctru::{prelude::*, services::soc::Soc};
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };
    use vibe_emu_3ds::{
        device, network,
        protocol::{DEVICE_ROOT, LAUNCHER_PATH, sha256},
    };
    let gfx = Gfx::new().expect("graphics");
    let mut hid = Hid::new().expect("input");
    let apt = Apt::new().expect("application service");
    let _console = Console::new(gfx.bottom_screen.borrow_mut());
    ctru::set_panic_hook(true);
    let _soc = Soc::new().expect("network service");
    unsafe {
        ctru_sys::osSetSpeedupEnable(true);
    }
    fs::create_dir_all(DEVICE_ROOT).expect("create development folder");
    let own_path = std::env::args().next().expect("launcher argv[0]");
    let own_bytes = fs::read(&own_path).expect("read launcher executable");
    let own_sha = sha256(&own_bytes);
    // Bootstrap once; never silently overwrite a different known launcher.
    if !Path::new(LAUNCHER_PATH).exists() {
        let temporary = format!("{LAUNCHER_PATH}.part");
        fs::write(&temporary, &own_bytes).expect("write launcher");
        fs::File::open(&temporary)
            .and_then(|f| f.sync_all())
            .expect("sync launcher");
        fs::rename(temporary, LAUNCHER_PATH).expect("publish launcher");
    }
    let installed_sha = sha256(&fs::read(LAUNCHER_PATH).unwrap());
    if installed_sha != own_sha {
        // A netloader bootstrap may explicitly replace only the expected old
        // launcher. Preserve its bytes for recovery and reject unknown installs.
        let expected =
            std::env::args().find_map(|a| a.strip_prefix("--replace-launcher=").map(str::to_owned));
        assert_eq!(
            expected.as_deref(),
            Some(installed_sha.as_str()),
            "Different launcher installed; explicit matching replacement hash required"
        );
        let backup = format!("{DEVICE_ROOT}/launcher.{installed_sha}.3dsx");
        // Horizon does not implement the metadata operations used by fs::copy.
        let previous_bytes = fs::read(LAUNCHER_PATH).expect("read previous launcher");
        fs::write(&backup, &previous_bytes).expect("preserve previous launcher");
        fs::File::open(&backup)
            .and_then(|f| f.sync_all())
            .expect("sync backup");
        assert_eq!(
            sha256(&fs::read(&backup).unwrap()),
            installed_sha,
            "previous launcher backup failed verification"
        );
        let temporary = format!("{LAUNCHER_PATH}.part");
        fs::write(&temporary, &own_bytes).expect("stage replacement launcher");
        fs::File::open(&temporary)
            .and_then(|f| f.sync_all())
            .expect("sync replacement");
        // This SDK/device rejects rename onto an existing SD file. The
        // verified backup above remains available across this replacement.
        fs::remove_file(LAUNCHER_PATH).expect("remove backed-up launcher");
        fs::rename(temporary, LAUNCHER_PATH).expect("replace expected launcher");
        assert_eq!(sha256(&fs::read(LAUNCHER_PATH).unwrap()), own_sha);
    }
    let mut state = device::read_state().expect("read install state");
    let mut error = String::new();
    let interrupted = state.pending.take();
    let mut command_ack = interrupted.as_ref().map_or(0, |t| t.deployment_id);
    if interrupted.is_some() {
        error = "Previous payload did not confirm startup; retained working payload".into();
        device::save_state(&state).expect("clear unconfirmed launch");
    }
    let boot_id = unsafe { ctru_sys::svcGetSystemTick() };
    let mut updated = Instant::now() - Duration::from_secs(2);
    while apt.main_loop() {
        hid.scan_input();
        if hid.keys_down().contains(KeyPad::START) {
            break;
        }
        if updated.elapsed() >= Duration::from_secs(1) {
            let state = device::read_state().expect("read state");
            let payload = serde_json::json!({"launcher_sha256":own_sha,"boot_id":boot_id,"state":"ready","confirmed":state.confirmed,"previous":state.previous,"error":error,"command_ack":command_ack});
            println!(
                "\x1b[2JvibeEmu development launcher\n\nWaiting for deployment...\n\nSTART: Homebrew Launcher\n\n{}",
                error
            );
            match network::post_json(
                env!("VIBE3DS_SERVER").parse().unwrap(),
                env!("VIBE3DS_TOKEN"),
                "launcher",
                &payload,
            ) {
                Ok(response) => {
                    if let Some(command) = response.get("command").filter(|c| !c.is_null()) {
                        let id = command["id"].as_u64().unwrap_or(0);
                        if id > command_ack {
                            command_ack = id;
                            match serde_json::from_value(command["release"].clone()) {
                                Ok(release) => {
                                    println!("Downloading and verifying...");
                                    match device::activate(device::Ticket {
                                        deployment_id: id,
                                        release,
                                    }) {
                                        Ok(()) => return,
                                        Err(e) => error = e,
                                    }
                                }
                                Err(e) => error = e.to_string(),
                            }
                        }
                    }
                }
                Err(e) => error = e,
            }
            updated = Instant::now();
        }
        gfx.wait_for_vblank();
    }
}
