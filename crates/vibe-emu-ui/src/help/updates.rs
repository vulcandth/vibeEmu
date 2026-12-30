//! Manual desktop update checks. No startup requests, downloads or background schedule.
mod protocol;

use crate::{APP_RELEASES_URL, APP_VERSION, desktop};
use eframe::egui::{self, Context, Ui, ViewportId};
use protocol::{Catalog, Failure};
use semver::Version;
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Result = std::result::Result<Catalog, Failure>;

enum Check {
    Waiting(Receiver<Result>),
    Done(Result),
}

impl Check {
    fn start(ctx: &Context, fetch: impl FnOnce() -> Result + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("check-updates".into())
            .spawn(move || {
                if tx.send(fetch()).is_ok() {
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            });
        match worker {
            Ok(_) => Self::Waiting(rx),
            Err(_) => Self::Done(Err(Failure::Network)),
        }
    }

    fn poll(&mut self) {
        if let Self::Waiting(rx) = self {
            match rx.try_recv() {
                Ok(result) => *self = Self::Done(result),
                Err(TryRecvError::Disconnected) => *self = Self::Done(Err(Failure::Network)),
                Err(TryRecvError::Empty) => {}
            }
        }
    }
}

pub(crate) struct Updates {
    check: Option<Check>,
    // A local Cargo build has no release tag. Show the published version
    // without claiming the player's checkout is older or newer than a tag.
    installed: Option<Version>,
    previews: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self::for_build(vibe_emu_frontend::PACKAGED_VERSION)
    }
}

fn id() -> ViewportId {
    ViewportId::from_hash_of("updates")
}

impl Updates {
    fn for_build(build: Option<&str>) -> Self {
        let installed = build
            .and_then(|v| Version::parse(v).ok())
            .filter(|v| !v.pre.starts_with("dev."));
        let previews = installed.as_ref().is_none_or(|v| !v.pre.is_empty());
        Self {
            check: None,
            installed,
            previews,
        }
    }

    pub(crate) fn open(&mut self, ctx: &Context) {
        self.check
            .get_or_insert_with(|| Check::start(ctx, protocol::query));
        desktop::window::focus(ctx, id());
    }

