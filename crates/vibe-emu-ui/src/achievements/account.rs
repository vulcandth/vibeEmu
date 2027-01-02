//! Keep one sign-in across cartridges. Only a zero-length opt-in marker
//! belongs in the profile. All secrets stay in memory or in the OS store.
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Duration,
};
use vibe_emu_achievements::LoginToken;

const SAVE_FAILED: &str = "Could not save the sign-in. It will last until you quit.";
const DELETE_FAILED: &str =
    "Check the system credential store. The saved sign-in could not be removed.";
const LOCKED: &str =
    "Could not read the saved sign-in. Unlock the system credential store and retry.";

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Read,
    Write,
    Erase,
}

type Reply = Result<Option<LoginToken>, ()>;
type Job = (Action, Option<LoginToken>, Sender<Reply>);

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn system_store(action: Action, token: Option<LoginToken>) -> Reply {
    use keyring_core::{Error, api::CredentialStoreApi};

    fn entry() -> keyring_core::Result<keyring_core::Entry> {
        #[cfg(target_os = "macos")]
        let store = apple_native_keyring_store::keychain::Store::new()?;
        #[cfg(target_os = "linux")]
        let store = dbus_secret_service_keyring_store::Store::new_with_configuration(
            &[("connect-timeout", "5")].into(),
        )?;
        #[cfg(target_os = "windows")]
        let store = windows_native_keyring_store::Store::new()?;
        #[cfg(target_os = "windows")]
        let options = Some([("persistence", "Local")].into());
        #[cfg(not(target_os = "windows"))]
        let options = None;
        let service = if vibe_emu_achievements::REVIEW_BUILD {
            "com.vibeemu.vibeemu.review"
        } else {
            "com.vibeemu.vibeemu"
        };
        store.build(service, "RetroAchievements", options.as_ref())
    }

    let entry = entry().map_err(|_| ())?;
    match action {
        Action::Read => match entry.get_secret() {
            Ok(bytes) => LoginToken::from_bytes(bytes).map(Some).ok_or(()),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        },
        Action::Write => entry
            .set_secret(token.ok_or(())?.as_bytes())
            .map(|_| None)
            .map_err(|_| ()),
        Action::Erase => match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        },
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn system_store(_: Action, _: Option<LoginToken>) -> Reply {
    Err(())
}

fn remember(marker: &Path) -> std::io::Result<()> {
    fs::create_dir_all(marker.parent().unwrap())?;
    // Never truncate another file, even if the profile contains a symlink.
    match fs::File::create_new(marker) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists && marker.is_file() => Ok(()),
        Err(e) => Err(e),
    }
}

#[derive(Default)]
pub(super) struct Account {
    pub token: Option<LoginToken>,
    pub warning: Option<&'static str>,
    marker: PathBuf,
    saved: bool,
    jobs: Option<Sender<Job>>,
    pending: Option<(Action, Receiver<Reply>)>,
}

impl Account {
    pub fn profile(marker: PathBuf) -> Self {
        let saved = marker.is_absolute() && marker.is_file();
        Self {
            marker,
            saved,
            ..Self::default()
        }
    }

    pub fn present(&self) -> bool {
        self.saved || self.token.is_some()
    }

    pub fn reading(&self) -> bool {
        matches!(self.pending, Some((Action::Read, _)))
    }

    fn worker(
        mut run: impl FnMut(Action, Option<LoginToken>) -> Reply + Send + 'static,
    ) -> Option<Sender<Job>> {
        let (tx, rx) = mpsc::channel::<Job>();
        // Keychain prompts must not block a frame. Serialize reads, saves
        // and deletions so a late save can never undo a sign-out.
        thread::Builder::new()
            .name("achievement-account".into())
            .spawn(move || {
                for (action, token, reply) in rx {
                    let _ = reply.send(run(action, token));
                }
            })
            .ok()?;
        Some(tx)
    }

    fn queue(&mut self, action: Action) {
        let (reply, result) = mpsc::channel();
        if self.jobs.is_none() {
            self.jobs = Self::worker(system_store);
        }
        if let Some(jobs) = &self.jobs {
            let token = if action == Action::Write {
                self.token.clone()
            } else {
                None
            };
            let _ = jobs.send((action, token, reply));
        }
        // Dropping the previous receiver also discards stale read results.
        self.pending = Some((action, result));
    }

    pub fn restore(&mut self) {
        if self.saved && self.token.is_none() && self.pending.is_none() {
            self.warning = None;
            self.queue(Action::Read);
        }
    }

    pub fn accept(&mut self, token: LoginToken, remember_me: bool) {
        let changed = self.token.as_ref() != Some(&token);
        self.token = Some(token);
        if changed && (remember_me || self.saved) {
            if self.marker.is_absolute() {
                self.queue(Action::Write);
            } else {
                self.warning = Some(SAVE_FAILED);
            }
        }
    }

    fn forget_marker(&mut self) {
        self.saved = false;
        if let Err(e) = fs::remove_file(&self.marker)
            && e.kind() != ErrorKind::NotFound
        {
            self.warning = Some(DELETE_FAILED);
        }
    }

    pub fn clear(&mut self) {
        self.token = None;
        self.warning = None;
        if self.saved || matches!(self.pending, Some((Action::Write, _))) {
            // Revoke consent before asking a possibly locked store to erase.
            self.forget_marker();
            self.queue(Action::Erase);
        }
    }

