//! Exercise exported callbacks, controller IDs, persistent buffers and
//! envelope validation with the same ROM as the other players.
use super::*;
use crate::host::Options;
use std::{cell::RefCell, ffi::CStr};
use vibe_emu_core::gameboy::{Buttons, FrameSource};
use vibe_emu_frontend::machine::EmulationMode;

const ROM: &[u8] = include_bytes!("../../../examples/cloudrise/Cloudrise.gb");

#[derive(Default)]
struct Observed {
    variables: usize,
    inputs: usize,
    mapped: Vec<(usize, usize, usize, usize)>,
    achievements: bool,
    pixels: Vec<u32>,
    geometry: (u32, u32, usize),
    polls: usize,
    samples: usize,
    saw_nonzero: bool,
    reentrant: usize,
    rumble: Vec<(u32, std::ffi::c_int, u16)>,
}
thread_local! { static HOST: RefCell<Observed> = RefCell::default(); }

unsafe extern "C" fn environment(cmd: u32, data: *mut c_void) -> bool {
    HOST.with_borrow_mut(|observed| {
        // SAFETY: The test frontend implements the same v1 C layouts.
        unsafe {
            match cmd {
                GET_RUMBLE_INTERFACE => {
                    (*data.cast::<RumbleInterface>()).set_rumble_state = Some(motor);
                }
                SET_VARIABLES => {
                    while !(*data.cast::<Variable>().add(observed.variables))
                        .key
                        .is_null()
                    {
                        observed.variables += 1;
                    }
                }
                GET_VARIABLE => {
                    let var = &mut *data.cast::<Variable>();
                    var.value = match CStr::from_ptr(var.key).to_bytes() {
                        b"vibeemu_startup" => c"Skip".as_ptr(),
                        _ => return false,
                    };
                }
                SET_INPUT_DESCRIPTORS => {
                    while !(*data.cast::<InputDescriptor>().add(observed.inputs))
                        .description
                        .is_null()
                    {
                        observed.inputs += 1;
                    }
                }
                SET_MEMORY_MAPS => {
                    let map = &*data.cast::<MemoryMap>();
                    for d in slice::from_raw_parts(map.descriptors, map.count as usize) {
                        observed
                            .mapped
                            .push((d.start, d.len, d.ptr as usize, d.offset));
                    }
                }
                SET_SUPPORT_ACHIEVEMENTS => observed.achievements = *data.cast::<bool>(),
                SET_PIXEL_FORMAT => return *data.cast::<u32>() == XRGB8888,
                _ => return false,
            }
        }
        true
    })
}

unsafe extern "C" fn motor(port: u32, effect: std::ffi::c_int, strength: u16) -> bool {
    // Frontends may query the core from inside a rumble callback.
    let _ = retro_get_memory_size(SYSTEM);
    HOST.with_borrow_mut(|o| o.rumble.push((port, effect, strength)));
    true
}

unsafe extern "C" fn video(pixels: *const c_void, w: u32, h: u32, pitch: usize) {
    HOST.with_borrow_mut(|o| {
        o.geometry = (w, h, pitch);
        o.reentrant = retro_get_memory_size(SYSTEM);
        // SAFETY: The chosen format is native XRGB8888.
        o.pixels =
            unsafe { slice::from_raw_parts(pixels.cast::<u32>(), (w * h) as usize) }.to_vec();
    });
}

unsafe extern "C" fn audio(data: *const i16, frames: usize) -> usize {
    let consumed = frames.min(146);
    HOST.with_borrow_mut(|o| {
        o.samples += consumed;
        // SAFETY: Each stereo frame contains two signed samples.
        o.saw_nonzero |= unsafe { slice::from_raw_parts(data, consumed * 2) }
            .iter()
            .any(|v| *v != 0);
    });
    consumed
}

