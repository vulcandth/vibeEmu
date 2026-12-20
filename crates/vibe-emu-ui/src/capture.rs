//! Store the emulated picture at its original resolution, independent of
//! window scale, filters and overlays. The UI gallery uses the same PNG writer.
use super::*;
use std::{fs::File, io, path::Path};

pub(super) fn write_png(
    output: impl io::Write,
    width: u32,
    height: u32,
    color: png::ColorType,
    bytes: &[u8],
) -> io::Result<()> {
    let mut encoder = png::Encoder::new(output, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    // Dropping the writer would discard errors flushing the final chunk.
    writer.finish()?;
    Ok(())
}

// Two windows can capture the same ROM during one clock tick. Reserve each
// name atomically, including when an old screenshot has the same timestamp.
fn create_png(folder: &Path, stem: &str) -> io::Result<(PathBuf, File)> {
    let mut path = folder.join(format!("{stem}.png"));
    let mut n = 0_u64;
    loop {
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
                path = folder.join(format!("{stem}-{n}.png"));
            }
            Err(e) => return Err(e),
        }
    }
}

impl VibeEmuApp {
    pub(super) fn screenshot_output_dir(&self) -> PathBuf {
        if let Some(path) = &self.ui_config.screenshot_directory {
            return path.clone();
        }
        if let Some(rom_path) = &self.current_rom_path
            && let Some(parent) = rom_path.parent()
        {
            return parent.join("screenshots");
        }

        std::env::home_dir().map_or_else(
            || PathBuf::from("screenshots"),
            |home| home.join("Pictures/vibeemu/screenshots"),
        )
    }

    fn screenshot_prefix(&self) -> String {
        self.current_rom_path
            .as_ref()
            .and_then(|path| path.file_stem())
            .and_then(|name| name.to_str())
            .map(|name| name.to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "vibeemu".to_string())
    }

    fn save_current_frame_screenshot(&self) -> io::Result<PathBuf> {
        let picture = self.picture();
        let (width, height) = picture.dimensions();
        let mut rgb = Vec::with_capacity(width * height * 3);
        for pixel in picture.pixels() {
            rgb.extend_from_slice(&pixel.to_be_bytes()[1..]);
        }

        let folder = self.screenshot_output_dir();
        std::fs::create_dir_all(&folder)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let stem = format!(
            "{}-{}-{:03}",
            self.screenshot_prefix(),
            now.as_secs(),
            now.subsec_millis()
        );
        let (path, file) = create_png(&folder, &stem)?;
        if let Err(error) = write_png(
            BufWriter::new(file),
            width as u32,
            height as u32,
            png::ColorType::Rgb,
            &rgb,
        ) {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
        Ok(path)
    }

    pub(super) fn capture_screenshot(&mut self, ctx: &egui::Context) {
        match self.save_current_frame_screenshot() {
            Ok(path) => {
                info!("Saved screenshot to {}", path.display());
                self.last_screenshot = Some(desktop::paths::SavedFile::new(path));
            }
            Err(e) => {
                warn!("Failed to save screenshot: {e}");
                self.last_screenshot = None;
                self.problem = Some(Problem::Screenshot(e.to_string()));
            }
        }
        // The key can arrive in a detached tool while the player is paused.
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_captures_do_not_replace_a_picture() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path();
        let old = folder.join("Game.png");
        std::fs::write(&old, b"first").unwrap();
        let (second, _file) = create_png(folder, "Game").unwrap();
        let (third, _file) = create_png(folder, "Game").unwrap();
        assert_eq!(second, folder.join("Game-1.png"));
        assert_eq!(third, folder.join("Game-2.png"));
        assert_eq!(std::fs::read(old).unwrap(), b"first");
    }

    #[test]
    fn png_success_requires_a_complete_flush() {
        struct Full;
        impl io::Write for Full {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("disk full"))
            }
        }
        let error = write_png(Full, 1, 1, png::ColorType::Rgb, &[1, 2, 3]).unwrap_err();
        assert!(error.to_string().contains("disk full"));
    }
}
