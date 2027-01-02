use super::*;
use vibe_emu_core::debug::Region;

#[path = "../../vibe-emu-core/tests/common/sgb_rom.rs"]
mod sgb_rom;

fn fill_sram(gb: &mut GameBoy, value: u8) {
    let mut battery = gb.export_battery(std::time::UNIX_EPOCH).unwrap();
    battery.ram.fill(value);
    gb.import_battery(&battery, vibe_emu_core::cartridge::BatteryClock::Emulated)
        .unwrap();
}

fn rom(cgb: bool, sgb: bool) -> Vec<u8> {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]);
    rom[0x143] = if cgb { 0x80 } else { 0 };
    rom[0x146] = if sgb { 3 } else { 0 };
    rom[0x14b] = 0x33;
    rom
}

#[test]
fn cheats_persist_per_playthrough_and_follow_restarts_and_reloads() {
    let root = std::env::temp_dir().join(format!("vibe-cheats-{}", std::process::id()));
    let mut h = EmulatorHandle::new(EmulationMode::Auto);
    let first = root.join("one/rom.gb");
    let second = root.join("two/rom.gb");
    for path in [&first, &second] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, rom(false, false)).unwrap();
    }
    assert!(h.cheat_operation(r#"{"op":"list"}"#).is_err());
    assert!(h.load_rom_from_file(first.clone(), true));
    assert!(
        h.cheat_operation(r#"{"op":"check","codes":"AA1-00F"}"#)
            .unwrap()["summary"]
            .as_str()
            .unwrap()
            .contains("Game Genie")
    );
    assert_eq!(h.gb.inspect().peek(0x100), 0x18);
    let saved = h
        .cheat_operation(r#"{"op":"save","entry":{"name":"Jump","codes":"aa100f","enabled":true}}"#)
        .unwrap();
    assert_eq!(saved["list"]["entries"][0]["codes"], "AA1-00F");
    assert!(h.cheat_operation(r#"{"op":"delete","index":-1}"#).is_err());
    h.reset();
    assert_eq!(h.gb.inspect().peek(0x100), 0xaa);
    assert!(h.load_rom_from_file(second, true));
    assert_eq!(h.gb.inspect().peek(0x100), 0x18);
    assert!(h.load_rom_from_file(first, true));
    assert_eq!(h.gb.inspect().peek(0x100), 0xaa);
    h.cheat_operation(r#"{"op":"toggle","index":0,"enabled":false}"#)
        .unwrap();
    assert_eq!(h.gb.inspect().peek(0x100), 0x18);
    let deleted = h.cheat_operation(r#"{"op":"delete","index":0}"#).unwrap();
    assert_eq!(deleted["list"]["entries"], serde_json::json!([]));
    let temporary = h
        .cheat_operation(
            r#"{"op":"save","entry":{"name":"Once","codes":"015912C1","enabled":true,"frames":1}}"#,
        )
        .unwrap();
    assert_eq!(temporary["list"]["entries"][0]["frames"], 1);
    h.gb.run_until_frame(80_000);
    assert_eq!(h.gb.inspect().peek(0xc112), 0x59);
    let expired = h.cheat_operation(r#"{"op":"list"}"#).unwrap();
    assert_eq!(expired["list"]["entries"][0]["enabled"], false);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn printer_collects_a_demo_picture_and_releases_the_serial_port() {
    use vibe_emu_core::gameboy::Button;
    use vibe_emu_frontend::prints::Album;

    let root = std::env::temp_dir().join(format!("vibe-prints-{}", std::process::id()));
    let album = Album::new(root.join("prints"));
    let mut handle = EmulatorHandle::new(EmulationMode::ForceCgb);
    assert!(!handle.enable_printer(album.clone()));
    assert!(handle.load_rom(include_bytes!("../../../examples/cloudrise/Cloudrise.gb").to_vec()));
    std::fs::create_dir(&root).unwrap();
    assert!(handle.enable_printer(album.clone()));
    assert!(!handle.start_link(true, "", 5000, false));
    assert!(!handle.enable_mobile_adapter(root.join("unused.cfg"), MobileSettings::default()));
    assert!(!handle.load_rom(Vec::new()));
    for op in 0..=4 {
        assert_eq!(handle.state_operation(&root, op, 11, &root)["ok"], false);
    }
    assert!(handle.save());
    for frame in 0..800 {
        handle.set_input(
            Buttons::default()
                .with(Button::A, (50..53).contains(&frame))
                .active_low(),
        );
        handle.advance_frame();
    }
    let events = handle.printer.as_ref().unwrap().clone();
    handle.reset();
    assert!(!handle.peripheral_attached());
    let id = events.take().unwrap().unwrap();
    let key = i64::try_from(id).unwrap();
    let rows = prints::update(&album, 0, 0).unwrap();
    assert_eq!(rows["items"][0]["id"], id);
    assert_eq!(rows["items"][0]["favorite"], false);
    let pixels = album.pixels(id).unwrap();
    assert_eq!(pixels.len(), 160 * 144);
    assert!([0, 85, 170, 255].iter().all(|color| pixels.contains(color)));
    assert_eq!(
        prints::update(&album, 1, key).unwrap()["items"][0]["favorite"],
        true
    );
    assert_eq!(
        prints::update(&album, 2, key).unwrap()["items"][0]["favorite"],
        false
    );
    assert!(prints::update(&album, 3, -1).is_err());
    assert!(prints::update(&album, 42, key).is_err());
    assert_eq!(
        prints::update(&album, 3, key).unwrap()["items"],
        serde_json::json!([])
    );
    assert!(handle.enable_printer(album));
    assert!(handle.load_rom(rom(true, false)));
    assert!(!handle.peripheral_attached());
    assert_eq!(handle.state_operation(&root, 1, 11, &root)["ok"], true);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn network_sessions_reserve_the_port_and_end_only_on_successful_game_changes() {
    let mut handle = EmulatorHandle::new(EmulationMode::Auto);
    assert!(!handle.start_link(true, "", 5000, false));
    assert!(handle.load_rom(rom(false, false)));
    assert!(!handle.start_link(true, "", 0, false));
    assert!(!handle.start_link(false, " ", 5000, false));
    let root = std::env::temp_dir().join(format!("vibe-link-{}", std::process::id()));
    for reset in [true, false] {
        handle.cable.start(
            network_link::Request::Listen("127.0.0.1:0".parse().unwrap()),
            true,
        );
        assert!(!handle.start_link(false, "127.0.0.1", 5000, false));
        assert!(!handle.enable_mobile_adapter(root.join("unused.cfg"), MobileSettings::default()));
        assert!(!handle.enable_printer(vibe_emu_frontend::prints::Album::new(root.clone())));
        handle.disable_mobile_adapter();
        assert!(!handle.load_rom(vec![]));
        assert!(handle.poll_link(true).in_use());
        for operation in 0..=4 {
            let result = handle.state_operation(&root, operation, 11, &root);
            assert_eq!(result["ok"], false);
            assert!(result["message"].as_str().unwrap().contains("network play"));
        }
        assert!(handle.save());
        if reset {
            handle.reset();
        } else {
            assert!(handle.load_rom(rom(true, false)));
        }
        assert!(!handle.poll_link(true).in_use());
        assert!(handle.link_clock.is_none());
    }
    assert!(!root.exists());
}

#[test]
fn linked_android_frames_exchange_bytes_without_display_copies() {
    use std::time::{Duration, Instant};
    fn player(data: u8, control: u8) -> EmulatorHandle {
        let mut h = EmulatorHandle::new(EmulationMode::Auto);
        let mut bytes = rom(false, false);
        bytes[0x100..0x10a]
            .copy_from_slice(&[0x3e, data, 0xe0, 1, 0x3e, control, 0xe0, 2, 0x18, 0xfe]);
        assert!(h.load_rom(bytes));
        h
    }
    let mut external = player(0x5a, 0x80);
    let mut internal = player(0xc3, 0x81);
    external.cable.start(
        network_link::Request::Listen("127.0.0.1:0".parse().unwrap()),
        false,
    );
    let until = Instant::now() + Duration::from_secs(10);
    let port = loop {
        if let network_link::Status::Listening { port } = external.poll_link(false) {
            break *port;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(internal.start_link(false, " 127.0.0.1 ", port, false));
    while !internal.poll_link(false).connected() || !external.poll_link(false).connected() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    // A redundant adapter-off command must never unplug the cable.
    external.disable_mobile_adapter();
    // Hold the first request in the send queue to simulate a delayed
    // socket. A scheduled redraw must keep showing the previous frame.
    internal.cable.set_paused(true);
    assert!(internal.run_frame());
    let dots = internal.gb.elapsed_dots();
    let screen = internal.frame.clone();
    assert!(
        !internal.advance_frame(),
        "a held frame must not increase playback speed"
    );
    assert!(!internal.run_frame());
    assert_eq!(internal.gb.elapsed_dots(), dots);
    assert_eq!(internal.frame, screen);
    internal.cable.set_paused(false);
    while external.gb.inspect().serial().data != 0xc3
        || internal.gb.inspect().serial().data != 0x5a
        || external.gb.inspect().serial().active
        || internal.gb.inspect().serial().active
    {
        assert!(
            Instant::now() < until,
            "The Android player stopped clocking the link"
        );
        assert!(external.advance_frame());
        // It can take several ticks for the sender to get the reply.
        internal.run_frame();
        std::thread::sleep(Duration::from_millis(1));
    }
    for h in [&internal, &external] {
        assert_ne!(h.gb.inspect().peek(0xff0f) & 8, 0);
    }
    external.reset();
    while internal.poll_link(false).in_use() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(internal.link_clock.is_none());
    assert!(external.link_clock.is_none());
}

#[test]
fn model_selection_preserves_ids_and_checks_both_header_flags() {
    let dmg = Model::from_cgb_flag(false);
    let cgb = Model::from_cgb_flag(true);
    for (id, model) in [
        (1, dmg),
        (2, cgb),
        (3, Model::Mgb),
        (4, Model::Sgb),
        (5, Model::Sgb2),
        (6, Model::Agb0),
        (7, Model::Agb),
        (8, cgb),
        (9, cgb),
    ] {
        assert_eq!(
            EmulationMode::from_android_id(id).model(None, Revisions::default()),
            model
        );
    }
    for color in [false, true] {
        for enhanced in [false, true] {
            let mut rom = rom(color, enhanced);
            let native = Model::from_cgb_flag(color);
            let cart = Cartridge::from_bytes(rom.clone());
            let model =
                |id| EmulationMode::from_android_id(id).model(Some(&cart), Revisions::default());
            assert_eq!(model(0), native);
            assert_eq!(
                model(10),
                if enhanced && !color {
                    Model::Sgb
                } else {
                    native
                }
            );
            assert_eq!(model(11), if enhanced { Model::Sgb } else { native });
            rom[0x14b] = 0;
            assert_eq!(
                EmulationMode::AutoPreferSgb
                    .model(Some(&Cartridge::from_bytes(rom)), Revisions::default()),
                native
            );
        }
    }
    assert_eq!(EmulationMode::from_android_id(-1), EmulationMode::Auto);
}

#[test]
fn automatic_revision_choices_start_the_matching_firmware_and_survive_reset() {
    use vibe_emu_core::hardware::{CgbRevision as Cgb, DmgRevision as Dmg};
    for (index, expected) in [
        Model::Dmg(Dmg::Rev0),
        Model::Dmg(Dmg::RevA),
        Model::Dmg(Dmg::RevB),
        Model::Dmg(Dmg::RevC),
        Model::Cgb(Cgb::Rev0),
        Model::Cgb(Cgb::RevA),
        Model::Cgb(Cgb::RevB),
        Model::Cgb(Cgb::RevC),
        Model::Cgb(Cgb::RevD),
        Model::Cgb(Cgb::RevE),
    ]
    .into_iter()
    .enumerate()
    {
        let mut handle = EmulatorHandle::new(EmulationMode::Auto);
        handle.revisions = if expected.is_cgb() {
            Revisions::from_indices(3, (index - 4) as u8)
        } else {
            Revisions::from_indices(index as u8, 5)
        };
        handle.boot_fallback = BootFallback::BuiltIn;
        assert!(handle.load_rom(rom(expected.is_cgb(), false)));
        let firmware = vibe_emu_frontend::firmware::built_in(expected);
        assert_eq!(handle.gb.model(), expected);
        assert_eq!(handle.gb.inspect().cpu().pc, 0);
        for (addr, byte) in firmware.iter().enumerate() {
            if !(0x100..0x200).contains(&addr) {
                assert_eq!(handle.gb.inspect().peek(addr as u16), *byte);
            }
        }
        assert!(handle.run_frame());
        handle.reset();
        assert_eq!(handle.gb.model(), expected);
        assert_eq!(handle.gb.inspect().cpu().pc, 0);
    }
}

#[test]
fn every_model_uses_its_own_validated_boot_slot() {
    for id in 1..=7 {
        let mut handle = EmulatorHandle::new(EmulationMode::from_android_id(id));
        let model = handle.emulation_mode.model(None, Revisions::default());
        let slot = bootrom_index(model);
        let size = if model.is_cgb() { 0x800 } else { 0x100 };
        let mut boot = vec![id as u8; size];
        boot[..3].copy_from_slice(&[0xc3, 0xfc, 0]);
        boot[252..256].copy_from_slice(&[0x3e, 1, 0xe0, 0x50]);
        assert!(handle.set_boot_rom(slot, boot));
        assert!(!handle.set_boot_rom(slot, vec![0; 123]));
        if model.is_cgb() {
            let expanded = handle.bootroms[slot].as_ref().unwrap();
            assert_eq!(expanded.len(), 0x900);
            assert_eq!(&expanded[0x100..0x200], &[0; 0x100]);
            assert_eq!(expanded[0x200], id as u8);
        }
        assert!(handle.load_rom(rom(model.is_cgb(), model.is_sgb())));
        assert_eq!(handle.gb.model(), model);
        assert_eq!(handle.gb.inspect().cpu().pc, 0);
        assert_eq!(handle.gb.inspect().peek(4), id as u8);
        assert!(handle.run_frame());
        handle.reset();
        assert_eq!(handle.gb.inspect().cpu().pc, 0);
        handle.clear_boot_rom(slot);
        assert!(handle.load_rom(rom(model.is_cgb(), model.is_sgb())));
        assert_eq!(handle.gb.inspect().cpu().pc, 0x100);
    }
}

#[test]
fn android_resolves_the_game_and_border_images_independently() {
    let mut handle = EmulatorHandle::new(EmulationMode::CgbInitialSgbBorder);
    let color = Model::from_cgb_flag(true);
    assert_eq!(handle.boot_image(color).unwrap(), None);
    handle.boot_fallback = BootFallback::BuiltIn;
    assert!(handle.set_boot_rom(3, vec![42; 256]));
    assert_eq!(handle.boot_image(Model::Sgb).unwrap().unwrap(), &[42; 256]);
    assert_eq!(
        handle.boot_image(color).unwrap().unwrap(),
        vibe_emu_frontend::firmware::built_in(color)
    );
    handle.clear_boot_rom(3);
    assert_eq!(
        handle.boot_image(Model::Sgb).unwrap().unwrap(),
        vibe_emu_frontend::firmware::built_in(Model::Sgb)
    );
}

#[test]
fn custom_palette_follows_monochrome_loads_and_resets_without_recoloring_cgb() {
    let mut handle = EmulatorHandle::new(EmulationMode::Auto);
    handle.set_dmg_palette(palette::LCD_GREEN);
    assert!(handle.load_rom(rom(false, false)));
    assert_eq!(handle.gb.inspect().dmg_palette(), palette::LCD_GREEN);
    handle.reset();
    assert_eq!(handle.gb.inspect().dmg_palette(), palette::LCD_GREEN);
    assert!(handle.load_rom(rom(true, false)));
    handle.set_dmg_palette(palette::GREYSCALE);
    assert_eq!(handle.gb.inspect().dmg_palette(), palette::CLASSIC);
    assert!(handle.load_rom(rom(false, false)));
    assert_eq!(handle.gb.inspect().dmg_palette(), palette::GREYSCALE);
}

#[test]
fn color_filters_apply_to_display_copies_only() {
    use palette::CgbColors;
    let shades = [0x102030, 0xaa0000, 0x00bb00, 0xff8056];
    for mode in [
        EmulationMode::ForceCgb,
        EmulationMode::ForceDmg,
        EmulationMode::ForceSgb,
        EmulationMode::ForceCgbSgb,
    ] {
        let mut handle = EmulatorHandle::new(mode);
        let cgb = matches!(mode, EmulationMode::ForceCgb | EmulationMode::ForceCgbSgb);
        assert!(handle.load_rom(rom(cgb, true)));
        handle.set_dmg_palette(shades);
        assert!(handle.run_frame());
        handle.frame.fill(0);
        let center = handle.frame.len() / 2 + 80;
        let before = handle.gb.elapsed_dots();
        handle.prepare_argb(CgbColors::DmgPalette);
        assert_eq!(
            handle.argb[center],
            opaque_pixel(if cgb { shades[3] } else { 0 })
        );
        if handle.frame.len() != FB_PIXELS {
            assert_eq!(handle.argb[0], opaque_pixel(0));
        }
        handle.prepare_argb(CgbColors::Lcd);
        assert_eq!(handle.argb[center] != opaque_pixel(0), cgb);
        handle.prepare_argb(CgbColors::Unfiltered);
        assert!(handle.argb.iter().all(|&p| p == opaque_pixel(0)));
        assert!(handle.frame.iter().all(|&p| p == 0));
        assert_eq!(handle.gb.elapsed_dots(), before);
    }
}

#[test]
fn native_frames_preserve_sgb_viewport_when_border_hidden() {
    for mode in [
        EmulationMode::ForceSgb,
        EmulationMode::ForceSgb2,
        EmulationMode::ForceCgbSgb,
    ] {
        let mut handle = EmulatorHandle::new(mode);
        assert!(handle.load_rom(rom(mode == EmulationMode::ForceCgbSgb, true)));
        assert!(handle.run_frame());
        assert_eq!(handle.dimensions(), (256, 224));
        let full = handle.frame.clone();
        handle.show_border = false;
        handle.copy_frame();
        assert_eq!(handle.dimensions(), (160, 144));
        assert_eq!(handle.frame.len(), FB_PIXELS);
        for y in 0..144 {
            assert_eq!(
                &handle.frame[y * 160..(y + 1) * 160],
                &full[(y + 40) * 256 + 48..(y + 40) * 256 + 208]
            );
        }
        for player in 0..4 {
            handle.set_player_input(player, !(1 << player));
        }
        handle.gb.edit().write(0xff00, 0x20).unwrap();
        for player in 0..4 {
            assert_eq!(
                handle
                    .gb
                    .inspect()
                    .buttons(Player::from_index(player).unwrap())
                    .active_low()
                    & 15,
                15 ^ (1 << player)
            );
        }
    }
}

#[test]
fn initial_border_uses_separate_boots_and_survives_android_reset() {
    let mut handle = EmulatorHandle::new(EmulationMode::CgbInitialSgbBorder);
    let mut sgb_boot = vec![0; 256];
    sgb_boot[..3].copy_from_slice(&[0xc3, 0xfc, 0]);
    sgb_boot[252..].copy_from_slice(&[0x3e, 1, 0xe0, 0x50]);
    assert!(handle.set_boot_rom(3, sgb_boot));
    let mut cgb_boot = vec![0; 0x900];
    cgb_boot[..3].copy_from_slice(&[0xc3, 0xfc, 0]);
    cgb_boot[252..256].copy_from_slice(&[0x3e, 0x11, 0xe0, 0x50]);
    assert!(handle.set_boot_rom(1, cgb_boot));
    let mut cart = Cartridge::from_bytes(sgb_rom::initial_border_rom());
    let mut image = cart.export_battery(std::time::UNIX_EPOCH).unwrap();
    image.ram[0] = 0x57;
    cart.import_battery(&image, vibe_emu_core::cartridge::BatteryClock::Emulated)
        .unwrap();
    assert!(handle.load_cart(cart, false));
    assert_eq!(handle.dimensions(), (256, 224));
    assert_eq!(handle.frame[0], 0x00ff00);
    assert_eq!(handle.gb.inspect().cpu().pc, 0);
    assert!(!handle.gb.inspect().sgb().unwrap().command_host);
    assert_eq!(handle.gb.cartridge().unwrap().ram()[0], 0x57);
    assert!(handle.run_frame());
    assert_eq!(
        handle.gb.inspect().region(Region::WorkRam(0)).unwrap()[0],
        0x42
    );
    handle.reset();
    assert_eq!(handle.gb.inspect().cpu().pc, 0);
    assert_eq!(handle.frame[0], 0x00ff00);
    assert!(handle.run_frame());
    assert_eq!(
        handle.gb.inspect().region(Region::WorkRam(0)).unwrap()[0],
        0x42
    );
}

#[test]
fn skipping_display_copies_preserves_emulation() {
    const CLOUDRISE: &[u8] = include_bytes!("../../../examples/cloudrise/Cloudrise.gb");
    for mode in [EmulationMode::ForceCgb, EmulationMode::ForceSgb] {
        let mut displayed = EmulatorHandle::new(mode);
        let mut skipped = EmulatorHandle::new(mode);
        for handle in [&mut displayed, &mut skipped] {
            assert!(handle.load_rom(CLOUDRISE.to_vec()));
            handle.set_input(0xfe);
        }
        skipped.audio_speed = Speed::Percent(400);
        for _ in 0..100 {
            assert!(displayed.run_frame());
            assert!(skipped.advance_frame());
        }
        assert!(!displayed.audio.is_empty());
        assert!(!skipped.audio.is_empty());
        assert_ne!(displayed.frame, skipped.frame);
        skipped.copy_frame();
        assert_eq!(displayed.frame, skipped.frame);
        let time = std::time::UNIX_EPOCH;
        assert!(
            displayed.gb.save_state_at(time).unwrap() == skipped.gb.save_state_at(time).unwrap()
        );
    }
}

#[test]
fn faulty_rom_returns_without_hanging_android_frame_loop() {
    let mut handle = EmulatorHandle::new(EmulationMode::ForceDmg);
    let mut rom = rom(false, false);
    rom[0x100] = 0xd3;
    handle.load_rom(rom);
    assert!(!handle.run_frame());
}

#[test]
fn resume_then_restart_keeps_elapsed_time_and_the_paired_save() {
    use std::time::{Duration, SystemTime};
    use vibe_emu_core::cartridge::RtcSnapshot;

    let root = std::env::temp_dir().join(format!("vibe-clock-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("rom.gb");
    let session = root.join("a.vstate");
    for ram in [3, 5] {
        let mut data = rom(true, false);
        data[0x147] = 0x10;
        data[0x149] = ram;
        std::fs::write(&path, &data).unwrap();
        let mut game = EmulatorHandle::new(EmulationMode::ForceCgb);
        assert!(game.load_rom(data));
        fill_sram(&mut game.gb, 0x82);
        game.gb.edit().write_bytes(0xc002, &[0x81]).unwrap();
        game.gb
            .advance_cartridge_clock(Duration::from_secs(21 * 3600 + 1800));
        let saved = SystemTime::now() - Duration::from_secs(6 * 3600);
        std::fs::write(
            path.with_extension("sav"),
            game.gb.export_sav(saved).unwrap(),
        )
        .unwrap();
        std::fs::write(&session, game.gb.save_state_at(saved).unwrap()).unwrap();
        let clock = |h: &EmulatorHandle| {
            let Some(RtcSnapshot::Mbc3 { live, .. }) = h.gb.inspect().rtc() else {
                panic!()
            };
            (live.days, live.hours, live.minutes)
        };
        let mut next = EmulatorHandle::new(EmulationMode::ForceCgb);
        assert!(next.load_rom_from_file(path.clone(), true));
        assert_eq!(clock(&next), (1, 3, 30));
        for (keep, expected) in [(true, (1, 3, 30)), (false, (0, 21, 30)), (true, (1, 3, 30))] {
            next.keep_clock_running_on_load = keep;
            assert_eq!(next.state_operation(&root, 3, 11, &session)["ok"], true);
            assert_eq!(clock(&next), expected);
            assert_eq!(next.gb.inspect().peek(0xc002), 0x81);
            assert_eq!(next.gb.cartridge().unwrap().ram()[123], 0x82);
        }
        next.reset();
        assert_eq!(clock(&next), (1, 3, 30));
        assert!(next.save());
        let mut cold = EmulatorHandle::new(EmulationMode::ForceCgb);
        assert!(cold.load_rom_from_file(path.clone(), false));
        assert_eq!(clock(&cold), (1, 3, 30));
        assert_eq!(cold.gb.cartridge().unwrap().ram()[123], 0x82);
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn state_operations_restore_sram_and_report_failed_imports() {
    let root = std::env::temp_dir().join(format!("vibe-state-jni-{}", std::process::id()));
    let mut handle = EmulatorHandle::new(EmulationMode::ForceCgb);
    let mut data = rom(true, false);
    data[0x147] = 3;
    data[0x149] = 3;
    handle.load_rom(data);
    handle.achievements = vibe_emu_achievements::Session::for_launch(true);
    fill_sram(&mut handle.gb, 11);
    assert_eq!(handle.state_operation(&root, 1, 11, &root)["ok"], true);
    fill_sram(&mut handle.gb, 22);
    assert_eq!(handle.state_operation(&root, 2, 11, &root)["ok"], true);
    assert!(
        handle
            .gb
            .cartridge()
            .unwrap()
            .ram()
            .iter()
            .all(|&b| b == 11)
    );
    assert_eq!(handle.state_operation(&root, 2, 12, &root)["ok"], true);
    assert!(
        handle
            .gb
            .cartridge()
            .unwrap()
            .ram()
            .iter()
            .all(|&b| b == 22)
    );
    assert_eq!(
        handle.state_operation(&root, 3, 11, &root.join("missing"))["ok"],
        false
    );
    assert_eq!(handle.state_operation(&root, 1, 99, &root)["ok"], false);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn running_android_states_validate_each_slot_before_offering_resume() {
    use vibe_emu_core::state_store::{Slot, StateStore};
    let root = std::env::temp_dir().join(format!("vibe-resume-jni-{}", std::process::id()));
    let mut handle = EmulatorHandle::new(EmulationMode::ForceDmg);
    let data = rom(false, false);
    assert!(handle.load_rom(data.clone()));
    handle.achievements = vibe_emu_achievements::Session::for_launch(true);
    for _ in 0..4 {
        assert!(handle.run_frame());
    }
    let saved_frame = handle.frame.clone();
    let saved_cycles = handle.gb.elapsed_dots();
    let saved = handle.state_operation(&root, 1, 11, &root);
    assert_eq!(saved["ok"], true);
    let quick = &saved["rows"][10];
    assert_eq!(quick["slot"], 11);
    assert_eq!(quick["present"], true);
    assert_eq!(quick["available"], true);
    assert_eq!(quick["description"], "DMG-C · 0:00:00");
    assert_eq!(
        handle.state_previews[10],
        saved_frame
            .iter()
            .copied()
            .map(opaque_pixel)
            .collect::<Vec<_>>()
    );
    assert!(quick["created_unix"].as_u64().unwrap() > 0);
    assert_eq!(saved["rows"][0]["present"], false);
    for _ in 0..4 {
        assert!(handle.run_frame());
    }
    let colors = [0xddffff, 0xaa9922, 0x663311, 0x442200];
    handle.set_dmg_palette(colors);
    assert_eq!(handle.state_operation(&root, 2, 11, &root)["ok"], true);
    assert_eq!(handle.gb.inspect().dmg_palette(), colors);
    assert_eq!(handle.gb.elapsed_dots(), saved_cycles);
    assert_eq!(handle.frame, saved_frame);
    handle.copy_frame();
    assert_eq!(
        handle.gb.elapsed_dots(),
        saved_cycles,
        "paused redraw must not advance CPU"
    );

    let mut different_model = EmulatorHandle::new(EmulationMode::ForceMgb);
    assert!(different_model.load_rom(data));
    let incompatible = different_model.state_operation(&root, 0, 11, &root);
    assert_eq!(incompatible["ok"], true);
    assert_eq!(incompatible["rows"][10]["present"], true);
    assert_eq!(incompatible["rows"][10]["available"], false);
    assert_eq!(
        incompatible["rows"][10]["description"],
        "Requires DMG-C · Current hardware is MGB"
    );
    assert!(different_model.state_previews.iter().all(Vec::is_empty));
    let store = StateStore::new(&root, &handle.gb).unwrap();
    std::fs::write(store.path(Slot::Number(1)).unwrap(), b"broken").unwrap();
    let damaged = handle.state_operation(&root, 0, 11, &root);
    assert_eq!(damaged["rows"][0]["present"], true);
    assert_eq!(damaged["rows"][0]["available"], false);
    std::fs::remove_file(store.path(Slot::Quick).unwrap()).unwrap();
    assert_eq!(handle.state_operation(&root, 2, 11, &root)["ok"], false);
    assert!(handle.state_previews[10].is_empty());
    assert_eq!(handle.gb.elapsed_dots(), saved_cycles);
    let blocked = root.join("blocked-store");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let unreadable = handle.state_operation(&blocked, 0, 11, &root);
    assert_eq!(unreadable["ok"], false);
    std::fs::create_dir(store.path(Slot::Quick).unwrap()).unwrap();
    let unreadable = handle.state_operation(&root, 0, 11, &root);
    assert_eq!(unreadable["rows"][10]["present"], true);
    assert_eq!(unreadable["rows"][10]["available"], false);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_battery_flush_keeps_the_old_machine_available_for_retry() {
    let root = std::env::temp_dir().join(format!("vibe-save-retry-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("game.gb");
    let save = path.with_extension("sav");
    let mut data = rom(false, false);
    data[0x147] = 3;
    data[0x149] = 3;
    std::fs::write(&path, &data).unwrap();
    let id = handles::create(EmulationMode::ForceDmg).unwrap();
    handles::with(id, |handle| {
        assert!(handle.load_rom_from_file(path.clone(), false));
        fill_sram(&mut handle.gb, 0x55);
        std::fs::create_dir(&save).unwrap();
        assert!(!handle.save());
        assert!(!handle.load_rom_from_file(path, false));
        assert!(!handle.load_rom(data));
        assert_eq!(handle.gb.cartridge().unwrap().ram()[0], 0x55);
        std::fs::remove_dir(&save).unwrap();
        assert!(handle.save());
        assert_eq!(std::fs::read(&save).unwrap()[0], 0x55);
    })
    .unwrap();
    handles::discard(id);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn repeated_handle_lifecycle_preserves_saved_ram_and_rejects_retired_ids() {
    let root = std::env::temp_dir().join(format!("vibe-handle-lifecycle-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("game.gb");
    let mut data = rom(false, false);
    data[0x147] = 3;
    data[0x149] = 3;
    std::fs::write(&path, data).unwrap();

    let mut previous = 0;
    for value in 1..=3 {
        let id = handles::create(EmulationMode::ForceDmg).unwrap();
        assert!(id > previous);
        handles::with(id, |handle| {
            assert!(handle.load_rom_from_file(path.clone(), true));
            fill_sram(&mut handle.gb, value);
            assert_eq!(handle.state_operation(&root, 1, 11, &path)["ok"], true);
            fill_sram(&mut handle.gb, 0);
            assert_eq!(handle.state_operation(&root, 2, 11, &path)["ok"], true);
            assert_eq!(handle.gb.cartridge().unwrap().ram()[0], value);
        })
        .unwrap();
        handles::destroy(id);
        handles::destroy(id);
        assert!(handles::with(id, |_| ()).is_none());

        let candidate = handles::create(EmulationMode::ForceDmg).unwrap();
        assert!(candidate > id);
        handles::with(candidate, |handle| {
            assert!(handle.load_rom_from_file(path.clone(), true));
            assert_eq!(handle.gb.cartridge().unwrap().ram()[0], value);
            fill_sram(&mut handle.gb, 0xff);
        })
        .unwrap();
        handles::discard(candidate);
        handles::destroy(candidate);
        assert_eq!(std::fs::read(path.with_extension("sav")).unwrap()[0], value);
        previous = candidate;
    }
    assert!(handles::with(0, |_| ()).is_none());
    assert!(handles::with(-1, |_| ()).is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn hardcore_review_rejects_saved_and_live_cheats_and_state_loads_until_a_casual_launch() {
    let root = std::env::temp_dir().join(format!("vibe-rules-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("rom.gb");
    std::fs::write(&path, rom(false, false)).unwrap();
    let mut h = EmulatorHandle::new(EmulationMode::Auto);
    assert!(h.load_rom_from_file(path.clone(), true));
    assert!(!h.achievements.rules().hardcore());
    h.cheat_operation(r#"{"op":"save","entry":{"name":"Jump","codes":"aa100f","enabled":true}}"#)
        .unwrap();
    assert_eq!(h.gb.inspect().peek(0x100), 0xaa);
    assert!(h.load_rom_from_file(path.clone(), false));
    let review = vibe_emu_achievements::REVIEW_BUILD;
    assert_eq!(h.achievements.rules().hardcore(), review);
    h.achievements.sign_out();
    h.reset();
    assert_eq!(h.gb.inspect().peek(0x100), if review { 0x18 } else { 0xaa });
    assert_eq!(h.cheat_operation(r#"{"op":"reload"}"#).is_err(), review);
    assert_eq!(h.state_operation(&root, 1, 11, &root)["ok"], true);
    assert_eq!(h.state_operation(&root, 2, 11, &root)["ok"], !review);
    assert!(h.load_rom_from_file(path, true));
    assert_eq!(h.state_operation(&root, 2, 11, &root)["ok"], true);
    assert_eq!(h.gb.inspect().peek(0x100), 0xaa);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn achievements_follow_only_successfully_installed_cartridges() {
    use vibe_emu_achievements::{Credentials, Phase};
    let mut h = EmulatorHandle::new(EmulationMode::Auto);
    assert!(h.load_rom(rom(false, false)));
    // Cause a local error to identify this session without any HTTP request.
    h.achievements.sign_in(&h.gb, Credentials::default());
    assert_eq!(h.achievements.phase(), Phase::Failed);
    assert!(!h.load_rom(Vec::new()));
    assert_eq!(h.achievements.phase(), Phase::Failed);
    h.reset();
    assert!(h.advance_frame());
    assert_eq!(h.achievements.phase(), Phase::Failed);
    assert!(h.load_rom(rom(true, false)));
    assert_eq!(h.achievements.phase(), Phase::SignedOut);
    assert!(h.achievements.take_notice().is_none());
}
