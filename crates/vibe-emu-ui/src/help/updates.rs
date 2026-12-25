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
        let installed = vibe_emu_frontend::PACKAGED_VERSION
            .and_then(|v| Version::parse(v).ok())
            .filter(|v| !v.pre.starts_with("dev."));
        let previews = installed.as_ref().is_none_or(|v| !v.pre.is_empty());
        Self {
            check: None,
            installed,
            previews,
        }
    }
}

fn id() -> ViewportId {
    ViewportId::from_hash_of("updates")
}

impl Updates {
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
    pub(crate) fn sample() -> Self {
        let list = Catalog {
            stable: None,
            preview: Some(Version::parse("0.0.1-preview.2").unwrap()),
        };
        Self {
            check: Some(Check::Done(Ok(list))),
            installed: None,
            previews: true,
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
            if let Some(v) = latest {
                if ui.button("View release…").clicked() {
                    // Link only to a validated version on this project's GitHub page.
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                        "{APP_RELEASES_URL}/tag/app-v{v}"
                    )));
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
