use super::*;
use std::fs;

struct Player {
    guard: Session,
    gb: Mutex<Box<GameBoy>>,
}

fn make_rom(dir: &Path, kind: u8) -> PathBuf {
    let path = dir.join("test.gb");
    let mut bytes = vec![0; 32 * 1024];
    bytes[0x147] = kind;
    bytes[0x149] = 2;
    fs::write(&path, bytes).unwrap();
    path
}

impl Player {
    fn open(path: &Path) -> Self {
        let (cart, guard) = Session::load(path).unwrap();
        let mut gb = Box::<GameBoy>::default();
        gb.load_cart(cart);
        Self {
            guard: guard.unwrap(),
            gb: Mutex::new(gb),
        }
    }

    fn edit(&self, byte: u8) {
        self.gb
            .lock()
            .unwrap()
            .import_sav(&vec![byte; 8192], BatteryClock::Emulated)
            .unwrap();
    }

    fn bytes(&self) -> Vec<u8> {
        self.gb.lock().unwrap().export_sav(UNIX_EPOCH).unwrap()
    }

    fn save(&self) -> io::Result<()> {
        self.guard.flush(&self.gb)
    }

    fn poll(&self, panel: &mut Panel) {
        panel.due = Instant::now();
        panel.tick(&self.gb).unwrap();
    }

    #[track_caller]
    fn wait_for_write(&self, panel: &mut Panel) -> io::Result<()> {
        let result = panel
            .pending
            .take()
            .expect("queued save")
            .recv_timeout(Duration::from_secs(20))
            .expect("save worker");
        // The worker sends its result while it still holds history. Wait for
        // it to unlock before counting the next two nonblocking polls.
        drop(self.guard.history.lock().unwrap());
        result
    }

    fn autosave(&self) -> io::Result<()> {
        let mut panel = Panel::new(Some(self.guard.clone()));
        self.poll(&mut panel);
        assert!(panel.pending.is_none());
        self.poll(&mut panel);
        self.wait_for_write(&mut panel)
    }

    fn import(&self, path: &Path) -> io::Result<()> {
        self.guard.import(&mut self.gb.lock().unwrap(), path)
    }
}

#[test]
fn linked_windows_have_independent_ram_and_the_last_actual_save_wins() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let sav = path.with_extension("sav");
    fs::write(&sav, vec![1; 8192]).unwrap();
    let a = Player::open(&path);
    let b = Player::open(&path);
    a.edit(2);
    a.autosave().unwrap();
    b.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
    assert_eq!(b.bytes(), vec![1; 8192]);
    b.edit(3);
    b.autosave().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), b.bytes());
    assert_eq!(a.bytes(), vec![2; 8192]);
    a.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), b.bytes());
    let copy = dir.path().join("second.sav");
    {
        assert!(b.guard.copy(&b.gb, &sav).is_err());
        assert!(b.guard.copy(&b.gb, &path).is_err());
        b.guard.copy(&b.gb, &copy).unwrap();
    }
    assert_eq!(fs::read(copy).unwrap(), b.bytes());
    fs::write(&sav, vec![9; 8192]).unwrap();
    a.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), vec![9; 8192]);
    a.edit(4);
    a.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
    fs::remove_file(&sav).unwrap();
    a.save().unwrap();
    assert!(!sav.exists());
    a.edit(5);
    a.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
}

#[test]
fn simultaneous_first_writers_serialize_complete_saves() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let sav = path.with_extension("sav");
    let a = Player::open(&path);
    let b = Player::open(&path);
    a.edit(2);
    b.edit(3);
    let barrier = std::sync::Barrier::new(2);
    let attempt = |p: &Player| {
        barrier.wait();
        p.save()
    };
    let (one, two) = thread::scope(|s| {
        let other = s.spawn(|| attempt(&b));
        (attempt(&a), other.join().unwrap())
    });
    one.unwrap();
    two.unwrap();
    let final_image = fs::read(&sav).unwrap();
    assert!(final_image == a.bytes() || final_image == b.bytes());
    a.save().unwrap();
    b.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), final_image);
}

