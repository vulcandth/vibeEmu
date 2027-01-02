use crate::sgb_rom;

use vibe_emu_core::{
    cartridge::{Cartridge, MapperKind},
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
    save_state,
    state_store::{Slot, StateStore},
};

fn image(mapper: u8, ram: u8) -> Vec<u8> {
    let mut rom = vec![0; 0x10000];
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x60, 0x01]);
    rom[0x160..0x168].copy_from_slice(&[0x3c, 0xea, 0x00, 0xc0, 0xc3, 0x60, 0x01, 0]);
    rom[0x143] = 0x80;
    rom[0x146] = 3;
    rom[0x14b] = 0x33;
    rom[0x147] = mapper;
    rom[0x149] = ram;
    if mapper == 0xbc {
        rom[0x149] = 0xc1;
        rom[0x14a] = 0x65;
        rom[0x150] = 1;
        rom[0x151] = 0;
        rom[0x152] = 3;
        rom[0x153] = 0x0c;
    }
    rom
}

fn from_image(model: Model, rom: Vec<u8>) -> GameBoy {
    let mut gb = GameBoy::new(model);
    gb.load_cart(Cartridge::from_bytes(rom));
    gb
}

fn machine(model: Model, mapper: u8, ram: u8) -> GameBoy {
    from_image(model, image(mapper, ram))
}

// Keep the state and on-disk recovery matrices in sync. A missing footer
// length means the cartridge has no battery, while Some(0) means no clock.
fn mapper_images() -> impl Iterator<Item = (MapperKind, Vec<u8>, Option<usize>)> {
    use MapperKind::*;
    [
        (NoMbc, 0, 0, None),
        (Mbc1, 3, 3, Some(0)),
        (Mbc2, 6, 0, Some(0)),
        (Mbc3, 0x10, 3, Some(48)),
        (Mbc30, 0x10, 4, Some(48)),
        (Mbc5, 0x1b, 4, Some(0)),
        (Mbc6, 0x20, 3, Some(0)),
        (Mbc7, 0x22, 0, Some(0)),
        (Mmm01, 0x0d, 3, Some(0)),
        (M161, 0x10, 0, None),
        (HuC1, 0xff, 3, Some(0)),
        (HuC3, 0xfe, 3, Some(136)),
        (Tpp1, 0xbc, 3, Some(20)),
        (Unknown(0x7f), 0x7f, 0, None),
    ]
    .into_iter()
    .map(|(kind, header, ram, footer)| {
        let mut rom = image(header, ram);
        match kind {
            Mmm01 => rom.rotate_right(0x8000),
            M161 => {
                rom.resize(0x40000, 0);
                rom[0x134..0x13e].copy_from_slice(b"TETRIS SET");
                rom[0x14d] = 0x3f;
            }
            _ => {}
        }
        (kind, rom, footer)
    })
}

#[test]
fn mapper_snapshots_keep_legacy_types_and_distinguish_sram_from_storage() {
    use MapperKind::*;
    use vibe_emu_core::cartridge::MbcType;
    for (mapper, rom, _) in mapper_images() {
        let mut gb = from_image(Model::Mgb, rom);
        gb.set_cartridge_tilt(0.0, 0.0);
        assert_eq!(gb.take_cartridge_tone(), None);
        let c = gb.cartridge().unwrap();
        let snapshot = gb.inspect().mapper().unwrap();
        let legacy = match mapper {
            NoMbc => MbcType::NoMbc,
            Mbc1 => MbcType::Mbc1,
            Mbc2 => MbcType::Mbc2,
            Mbc3 => MbcType::Mbc3,
            Mbc30 => MbcType::Mbc30,
            Mbc5 => MbcType::Mbc5,
            Tpp1 => MbcType::Tpp1,
            Mmm01 => MbcType::Unknown(0x0d), // The menu header is at the end.
            _ => MbcType::Unknown(c.rom()[0x147]),
        };
        assert_eq!(snapshot.kind, legacy, "{mapper:?}");
        assert_eq!(snapshot.ram_bytes, c.ram().len());
        match mapper {
            Mbc6 => assert_eq!(c.sram(), &c.ram()[..0x8000]),
            Mbc7 | M161 => assert!(c.sram().is_empty()),
            _ => assert_eq!(c.sram(), c.ram()),
        }
        assert_eq!(c.mbc6_mapping().is_some(), mapper == Mbc6);
        assert_eq!(c.huc3_clock().is_some(), mapper == HuC3);
        assert_eq!(c.infrared_output().is_some(), matches!(mapper, HuC1 | HuC3));
    }
}

fn run(gb: &mut GameBoy, count: usize) {
    for _ in 0..count {
        gb.cpu.step(&mut gb.mmu);
    }
}

fn edited_state(bytes: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut json = serde_json::from_slice(&bytes[44..]).unwrap();
    edit(&mut json);
    let payload = serde_json::to_vec(&json).unwrap();
    let mut bytes = bytes[..12].to_vec();
    bytes.extend_from_slice(&Sha256::digest(&payload));
    bytes.extend(payload);
    bytes
}