    fn finish(&mut self, action: Action, reply: Reply) {
        match (action, reply) {
            (Action::Read, Ok(token)) => {
                self.token = token;
                if self.token.is_none() {
                    self.forget_marker();
                }
            }
            (Action::Read, Err(())) => self.warning = Some(LOCKED),
            (Action::Write, Ok(_)) if remember(&self.marker).is_ok() => self.saved = true,
            (Action::Write, reply) => {
                self.warning = Some(SAVE_FAILED);
                if self.saved || reply.is_ok() {
                    self.forget_marker();
                    self.queue(Action::Erase);
                }
            }
            (Action::Erase, Err(())) => self.warning = Some(DELETE_FAILED),
            (Action::Erase, Ok(_)) => {}
        }
    }

    pub fn poll(&mut self, ctx: &eframe::egui::Context) {
        if let Some((action, pending)) = &self.pending {
            let result = match pending.try_recv() {
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(60));
                    return;
                }
                result => result.unwrap_or(Err(())),
            };
            let action = *action;
            self.pending = None;
            self.finish(action, result);
        }
        if self.pending.is_some() {
            ctx.request_repaint();
        }
    }

    // Give an immediately preceding sign-in or sign-out a chance to
    // finish. Never wait indefinitely for a locked OS keychain on exit.
    pub fn flush(&mut self) {
        if let Some((action, reply)) = self.pending.take()
            && action != Action::Read
            && let Ok(result) = reply.recv_timeout(Duration::from_secs(2))
        {
            self.finish(action, result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn token() -> LoginToken {
        LoginToken::from_bytes(b"test\0temporary".to_vec()).unwrap()
    }

    fn settle(account: &mut Account) {
        while let Some((action, reply)) = account.pending.take() {
            account.finish(action, reply.recv_timeout(Duration::from_secs(5)).unwrap());
        }
    }

    #[test]
    fn memory_only_never_opens_a_store_or_writes_a_marker() {
        let profile = tempfile::tempdir().unwrap();
        let marker = profile.path().join("consent");
        let mut account = Account::profile(marker.clone());
        account.restore();
        account.accept(token(), false);
        assert!(account.present());
        account.clear();
        assert!(!account.present());
        assert!(account.jobs.is_none());
        assert!(!marker.exists());
    }

    #[test]
    fn only_a_marker_survives_outside_the_vault_and_sign_out_removes_both() {
        let profile = tempfile::tempdir().unwrap();
        let marker = profile.path().join("profile/consent");
        let stored = Arc::new(Mutex::new(None::<LoginToken>));
        let saved = stored.clone();
        let jobs = Account::worker(move |action, value| {
            let mut record = saved.lock().unwrap();
            if action == Action::Read {
                return Ok(record.clone());
            }
            *record = value;
            Ok(None)
        })
        .unwrap();
        let mut first = Account::profile(marker.clone());
        first.jobs = Some(jobs.clone());
        first.accept(token(), true);
        first.flush();
        assert_eq!(fs::metadata(&marker).unwrap().len(), 0);
        assert!(first.saved);
        drop(first);
        let mut next = Account::profile(marker.clone());
        next.jobs = Some(jobs);
        next.restore();
        settle(&mut next);
        assert!(next.token == Some(token()));
        next.accept(token(), false);
        assert!(next.pending.is_none(), "unchanged tokens need no write");
        let rotated = LoginToken::from_bytes(b"test\0rotated".to_vec()).unwrap();
        next.accept(rotated.clone(), false);
        settle(&mut next);
        assert!(*stored.lock().unwrap() == Some(rotated));
        next.clear();
        assert!(!marker.exists());
        settle(&mut next);
        assert!(stored.lock().unwrap().is_none());
        assert!(!next.present());
    }

    #[test]
    fn sign_out_during_a_read_or_write_cannot_restore_a_token() {
        let profile = tempfile::tempdir().unwrap();
        for write in [false, true] {
            let marker = profile.path().join("consent");
            if !write {
                remember(&marker).unwrap();
            }
            let mut account = Account::profile(marker.clone());
            let (tx, rx) = mpsc::channel();
            account.jobs = Account::worker(move |action, _| {
                tx.send(action).unwrap();
                Ok(Some(token()))
            });
            if write {
                account.accept(token(), true);
            } else {
                account.restore();
            }
            account.clear();
            settle(&mut account);
            assert!(rx.recv().unwrap() == if write { Action::Write } else { Action::Read });
            assert!(rx.recv().unwrap() == Action::Erase);
            assert!(!account.present());
            assert!(!marker.exists());
        }
    }

    #[test]
    fn locked_store_keeps_new_sign_ins_in_memory_and_allows_retrying_reads() {
        let profile = tempfile::tempdir().unwrap();
        let marker = profile.path().join("consent");
        let mut first = Account::profile(marker.clone());
        first.jobs = Account::worker(|_, _| Err(()));
        first.accept(token(), true);
        settle(&mut first);
        assert!(first.token == Some(token()));
        assert_eq!(first.warning, Some(SAVE_FAILED));
        assert!(!marker.exists());

        remember(&marker).unwrap();
        let mut second = Account::profile(marker.clone());
        second.jobs = Account::worker(|_, _| Err(()));
        second.restore();
        settle(&mut second);
        assert!(second.present() && second.token.is_none());
        assert_eq!(second.warning, Some(LOCKED));
        second.jobs = Account::worker(|_, _| Ok(None));
        second.restore();
        settle(&mut second);
        assert!(second.warning.is_none());
        assert!(!second.present());
        assert!(!marker.exists());
    }
}
