//! RetroAchievements for a single game in the desktop and Android players.
//!
//! Create a fresh [Session] for each loaded game. Sign in before requesting
//! any badges. Call [Session::frame] after each emulated frame,
//! including skipped display frames. Use [Session::idle] when paused.
//! Public builds run in Casual mode. Libretro leaves achievements to
//! its host and does not link this crate.

mod badges;
mod ffi;
mod login;
mod progress;
mod rules;
mod transport;

pub use badges::fetch_badge;
use ffi::{Client, Event};
pub use login::{Credentials, Login, LoginToken};
pub use rules::{REVIEW_BUILD, Rules};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use transport::{Online, Transport};
use vibe_emu_core::GameBoy;

/// The current player's progress. All fields are safe to show in the UI.
#[derive(Clone, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
pub struct Snapshot {
    pub phase: Phase,
    pub user: String,
    pub game: String,
    pub game_id: u32,
    pub message: String,
    pub disconnected: bool,
    pub achievements: Vec<Achievement>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hardcore: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub presence: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaderboards: Vec<Leaderboard>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
pub enum Phase {
    #[default]
    SignedOut,
    SigningIn,
    Loading,
    Playing,
    Unknown,
    /// A token was rejected. Remove the saved credential and request a password.
    Expired,
    Failed,
}

#[derive(Clone, PartialEq, Eq, Debug, Deserialize, Serialize)]
pub struct Achievement {
    pub id: u32,
    /// Validated media filename for the current state, or empty if unavailable.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    pub title: String,
    pub description: String,
    pub points: u32,
    pub measured: String,
    pub earned: bool,
    pub unsupported: bool,
    pub unsynced: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub challenge: bool,
}

/// A leaderboard and, while an attempt is active, its formatted value.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize, Serialize)]
pub struct Leaderboard {
    pub title: String,
    pub description: String,
    pub value: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Indicator {
    Measured,
    Tracker(u32),
    Challenge(u32),
}

/// A newly triggered achievement, distinct from previous unlocks in the list.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Unlock {
    pub title: String,
    pub points: u32,
    pub badge: String,
}

/// A display-only message. The player can show an unlock with its artwork
/// without polling the entire list or parsing a formatted title.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Notice {
    pub message: String,
    pub unlock: Option<Unlock>,
    /// Replace the live indicator line. An empty message clears it.
    pub indicator: bool,
}

impl Notice {
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unlock: None,
            indicator: false,
        }
    }

    pub fn unlocked(unlock: Unlock) -> Self {
        Self {
            message: format!("Unlocked {} · {} pts", unlock.title, unlock.points),
            unlock: Some(unlock),
            indicator: false,
        }
    }
}

/// Owned by the emulation thread. Dropping a session signs out and cancels
/// outstanding work. Credentials and tokens never enter a save state.
#[derive(Default)]
pub struct Session {
    rules: Rules,
    client: Option<Client>,
    renewing: bool,
    token: Option<LoginToken>,
    status: Snapshot,
    notices: VecDeque<Notice>,
    indicators: BTreeMap<Indicator, String>,
    indicators_changed: bool,
    pending_progress: Option<Vec<u8>>,
}

impl Session {
    /// Create a session before loading any game data or saved cheats.
    /// A game opened from a resume point stays Casual until closed.
    pub fn for_launch(restoring: bool) -> Self {
        Self {
            rules: Rules::for_launch(restoring),
            ..Self::default()
        }
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// Sign in and identify the running game. Nothing is sent before this call.
    pub fn sign_in(&mut self, machine: &GameBoy, credentials: impl Into<Login>) {
        self.begin(machine, credentials, || {
            Online::open(ffi::user_agent())
                .ok()
                .map(|t| Box::new(t) as Box<dyn Transport>)
        });
    }

    fn begin(
        &mut self,
        machine: &GameBoy,
        credentials: impl Into<Login>,
        connect: impl FnOnce() -> Option<Box<dyn Transport>>,
    ) {
        // Android can install a resume slot before its saved account is
        // available. Only an automatic token login inherits that checkpoint.
        let startup = self.pending_progress.take();
        let login = credentials.into();
        let resume = matches!(login, Login::Token(_)) && self.phase() == Phase::SignedOut;
        self.sign_out();
        if machine.cartridge().is_none() {
            self.fail("Open a game first.");
            return;
        }
        let Some((user, secret)) = login.fields() else {
            self.fail("Enter your RetroAchievements username and password.");
            return;
        };
        let Some(client) = connect().and_then(|transport| Client::new(transport, self.rules))
        else {
            self.fail("Could not start RetroAchievements.");
            return;
        };
        if resume {
            self.pending_progress = startup;
        }
        self.status.phase = Phase::SigningIn;
        self.renewing = matches!(login, Login::Token(_));
        client.login(user, secret, self.renewing);
        self.client = Some(client);
    }

    fn fail(&mut self, error: &str) {
        // A failure after login (such as a failed game lookup) does not
        // invalidate a token the player has yet to collect.
        self.client = None;
        self.pending_progress = None;
        self.status.phase = Phase::Failed;
        self.status.message = error.to_owned();
    }

    pub fn sign_out(&mut self) {
        *self = Self {
            rules: self.rules,
            ..Self::default()
        };
    }

    /// Transfer the latest successful login to the player's account.
    /// Call after processing responses, even if the game has no set.
    pub fn take_token(&mut self) -> Option<LoginToken> {
        self.token.take()
    }

    /// Whether the player must continue servicing requests while paused.
    pub fn active(&self) -> bool {
        self.client.is_some()
    }

    /// Evaluate the new frame once. Display scaling, presentation and
    /// host refresh rate do not determine the achievement clock.
    #[inline]
    pub fn frame(&mut self, machine: &GameBoy) {
        if self.active() {
            self.tick(machine, true);
        }
    }

    /// Deliver server responses and service retries without counting a frame.
    pub fn idle(&mut self, machine: &GameBoy) {
        self.tick(machine, false);
    }

    /// Start new attempts on machine reset. Previously earned achievements
    /// remain unlocked. For a checkpoint, use [`Self::state_operation`].
    pub fn reset(&mut self) {
        self.pending_progress = None;
        self.clear_indicators();
        if let Some(client) = &self.client {
            client.reset();
        }
    }

    /// Inspect the connection state without building a list of achievements.
    pub fn phase(&self) -> Phase {
        self.status.phase
    }

    /// Copy progress only on demand, for the achievements window.
    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.status.clone();
        snapshot.hardcore = self.rules.hardcore();
        if snapshot.phase == Phase::Playing
            && let Some(client) = &self.client
        {
            match client.list() {
                Some(items) => snapshot.achievements = items,
                None => snapshot.message = "Could not read the achievement list.".to_owned(),
            }
            snapshot.presence = client.presence();
            if snapshot.hardcore {
                snapshot.leaderboards = client.leaderboards();
            }
        }
        snapshot
    }