#[test]
fn legacy_stop_bus_grants_survive_restore_and_release_on_wake() {
    let mut gb = machine(Model::from_cgb_flag(true), 0, 0);
    gb.mmu.write_byte(0xff00, 0x10);
    let state = gb.save_state().unwrap();
    for blocked in [false, true] {
        let legacy = edited_state(&state, |json| {
            let machine = &mut json["machine"];
            machine["cpu"]["stopped"] = true.into();
            machine["cpu"]["stop_vram_blocked"] = blocked.into();
            let ppu = machine["mmu"]["ppu"].as_object_mut().unwrap();
            for field in ["stop_buses", "line_stop_buses", "stop_bus_events"] {
                ppu.remove(field);
            }
            ppu.insert("render_vram_blocked".into(), blocked.into());
        });
        gb.load_state(&legacy).unwrap();
        assert!(gb.cpu.stopped);
        let migrated = crate::save_state::test_value(&gb.mmu.ppu);
        let grants = serde_json::json!({"vram": blocked, "oam": blocked, "palettes": blocked});
        assert_eq!(migrated["stop_buses"], grants);
        assert_eq!(migrated["line_stop_buses"], grants);

        gb.mmu.input.update_state(0xef, &mut gb.mmu.if_reg); // Press A on P10.
        gb.cpu.step(&mut gb.mmu);
        assert!(!gb.cpu.stopped);
        let awake = crate::save_state::test_value(&gb.mmu.ppu);
        assert_eq!(
            awake["stop_buses"],
            serde_json::json!({"vram": false, "oam": false, "palettes": false})
        );
    }
}

#[test]
fn invalid_fetch_phases_are_rejected_before_the_ppu_runs() {
    let mut gb = machine(Model::default(), 0, 0);
    let created = std::time::SystemTime::UNIX_EPOCH;
    let state = gb.save_state_at(created).unwrap();
    for (bg, obj) in [(7, 1), (255, 1), (0, 0), (6, 6), (1, 255)] {
        let bad = edited_state(&state, |json| {
            let ppu = &mut json["machine"]["mmu"]["ppu"];
            ppu["mode3_fetcher_state"] = bg.into();
            ppu["mode3_obj_fetch_active"] = true.into();
            ppu["mode3_obj_fetch_stage"] = obj.into();
        });
        assert!(gb.load_state(&bad).is_err(), "BG={bg} OBJ={obj}");
        assert!(
            gb.save_state_at(created).unwrap() == state,
            "BG={bg} OBJ={obj}"
        );
    }
}

#[test]
fn imported_audio_phase_is_bounded_before_install_or_recovery_write() {
    for model in [
        Model::default(),
        Model::Mgb,
        Model::from_cgb_flag(true),
        Model::Sgb,
        Model::Sgb2,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut gb = machine(model, 3, 3);
        let audio = gb.mmu.apu.enable_output(44_100);
        run(&mut gb, 37);
        let store = StateStore::new(dir.path(), &gb).unwrap();
        store.save(&gb, Slot::Quick).unwrap();
        store.load(&mut gb, Slot::Quick).unwrap();
        let recovery = store.path(Slot::Recovery).unwrap();
        let previous = std::fs::read(&recovery).unwrap();
        let state = gb.save_state().unwrap();
        for phase in [u64::from(model.clock_hz()), u64::from(u32::MAX), u64::MAX] {
            let bad = edited_state(&state, |json| {
                json["machine"]["mmu"]["apu"]["sample_timer_accum"] = phase.into();
            });
            let pc = gb.cpu.pc;
            let cycles = gb.cpu.cycles;
            let ram = gb.mmu.cart.as_ref().unwrap().ram.clone();
            assert!(
                store.load_bytes(&mut gb, &bad).is_err(),
                "{model:?}: {phase}"
            );
            assert_eq!(gb.cpu.pc, pc);
            assert_eq!(gb.cpu.cycles, cycles);
            assert_eq!(gb.mmu.cart.as_ref().unwrap().ram, ram);
            assert_eq!(std::fs::read(&recovery).unwrap(), previous);
        }
        // The largest valid phase must still emit and normalize with the live
        // output queue after restore (including the SGB's different clock).
        let valid = edited_state(&state, |json| {
            json["machine"]["mmu"]["apu"]["sample_timer_accum"] = (model.clock_hz() - 1).into();
        });
        store.load_bytes(&mut gb, &valid).unwrap();
        while audio.pop_stereo().is_some() {}
        run(&mut gb, 100);
        assert!(audio.pop_stereo().is_some());
        let json: serde_json::Value =
            serde_json::from_slice(&gb.save_state().unwrap()[44..]).unwrap();
        assert!(
            json["machine"]["mmu"]["apu"]["sample_timer_accum"]
                .as_u64()
                .unwrap()
                < u64::from(model.clock_hz())
        );
    }
}

