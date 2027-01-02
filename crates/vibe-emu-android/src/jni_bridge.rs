//! Exports for the instance methods declared by com.example.vibeemua.NativeBridge.
//! The JVM resolves these exact symbol names and supplies the receiver, environment
//! and local references for the duration of each call. Each name must be unique
//! and its system ABI signature must match Emulator.kt. The linkage attributes
//! below are the only unsafe markers needed by the Android crate.
#![allow(non_snake_case)]

use super::{EmulationMode, EmulatorHandle, handles};
use jni::{
    Env, EnvUnowned, Outcome,
    errors::Result,
    objects::{JByteArray, JIntArray, JObject, JShortArray, JString},
    sys::{jboolean, jbyteArray, jfloat, jint, jintArray, jlong, jobject, jstring},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

use vibe_emu_frontend::{
    audio::{FastForwardAudio, Speed},
    prints::Album,
};

fn protect<T: Default>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_default()
}

fn with_handle<T: Default>(id: jlong, f: impl FnOnce(&mut EmulatorHandle) -> T) -> T {
    protect(|| handles::with(id, f)).unwrap_or_default()
}

// with_env lends the JVM attachment for one call and catches unwinding. Preserve
// the bridge's false/zero/null results on JNI errors or invalidated handles.
fn with_java<'local, T: Default>(
    mut env: EnvUnowned<'local>,
    f: impl FnOnce(&mut Env<'local>) -> Result<T>,
) -> T {
    match env.with_env(f).into_outcome() {
        Outcome::Ok(value) => value,
        _ => T::default(),
    }
}

