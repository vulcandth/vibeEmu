//! Shared desktop profile directories. Save states, workspace state and crash
//! reports follow ui.toml, including when upgrading an existing installation.
use super::{Ui, egui, menu};
use std::{
    env,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Show settings paths with both keyboard-accessible and context-menu copy.
pub fn row(ui: &mut Ui, name: &str, path: &Path) {
    let text = path.display().to_string();
    ui.horizontal_wrapped(|ui| {
        ui.strong(name);
        if ui.small_button("Copy path").clicked() {
            ui.ctx().copy_text(text.clone());
        }
    });
    let response = ui.add(egui::Label::new(&text).wrap());
    menu::context_menu(&response, |ui| {
        if ui.button("Copy path").clicked() {
            ui.ctx().copy_text(text);
        }
    });
}

/// File confirmations use existing toolbar space. Keep the path available
/// separately so a short-lived message need never cover the game or a plot.
pub struct SavedFile {
    pub path: PathBuf,
    until: Instant,
}

impl SavedFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path: std::path::absolute(&path).unwrap_or(path),
            until: Instant::now() + Duration::from_secs(4),
        }
    }

    pub fn recent(&self, ctx: &egui::Context) -> bool {
        if let Some(remaining) = self.until.checked_duration_since(Instant::now()) {
            // A paused player or frozen inspector may have no other repaints.
            ctx.request_repaint_after(remaining);
            true
        } else {
            false
        }
    }

    pub fn label(&self, ui: &mut Ui, text: &str) {
        let text = if super::fits_inline(ui, text) {
            text
        } else {
            "Saved"
        };
        let response = ui
            .add(
                egui::Label::new(text)
                    .truncate()
                    .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.label(self.path.display().to_string());
                ui.weak("Click to copy the path");
            });
        if response.clicked() {
            ui.ctx().copy_text(self.path.display().to_string());
        }
    }
}

pub fn config(name: &str) -> PathBuf {
    base(false).join(name)
}
pub fn prints() -> PathBuf {
    base(true).join("prints")
}

pub fn mobile() -> PathBuf {
    base(true).join("mobile.config")
}

fn base(data: bool) -> PathBuf {
    let var = if data {
        "XDG_DATA_HOME"
    } else {
        "XDG_CONFIG_HOME"
    };
    let override_dir = cfg!(windows)
        .then(|| env::var_os("APPDATA"))
        .flatten()
        .or_else(|| env::var_os(var))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let home = env::home_dir();
    resolve(
        data,
        cfg!(target_os = "macos"),
        home.as_deref(),
        override_dir.as_deref(),
        Path::is_dir,
    )
}

fn resolve(
    data: bool,
    mac: bool,
    home: Option<&Path>,
    override_dir: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    if let Some(path) = override_dir {
        return path.join("vibeemu");
    }
    let Some(home) = home else {
        return PathBuf::new();
    };
    let unix = home
        .join(if data { ".local/share" } else { ".config" })
        .join("vibeemu");
    // Keep old configuration, key bindings and saves together on upgrades.
    if mac && !exists(&unix) {
        home.join("Library/Application Support/vibeEmu")
    } else {
        unix
    }
}

/// A state can be older than the current daylight saving period. Resolve the
/// offset at capture time, and name the zone explicitly even on a UTC fallback.
pub fn local_time(seconds: u64) -> String {
    match jiff::tz::TimeZone::try_system() {
        Ok(zone) => time_in(seconds, zone),
        Err(_) => utc_time(seconds),
    }
}

pub fn utc_time(seconds: u64) -> String {
    time_in(seconds, jiff::tz::TimeZone::UTC)
}

fn time_in(seconds: u64, zone: jiff::tz::TimeZone) -> String {
    i64::try_from(seconds)
        .ok()
        .and_then(|s| jiff::Timestamp::from_second(s).ok())
        .map(|ts| {
            ts.to_zoned_datetime(zone)
                .strftime("%Y-%m-%d %H:%M %Z")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown date".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_overrides_and_legacy_mac_installations_keep_their_profiles() {
        let home = Path::new("home");
        let override_dir = Path::new("custom");
        for data in [true, false] {
            let unix = if data {
                "home/.local/share/vibeemu"
            } else {
                "home/.config/vibeemu"
            };
            assert_eq!(
                resolve(data, false, Some(home), None, |_| false),
                Path::new(unix)
            );
            assert_eq!(
                resolve(data, true, Some(home), None, |_| true),
                Path::new(unix)
            );
            assert_eq!(
                resolve(data, true, Some(home), None, |_| false),
                Path::new("home/Library/Application Support/vibeEmu")
            );
            for mac in [true, false] {
                assert_eq!(
                    resolve(data, mac, Some(home), Some(override_dir), |_| false),
                    Path::new("custom/vibeemu")
                );
            }
        }
    }
}