#[test]
fn every_model_and_mapper_roundtrips_and_continues_deterministically() {
    let models = [
        Model::Dmg(DmgRevision::Rev0),
        Model::Dmg(DmgRevision::RevA),
        Model::Dmg(DmgRevision::RevB),
        Model::Dmg(DmgRevision::RevC),
        Model::Mgb,
        Model::Cgb(CgbRevision::Rev0),
        Model::Cgb(CgbRevision::RevA),
        Model::Cgb(CgbRevision::RevB),
        Model::Cgb(CgbRevision::RevC),
        Model::Cgb(CgbRevision::RevD),
        Model::Cgb(CgbRevision::RevE),
        Model::Agb0,
        Model::Agb,
        Model::Sgb,
        Model::Sgb2,
    ];
    for model in models {
        for (mapper, rom, footer) in mapper_images() {
            let mut gb = from_image(model, rom.clone());
            let cart = gb.cartridge().unwrap();
            assert_eq!(cart.mapper_kind(), mapper);
            assert_eq!(cart.has_battery(), footer.is_some(), "{mapper:?}");
            run(&mut gb, 77);
            let bytes = gb.save_state().unwrap();
            let mut restored = from_image(model, rom);
            restored
                .load_state(&bytes)
                .unwrap_or_else(|e| panic!("{model:?}/{mapper:?}: {e}"));
            run(&mut gb, 12_000);
            run(&mut restored, 12_000);
            // Ignore wall time in metadata; compare every serialized machine field.
            let state = |g: &GameBoy| -> serde_json::Value {
                serde_json::from_slice(&g.save_state().unwrap()[44..]).unwrap()
            };
            assert_eq!(
                state(&gb)["machine"],
                state(&restored)["machine"],
                "{model:?}/{mapper:?}"
            );
        }
    }
}

#[test]
fn state_clock_catches_up_once_without_advancing_the_machine_or_latch() {
    use std::time::{Duration, UNIX_EPOCH};
    use vibe_emu_core::cartridge::{BatteryClock, RtcSnapshot};

    let saved = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let later = saved + Duration::from_secs(6 * 3600);
    for ram in [3, 5] {
        let dir = tempfile::tempdir().unwrap();
        let mut gb = machine(Model::Mgb, 0x10, ram);
        let store = StateStore::new(dir.path(), &gb).unwrap();
        gb.mmu.write_byte(0, 0x0a);
        gb.mmu.write_byte(0xa000, 0x52);
        gb.mmu.write_byte(0xc123, 0x83);
        for (reg, value) in [(9, 30), (10, 21), (11, 255), (12, 1)] {
            gb.mmu.write_byte(0x4000, reg);
            gb.mmu.write_byte(0xa000, value);
        }
        gb.mmu.write_byte(0x6000, 0);
        gb.mmu.write_byte(0x6000, 1);
        gb.advance_cartridge_clock(Duration::from_millis(250));
        let state = gb.save_state_at(saved).unwrap();
        let initial = gb.inspect().rtc();
        let cycles = gb.cpu.cycles;
        let resume = StateStore::new(dir.path(), &gb)
            .unwrap()
            .with_clock(BatteryClock::CatchUpTo(later));
        // Simulate an already caught-up battery loaded at startup.
        gb.advance_cartridge_clock(later.duration_since(saved).unwrap());
        gb.mmu.write_byte(0xc123, 0);
        for _ in 0..2 {
            resume.load_bytes(&mut gb, &state).unwrap();
            let Some(RtcSnapshot::Mbc3 {
                live,
                latched,
                subsecond_ticks,
            }) = gb.inspect().rtc()
            else {
                panic!()
            };
            assert_eq!(
                (live.days, live.hours, live.minutes, live.carry),
                (0, 3, 30, true)
            );
            assert_eq!(latched.unwrap().hours, 21);
            assert_eq!(subsecond_ticks, 1 << 20);
            assert_eq!(gb.cpu.cycles, cycles);
            assert_eq!(gb.inspect().peek(0xc123), 0x83);
            assert_eq!(gb.cartridge().unwrap().ram()[0], 0x52);
        }
        gb.restart_game();
        gb.mmu.write_byte(0, 0x0a);
        gb.mmu.write_byte(0x6000, 0);
        gb.mmu.write_byte(0x6000, 1);
        gb.mmu.write_byte(0x4000, 10);
        assert_eq!(gb.mmu.read_byte(0xa000), 3);
        store.load_bytes(&mut gb, &state).unwrap();
        assert_eq!(gb.inspect().rtc(), initial);
        for time in [UNIX_EPOCH, later + Duration::from_secs(3600)] {
            let bytes = gb.save_state_at(time).unwrap();
            resume.load_bytes(&mut gb, &bytes).unwrap();
            assert_eq!(gb.inspect().rtc(), initial);
        }
        gb.mmu.write_byte(0x4000, 12);
        gb.mmu.write_byte(0xa000, 0x41);
        let stopped = gb.inspect().rtc();
        let state = gb.save_state_at(saved).unwrap();
        resume.load_bytes(&mut gb, &state).unwrap();
        assert_eq!(gb.inspect().rtc(), stopped);
    }
}

