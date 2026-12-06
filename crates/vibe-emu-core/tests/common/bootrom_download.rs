use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

fn verify(bytes: &[u8], expected: &str) -> Result<(), String> {
    let actual: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "boot ROM checksum mismatch: expected {expected}, got {actual}"
        ))
    }
}

/// Reuse only verified bytes, including when a CI cache has been restored.
pub fn ensure_verified_file(
    path: &Path,
    primary: &str,
    backup: &str,
    expected: &str,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    match fs::read(path) {
        Ok(bytes) if verify(&bytes, expected).is_ok() => return Ok(()),
        Ok(_) => {} // Repair corrupt cache entries with verified bytes.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    }

    // Switch hosts immediately on timeout or digest mismatch. Allow one more
    // round for a transient outage; each boot image request has a 5s timeout.
    let mut errors = Vec::new();
    for url in [primary, backup, primary, backup] {
        match fetch(url).and_then(|bytes| {
            verify(&bytes, expected)?;
            Ok(bytes)
        }) {
            Ok(bytes) => {
                return super::write_downloaded_bytes(&bytes, path)
                    .map_err(|error| format!("could not write {}: {error}", path.display()));
            }
            Err(error) => errors.push(format!("{url}: {error}")),
        }
    }
    Err(errors.join("; "))
}