unsafe extern "C" fn poll() {
    HOST.with_borrow_mut(|o| o.polls += 1);
}
unsafe extern "C" fn input(port: u32, device: u32, index: u32, id: u32) -> i16 {
    i16::from((port, device, index) == (0, JOYPAD, 0) && matches!(id, 4 | 6 | 7 | 8))
}

#[test]
fn tilt_uses_the_two_analog_right_axes() {
    unsafe extern "C" fn stick(port: u32, device: u32, index: u32, id: u32) -> i16 {
        match (port, device, index, id) {
            (0, ANALOG, ANALOG_RIGHT, 0) => -16384,
            (0, ANALOG, ANALOG_RIGHT, 1) => 8192,
            _ => 0,
        }
    }
    assert_eq!(Host::default().tilt(), [0.0; 2]);
    let host = Host {
        input: Some(stick),
        ..Host::default()
    };
    assert_eq!(host.tilt(), [-0.5, 0.25]);
}

fn load(bytes: &[u8]) -> bool {
    // SAFETY: The content slice outlives the in-memory load.
    unsafe {
        retro_load_game(&Game {
            path: ptr::null(),
            data: bytes.as_ptr().cast(),
            size: bytes.len(),
            meta: ptr::null(),
        })
    }
}

fn options(mode: EmulationMode) -> Options {
    Options {
        mode,
        boot: false,
        source: FrameSource::Display,
        xrgb: true,
    }
}