#[test]
fn suspended_time_only_affects_running_cartridge_clocks() {
    use std::time::Duration;
    use vibe_emu_core::cartridge::RtcSnapshot;
    let elapsed = Duration::from_secs(3600 + 60);
    GameBoy::new(Model::Mgb).advance_cartridge_clock(elapsed);
    let mut plain = machine(Model::Mgb, 3, 3);
    let original = plain.save_state_at(std::time::UNIX_EPOCH).unwrap();
    plain.advance_cartridge_clock(elapsed);
    assert_eq!(
        plain.save_state_at(std::time::UNIX_EPOCH).unwrap(),
        original
    );

    let mut gb = machine(Model::Mgb, 0xbc, 3);
    let stopped = gb.inspect().rtc();
    gb.advance_cartridge_clock(elapsed);
    assert_eq!(gb.inspect().rtc(), stopped);
    gb.mmu.write_byte(3, 0x19);
    gb.advance_cartridge_clock(elapsed);
    let Some(RtcSnapshot::Tpp1 { live, latched, .. }) = gb.inspect().rtc() else {
        panic!()
    };
    assert_eq!(live, [0, 1, 1, 0]);
    assert_eq!(latched, [0; 4]);

    let mut gb = machine(Model::Mgb, 0xfe, 3);
    gb.advance_cartridge_clock(elapsed);
    assert_eq!(gb.cartridge().unwrap().huc3_clock().unwrap().minutes, 61);
}

#[test]
fn browser_lists_empty_saved_corrupt_and_reserved_slots() {
    let dir = tempfile::tempdir().unwrap();
    let gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    for slot in Slot::ALL {
        assert!(store.metadata(slot).unwrap().is_none());
        assert!(!slot.label().is_empty());
        if slot != Slot::Recovery {
            store.save(&gb, slot).unwrap();
            let metadata = store.metadata(slot).unwrap().unwrap();
            assert_eq!(metadata.model, gb.model);
            assert_eq!(metadata.rom_sha256, save_state::rom_identity(&gb).unwrap());
            assert_eq!(metadata.cycles, gb.cpu.cycles);
        }
    }
    assert!(store.save(&gb, Slot::Recovery).is_err());
    assert!(store.metadata(Slot::Recovery).unwrap().is_none());
    for slot in [Slot::Number(0), Slot::Number(11), Slot::Number(255)] {
        assert!(store.path(slot).is_err());
        assert!(store.metadata(slot).is_err());
    }
    let path = store.path(Slot::Number(1)).unwrap();
    std::fs::write(&path, b"corrupt state").unwrap();
    assert!(store.metadata(Slot::Number(1)).is_err());
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(store.metadata(Slot::Number(1)).is_err());
}

#[test]
fn frontend_data_follows_slots_import_and_repeated_undo() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let plain = gb.save_state().unwrap();
    assert!(
        !plain
            .windows(b"\"frontend\"".len())
            .any(|w| w == b"\"frontend\"")
    );
    let path = dir.path().join("first.vstate");
    let first = [0, 128, 255];
    store.with_frontend_data(&first).export(&gb, &path).unwrap();
    let slot = Slot::Number(7);
    run(&mut gb, 42);
    let saved = gb.cpu.cycles;
    store.with_frontend_data(b"second").save(&gb, slot).unwrap();
    let bytes = std::fs::read(store.path(slot).unwrap()).unwrap();
    assert_eq!(gb.prepare_state(&bytes).unwrap().cpu.cycles, saved);
    assert_eq!(store.metadata(slot).unwrap().unwrap().cycles, saved);

    let incoming = store
        .with_frontend_data(b"second")
        .import(&mut gb, &path)
        .unwrap();
    assert_eq!(incoming, first);
    assert_ne!(gb.cpu.cycles, saved);
    let undo = store
        .with_frontend_data(&incoming)
        .load(&mut gb, Slot::Recovery)
        .unwrap();
    assert_eq!(undo, b"second");
    assert_eq!(gb.cpu.cycles, saved);
    assert_eq!(
        store
            .with_frontend_data(&undo)
            .load(&mut gb, Slot::Recovery)
            .unwrap(),
        first
    );
    assert_eq!(
        store
            .with_frontend_data(&first)
            .load(&mut gb, slot)
            .unwrap(),
        b"second"
    );
    assert_eq!(gb.cpu.cycles, saved);

    // Reading a plain v1 state never carries over an earlier attachment.
    assert!(
        store
            .with_frontend_data(b"second")
            .load_bytes(&mut gb, &plain)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .with_frontend_data(&[])
            .load(&mut gb, Slot::Recovery)
            .unwrap(),
        b"second"
    );
    assert!(
        store
            .with_frontend_data(b"reserved")
            .save(&gb, Slot::Recovery)
            .is_err()
    );
}

#[test]
fn frontend_limits_protect_machine_slot_and_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let mut data = vec![255; save_state::MAX_FRONTEND_BYTES];
    store
        .with_frontend_data(&data)
        .save(&gb, Slot::Quick)
        .unwrap();
    let path = store.path(Slot::Quick).unwrap();
    let old = std::fs::read(&path).unwrap();
    assert_eq!(
        store
            .with_frontend_data(b"before")
            .load_bytes(&mut gb, &old)
            .unwrap(),
        data
    );
    let recovery = store.path(Slot::Recovery).unwrap();
    let previous = std::fs::read(&recovery).unwrap();
    run(&mut gb, 33);
    let current = gb.cpu.cycles;

    data.push(0);
    let too_large = store.with_frontend_data(&data);
    assert!(too_large.save(&gb, Slot::Quick).is_err());
    assert!(too_large.load(&mut gb, Slot::Quick).is_err());
    assert_eq!(std::fs::read(path).unwrap(), old);
    let invalid = edited_state(&previous, |json| json["frontend"] = serde_json::json!(data));
    assert!(store.load_bytes(&mut gb, &invalid).is_err());
    assert_eq!(gb.cpu.cycles, current);
    assert_eq!(std::fs::read(recovery).unwrap(), previous);
}

