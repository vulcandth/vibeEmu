//! Native-resolution PNG captures of the completed image, without display scaling.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
pub const ROOT: &str = "sdmc:/3ds/vibe-emu/screenshots";

fn name_collision(path: &Path, error: &io::Error) -> bool {
    // libctru/newlib can return an untranslated FS Result for an existing name.
    // Probe only AFTER exclusive creation failed; never replace a check with a
    // non-exclusive open (which would race and overwrite an existing capture).
    error.kind() == io::ErrorKind::AlreadyExists || path.exists()
}
pub fn png(pixels: &[u32], width: u32, height: u32) -> io::Result<Vec<u8>> {
    if pixels.len() != width as usize * height as usize {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Screenshot dimensions",
        ));
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        let mut rgb = Vec::with_capacity(pixels.len() * 3);
        for &p in pixels {
            rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
        writer.write_image_data(&rgb)?;
    }
    Ok(bytes)
}
pub fn save(root: &Path, rom_hash: &str, pixels: &[u32]) -> io::Result<PathBuf> {
    if rom_hash.len() != 64 || !rom_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "ROM identity"));
    }
    fs::create_dir_all(root)?;
    let (width, height) = match pixels.len() {
        23040 => (160, 144),
        57344 => (256, 224),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Screenshot dimensions",
            ));
        }
    };
    let bytes = png(pixels, width, height)?;
    for n in 1..=9999 {
        let path = root.join(format!("{}-{n:04}.png", &rom_hash[..12]));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if name_collision(&path, &e) => continue,
            Err(e) => return Err(e),
        };
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        if fs::read(&path)? != bytes {
            return Err(io::Error::other("Screenshot readback verification failed"));
        }
        return Ok(path);
    }
    Err(io::Error::other(
        "Screenshot directory full (9999 images for this game)",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_preserves_every_rgb_channel_and_never_overwrites() {
        let pixels: Vec<_> = (0..160 * 144)
            .map(|i| (i as u32).wrapping_mul(0x174b3))
            .collect();
        let bytes = png(&pixels, 160, 144).unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut out = vec![0; decoder.output_buffer_size().unwrap()];
        let info = decoder.next_frame(&mut out).unwrap();
        assert_eq!((info.width, info.height), (160, 144));
        for (pixel, rgb) in pixels.iter().zip(out.as_chunks::<3>().0) {
            assert_eq!(
                rgb,
                &[(*pixel >> 16) as u8, (*pixel >> 8) as u8, *pixel as u8]
            );
        }
        let root = std::env::temp_dir().join(format!("vibe-capture-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let hash = "a".repeat(64);
        let a = save(&root, &hash, &pixels).unwrap();
        let b = save(&root, &hash, &pixels).unwrap();
        assert_ne!(a, b);
        let sdk_collision = io::Error::from_raw_os_error(-937409346);
        assert!(name_collision(&a, &sdk_collision));
        assert!(!name_collision(&root.join("missing.png"), &sdk_collision));
        assert_eq!(fs::read(a).unwrap(), fs::read(b).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
}