// Only this test uses the global ABI. The remaining cases own their sessions.
#[test]
fn frontend_callbacks_use_live_memory_and_run_the_demo() {
    retro_deinit();
    assert_eq!(retro_api_version(), 1);
    assert_eq!(retro_get_region(), 0);
    retro_set_environment(Some(environment));
    retro_set_input_poll(Some(poll));
    retro_set_input_state(Some(input));
    retro_set_video_refresh(Some(video));
    retro_set_audio_sample_batch(Some(audio));
    retro_init();
    assert_eq!(retro_serialize_size(), 0);
    // SAFETY: Null and short inputs are explicitly checked by these methods.
    unsafe {
        assert!(!retro_load_game(ptr::null()));
        assert!(!retro_unserialize(ptr::null(), 1));
        assert!(!retro_serialize(ptr::null_mut(), CAPACITY));
        let mut info = std::mem::MaybeUninit::uninit();
        retro_get_system_info(info.as_mut_ptr());
        let info = info.assume_init();
        assert_eq!(CStr::from_ptr(info.name), c"vibeEmu");
        assert!(!info.need_fullpath);
    }
    assert!(!load(&ROM[..0x14f]));
    assert!(load(ROM));
    let mut av = Av::default();
    // SAFETY: av is valid writable output storage.
    unsafe { retro_get_system_av_info(&mut av) };
    assert_eq!((av.geometry.width, av.geometry.height), (160, 144));
    assert_eq!(av.timing.sample_rate, 48_000.0);
    assert!((av.timing.fps - 59.7275).abs() < 0.001);
    assert_eq!(retro_get_memory_size(SYSTEM), 0x8000);
    assert_eq!(retro_get_memory_size(VIDEO), 0x4000);
    assert!(retro_get_memory_data(42).is_null());
    assert_eq!(retro_get_memory_size(42), 0);
    let ram = retro_get_memory_data(SYSTEM);
    for _ in 0..180 {
        retro_run();
    }
    HOST.with_borrow(|host| {
        assert_eq!(host.variables, 3);
        assert_eq!(host.inputs, 8);
        assert_eq!(host.polls, 180);
        assert_eq!(host.geometry, (160, 144, 640));
        assert_eq!(host.reentrant, 0x8000);
        assert!(host.pixels.windows(2).any(|pair| pair[0] != pair[1]));
        assert!(host.saw_nonzero);
        assert!((host.samples as f64 - 180.0 * av.timing.sample_rate / av.timing.fps).abs() < 2.0);
        assert!(host.achievements);
        for (addr, target) in [
            (0xc000, 0),
            (0xd000, 0x1000),
            (0x10000, 0x2000),
            (0x15fff, 0x7fff),
        ] {
            let &(start, _, base, offset) = host
                .mapped
                .iter()
                .find(|&&(a, n, _, _)| a <= addr && addr < a + n)
                .unwrap();
            assert_eq!(base + offset + (addr - start), ram as usize + target);
        }
    });

    let host = runtime().host;
    let keys = host.buttons([true; 4], 1);
    // A and Up remain pressed. Simultaneous Left and Right cancel.
    assert_eq!(keys[0].active_low(), 0xeb);
    assert_eq!(keys[1], Buttons::default());
    retro_set_controller_port_device(0, 0);
    let active = runtime().active;
    assert_eq!(host.buttons(active, 1), [Buttons::default(); 4]);

    let mut state = vec![42u8; retro_serialize_size()];
    // SAFETY: All buffers cover the declared sizes and remain live while loaded.
    unsafe {
        *ram.cast::<u8>().add(0x7ff0) = 0xcf;
        assert!(!retro_serialize(state.as_mut_ptr().cast(), 42));
        assert!(retro_serialize(state.as_mut_ptr().cast(), state.len()));
        assert_eq!(state.last(), Some(&0));
        retro_run();
        retro_reset();
        assert_eq!(retro_get_memory_data(SYSTEM), ram);
        assert!(!retro_unserialize(state.as_ptr().cast(), 32));
        assert!(retro_unserialize(state.as_ptr().cast(), state.len()));
        assert_eq!(retro_get_memory_data(SYSTEM), ram);
        assert_eq!(*ram.cast::<u8>().add(0x7ff0), 0xcf);
    }
    assert!(!load(ROM));
    // Simulate an internal unwind. A frontend may still use a cached RAM
    // pointer before it calls unload, even after emulation has stopped.
    guarded::<()>(|| {
        let _session = runtime();
        panic!("simulated machine error");
    });
    retro_run();
    retro_reset();
    assert_eq!(retro_serialize_size(), 0);
    assert_eq!(retro_get_memory_data(SYSTEM), ram);
    // SAFETY: The original allocation must remain live up to unload.
    unsafe { assert_eq!(*ram.cast::<u8>().add(0x7ff0), 0xcf) };
    retro_unload_game();
    assert!(retro_get_memory_data(SYSTEM).is_null());
    assert_eq!(retro_serialize_size(), 0);
    HOST.with_borrow_mut(|host| *host = Observed::default());
    assert!(load(ROM));
    assert_ne!(retro_serialize_size(), 0);
    retro_unload_game();
    exercise_cheat_callbacks();
    exercise_rumble_callbacks();
    retro_deinit();
}

fn exercise_rumble_callbacks() {
    fn samples() -> Vec<(u32, std::ffi::c_int, u16)> {
        HOST.with_borrow_mut(|o| std::mem::take(&mut o.rumble))
    }

    assert!(samples().is_empty()); // ordinary MBCs never touch the host motor
    assert!(Host::default().rumble_interface().is_none());
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x1c;
    rom[0x100..0x107].copy_from_slice(&[0x3e, 8, 0xea, 0, 0x40, 0x18, 0xfe]);
    assert!(load(&rom));
    retro_set_controller_port_device(0, JOYPAD);
    retro_run();
    retro_run();
    retro_run();
    let on = (0, RUMBLE_STRONG, u16::MAX);
    let off = (0, RUMBLE_STRONG, 0);
    let start = samples();
    assert_eq!(start.len(), 2); // no duplicate requests at steady strength
    assert!(matches!(start[0], (0, RUMBLE_STRONG, 1..=65534)));
    assert_eq!(start[1], on);
    let state = runtime().running().unwrap().save().unwrap();
    retro_set_controller_port_device(0, 0);
    retro_run();
    retro_set_controller_port_device(0, JOYPAD);
    retro_run();
    assert_eq!(samples(), [off, on]);
    retro_reset();
    retro_run();
    assert_eq!(samples(), [off, start[0]]);
    // SAFETY: This is a live buffer containing the core's own state.
    assert!(unsafe { retro_unserialize(state.as_ptr().cast(), state.len()) });
    retro_run();
    retro_unload_game();
    assert_eq!(samples(), [off, on, off]);
    assert!(load(&rom));
    retro_run();
    retro_deinit();
    assert_eq!(samples(), [start[0], off]);
}