#[test]
fn export_import_replacement_and_failed_import_preserve_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let external = dir.path().join("exported/game.vstate");
    store.export(&gb, &external).unwrap();
    run(&mut gb, 91);
    gb.mmu.cart.as_mut().unwrap().ram.fill(0x42);
    store.export(&gb, &external).unwrap();
    let saved_pc = gb.cpu.pc;
    let saved_cycles = gb.cpu.cycles;
    run(&mut gb, 33);
    gb.mmu.cart.as_mut().unwrap().ram.fill(0x99);
    let previous_cycles = gb.cpu.cycles;
    store.import(&mut gb, &external).unwrap();
    assert_eq!(gb.cpu.pc, saved_pc);
    assert_eq!(gb.cpu.cycles, saved_cycles);
    assert!(gb.mmu.cart.as_ref().unwrap().ram.iter().all(|b| *b == 0x42));
    assert_eq!(
        store.metadata(Slot::Recovery).unwrap().unwrap().cycles,
        previous_cycles
    );
    let recovery = std::fs::read(store.path(Slot::Recovery).unwrap()).unwrap();
    for path in [dir.path().join("missing.vstate"), external.clone()] {
        std::fs::write(&external, b"invalid export").unwrap();
        assert!(store.import(&mut gb, &path).is_err());
        assert_eq!(gb.cpu.cycles, saved_cycles);
        assert_eq!(
            std::fs::read(store.path(Slot::Recovery).unwrap()).unwrap(),
            recovery
        );
    }
    // A directory in place of the destination makes replacement fail safely.
    assert!(store.export(&gb, dir.path()).is_err());
    store.load(&mut gb, Slot::Recovery).unwrap();
    assert_eq!(gb.cpu.cycles, previous_cycles);
    assert!(gb.mmu.cart.as_ref().unwrap().ram.iter().all(|b| *b == 0x99));
}

#[test]
fn oversized_files_and_machine_snapshots_are_rejected() {
    use vibe_emu_core::state_store;
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let path = dir.path().join("oversized.vstate");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(save_state::MAX_STATE_BYTES as u64 + 1)
        .unwrap();
    drop(file);
    assert!(
        state_store::read(&path)
            .unwrap_err()
            .to_string()
            .contains("size limit")
    );
    assert!(store.import(&mut gb, &path).is_err());
    assert_eq!(gb.cpu.pc, 0x100);
    assert!(store.metadata(Slot::Recovery).unwrap().is_none());
    // Public cartridge storage can be enlarged by a caller. Export must not
    // replace a valid file with a snapshot that the reader cannot accept.
    store.save(&gb, Slot::Quick).unwrap();
    let quick = store.path(Slot::Quick).unwrap();
    let previous = std::fs::read(&quick).unwrap();
    gb.mmu
        .cart
        .as_mut()
        .unwrap()
        .ram
        .resize(save_state::MAX_STATE_BYTES, 255);
    assert!(
        store
            .save(&gb, Slot::Quick)
            .unwrap_err()
            .to_string()
            .contains("size limit")
    );
    assert_eq!(std::fs::read(quick).unwrap(), previous);
}

#[test]
fn malformed_fixed_arrays_and_missing_rom_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut empty = GameBoy::new(Model::Mgb);
    assert!(empty.save_state().is_err());
    assert!(StateStore::new(dir.path(), &empty).is_err());
    let mut gb = machine(Model::Mgb, 3, 3);
    let bytes = gb.save_state().unwrap();
    assert!(empty.load_state(&bytes).is_err());
    for length in [0, 126, 128] {
        let bad = edited_state(&bytes, |json| {
            json["machine"]["mmu"]["hram"] = vec![0; length].into();
        });
        let error = gb.load_state(&bad).unwrap_err().to_string();
        assert!(
            error.contains(&format!("invalid length {length},")),
            "{error}"
        );
        assert!(error.contains("an array of 127 elements"), "{error}");
        assert_eq!(gb.cpu.pc, 0x100);
    }
    let no_cart = edited_state(&bytes, |json| {
        json["machine"]["mmu"]["cart"] = serde_json::Value::Null
    });
    assert!(gb.load_state(&no_cart).is_err());
    let bad_metadata = edited_state(&bytes, |json| json["metadata"] = serde_json::Value::Null);
    assert!(save_state::metadata(&bad_metadata).is_err());
}