#[test]
fn mbc6_sram_import_keeps_flash_in_the_game_and_in_the_save_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x20);
    let source = dir.path().join("incoming.sav");
    let player = Player::open(&path);
    let mut original = player.bytes();
    original[0x8000] = 0x42;
    original[0x108000] = 0x71;
    fs::write(&source, &original).unwrap();
    player.import(&source).unwrap();
    for len in [0x8000, 0x108000] {
        let mut expected = original.clone();
        expected[..len].fill(0x95);
        fs::write(&source, &expected[..len]).unwrap();
        player.import(&source).unwrap();
        assert_eq!(player.bytes(), expected);
        assert_eq!(fs::read(path.with_extension("sav")).unwrap(), expected);
        assert_eq!(fs::read(player.guard.backup()).unwrap(), original);
        original = expected;
    }
}

#[test]
fn imports_validate_before_replacing_ram_and_restore_the_previous_live_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x03);
    let sav = path.with_extension("sav");
    let backup = dir.path().join("test.sav.vibeemu-backup");
    let incoming = dir.path().join("patched.sav");
    let a = Player::open(&path);
    a.edit(1);
    a.save().unwrap();
    a.edit(7);
    fs::write(&incoming, [0, 1, 2]).unwrap();
    assert!(a.import(&incoming).is_err());
    assert!(!backup.exists());
    assert_eq!(a.bytes(), vec![7; 8192]);
    assert_eq!(fs::read(&sav).unwrap(), vec![1; 8192]);
    fs::write(&incoming, vec![4; 8192]).unwrap();
    fs::create_dir(&backup).unwrap();
    assert!(a.import(&incoming).is_err());
    assert_eq!(a.bytes(), vec![7; 8192]);
    fs::remove_dir(&backup).unwrap();
    a.import(&incoming).unwrap();
    assert_eq!(a.bytes(), vec![4; 8192]);
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
    assert_eq!(fs::read(&backup).unwrap(), vec![7; 8192]);
    let b = Player::open(&path);
    assert!(Panel::new(Some(b.guard.clone())).can_restore());
    b.import(&backup).unwrap();
    assert_eq!(b.bytes(), vec![7; 8192]);
    assert_eq!(fs::read(&backup).unwrap(), vec![4; 8192]);
    assert_eq!(fs::read(&sav).unwrap(), b.bytes());
    assert!(a.import(&incoming).is_err());
    assert_eq!(fs::read(&backup).unwrap(), vec![4; 8192]);
}

#[test]
fn saves_wait_for_a_quiet_interval_and_never_roll_back_a_later_flush() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let sav = path.with_extension("sav");
    let p = Player::open(&path);
    let mut panel = Panel::new(Some(p.guard.clone()));
    p.poll(&mut panel);
    assert!(panel.pending.is_none());
    assert!(!sav.exists());
    p.edit(1);
    panel.tick(&p.gb).unwrap();
    assert!(panel.pending.is_none());
    p.poll(&mut panel);
    assert!(panel.pending.is_none());
    p.edit(2);
    p.poll(&mut panel);
    assert!(panel.pending.is_none());
    assert!(!sav.exists());
    p.poll(&mut panel);
    p.wait_for_write(&mut panel).unwrap();
    assert_eq!(fs::read(&sav).unwrap(), vec![2; 8192]);
    p.poll(&mut panel);
    assert!(panel.pending.is_none());
    p.edit(3);
    {
        // A busy poll must not count as a sample or postpone the next one.
        let _busy = p.guard.history.lock().unwrap();
        let deadline = Instant::now();
        panel.due = deadline;
        panel.tick(&p.gb).unwrap();
        assert_eq!(panel.due, deadline);
        assert!(panel.observed.is_none());
    }
    p.poll(&mut panel);
    assert!(panel.pending.is_none());
    assert_eq!(panel.observed, Some(p.bytes()));
    p.poll(&mut panel);
    p.edit(4);
    p.save().unwrap();
    p.wait_for_write(&mut panel).unwrap();
    assert_eq!(fs::read(&sav).unwrap(), vec![4; 8192]);
}