    pub fn take_notice(&mut self) -> Option<Notice> {
        // A score can change every frame. Never queue stale scores ahead of
        // an unlock, or leave a finished challenge on screen while paused.
        self.notices.pop_front().or_else(|| {
            std::mem::take(&mut self.indicators_changed).then(|| Notice {
                message: self
                    .indicators
                    .values()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(" · "),
                unlock: None,
                indicator: true,
            })
        })
    }

    fn clear_indicators(&mut self) {
        self.indicators_changed |= !self.indicators.is_empty();
        self.indicators.clear();
    }

    fn notice(&mut self, notice: Notice) {
        if self.notices.len() >= 16 {
            self.notices.pop_front();
        }
        self.notices.push_back(notice);
    }

    fn tick(&mut self, machine: &GameBoy, frame: bool) {
        let Some(client) = self.client.as_ref() else {
            return;
        };
        let playing = self.status.phase == Phase::Playing;
        client.poll();
        // With background memory reads disabled, rcheevos schedules game
        // activation for its next idle call. During loading, run that call
        // first so we can restore the counters before sampling this frame.
        client.evaluate(machine, frame && playing);
        self.process_events(machine);
        if frame
            && !playing
            && self.status.phase == Phase::Playing
            && let Some(client) = &self.client
        {
            client.evaluate(machine, true);
            self.process_events(machine);
        }
    }

    fn process_events(&mut self, machine: &GameBoy) {
        while let Some(event) = self.client.as_ref().and_then(Client::event) {
            match event {
                Event::Rejected if self.renewing => {
                    self.sign_out();
                    self.status.phase = Phase::Expired;
                    self.status.message = "Sign in again to use RetroAchievements.".into();
                }
                Event::Rejected => self.fail("Check your username and password."),
                Event::SignedIn(name, token) => {
                    self.token = Some(token);
                    self.status.user = name;
                    self.status.phase = Phase::Loading;
                    let Some(cart) = machine.cartridge() else {
                        self.sign_out();
                        return;
                    };
                    if let Some(client) = &self.client {
                        client.load(cart.rom());
                    }
                }
                Event::Loaded(title, id) => {
                    self.status.phase = Phase::Playing;
                    self.status.game = title;
                    self.status.game_id = id;
                    if REVIEW_BUILD || self.rules.hardcore() {
                        let mode = if self.rules.hardcore() {
                            "Hardcore"
                        } else {
                            "Casual"
                        };
                        self.notice(Notice::plain(format!("RetroAchievements · {mode}")));
                    }
                    if let Some(data) = self.pending_progress.take() {
                        self.restore_progress(&data);
                    }
                }
                Event::Unknown => {
                    // There is no loaded game or retry to service.
                    self.client = None;
                    self.pending_progress = None;
                    self.status.phase = Phase::Unknown;
                    self.status.message = "No achievement set found for this ROM.".into();
                }
                Event::Failed(message) => self.fail(&message),
                Event::Earned(unlock) => self.notice(Notice::unlocked(unlock)),
                Event::Leaderboard(message) => self.notice(Notice::plain(message)),
                Event::Indicator(key, message) => {
                    if let Some(message) = message {
                        self.indicators.insert(key, message);
                        self.indicators_changed = true;
                    } else {
                        self.indicators_changed |= self.indicators.remove(&key).is_some();
                    }
                }
                Event::Disconnected => {
                    self.status.disconnected = true;
                    self.notice(Notice::plain("RetroAchievements disconnected. Retrying…"));
                }
                Event::Reconnected => {
                    self.status.disconnected = false;
                    self.notice(Notice::plain("RetroAchievements reconnected"));
                }
                Event::ServerError => {
                    self.status.message = "RetroAchievements could not sync progress.".into();
                    self.notice(Notice::plain(self.status.message.clone()));
                }
                Event::Completed => {
                    self.notice(Notice::plain(format!("Completed {}", self.status.game)))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