#[test]
fn load_restores_all_sram_and_recovery_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Cgb(CgbRevision::RevE), 0x1b, 4);
    gb.mmu
        .cart
        .as_mut()
        .unwrap()
        .ram
        .iter_mut()
        .enumerate()
        .for_each(|(i, b)| *b = (i / 0x2000) as u8);
    let saved = gb.mmu.cart.as_ref().unwrap().ram.clone();
    let store = StateStore::new(dir.path(), &gb).unwrap();
    store.save(&gb, Slot::Quick).unwrap();
    gb.mmu.cart.as_mut().unwrap().ram.fill(0x99);
    store.load(&mut gb, Slot::Quick).unwrap();
    assert_eq!(gb.mmu.cart.as_ref().unwrap().ram, saved);
    let mut restarted = machine(gb.model, 0x1b, 4);
    store.load(&mut restarted, Slot::Recovery).unwrap();
    assert!(
        restarted
            .mmu
            .cart
            .as_ref()
            .unwrap()
            .ram
            .iter()
            .all(|&b| b == 0x99)
    );
    store.load(&mut gb, Slot::Quick).unwrap();
    store.load(&mut gb, Slot::Recovery).unwrap();
    assert_eq!(gb.mmu.cart.as_ref().unwrap().ram, saved);
}

#[test]
fn invalid_files_and_wrong_machine_leave_state_untouched() {
    let mut gb = machine(Model::Dmg(DmgRevision::RevC), 3, 3);
    let bytes = gb.save_state().unwrap();
    for bad in [
        vec![],
        bytes[..100].to_vec(),
        {
            let mut b = bytes.clone();
            b[8] = 2;
            b
        },
        {
            let mut b = bytes.clone();
            b[100] ^= 1;
            b
        },
    ] {
        assert!(gb.load_state(&bad).is_err());
        assert_eq!(gb.cpu.pc, 0x100);
    }
    let other = machine(Model::Mgb, 3, 3).save_state().unwrap();
    assert!(gb.load_state(&other).is_err());
    gb.mmu.cart.as_mut().unwrap().rom[0x300] ^= 1;
    assert!(gb.load_state(&bytes).is_err());
    assert_eq!(save_state::metadata(&bytes).unwrap().version, 1);
}

#[test]
fn external_sessions_are_rejected_and_loopback_is_preserved() {
    use vibe_emu_core::serial::{LinkPort, NullLinkPort};
    struct External;
    impl LinkPort for External {
        fn transfer(&mut self, b: u8) -> u8 {
            b
        }
    }
    let mut gb = machine(Model::Mgb, 0, 0);
    let bytes = gb.save_state().unwrap();
    gb.mmu.serial.connect(Box::new(External));
    assert!(gb.save_state().is_err());
    assert!(gb.load_state(&bytes).is_err());
    gb.mmu.serial.connect(Box::new(NullLinkPort::new(true)));
    let bytes = gb.save_state().unwrap();
    gb.load_state(&bytes).unwrap();
    assert!(gb.save_state().is_ok());
}

#[test]
fn sram_restore_is_flushed_to_original_battery_file_and_undo_recovers_it() {
    for (mapper, rom, footer) in mapper_images() {
        let Some(footer_len) = footer else { continue };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("game.gb");
        std::fs::write(&path, rom).unwrap();
        let mut gb = GameBoy::new(Model::Mgb);
        gb.load_cart(Cartridge::from_file(&path).unwrap());
        let cart = gb.mmu.cart.as_mut().unwrap();
        for (i, b) in cart.ram.iter_mut().enumerate() {
            *b = (i / 512 % 16) as u8;
        }
        let expected = cart.ram.clone();
        let store = StateStore::new(dir.path(), &gb).unwrap();
        store.save(&gb, Slot::Number(10)).unwrap();
        gb.mmu.cart.as_mut().unwrap().ram.fill(7);
        store.load(&mut gb, Slot::Number(10)).unwrap();
        gb.mmu.cart.as_mut().unwrap().save_ram().unwrap();
        let check_save = |ram: &[u8]| {
            let save = std::fs::read(path.with_extension("sav")).unwrap();
            assert_eq!(save.len(), ram.len() + footer_len);
            assert_eq!(&save[..ram.len()], ram, "mapper {mapper:?}");
            assert_eq!(Cartridge::from_file(&path).unwrap().ram, ram);
        };
        check_save(&expected);
        store.load(&mut gb, Slot::Recovery).unwrap();
        gb.mmu.cart.as_mut().unwrap().save_ram().unwrap();
        check_save(&vec![7; expected.len()]);
    }
}

#[test]
fn failed_recovery_write_and_atomic_replace_do_not_destroy_existing_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = machine(Model::Mgb, 3, 3);
    let store = StateStore::new(dir.path(), &gb).unwrap();
    store.save(&gb, Slot::Number(1)).unwrap();
    let old = std::fs::read(store.path(Slot::Number(1)).unwrap()).unwrap();
    gb.mmu.cart.as_mut().unwrap().ram.fill(3);
    let recovery = store.path(Slot::Recovery).unwrap();
    std::fs::create_dir_all(&recovery).unwrap();
    assert!(store.load(&mut gb, Slot::Number(1)).is_err());
    assert!(gb.mmu.cart.as_ref().unwrap().ram.iter().all(|&b| b == 3));
    assert_eq!(
        std::fs::read(store.path(Slot::Number(1)).unwrap()).unwrap(),
        old
    );
    assert!(store.save(&gb, Slot::Number(0)).is_err());
    assert!(vibe_emu_core::state_store::write_atomic(&recovery, b"failed").is_err());
    assert_eq!(
        std::fs::read_dir(recovery.parent().unwrap())
            .unwrap()
            .count(),
        2
    );
}