fn with_env_handle<'local, T: Default>(
    env: EnvUnowned<'local>,
    id: jlong,
    f: impl FnOnce(&mut Env<'local>, &mut EmulatorHandle) -> Result<T>,
) -> T {
    with_java(env, |env| {
        handles::with(id, |handle| f(env, handle)).transpose()
    })
    .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_create(
    _env: EnvUnowned,
    _this: JObject,
    emulationMode: jint,
) -> jlong {
    protect(|| handles::create(EmulationMode::from_android_id(emulationMode))).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_dmgPalette(
    env: EnvUnowned,
    _this: JObject,
    choice: jint,
    light: jint,
    dark: jint,
) -> jintArray {
    use vibe_emu_frontend::palette::{PRESETS, interpolate};
    with_java(env, |env| {
        let colors = if choice == -1 && rgb(light) && rgb(dark) {
            interpolate(light as u32, dark as u32)
        } else if let Some((_, colors)) = PRESETS.get(choice as usize) {
            *colors
        } else {
            return Ok(std::ptr::null_mut());
        };
        let result = env.new_int_array(colors.len())?;
        result.set_region(env, 0, &colors.map(|c| c as jint))?;
        Ok(result.into_raw())
    })
}

fn rgb(value: jint) -> bool {
    (0..=0xffffff).contains(&value)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setDmgPalette(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    colors: JIntArray,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let mut values = [0; 4];
        if colors.len(env)? != values.len() {
            return Ok(false);
        }
        colors.get_region(env, 0, &mut values)?;
        if !values.iter().copied().all(rgb) {
            return Ok(false);
        }
        h.set_dmg_palette(values.map(|c| c as u32));
        Ok(true)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setRevisions(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    dmg: jint,
    cgb: jint,
) -> jboolean {
    if !(0..=3).contains(&dmg) || !(0..=5).contains(&cgb) {
        return false;
    }
    with_handle(handle, |h| {
        h.revisions = super::Revisions::from_indices(dmg as u8, cgb as u8);
        true
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setBuiltInBoot(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    enabled: jboolean,
) {
    use vibe_emu_frontend::firmware::BootFallback;
    with_handle(handle, |h| {
        h.boot_fallback = if enabled {
            BootFallback::BuiltIn
        } else {
            BootFallback::Skip
        };
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setBootRom(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    mode: jint,
    data: JByteArray,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        Ok(h.set_boot_rom(mode as usize, env.convert_byte_array(data)?))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_clearBootRom(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    mode: jint,
) {
    with_handle(handle, |h| h.clear_boot_rom(mode as usize));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_discard(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    protect(|| handles::discard(handle));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_destroy(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    protect(|| handles::destroy(handle));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_startLink(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    listen: jboolean,
    host: JString,
    port: jint,
    four: jboolean,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let host = host.mutf8_chars(env)?;
        let Ok(port) = u16::try_from(port) else {
            return Ok(false);
        };
        Ok(h.start_link(listen, &host.to_str(), port, four))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_pollLink(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    paused: jboolean,
) -> jobject {
    use jni::JValue;
    use vibe_emu_frontend::network_link::Status;

    with_env_handle(env, handle, |env, h| {
        let status = h.poll_link(paused);
        let port = match status {
            Status::Listening { port } => i32::from(*port),
            Status::Room(room) if room.number() == 1 => i32::from(room.port),
            _ => 0,
        };
        // A single immutable string keeps Compose equality cheap between
        // polls. Seat labels are shared with the desktop player.
        let (player, playing, seats) = match status {
            Status::Room(room) => (
                i32::from(room.number()),
                room.playing,
                room.seats().join("\n"),
            ),
            _ => (0, false, String::new()),
        };
        let seats = env.new_string(seats)?;
        let problem = env.new_string(match status {
            Status::Error(message) => message.as_str(),
            _ => "",
        })?;
        Ok(env
            .new_object(
                jni::jni_str!("com/example/vibeemua/LinkStatus"),
                jni::jni_sig!("(ZIZZLjava/lang/String;IZLjava/lang/String;)V"),
                &[
                    JValue::Bool(status.in_use()),
                    JValue::Int(port),
                    JValue::Bool(status.connected()),
                    JValue::Bool(status.peer_paused()),
                    JValue::Object(&problem),
                    JValue::Int(player),
                    JValue::Bool(playing),
                    JValue::Object(&seats),
                ],
            )?
            .into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_disconnectLink(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    with_handle(handle, EmulatorHandle::disconnect_link);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_enableMobileAdapter(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    configPath: JString,
    settings: JString,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let path = configPath.mutf8_chars(env)?;
        let json = settings.mutf8_chars(env)?;
        let Ok(settings) = serde_json::from_str(&json.to_str()) else {
            return Ok(false);
        };
        Ok(h.enable_mobile_adapter(PathBuf::from(path.to_str().into_owned()), settings))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_mobilePhoneNumber(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        let adapter = h.mobile.as_ref().and_then(|adapter| adapter.lock().ok());
        let number = adapter
            .as_deref()
            .and_then(|adapter| adapter.phone_number())
            .unwrap_or("");
        Ok(env.new_string(number)?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_signInAchievements(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    username: JString,
    password: JString,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let name = username.mutf8_chars(env)?.to_str().into_owned();
        let secret = password.mutf8_chars(env)?.to_str().into_owned();
        h.achievements
            .sign_in(&h.gb, vibe_emu_achievements::Credentials::new(name, secret));
        Ok(true)
    })
}

// Opaque token bytes cross only these two calls, never the display JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_resumeAchievements(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    bytes: JByteArray,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let Some(token) =
            vibe_emu_achievements::LoginToken::from_bytes(env.convert_byte_array(bytes)?)
        else {
            return Ok(false);
        };
        h.achievements.sign_in(&h.gb, token);
        Ok(true)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_takeAchievementToken(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jbyteArray {
    with_env_handle(env, handle, |env, h| {
        let Some(token) = h.achievements.take_token() else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.byte_array_from_slice(token.as_bytes())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_signOutAchievements(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    with_handle(handle, |h| h.achievements.sign_out());
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_idleAchievements(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    with_handle(handle, |h| h.achievements.idle(&h.gb));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_achievements(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        h.achievements.idle(&h.gb);
        let Ok(json) = serde_json::to_string(&h.achievements.snapshot()) else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.new_string(json)?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_pollAchievementNotice(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        h.achievements.idle(&h.gb);
        let Some(notice) = h.achievements.take_notice() else {
            return Ok(std::ptr::null_mut());
        };
        let Ok(json) = serde_json::to_string(&notice) else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.new_string(json)?.into_raw())
    })
}

// Called on the image IO dispatcher, outside nativeLock and the emulator
// handle registry. First two entries are dimensions, followed by ARGB pixels.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_achievementBadge(
    env: EnvUnowned,
    _this: JObject,
    filename: JString,
) -> jintArray {
    with_java(env, |env| {
        let file = filename.mutf8_chars(env)?.to_str().into_owned();
        let Some(image) = vibe_emu_achievements::fetch_badge(&file) else {
            return Ok(std::ptr::null_mut());
        };
        let mut data = Vec::with_capacity(2 + image.rgba.len() / 4);
        data.extend([image.width as jint, image.height as jint]);
        data.extend(
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&[r, g, b, a]| jint::from_be_bytes([a, r, g, b])),
        );
        let result = env.new_int_array(data.len())?;
        result.set_region(env, 0, &data)?;
        Ok(result.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_enablePrinter(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    folder: JString,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        Ok(h.enable_printer(print_album(env, folder)?))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_pollPrinter(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        let Some(event) = h.printer.as_ref().and_then(|p| p.take()) else {
            return Ok(std::ptr::null_mut());
        };
        let text = match event {
            Ok(_) => String::new(),
            Err(reason) => reason,
        };
        Ok(env.new_string(text)?.into_raw())
    })
}

fn print_album(env: &mut Env<'_>, folder: JString) -> Result<Album> {
    let path = folder.mutf8_chars(env)?.to_str().into_owned();
    Ok(Album::new(PathBuf::from(path)))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_printOperation(
    env: EnvUnowned,
    _this: JObject,
    folder: JString,
    operation: jint,
    id: jlong,
) -> jstring {
    text_reply(env, |env| {
        let album = print_album(env, folder)?;
        let result = super::prints::update(&album, operation, id)
            .unwrap_or_else(|error| serde_json::json!({ "error": error.to_string() }));
        Ok(result.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_printPng(
    env: EnvUnowned,
    _this: JObject,
    folder: JString,
    id: jlong,
) -> jbyteArray {
    with_java(env, |env| {
        let album = print_album(env, folder)?;
        let Some(png) = u64::try_from(id).ok().and_then(|id| album.png(id).ok()) else {
            return Ok(std::ptr::null_mut());
        };
        Ok(env.byte_array_from_slice(&png)?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_detachPeripheral(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    with_handle(handle, EmulatorHandle::detach_peripheral);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_loadRom(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    rom: JByteArray,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        Ok(h.load_rom(env.convert_byte_array(rom)?))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_loadRomFile(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    path: JString,
    restoring: jboolean,
) -> jboolean {
    with_env_handle(env, handle, |env, h| {
        let path = path.mutf8_chars(env)?;
        Ok(h.load_rom_from_file(PathBuf::from(path.to_str().into_owned()), restoring))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_hardcore(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    with_handle(handle, |h| h.achievements.rules().hardcore())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_advanceFrame(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    speed: jint,
    audio: jint,
) -> jboolean {
    with_handle(handle, |handle| {
        (handle.audio_speed, handle.fast_forward_audio) = playback_settings(speed, audio);
        handle.advance_frame()
    })
}

// The player sends zero for unlimited and a negative value for silent play.
fn playback_settings(percent: jint, mode: jint) -> (Speed, FastForwardAudio) {
    let speed = if percent == 0 {
        Speed::Unlimited
    } else {
        Speed::Percent(u16::try_from(percent).unwrap_or(0))
    };
    (
        speed,
        FastForwardAudio::from_id(u8::try_from(mode).unwrap_or_default()),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_runFrame(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    buffer: JIntArray,
    speed: jint,
    audio: jint,
    colors: jint,
) -> jint {
    frame_to_java(
        env,
        handle,
        buffer,
        colors,
        Some(playback_settings(speed, audio)),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_copyFrame(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    buffer: JIntArray,
    colors: jint,
) -> jint {
    frame_to_java(env, handle, buffer, colors, None)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_statePreview(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    slot: jint,
    buffer: JIntArray,
) -> jboolean {
    with_env_handle(env, handle, |env, handle| {
        let Some(preview) = handle.state_previews.get(slot.wrapping_sub(1) as usize) else {
            return Ok(false);
        };
        if preview.len() != super::FB_PIXELS || buffer.len(env)? < preview.len() {
            return Ok(false);
        }
        buffer.set_region(env, 0, preview)?;
        Ok(true)
    })
}

fn frame_to_java(
    env: EnvUnowned,
    handle: jlong,
    buffer: JIntArray,
    colors: jint,
    advance: Option<(Speed, FastForwardAudio)>,
) -> jint {
    with_env_handle(env, handle, |env, handle| {
        if let Some(settings) = advance {
            (handle.audio_speed, handle.fast_forward_audio) = settings;
            if !handle.run_frame() {
                return Ok(0);
            }
        } else {
            handle.copy_frame();
        }
        if buffer.len(env)? < handle.frame.len() {
            return Ok(0);
        }
        handle.prepare_argb(vibe_emu_frontend::palette::CgbColors::from_id(colors));
        buffer.set_region(env, 0, &handle.argb)?;
        let (width, height) = handle.dimensions();
        Ok(((width << 16) | height) as jint)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_drainAudio(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    out: JShortArray,
) -> jint {
    with_env_handle(env, handle, |env, handle| {
        let max_len = out.len(env)?;
        if max_len < 2 {
            return Ok(0);
        }
        let mut samples = Vec::with_capacity(max_len);
        while samples.len() + 1 < max_len {
            if let Some((left, right)) = handle.audio.pop_stereo() {
                samples.push(left);
                samples.push(right);
            } else {
                break;
            }
        }
        if !samples.is_empty() {
            let _ = out.set_region(env, 0, &samples);
        }
        Ok((samples.len() / 2) as jint)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setInput(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    state: jint,
) {
    with_handle(handle, |h| h.set_input(state as u8));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_saveRam(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    with_handle(handle, EmulatorHandle::save)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setKeepClockRunningOnLoad(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    enabled: jboolean,
) {
    with_handle(handle, |h| h.keep_clock_running_on_load = enabled);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_advanceCartridgeClock(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    elapsed_ms: jlong,
) {
    if elapsed_ms > 0 {
        with_handle(handle, |h| {
            h.gb.advance_cartridge_clock(std::time::Duration::from_millis(elapsed_ms as u64));
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_reset(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) {
    with_handle(handle, EmulatorHandle::reset);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setPlayerInput(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    player: jint,
    state: jint,
) {
    with_handle(handle, |h| h.set_player_input(player as usize, state as u8));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setShowBorder(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    show: jboolean,
) {
    with_handle(handle, |h| {
        h.show_border = show;
        h.copy_frame();
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_troubleshooting(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    version: JString,
    api: jint,
) -> jstring {
    text_reply(env, |env| {
        let version = version.mutf8_chars(env)?.to_str().into_owned();
        let model = handles::with(handle, |h| h.gb.model());
        Ok(vibe_emu_frontend::machine::troubleshooting(
            &version,
            &format!("Canvas (API {api})"),
            model,
        ))
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_clockHz(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jint {
    protect(|| handles::with(handle, |h| h.gb.model().clock_hz() as jint)).unwrap_or(4_194_304)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_hasRumble(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    with_handle(handle, |h| {
        h.gb.cartridge().is_some_and(|cart| cart.has_rumble())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_takeRumble(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jint {
    with_handle(handle, |h| jint::from(h.gb.take_rumble()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_usesTilt(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    with_handle(handle, |h| vibe_emu_frontend::input::uses_tilt(&h.gb))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_setTilt(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) {
    with_handle(handle, |h| {
        vibe_emu_frontend::input::set_tilt(&mut h.gb, [x, y])
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_sgbHost(
    _env: EnvUnowned,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    with_handle(handle, |h| {
        h.gb.inspect().sgb().is_some_and(|sgb| sgb.command_host)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_cheatOperation(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    request: JString,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        let text = request.mutf8_chars(env)?;
        let result = h
            .cheat_operation(&text.to_str())
            .unwrap_or_else(|error| serde_json::json!({"error": error}));
        Ok(env.new_string(result.to_string())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_stateOperation(
    env: EnvUnowned,
    _this: JObject,
    handle: jlong,
    root: JString,
    operation: jint,
    slot: jint,
    path: JString,
) -> jstring {
    with_env_handle(env, handle, |env, h| {
        let root = PathBuf::from(root.mutf8_chars(env)?.to_str().into_owned());
        let path = PathBuf::from(path.mutf8_chars(env)?.to_str().into_owned());
        let reply = h.state_operation(&root, operation, slot, &path).to_string();
        Ok(env.new_string(reply)?.into_raw())
    })
}

// The library and the mobile settings sheet can validate a selection before
// a machine exists. All validation runs without replacing the current handle.
fn text_reply<'local>(
    env: EnvUnowned<'local>,
    reply: impl FnOnce(&mut Env<'local>) -> Result<String>,
) -> jstring {
    with_java(env, |env| {
        let text = reply(env)?;
        Ok(env.new_string(text)?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_inspectCartridge(
    env: EnvUnowned,
    _this: JObject,
    rom: JString,
    save: JString,
) -> jstring {
    text_reply(env, |env| {
        let rom = PathBuf::from(rom.mutf8_chars(env)?.to_str().into_owned());
        let save = PathBuf::from(save.mutf8_chars(env)?.to_str().into_owned());
        let path = (!save.as_os_str().is_empty()).then_some(save.as_path());
        let reply = super::library::inspect(&rom, path)
            .unwrap_or_else(|message| serde_json::json!({"error": message}));
        Ok(reply.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_vibeemua_NativeBridge_validateMobile(
    env: EnvUnowned,
    _this: JObject,
    settings: JString,
) -> jstring {
    text_reply(env, |env| {
        let json = settings.mutf8_chars(env)?;
        let Ok(settings) = serde_json::from_str::<super::MobileSettings>(&json.to_str()) else {
            return Ok("Invalid adapter settings".into());
        };
        Ok(settings.config().err().unwrap_or_default().to_owned())
    })
}
