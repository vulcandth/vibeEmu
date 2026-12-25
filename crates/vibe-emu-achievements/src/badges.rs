//! Public images have their own connection pool. A slow badge must never
//! delay a login, award submission or game frame.
use super::{ffi, transport};
use std::sync::LazyLock;
use vibe_emu_frontend::image::{RgbaImage, read_icon};

const MEDIA: &str = "https://media.retroachievements.org/Badge/";
const MAX_BYTES: u64 = 256 * 1024;
const MAX_EDGE: u32 = 192;

fn valid(file: &str) -> bool {
    let Some(stem) = file.strip_suffix(".png") else {
        return false;
    };
    let id = stem.strip_suffix("_lock").unwrap_or(stem);
    (1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

// Keep the spelling (including leading zeros) provided by rcheevos. Do
// not forward arbitrary URLs, query strings or paths from a game response.
pub(super) fn filename(url: &str) -> &str {
    url.strip_prefix(MEDIA)
        .filter(|f| valid(f))
        .unwrap_or_default()
}

/// Read an achievement's public badge on a background thread. The two
/// players request only visible entries and new unlocks. No session or
/// credentials are available to this function. Failed requests yield None.
pub fn fetch_badge(file: &str) -> Option<RgbaImage> {
    if !valid(file) {
        return None;
    }
    static IMAGES: LazyLock<ureq::Agent> = LazyLock::new(|| transport::https(&ffi::user_agent()));
    let mut response = IMAGES
        .get(format!("{MEDIA}{file}"))
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(5)))
        .build()
        .call()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    read_icon(&body, MAX_EDGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "manual HTTPS check against the public RetroAchievements media host"]
    fn public_badge_art() {
        for file in ["12345.png", "12345_lock.png"] {
            let image = fetch_badge(file).expect("public badge PNG");
            assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
            println!("{file}: {} × {}", image.width, image.height);
        }
    }

    #[test]
    fn only_public_badge_filenames_can_be_requested() {
        for file in ["00001.png", "100021_lock.png"] {
            assert_eq!(filename(&format!("{MEDIA}{file}")), file);
        }
        for file in [
            "",
            ".png",
            "_lock.png",
            "../1.png",
            "12345.png?u=x",
            "1/2.png",
            "10.png#frag",
            "11%2f0.png",
            "01234567890.png",
            "1_lock_lock.png",
            "https://example.org/Badge/1.png",
        ] {
            assert_eq!(filename(&format!("{MEDIA}{file}")), "");
            assert!(fetch_badge(file).is_none());
        }
        assert_eq!(filename("https://example.org/Badge/00001.png"), "");
        assert_eq!(
            filename("http://media.retroachievements.org/Badge/00001.png"),
            ""
        );
    }
}