    pub(crate) fn show(&mut self, ctx: &Context) {
        let Some(check) = self.check.as_mut() else {
            return;
        };
        check.poll();
        let mut close = false;
        close |= desktop::Window::new(id(), "Software Update", [368.0, 162.0])
            .min([336.0, 158.0])
            .show(ctx, |ui| close = self.contents(ui));
        if close {
            self.check = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn sample(build: Option<&str>, stable: Option<&str>, preview: Option<&str>) -> Self {
        let parse = |v: &str| Version::parse(v).unwrap();
        let list = Catalog {
            stable: stable.map(parse),
            preview: preview.map(parse),
        };
        Self {
            check: Some(Check::Done(Ok(list))),
            ..Self::for_build(build)
        }
    }

    pub(crate) fn contents(&mut self, ui: &mut Ui) -> bool {
        let Some(check) = self.check.as_ref() else {
            return false;
        };
        let latest = match check {
            Check::Done(Ok(list)) => list.latest(self.previews),
            _ => None,
        };
        let mut retry = false;
        let closed = desktop::footer(ui, |ui| {
            if let Some(url) = release_url(self.installed.as_ref(), latest) {
                if ui.button("View release…").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            } else if matches!(check, Check::Done(_)) {
                if matches!(check, Check::Done(Err(_))) {
                    retry = ui.button("Retry").clicked();
                }
                ui.hyperlink_to("All releases", APP_RELEASES_URL);
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| match check {
                Check::Waiting(_) => {
                    ui.spinner();
                    ui.heading("Checking GitHub…");
                }
                Check::Done(Err(failure)) => {
                    ui.heading(match failure {
                        Failure::Network => "Could not reach GitHub.",
                        Failure::RateLimit => "GitHub limited requests. Try later.",
                        Failure::Response => "Could not read the release list.",
                    });
                }
                Check::Done(Ok(_)) => {
                    ui.heading(status(self.installed.as_ref(), latest, self.previews));
                }
            });
            let build = if self.installed.is_none() {
                "Development build"
            } else {
                "Installed"
            };
            ui.label(format!("{build}  ·  vibeEmu {APP_VERSION}"));
            ui.add_space(6.);
            ui.checkbox(&mut self.previews, "Include preview builds");
        });
        if retry {
            self.check = Some(Check::start(ui.ctx(), protocol::query));
        }
        closed
    }
}

// A newer installed preview can be ahead of the latest stable release.
// Never suggest replacing it with an older build.
fn release_url(current: Option<&Version>, latest: Option<&Version>) -> Option<String> {
    let version = latest.filter(|v| current.is_none_or(|installed| installed <= *v))?;
    Some(format!("{APP_RELEASES_URL}/tag/app-v{version}"))
}

fn status(current: Option<&Version>, latest: Option<&Version>, previews: bool) -> String {
    match (current, latest) {
        (_, None) if previews => "No build for this platform.".into(),
        (_, None) => "No stable release for this platform.".into(),
        (None, Some(v)) => format!("Latest release  ·  {v}"),
        (Some(installed), Some(v)) if v > installed => format!("vibeEmu {v} is available"),
        _ => "You’re up to date.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_builds_do_not_claim_to_be_release_versions() {
        let version = Version::parse("0.1.0-preview.2").unwrap();
        let preview = Some(&version);
        let stable = Version::new(0, 1, 0);
        assert_eq!(
            status(None, preview, true),
            "Latest release  ·  0.1.0-preview.2"
        );
        assert_eq!(
            status(preview, Some(&stable), true),
            "vibeEmu 0.1.0 is available"
        );
        assert_eq!(status(Some(&stable), preview, true), "You’re up to date.");
        assert_eq!(status(preview, preview, true), "You’re up to date.");
        assert!(status(preview, None, false).contains("No stable"));
        assert!(status(preview, None, true).contains("No build"));
    }

    #[test]
    fn preview_to_stable_to_patch_opens_the_matching_release_for_each_target() {
        use serde_json::json;
        for (os, arch, file) in [
            (
                "windows",
                "x86_64",
                "vibeEmu-windows-x86_64-pc-windows-msvc-setup.exe",
            ),
            (
                "windows",
                "aarch64",
                "vibeEmu-windows-aarch64-pc-windows-msvc.zip",
            ),
            ("macos", "aarch64", "vibeEmu.dmg"),
            ("macos", "x86_64", "vibeEmu.app.zip"),
            (
                "linux",
                "x86_64",
                "vibeEmu-linux-x86_64-unknown-linux-gnu.deb",
            ),
            (
                "linux",
                "aarch64",
                "vibeEmu-linux-aarch64-unknown-linux-gnu.tar.gz",
            ),
        ] {
            let release = |name: &str, file: &str| {
                json!({
                    "tag_name": format!("app-v{name}"), "draft": false,
                    "prerelease": name.contains('-'),
                    "assets": [{"name":file,"state":"uploaded","size":123}]
                })
            };
            let parse =
                |rows| Catalog::parse(&serde_json::to_vec(&rows).unwrap(), os, arch).unwrap();
            let first = release("1.0.0", file);
            let stable = parse(json!([first]));
            let preview = Updates::for_build(Some("0.0.1-preview.6"));
            assert!(preview.previews);
            assert_eq!(
                release_url(preview.installed.as_ref(), stable.latest(preview.previews)).unwrap(),
                "https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.0"
            );
            let next = parse(json!([
                release("1.2.0-preview.1", file),
                release("1.1.0", "vibeEmu-android.apk"),
                first,
                release("1.0.1", file),
            ]));
            let installed = Updates::for_build(Some("1.0.0"));
            assert!(!installed.previews);
            let latest = next.latest(installed.previews);
            assert_eq!(
                status(installed.installed.as_ref(), latest, false),
                "vibeEmu 1.0.1 is available"
            );
            assert_eq!(
                release_url(installed.installed.as_ref(), latest).unwrap(),
                "https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.1"
            );
            assert_eq!(next.latest(true).unwrap().to_string(), "1.2.0-preview.1");
            assert_eq!(status(latest, latest, false), "You’re up to date.");
            assert_eq!(release_url(latest, stable.latest(false)), None);
        }
    }

    #[test]
    fn a_slow_check_does_not_block_the_ui_or_get_replaced_on_refocus() {
        let ctx = Context::default();
        let (deliver, wait) = mpsc::channel();
        let mut updates = Updates {
            check: Some(Check::start(&ctx, move || wait.recv().unwrap())),
            ..Default::default()
        };
        updates.open(&ctx);
        let mut check = updates.check.take().unwrap();
        check.poll();
        assert!(matches!(check, Check::Waiting(_)));
        deliver.send(Err(Failure::RateLimit)).unwrap();
        let timeout = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while matches!(check, Check::Waiting(_)) {
            assert!(std::time::Instant::now() < timeout);
            std::thread::yield_now();
            check.poll();
        }
        assert!(matches!(check, Check::Done(Err(Failure::RateLimit))));
    }
}
