use super::*;
use vibe_emu_core::Cartridge;

#[test]
fn a_one_frame_group_runs_once_and_only_when_armed() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = game(0);
    let mut session = Session::open(dir.path(), &mut gb);
    let mut entry = Entry::new("Once", "AA1-00F + 015912C1", true);
    entry.frames = NonZeroU32::new(1);
    session
        .change(&mut gb, Change::Save { index: None, entry })
        .unwrap();
    let saved = fs::read(&session.path).unwrap();
    let stored: List = serde_json::from_slice(&saved).unwrap();
    assert!(!stored.entries[0].enabled);
    assert_eq!(stored.entries[0].frames, NonZeroU32::new(1));
    assert!(session.has_timers());
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
    gb.run_until_frame(80_000);
    assert_eq!(gb.inspect().peek(0x100), 0);
    assert_eq!(gb.inspect().peek(0xc112), 0x59);
    gb.edit().write(0xc112, 9).unwrap();
    gb.run_unlinked(160_000);
    assert_eq!(gb.inspect().peek(0xc112), 9);
    session.synchronize(&gb);
    assert!(!session.has_timers());
    assert!(!session.list().entries[0].enabled);
    assert_eq!(fs::read(&session.path).unwrap(), saved);
    session
        .change(
            &mut gb,
            Change::Toggle {
                index: 0,
                enabled: true,
            },
        )
        .unwrap();
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
    let mut next = game(0);
    let reopened = Session::open(dir.path(), &mut next);
    assert!(!reopened.list().entries[0].enabled);
    assert_eq!(next.inspect().peek(0x100), 0);
}

#[test]
fn editing_or_suspending_other_codes_does_not_extend_a_timer() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = game(0);
    let mut session = Session::open(dir.path(), &mut gb);
    let mut entry = Entry::new("First", "aa100f", true);
    entry.frames = NonZeroU32::new(3);
    session
        .change(
            &mut gb,
            Change::Save {
                index: None,
                entry: entry.clone(),
            },
        )
        .unwrap();
    gb.run_until_frame(80_000);
    session.change(&mut gb, save(None, "BB1-01F")).unwrap();
    gb.run_until_frame(80_000);
    entry.name = "Renamed".into();
    session
        .change(
            &mut gb,
            Change::Save {
                index: Some(0),
                entry: entry.clone(),
            },
        )
        .unwrap();
    session
        .change(&mut gb, Change::Master { enabled: false })
        .unwrap();
    gb.run_unlinked(200_000);
    session
        .change(&mut gb, Change::Master { enabled: true })
        .unwrap();
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
    assert_eq!(gb.inspect().peek(0x101), 0xbb);
    gb.run_until_frame(80_000);
    assert_eq!(gb.inspect().peek(0x100), 0);
    assert_eq!(gb.inspect().peek(0x101), 0xbb);
    // A draft that was still open at expiry must not rearm the code.
    session
        .change(
            &mut gb,
            Change::Save {
                index: Some(0),
                entry,
            },
        )
        .unwrap();
    assert!(!session.list().entries[0].enabled);
    assert!(!session.has_timers());
    assert_eq!(gb.inspect().peek(0x100), 0);
}

#[test]
fn older_files_stay_enabled_and_imported_timers_start_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = game(0);
    let mut session = Session::open(dir.path(), &mut gb);
    let json = br#"{"version":1,"enabled":true,"entries":[
        {"name":"original","enabled":true,"codes":"AA1-00F"},
        {"name":"timed","enabled":true,"codes":"BB1-01F","frames":60}
    ]}"#;
    fs::write(&session.path, json).unwrap();
    session.reload(&mut gb).unwrap();
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
    assert_eq!(gb.inspect().peek(0x101), 0);
    assert!(!session.list().entries[1].enabled);
    let mut invalid = Entry::new("", "CC1-00F", true);
    invalid.frames = NonZeroU32::new(MAX_FRAMES + 1);
    assert!(
        session
            .change(
                &mut gb,
                Change::Save {
                    index: Some(0),
                    entry: invalid
                }
            )
            .is_err()
    );
    assert_eq!(fs::read(&session.path).unwrap(), json);
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
}

#[test]
fn warnings_use_split_rom_pages_and_exclude_flash_and_serial_storage() {
    let game = |kind| {
        let mut bytes = vec![0xff; 0x10000];
        bytes[0x147] = kind;
        bytes[0x149] = 0;
        bytes[0x6100] = 0;
        GameBoy::with_cartridge(Default::default(), Cartridge::from_bytes(bytes), None).unwrap()
    };
    let gb = game(0x20);
    // The compare byte exists only in the odd 8 KiB page.
    assert!(describe(&gb, "AA1-00B-E0A").unwrap().warning.is_none());
    assert!(
        describe(&gb, "870100A0")
            .unwrap()
            .warning
            .unwrap()
            .starts_with("Writes")
    );
    assert!(
        describe(&gb, "880100A0")
            .unwrap()
            .warning
            .unwrap()
            .contains("no cartridge RAM")
    );
    assert_eq!(
        describe(&game(0x22), "010100A0")
            .unwrap()
            .warning
            .as_deref(),
        Some("This game has no cartridge RAM at that bank.")
    );
}

fn game(tag: u8) -> GameBoy {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 9;
    rom[0x149] = 2;
    rom[0x190] = tag;
    GameBoy::with_cartridge(Default::default(), Cartridge::from_bytes(rom), None).unwrap()
}

fn save(index: Option<usize>, codes: &str) -> Change {
    Change::Save {
        index,
        entry: Entry::new("  Time ⏱ ", codes, true),
    }
}