fn exercise_cheat_callbacks() {
    let mut rom = vec![0; 0x8000];
    // LD A,$11 / LD [$C000],A / JR -2
    rom[0x100..0x107].copy_from_slice(&[0x3e, 0x11, 0xea, 0, 0xc0, 0x18, 0xfe]);
    assert!(load(&rom));
    let ram = retro_get_memory_data(SYSTEM).cast::<u8>();
    assert!(!ram.is_null());
    // SAFETY: Strings are terminated and RAM remains live until unload.
    unsafe {
        retro_cheat_set(u32::MAX, true, c"AA1-01F+012301C0".as_ptr());
        retro_cheat_set(0, true, c"BB1-01F".as_ptr());
        retro_run();
        assert_eq!((*ram, *ram.add(1)), (0xaa, 0x23));
        retro_cheat_set(u32::MAX, false, ptr::null());
        retro_reset();
        retro_run();
        assert_eq!(*ram, 0xbb);
        retro_cheat_set(0, true, c"CC1-01F".as_ptr());
        retro_reset();
        retro_run();
        assert_eq!(*ram, 0xcc);
        retro_cheat_set(0, true, c"DD1-01F+BAD".as_ptr());
        retro_reset();
        retro_run();
        assert_eq!(*ram, 0x11);
        retro_cheat_set(2, true, c"AA1-01F".as_ptr());
        retro_cheat_reset();
        retro_reset();
        retro_run();
        assert_eq!(*ram, 0x11);
        retro_cheat_set(1, true, c"EE1-01F".as_ptr());
    }
    retro_unload_game();
    assert!(load(&rom));
    retro_run();
    // SAFETY: This pointer belongs to the newly loaded game.
    unsafe { assert_eq!(*retro_get_memory_data(SYSTEM).cast::<u8>(), 0x11) };
    retro_unload_game();
}

#[test]
fn persistence_includes_cartridge_storage_without_mapping_it_all_as_sram() {
    for (kind, storage, mapped, clock) in [
        (0x20, 0x108101, 0x8000, 0), // MBC6 includes flash
        (0x22, 256, 0, 0),           // MBC7 is serial
        (0xfe, 0x8000, 0x8000, 145), // HuC-3 has a separate RTC
    ] {
        let mut rom = vec![0; 0x8000];
        rom[0x147] = kind;
        rom[0x149] = 3;
        let mut session = Session::new(&rom, options(EmulationMode::ForceDmg)).unwrap();
        let (ptr, len) = session.memory.get(SAVE);
        assert_eq!(len, storage);
        assert_eq!(session.memory.get(RTC).1, clock);
        let map = session.memory.descriptors();
        let sram: usize = map.iter().filter(|d| d.ptr == ptr).map(|d| d.len).sum();
        assert_eq!(sram, mapped);
        // SAFETY: The save area belongs to this session. Both offsets are
        // within the checked length, and reset must retain the allocation.
        unsafe {
            *ptr.cast::<u8>() = 0x56;
            *ptr.cast::<u8>().add(len - 1) = 1;
        }
        session.reset();
        assert_eq!(session.memory.get(SAVE).0, ptr);
        // SAFETY: The two offsets above remain valid after reset.
        unsafe {
            assert_eq!(*ptr.cast::<u8>(), 0x56);
            assert_eq!(*ptr.cast::<u8>().add(len - 1), 1);
        }
    }
}

