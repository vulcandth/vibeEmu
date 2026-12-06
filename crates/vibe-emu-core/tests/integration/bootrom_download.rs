//! Boot fixture fallback must not change the bytes used by accuracy tests.
use crate::common::bootrom_download::ensure_verified_file;
use std::fs;

const FIXTURE: &[u8] = b"verified boot fixture";
const DIGEST: &str = "7ed93e71a1c2aa7c465e50b3afe5fa874ce5a9241b7d219754e35c6e14db1f7a";

#[test]
fn primary_success_does_not_contact_backup() {
    let mut calls = Vec::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("boot.bin");
    ensure_verified_file(&path, "primary", "backup", DIGEST, |url| {
        calls.push(url.to_owned());
        Ok(FIXTURE.to_vec())
    })
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), FIXTURE);
    assert_eq!(calls, ["primary"]);
    ensure_verified_file(&path, "primary", "backup", DIGEST, |_| panic!("warm cache")).unwrap();
}

#[test]
fn backup_is_verified_after_primary_error_or_corruption() {
    for primary in [Err("offline".to_owned()), Ok(b"corrupt primary".to_vec())] {
        let mut calls = Vec::new();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("boot.bin");
        ensure_verified_file(&path, "primary", "backup", DIGEST, |url| {
            calls.push(url.to_owned());
            if url == "primary" {
                primary.clone()
            } else {
                Ok(FIXTURE.to_vec())
            }
        })
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), FIXTURE);
        assert_eq!(calls, ["primary", "backup"]);
    }
}

#[test]
fn failed_or_corrupt_backup_is_never_accepted() {
    for backup in [
        Err("also offline".to_owned()),
        Ok(b"corrupt backup".to_vec()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("boot.bin");
        let mut calls = Vec::new();
        let error = ensure_verified_file(&path, "primary", "backup", DIGEST, |url| {
            calls.push(url.to_owned());
            if url == "primary" {
                Err("offline".to_owned())
            } else {
                backup.clone()
            }
        })
        .unwrap_err();
        assert!(error.contains("primary: offline"));
        assert!(error.contains("backup:"));
        assert_eq!(calls, ["primary", "backup", "primary", "backup"]);
        assert!(!path.exists());
    }
}

#[test]
fn corrupt_cache_is_repaired_after_a_transient_outage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("boot.bin");
    fs::write(&path, b"corrupt cache").unwrap();
    let mut calls = Vec::new();
    ensure_verified_file(&path, "primary", "backup", DIGEST, |url| {
        calls.push(url.to_owned());
        if calls.len() == 3 {
            Ok(FIXTURE.to_vec())
        } else {
            Err("offline".to_owned())
        }
    })
    .unwrap();
    assert_eq!(calls, ["primary", "backup", "primary"]);
    assert_eq!(fs::read(path).unwrap(), FIXTURE);
}