#[test]
fn changes_are_atomic_and_scoped_by_cartridge_and_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut gb = game(42);
    let mut session = Session::open(dir.path(), &mut gb);
    assert!(session.problem().is_none());
    assert!(!session.path.exists());
    session
        .change(&mut gb, save(None, "aa1-00f + 01ff03c0"))
        .unwrap();
    assert_eq!(session.list().entries[0].codes, "AA1-00F\n01FF03C0");
    assert_eq!(session.list().entries[0].name, "Time ⏱");
    assert_eq!(gb.inspect().peek(0x100), 0xaa);
    let first = fs::read(&session.path).unwrap();
    for change in [
        save(Some(0), "bb1-00f + invalid"),
        save(Some(4), "bb1-00f"),
        Change::Toggle {
            index: 9,
            enabled: false,
        },
        Change::Delete { index: 42 },
    ] {
        assert!(session.change(&mut gb, change).is_err());
        assert_eq!(fs::read(&session.path).unwrap(), first);
        assert_eq!(gb.inspect().peek(0x100), 0xaa);
    }
    session
        .change(&mut gb, Change::Master { enabled: false })
        .unwrap();
    assert_eq!(gb.inspect().peek(0x100), 0);
    let mut second = game(42);
    let mut reopened = Session::open(dir.path(), &mut second);
    assert!(reopened.list().entries[0].enabled);
    assert!(!reopened.list().enabled);
    assert_eq!(second.inspect().peek(0x100), 0);
    reopened
        .change(&mut second, Change::Master { enabled: true })
        .unwrap();
    assert_eq!(second.inspect().peek(0x100), 0xaa);
    reopened
        .change(
            &mut second,
            Change::Toggle {
                index: 0,
                enabled: false,
            },
        )
        .unwrap();
    assert_eq!(second.inspect().peek(0x100), 0);
    reopened
        .change(&mut second, save(Some(0), "bb1-00f"))
        .unwrap();
    assert_eq!(second.inspect().peek(0x100), 0xbb);
    assert!(
        Session::open(dir.path(), &mut game(43))
            .list()
            .entries
            .is_empty()
    );
    assert!(
        Session::open(&dir.path().join("other"), &mut game(42))
            .list()
            .entries
            .is_empty()
    );
    reopened
        .change(&mut second, Change::Delete { index: 0 })
        .unwrap();
    assert_eq!(second.inspect().peek(0x100), 0);
    assert!(
        Session::open(dir.path(), &mut game(42))
            .list()
            .entries
            .is_empty()
    );
}

#[test]
fn another_window_or_a_bad_file_never_loses_data() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b) = (game(0), game(0));
    let mut first = Session::open(dir.path(), &mut a);
    let mut other = Session::open(dir.path(), &mut b);
    first.change(&mut a, save(None, "AA1-00F")).unwrap();
    assert!(other.change(&mut b, save(None, "BB1-00F")).is_err());
    assert!(other.problem().is_some());
    assert_eq!(b.inspect().peek(0x100), 0);
    other.reload(&mut b).unwrap();
    assert!(other.problem().is_none());
    assert_eq!(b.inspect().peek(0x100), 0xaa);
    let _guard = lock_directory(&first.path).unwrap();
    assert!(other.change(&mut b, Change::Delete { index: 0 }).is_err());
    drop(_guard);
    for bytes in [
        b"not-json".to_vec(),
        br#"{"version":2,"enabled":true,"entries":[]}"#.to_vec(),
        br#"{"version":1,"enabled":true,"entries":[{"name":"","codes":"bad","enabled":true}]}"#
            .to_vec(),
        vec![0; LIMIT as usize + 1],
    ] {
        fs::write(&first.path, &bytes).unwrap();
        let mut again = Session::open(dir.path(), &mut a);
        assert!(again.problem().is_some());
        assert_eq!(a.inspect().peek(0x100), 0);
        assert!(again.change(&mut a, save(None, "AA1-00F")).is_err());
        assert_eq!(fs::read(&first.path).unwrap(), bytes);
        assert!(other.reload(&mut b).is_err());
        assert_eq!(b.inspect().peek(0x100), 0xaa);
    }
}

#[test]
fn descriptions_flag_mismatches_and_battery_writes_without_applying_them() {
    let gb = game(0);
    assert_eq!(
        describe(&gb, "AA1-00F").unwrap().summary,
        "Game Genie · Set $0100 to $AA"
    );
    assert_eq!(
        describe(&gb, "99e-3be-2aa").unwrap().summary,
        "Game Genie · Replace $30 with $99 at $1E3B"
    );
    assert_eq!(
        describe(&gb, "91596dd8").unwrap().summary,
        "GameShark · Write $59 to $01:D86D"
    );
    assert!(describe(&gb, "AA1-00F-AFE").unwrap().warning.is_some());
    assert!(describe(&gb, "AA1-00F-E0A").unwrap().warning.is_none());
    assert!(
        describe(&gb, "010100A0")
            .unwrap()
            .warning
            .unwrap()
            .contains("Back up")
    );
    assert!(describe(&gb, "9101A0D0").unwrap().warning.is_none());
    assert!(describe(&gb, "9701A0D0").unwrap().warning.is_some());
    assert!(
        describe(&gb, "8f0023b0")
            .unwrap()
            .warning
            .unwrap()
            .contains("no cartridge")
    );
    assert_eq!(
        describe(&gb, "AA1-00F + 9101A0D0").unwrap().summary,
        "1 Game Genie · 1 GameShark"
    );
    assert_eq!(gb.inspect().peek(0x100), 0);
}