#[test]
fn an_unwritable_destination_only_blocks_close_while_ram_is_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let p = Player::open(&path);
    let sav = path.with_extension("sav");
    fs::create_dir(&sav).unwrap();
    p.save().unwrap();
    p.edit(1);
    assert!(p.autosave().is_err());
    assert!(p.save().is_err());
    let alternate = dir.path().join("alternate.sav");
    p.guard.copy(&p.gb, &alternate).unwrap();
    assert_eq!(fs::read(alternate).unwrap(), p.bytes());
    fs::remove_dir(&sav).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read(sav).unwrap(), p.bytes());
}

#[test]
fn a_clock_alone_does_not_trigger_autosave_or_erase_a_partners_ram() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x10);
    let sav = path.with_extension("sav");
    let a = Player::open(&path);
    let b = Player::open(&path);
    let mut clock = a.bytes();
    clock[8192] = 25;
    a.gb.lock()
        .unwrap()
        .import_sav(&clock, BatteryClock::Emulated)
        .unwrap();
    let mut panel = Panel::new(Some(a.guard.clone()));
    a.poll(&mut panel);
    a.poll(&mut panel);
    assert!(panel.pending.is_none());
    assert!(!sav.exists());
    let mut progress = b.bytes();
    progress[42] = 7;
    b.gb.lock()
        .unwrap()
        .import_sav(&progress, BatteryClock::Emulated)
        .unwrap();
    b.autosave().unwrap();
    let shared = fs::read(&sav).unwrap();
    assert_eq!(shared.len(), 8192 + 48);
    assert_eq!(shared[42], 7);
    a.save().unwrap();
    assert_eq!(fs::read(sav).unwrap(), shared);
}

#[test]
fn a_clock_footer_tracks_emulated_changes_and_travels_with_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x10);
    let sav = path.with_extension("sav");
    let p = Player::open(&path);
    p.save().unwrap();
    let mut clock = p.bytes();
    assert_eq!(clock.len(), 8192 + 48);
    clock[8192] = 25;
    clock[8192 + 16] = 0x40; // Halted MBC3 timer.
    p.gb.lock()
        .unwrap()
        .import_sav(&clock, BatteryClock::Emulated)
        .unwrap();
    p.save().unwrap();
    let saved = fs::read(&sav).unwrap();
    assert_eq!(saved[8192], 25);
    assert_eq!(Player::open(&path).bytes(), p.bytes());
    let mut panel = Panel::new(Some(p.guard.clone()));
    panel.due = Instant::now();
    panel.tick(&p.gb).unwrap();
    assert!(panel.pending.is_none());
}

#[test]
fn an_interrupted_import_preserves_both_the_active_save_and_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let p = Player::open(&path);
    p.edit(7);
    p.save().unwrap();
    let incoming = dir.path().join("import.sav");
    fs::write(&incoming, vec![8; 8192]).unwrap();
    p.import(&incoming).unwrap();
    let pending = path.with_extension("sav.vibeemu-pending");
    fs::write(&pending, vec![9; 8192]).unwrap();
    let q = Player::open(&path);
    assert!(
        q.import(&q.guard.backup())
            .unwrap_err()
            .to_string()
            .contains("interrupted")
    );
    assert_eq!(fs::read(pending).unwrap(), vec![9; 8192]);
    assert_eq!(fs::read(q.guard.backup()).unwrap(), vec![7; 8192]);
    assert_eq!(fs::read(q.guard.path).unwrap(), vec![8; 8192]);
}

#[test]
fn a_volatile_cartridge_does_not_offer_battery_operations() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0);
    assert!(Session::load(&path).unwrap().1.is_none());
}