#[test]
fn separate_rtc_and_battery_survive_reset_and_rewind() {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR to self
    rom[0x147] = 0x10;
    rom[0x149] = 3;
    let mut session = Session::new(&rom, options(EmulationMode::ForceDmg)).unwrap();
    let (sram, n) = session.memory.get(SAVE);
    let (rtc, clock) = session.memory.get(RTC);
    assert_eq!(n, 0x8000);
    assert!(clock > 8);
    assert_eq!(session.memory.get(SYSTEM).1, 0x2000);
    let map = session.memory.descriptors();
    assert!(map.iter().any(|d| d.start == 0x16000 && d.offset == 0x2000));
    assert!(!map.iter().any(|d| d.start == 0x10000));
    // SAFETY: Both buffers are host-managed between ABI calls and have
    // just been checked for size. The clock header is deliberately invalid.
    unsafe {
        *sram.cast::<u8>().add(0x6123) = 0x8a;
        rtc.cast::<u8>().write_bytes(0, clock);
    }
    session.reset();
    assert_eq!(session.memory.get(SAVE).0, sram);
    assert_eq!(session.memory.get(RTC).0, rtc);
    let saved = session.save().unwrap();
    // SAFETY: Reset retains the two session buffers.
    unsafe {
        assert_eq!(*sram.cast::<u8>().add(0x6123), 0x8a);
        assert_ne!(*rtc.cast::<u8>(), 0);
        *sram.cast::<u8>().add(0x6123) = 42;
    }
    session.run([Buttons::default(); 4], [0.0; 2], &mut Output::default());
    let mut damaged = saved.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert!(!session.load(&damaged));
    // SAFETY: Failed loads leave all live pointers and values in place.
    unsafe {
        assert_eq!(*sram.cast::<u8>().add(0x6123), 42);
    }
    assert!(session.load(&saved));
    assert_eq!(session.memory.get(SAVE).0, sram);
    // SAFETY: The validated checkpoint was installed into the same host buffer.
    unsafe {
        assert_eq!(*sram.cast::<u8>().add(0x6123), 0x8a);
    }
}

#[test]
fn super_game_boy_timing_border_crop_and_legacy_video() {
    for mode in [EmulationMode::ForceSgb, EmulationMode::ForceSgb2] {
        let mut choice = options(mode);
        choice.boot = true;
        choice.xrgb = false;
        if mode == EmulationMode::ForceSgb2 {
            choice.source = FrameSource::GameArea;
        }
        let mut session = Session::new(ROM, choice).unwrap();
        assert_eq!(session.ports, 4);
        let av = session.av();
        let (width, height, clock) = if mode == EmulationMode::ForceSgb {
            (256, 224, 4_295_454.0)
        } else {
            (160, 144, 4_194_304.0)
        };
        assert_eq!((av.geometry.width, av.geometry.height), (width, height));
        assert_eq!(av.timing.fps, clock / 70_224.0);
        let mut out = Output::default();
        let mut samples = 0;
        for _ in 0..30 {
            session.run([Buttons::default(); 4], [0.0; 2], &mut out);
            samples += out.samples.len() / 2;
        }
        assert!((samples as f64 - 30.0 * av.timing.sample_rate / av.timing.fps).abs() < 2.0);
        assert_eq!(out.short.len(), (width * height) as usize);
        assert!(out.short.iter().all(|&pixel| pixel < 0x8000));
        session.reset();
        assert_eq!(session.av().timing.fps, av.timing.fps);
    }
}

