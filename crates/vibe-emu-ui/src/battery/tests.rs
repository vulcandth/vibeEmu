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
    fn import(&self, path: &Path) -> io::Result<()> {
        self.guard.import(&mut self.gb.lock().unwrap(), path)
    }
}

#[cfg(unix)]
#[test]
fn a_duplicated_descriptor_does_not_extend_the_save_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.sav");
    let guard = lock_directory(&path).unwrap();
    let copy = guard.0.try_clone().unwrap();
    assert!(lock_directory(&path).is_err());
    drop(guard);
    let next = lock_directory(&path).unwrap();
    drop(copy);
    assert!(lock_directory(&path).is_err());
    drop(next);
    assert!(lock_directory(&path).is_ok());
}

#[test]
fn unchanged_or_conflicting_windows_never_replace_a_newer_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let sav = path.with_extension("sav");
    fs::write(&sav, vec![1; 8192]).unwrap();
    let a = Player::open(&path);
    let b = Player::open(&path);
    a.edit(2);
    a.save().unwrap();
    b.save().unwrap();
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
    b.edit(3);
    let error = b.save().unwrap_err();
    assert!(error.to_string().contains("changed outside"), "{error:?}");
    assert_eq!(fs::read(&sav).unwrap(), a.bytes());
    let copy = dir.path().join("second.sav");
    {
        assert!(b.guard.copy(&b.gb, &sav).is_err());
        assert!(b.guard.copy(&b.gb, &path).is_err());
        b.guard.copy(&b.gb, &copy).unwrap();
    }
    assert_eq!(fs::read(copy).unwrap(), b.bytes());
    fs::write(&sav, vec![9; 8192]).unwrap();
    a.edit(4);
    assert!(a.save().is_err());
    assert_eq!(fs::read(&sav).unwrap(), vec![9; 8192]);
    fs::remove_file(&sav).unwrap();
    assert!(a.save().is_err());
    assert!(!sav.exists());
}

#[test]
fn simultaneous_first_writers_have_one_winner_even_without_a_prior_save() {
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
        p.save().is_ok()
    };
    let (one, two) = thread::scope(|s| {
        let other = s.spawn(|| attempt(&b));
        (attempt(&a), other.join().unwrap())
    });
    assert_ne!(one, two);
    assert_eq!(
        fs::read(&sav).unwrap(),
        if one { a.bytes() } else { b.bytes() }
    );
    assert!(if one { b.save() } else { a.save() }.is_err());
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
fn periodic_flushes_skip_clean_snapshots_and_never_roll_back_a_later_flush() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_rom(dir.path(), 0x1b);
    let sav = path.with_extension("sav");
    let p = Player::open(&path);
    let mut panel = Panel::new(Some(p.guard.clone()));
    panel.due = Instant::now();
    panel.tick(&p.gb).unwrap();
    assert!(panel.pending.is_none());
    assert!(!sav.exists());
    p.edit(1);
    panel.tick(&p.gb).unwrap();
    assert!(panel.pending.is_none());
    panel.due = Instant::now();
    panel.tick(&p.gb).unwrap();
    panel
        .pending
        .take()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(&sav).unwrap(), vec![1; 8192]);
    p.edit(2);
    panel.due = Instant::now();
    panel.tick(&p.gb).unwrap();
    p.edit(3);
    p.save().unwrap();
    panel
        .pending
        .take()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(&sav).unwrap(), vec![3; 8192]);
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