#[test]
fn initial_border_restores_older_monochrome_cgb_states_without_a_border() {
    let mut rom = sgb_rom::initial_border_rom();
    rom[0x143] = 0;
    let mut gb = from_image(Model::from_cgb_flag(true), rom);
    gb.mmu.wram[0][0] = 0x57;
    let old_state = gb.save_state().unwrap();
    let lcd = gb.mmu.ppu.framebuffer()[0];
    gb.mmu.wram[0][0] = 0;
    assert!(gb.borrow_sgb_border(None, 120));
    gb.load_state(&old_state).unwrap();
    assert_eq!(gb.mmu.wram[0][0], 0x57);
    assert!(!gb.mmu.ppu.sgb.as_ref().unwrap().is_command_host());
    assert_eq!(gb.mmu.ppu.display_framebuffer()[0], 0x00ff00);
    assert_eq!(gb.mmu.ppu.display_framebuffer()[40 * 256 + 48], lcd);
    let new_state = gb.save_state().unwrap();
    gb.reset();
    gb.load_state(&new_state).unwrap();
    assert_eq!(gb.mmu.ppu.display_framebuffer()[0], 0x00ff00);
    gb.enable_sgb_extensions();
    assert!(gb.load_state(&old_state).is_err());
    assert!(gb.load_state(&new_state).is_err());
}

#[test]
fn hybrid_and_initial_border_roundtrip() {
    for initial in [false, true] {
        let mut gb = GameBoy::new(Model::from_cgb_flag(true));
        if !initial {
            gb.enable_sgb_extensions();
        }
        gb.load_cart(Cartridge::from_bytes(sgb_rom::initial_border_rom()));
        if initial {
            assert!(gb.borrow_sgb_border(None, 600));
        }
        run(&mut gb, 1000);
        let bytes = gb.save_state().unwrap();
        let before = gb.mmu.ppu.display_framebuffer().to_vec();
        run(&mut gb, 1000);
        gb.load_state(&bytes).unwrap();
        assert_eq!(gb.mmu.ppu.display_framebuffer(), before);
    }
}

#[test]
fn checksummed_invalid_indices_are_rejected_without_mutation() {
    use sha2::{Digest, Sha256};
    let mut gb = machine(Model::Mgb, 3, 3);
    let bytes = gb.save_state().unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&bytes[44..]).unwrap();
    for field in ["wram_bank", "dma_cycles"] {
        let saved = json["machine"]["mmu"][field].clone();
        json["machine"]["mmu"][field] = 65535.into();
        let payload = serde_json::to_vec(&json).unwrap();
        let mut invalid = bytes[..12].to_vec();
        invalid.extend_from_slice(&Sha256::digest(&payload));
        invalid.extend(payload);
        assert!(gb.load_state(&invalid).is_err());
        assert_eq!(gb.cpu.pc, 0x100);
        json["machine"]["mmu"][field] = saved;
    }
}

#[test]
fn partially_completed_vram_dma_can_resume_only_within_its_remaining_block() {
    let mut gb = machine(Model::Cgb(CgbRevision::RevE), 0, 0);
    gb.mmu.write_byte(0xff40, 0);
    for i in 0..16 {
        gb.mmu.write_byte(0xc000 + i, 0x40 + i as u8);
    }
    gb.mmu.write_byte(0xff51, 0xc0);
    gb.mmu.write_byte(0xff52, 0);
    gb.mmu.write_byte(0xff53, 0x80);
    gb.mmu.write_byte(0xff54, 0);
    gb.mmu.write_byte(0xff55, 0);
    run(&mut gb, 1);
    let saved = gb.save_state().unwrap();
    // One byte has been written. Sixteen more bytes would run past the
    // block even though the byte count alone fits within a single block.
    let invalid = edited_state(&saved, |state| {
        let dma = &mut state["machine"]["mmu"]["hdma"];
        assert_eq!(dma["burst_bytes"], 15);
        dma["burst_bytes"] = 16.into();
    });
    assert!(gb.load_state(&invalid).is_err());
    gb.load_state(&saved).unwrap();
    run(&mut gb, 8);
    assert!(!gb.mmu.gdma_active());
    for i in 0..16 {
        assert_eq!(gb.mmu.read_byte(0x8000 + i), 0x40 + i as u8);
    }
}