#[test]
fn all_banks_are_reachable_and_match_the_achievement_addresses() {
    let mut rom = ROM.to_vec();
    rom[0x147] = 0x1b; // MBC5, RAM and battery
    rom[0x149] = 4; // 128 KiB
    let mut session = Session::new(&rom, options(EmulationMode::ForceCgb)).unwrap();
    let map = session.memory.descriptors();
    for entry in &map {
        assert!(entry.len.is_power_of_two());
        assert_eq!(entry.start % entry.len, 0);
        assert!(!entry.ptr.is_null());
    }
    for (address, region, expected) in [
        (0xa000, SAVE, 0),
        (0x16000, SAVE, 0x2000),
        (0x33fff, SAVE, 0x1ffff),
        (0x9fff, VIDEO, 0x1fff),
        (0xe123, SYSTEM, 0x123),
        (0xfdff, SYSTEM, 0x1dff),
        (0x15fff, SYSTEM, 0x7fff),
    ] {
        let mut matches = map
            .iter()
            .filter(|d| (d.start..d.start + d.len).contains(&address));
        let d = matches.next().unwrap();
        assert!(matches.next().is_none());
        let (ptr, len) = session.memory.get(region);
        assert!(expected < len);
        assert_eq!(d.ptr, ptr);
        assert_eq!(d.offset + address - d.start, expected);
        // SAFETY: The offset was checked against the region's capacity.
        unsafe { *ptr.cast::<u8>().add(expected) = 0xb1 };
    }
    let checkpoint = session.save().unwrap();
    assert!(session.load(&checkpoint));
    for (addr, value) in [
        (0x33fff, 0xb1),
        (0x16000, 0xb1),
        (0x15fff, 0xb1),
        (0x9fff, 0xb1),
    ] {
        let d = map
            .iter()
            .find(|d| (d.start..d.start + d.len).contains(&addr))
            .unwrap();
        // SAFETY: A state restore does not invalidate the mapped buffers.
        assert_eq!(
            unsafe { *d.ptr.cast::<u8>().add(d.offset + addr - d.start) },
            value
        );
    }
}

#[test]
fn fallback_audio_and_player_ports_work_without_extension_callbacks() {
    use std::cell::Cell;
    thread_local! { static SUM: Cell<i32> = const {Cell::new(0)}; }
    unsafe extern "C" fn sample(left: i16, right: i16) {
        SUM.set(SUM.get() + i32::from(left) - i32::from(right));
    }
    unsafe extern "C" fn controller(port: u32, _: u32, _: u32, id: u32) -> i16 {
        i16::from((port, id) == (3, 3))
    }
    let host = Host {
        sample: Some(sample),
        input: Some(controller),
        ..Host::default()
    };
    assert!(!host.options().xrgb);
    assert_eq!(host.buttons([true; 4], 1), [Buttons::default(); 4]);
    assert_eq!(host.buttons([true; 4], 4)[3].active_low(), 0x7f);
    host.present(&Output {
        samples: vec![9, 1, -1, 5],
        ..Output::default()
    });
    assert_eq!(SUM.get(), 2);
}

#[test]
fn skipping_firmware_still_resets_the_mapper_before_entering_the_game() {
    let mut rom = vec![0; 0x10000];
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0, 0x40]); // JP $4000
    rom[0x147] = 0x1b; // MBC5, RAM and battery
    rom[0x148] = 1;
    rom[0x149] = 3;
    // Record the bank that the entry point reached. Bank 1 switches to
    // bank 2, where execution stays until the frontend resets the game.
    for (base, value) in [(0x4000, 1), (0x8000, 2)] {
        rom[base..base + 10].copy_from_slice(&[0x3e, value, 0xea, 0, 0xc1, 0x3e, 2, 0xea, 0, 0x20]);
    }
    rom[0x800a..0x800c].copy_from_slice(&[0x18, 0xfe]);
    let mut session = Session::new(&rom, options(EmulationMode::ForceDmg)).unwrap();
    let (work, size) = session.memory.get(SYSTEM);
    assert!(size > 0x100);
    for _ in 0..2 {
        session.run([Buttons::default(); 4], [0.0; 2], &mut Output::default());
        // SAFETY: System RAM covers $C100 and the allocation is stable.
        assert_eq!(unsafe { *work.cast::<u8>().add(0x100) }, 1);
        session.reset();
    }
}
