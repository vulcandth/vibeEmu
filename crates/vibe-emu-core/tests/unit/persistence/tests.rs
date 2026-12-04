use super::*;

#[test]
fn failed_partial_write_preserves_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.sav");
    StagedFile::new(&path, b"old progress")
        .unwrap()
        .persist()
        .unwrap();
    assert!(
        stage_with(&path, &AtomicU32::new(0), |f| {
            f.write_all(b"partial")?;
            Err(io::Error::other("injected write failure"))
        })
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), b"old progress");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    StagedFile::new(&path, b"new progress")
        .unwrap()
        .persist()
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), b"new progress");
}

#[test]
fn staging_skips_the_destination_and_preserves_existing_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let pid = std::process::id();
    let target = dir.path().join(format!(".vibeemu-{pid}-0.tmp"));
    let occupied = dir.path().join(format!(".vibeemu-{pid}-1.tmp"));
    fs::write(&occupied, b"another save in progress").unwrap();

    let staged = stage_with(&target, &AtomicU32::new(0), |f| f.write_all(b"new save")).unwrap();
    assert!(!target.exists());
    staged.persist().unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new save");
    assert_eq!(fs::read(&occupied).unwrap(), b"another save in progress");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}