#[test]
fn pending_dma_timer_serial_audio_and_rtc_continue_exactly() {
    use vibe_emu_core::serial::NullLinkPort;
    for model in [Model::Mgb, Model::from_cgb_flag(true), Model::Sgb2] {
        let mut gb = machine(model, 0x10, 4);
        let audio = gb.mmu.apu.enable_output(44_100);
        gb.mmu.serial.connect(Box::new(NullLinkPort::new(true)));
        for (addr, value) in [
            (0xff26, 0x80),
            (0xff24, 0x77),
            (0xff25, 0xff),
            (0xff11, 0x80),
            (0xff12, 0xf3),
            (0xff13, 0xff),
            (0xff14, 0x87),
            (0xff1a, 0x80),
            (0xff1c, 0x20),
            (0xff1e, 0x87),
            (0xff21, 0xf2),
            (0xff22, 0x25),
            (0xff23, 0x80),
            (0xff05, 0xfe),
            (0xff06, 0x73),
            (0xff07, 5),
            (0xff01, 0x5a),
            (0xff02, 0x81),
            (0xff46, 0xc0),
            (0x0000, 0x0a),
            (0x4000, 8),
            (0xa000, 37),
        ] {
            gb.mmu.write_byte(addr, value);
        }
        // Execute from HRAM while OAM DMA owns the cartridge bus.
        gb.mmu.hram[..3].copy_from_slice(&[0x00, 0x18, 0xfd]);
        gb.cpu.pc = 0xff80;
        for steps in [1, 3, 17, 99, 777] {
            run(&mut gb, steps);
            while audio.pop_stereo().is_some() {}
            let saved = gb.save_state().unwrap();
            let mut restored = machine(model, 0x10, 4);
            let restored_audio = restored.mmu.apu.enable_output(44_100);
            restored.load_state(&saved).unwrap();
            run(&mut gb, 1000);
            run(&mut restored, 1000);
            let a: serde_json::Value =
                serde_json::from_slice(&gb.save_state().unwrap()[44..]).unwrap();
            let b: serde_json::Value =
                serde_json::from_slice(&restored.save_state().unwrap()[44..]).unwrap();
            assert_eq!(a["machine"], b["machine"]);
            let samples = |q: &vibe_emu_core::audio_queue::AudioConsumer| {
                let mut v = vec![];
                while let Some(s) = q.pop_stereo() {
                    v.push(s)
                }
                v
            };
            assert_eq!(samples(&audio), samples(&restored_audio));
        }
    }
}

#[test]
fn pending_sgb_tile_transfer_and_packet_bits_survive_restore() {
    let mut gb = machine(Model::Sgb2, 0, 0);
    let mut packet = [0; 16];
    packet[0] = (0x13 << 3) | 1;
    packet[1] = 1;
    gb.mmu.write_byte(0xff00, 0);
    gb.mmu.write_byte(0xff00, 0x30);
    for (i, byte) in packet.into_iter().enumerate() {
        for bit in 0..8 {
            gb.mmu
                .write_byte(0xff00, if byte & (1 << bit) == 0 { 0x20 } else { 0x10 });
            gb.mmu.write_byte(0xff00, 0x30);
        }
        if i == 8 {
            let saved = gb.save_state().unwrap();
            gb.load_state(&saved).unwrap();
        }
    }
    gb.mmu.write_byte(0xff00, 0x20);
    gb.mmu.write_byte(0xff00, 0x30);
    let saved = gb.save_state().unwrap();
    gb.load_state(&saved).unwrap();
    run(&mut gb, 80000);
}

#[test]
fn lcd_restart_and_boot_mapped_states_roundtrip() {
    for model in [Model::default(), Model::Mgb, Model::from_cgb_flag(true)] {
        let mut gb = machine(model, 3, 3);
        gb.mmu.write_byte(0xff40, 0);
        gb.mmu.write_byte(0xff40, 0x91);
        for _ in 0..30 {
            run(&mut gb, 7);
            let saved = gb.save_state().unwrap();
            gb.load_state(&saved).unwrap();
        }
        gb.mmu
            .load_boot_rom(vec![0; if model.is_cgb() { 0x900 } else { 0x100 }]);
        let bytes = gb.save_state().unwrap();
        gb.load_state(&bytes).unwrap();
        gb.mmu.boot_rom.as_mut().unwrap()[0] = 1;
        assert!(gb.load_state(&bytes).is_err());
    }
}

#[test]
fn legacy_timerless_mbc3_state_keeps_ram_and_discards_synthetic_clock() {
    for (size, mapper) in [(3, "Mbc3"), (5, "Mbc30")] {
        let mut gb = machine(Model::default(), 0x13, size);
        let timer = machine(Model::default(), 0x10, size).save_state().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&timer[44..]).unwrap();
        let mut clock = json["machine"]["mmu"]["cart"]["mbc_state"][mapper]["rtc"].clone();
        // This field did not exist in the original save-state format.
        clock.as_object_mut().unwrap().remove("dot_remainder");
        let legacy = edited_state(&gb.save_state().unwrap(), |json| {
            let cart = &mut json["machine"]["mmu"]["cart"];
            cart["mbc_state"][mapper]["rtc"] = clock;
            cart["ram"][0] = 42.into();
        });
        gb.load_state(&legacy).unwrap();
        assert_eq!(gb.mmu.cart.as_ref().unwrap().ram[0], 42);
        gb.mmu.write_byte(0, 0x0a);
        gb.mmu.write_byte(0x4000, 8);
        assert_eq!(gb.mmu.read_byte(0xa000), 0xff);
    }
}
