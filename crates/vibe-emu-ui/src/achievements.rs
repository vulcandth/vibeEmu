//! One client per cartridge. Replacing the game revokes the worker's
//! mailbox. The account can then authorize the new game separately.
mod account;
mod badges;
mod popup;

use super::*;
use account::Account;
use egui::{Align, Color32, Layout, RichText, Ui, vec2};
use std::{collections::VecDeque, sync::Weak};
use vibe_emu_achievements::{
    Achievement, Credentials, Login, LoginToken, Notice, Phase, Session, Snapshot,
};

static ID: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("achievements"));
const FORM_SIZE: [f32; 2] = [418.0, 218.0];
pub(super) const LIST_SIZE: [f32; 2] = [460.0, 496.0];
const REFRESH: Duration = Duration::from_millis(250);
const NOTICE_TIME: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(super) struct Feed {
    visible: AtomicBool,
    changes: Mutex<Changes>,
}

#[derive(Default)]
struct Changes {
    progress: Option<Snapshot>,
    token: Option<LoginToken>,
    notices: VecDeque<Notice>,
    indicator: Option<Notice>,
}

pub(super) enum Request {
    SignIn(Login, Weak<Feed>),
    SignOut,
}

#[derive(Default)]
pub(super) struct Worker {
    session: Session,
    feed: Weak<Feed>,
    refresh: Option<Instant>,
}

impl Worker {
    pub fn command(&mut self, request: Request, gb: &GameBoy, frames: &display::Frames) {
        *self = Self::default();
        if let Request::SignIn(credentials, feed) = request
            && let Some(target) = feed.upgrade()
        {
            self.session.sign_in(gb, credentials);
            self.feed = feed;
            self.publish(&target, true, frames);
        }
    }

    pub fn active(&self) -> bool {
        self.session.active()
    }

    pub fn reset(&mut self) {
        self.session.reset();
        self.refresh = None;
    }

    pub fn state_session(&mut self) -> &mut Session {
        // Never attach an old game's progress to a replacement cartridge.
        if self.feed.strong_count() == 0 {
            *self = Self::default();
        }
        self.refresh = None;
        &mut self.session
    }

    pub fn tick(&mut self, gb: &GameBoy, complete: bool, frames: &display::Frames) {
        if !self.active() {
            return;
        }
        let Some(feed) = self.feed.upgrade() else {
            *self = Self::default();
            return;
        };
        let phase = self.session.phase();
        if complete {
            self.session.frame(gb);
        } else {
            self.session.idle(gb);
        }
        self.publish(&feed, phase != self.session.phase(), frames);
    }

    fn publish(&mut self, feed: &Feed, changed: bool, frames: &display::Frames) {
        let first = self.session.take_notice();
        // No list allocation while the window is closed. A phase transition
        // also reports a failed login if the window closed during sign-in.
        let report = changed
            || (feed.visible.load(Ordering::Relaxed)
                && (first.as_ref().is_some_and(|n| !n.indicator)
                    || self.refresh.is_none_or(|t| Instant::now() >= t)));
        if !report && first.is_none() {
            return;
        }
        let progress = report.then(|| {
            self.refresh = Some(Instant::now() + REFRESH);
            self.session.snapshot()
        });
        let mut changes = feed.changes.lock().unwrap();
        if let Some(token) = self.session.take_token() {
            changes.token = Some(token);
        }
        if report {
            changes.progress = progress;
        }
        for notice in first
            .into_iter()
            .chain(std::iter::from_fn(|| self.session.take_notice()))
        {
            if notice.indicator {
                changes.indicator = Some(notice);
                continue;
            }
            if changes.notices.len() >= 16 {
                changes.notices.pop_front();
            }
            changes.notices.push_back(notice);
        }
        drop(changes);
        frames.wake();
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Locked,
    Unlocked,
}

impl Filter {
    fn matches(self, item: &Achievement, search: &str) -> bool {
        (self == Self::All || (self == Self::Unlocked) == item.earned)
            && (search.is_empty()
                || item.title.to_lowercase().contains(search)
                || item.description.to_lowercase().contains(search))
    }
}

#[derive(Default)]
pub(super) struct Panel {
    open: bool,
    account: Account,
    in_game: bool,
    remember_me: bool,
    form: Credentials,
    feed: Option<Arc<Feed>>,
    progress: Snapshot,
    filter: Filter,
    search: String,
    notice: Option<(Notice, Instant)>,
    indicator: Option<Notice>,
    show_boards: bool,
    badges: badges::Badges,
}

impl Panel {
    pub fn configure(&mut self, marker: PathBuf) {
        self.account = Account::profile(marker);
    }

    pub fn has_account(&self) -> bool {
        self.account.present()
    }

    pub fn flush(&mut self) {
        self.account.flush();
    }

    pub fn open(&mut self, ctx: &egui::Context) {
        desktop::window::focus(ctx, *ID);
        self.open = true;
        if let Some(feed) = &self.feed {
            feed.visible.store(true, Ordering::Relaxed);
        }
    }

    fn close(&mut self) {
        self.form = Credentials::default();
        if self.progress.phase != Phase::SigningIn {
            self.remember_me = false;
        }
        self.open = false;
        if let Some(feed) = &self.feed {
            feed.visible.store(false, Ordering::Relaxed);
        }
    }

    pub fn detach(&mut self, tx: &mpsc::Sender<EmuCommand>) {
        let attached = self.feed.take().is_some();
        *self = Self {
            account: std::mem::take(&mut self.account),
            ..Self::default()
        };
        if attached {
            let _ = tx.send(EmuCommand::Achievements(Request::SignOut));
        }
    }

    fn sign_in(&mut self, tx: &mpsc::Sender<EmuCommand>) {
        let login = if let Some(token) = &self.account.token {
            Login::Token(token.clone())
        } else {
            self.account.warning = None;
            Login::Password(std::mem::take(&mut self.form))
        };
        let feed = Arc::new(Feed::default());
        feed.visible.store(self.open, Ordering::Relaxed);
        let request = Request::SignIn(login, Arc::downgrade(&feed));
        if tx.send(EmuCommand::Achievements(request)).is_ok() {
            self.feed = Some(feed);
            self.progress = Snapshot {
                phase: Phase::SigningIn,
                ..Default::default()
            };
        } else {
            self.progress = Snapshot {
                phase: Phase::Failed,
                message: "The emulation thread stopped.".into(),
                ..Default::default()
            };
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, tx: &mpsc::Sender<EmuCommand>, in_game: bool) {
        self.in_game = in_game;
        let old_warning = self.account.warning;
        self.account.poll(ctx);
        if in_game && self.feed.is_none() && self.progress.phase == Phase::SignedOut {
            if self.account.token.is_some() {
                self.sign_in(tx);
            } else if self.account.warning.is_none() {
                self.account.restore();
                if self.account.reading() {
                    ctx.request_repaint_after(REFRESH);
                }
            }
        }
        if old_warning != self.account.warning
            && !self.open
            && let Some(message) = self.account.warning
        {
            self.notice = Some((Notice::plain(message), Instant::now() + NOTICE_TIME));
        }
        self.receive(ctx);
    }

    fn receive(&mut self, ctx: &egui::Context) {
        // A keyring warning can arrive after sign-out or before a cartridge
        // is open, when there is no emulation feed to advance the notices.
        let now = Instant::now();
        if self.notice.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.notice = None;
        }
        self.collect_changes(ctx, now);
        if let Some((_, until)) = &self.notice {
            ctx.request_repaint_after(until.saturating_duration_since(now));
        }
    }

    fn collect_changes(&mut self, ctx: &egui::Context, now: Instant) {
        let Some(feed) = &self.feed else { return };
        let mut changes = feed.changes.lock().unwrap();
        if let Some(token) = changes.token.take() {
            self.account
                .accept(token, std::mem::take(&mut self.remember_me));
            ctx.request_repaint();
        }
        if let Some(progress) = changes.progress.take() {
            if progress.phase == Phase::Expired {
                self.account.clear();
                ctx.request_repaint();
            }
            if matches!(progress.phase, Phase::Failed | Phase::Expired) && !self.open {
                changes.notices.push_back(Notice::plain(&progress.message));
            }
            if self.open
                && progress.phase == Phase::Playing
                && self.progress.phase != Phase::Playing
                && !progress.achievements.is_empty()
            {
                Self::resize_default(ctx, FORM_SIZE, LIST_SIZE);
            }
            self.progress = progress;
        }
        if let Some(indicator) = changes.indicator.take() {
            self.indicator = (!indicator.message.is_empty()).then_some(indicator);
        }
        if self.notice.is_none() {
            self.notice = changes
                .notices
                .pop_front()
                .map(|text| (text, now + NOTICE_TIME));
        }
    }

    // Change size only if the user left this viewport at its initial size.
    fn resize_default(ctx: &egui::Context, from: [f32; 2], to: [f32; 2]) {
        let initial = ctx.input(|i| {
            i.raw
                .viewports
                .get(&*ID)
                .and_then(|v| v.inner_rect)
                .is_some_and(|r| (r.size() - egui::Vec2::from(from)).length() < 2.0)
        });
        if initial && !ctx.embed_viewports() {
            ctx.send_viewport_cmd_to(*ID, egui::ViewportCommand::InnerSize(to.into()));
        }
    }

    #[cfg(test)]
    pub fn preview(&mut self, ctx: &egui::Context, snapshot: Snapshot) {
        for row in &snapshot.achievements {
            self.badges.sample(ctx, &row.badge);
        }
        self.progress = snapshot;
    }

    #[cfg(test)]
    pub fn sample_unlock(&mut self, ctx: &egui::Context, show: bool) {
        self.notice = show.then(|| {
            self.badges.sample(ctx, "flight.png");
            let notice = Notice::unlocked(vibe_emu_achievements::Unlock {
                title: "First flight".into(),
                points: 5,
                badge: "flight.png".into(),
            });
            // Hold the countdown full while the offscreen renderer settles.
            (notice, Instant::now() + NOTICE_TIME * 2)
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, tx: &mpsc::Sender<EmuCommand>) {
        if !self.open {
            return;
        }
        let size = if self.progress.phase == Phase::Playing {
            LIST_SIZE
        } else {
            FORM_SIZE
        };
        let close = desktop::Window::new(*ID, "Achievements", size)
            .min([334.0, 204.0])
            .show(ctx, |ui| self.contents(ui, tx));
        if close {
            self.close();
        }
    }
}

impl Panel {
    pub fn contents(&mut self, ui: &mut Ui, tx: &mpsc::Sender<EmuCommand>) {
        let phase = self.progress.phase;
        if !self.has_account() && matches!(phase, Phase::SignedOut | Phase::Failed | Phase::Expired)
        {
            egui::ScrollArea::vertical().show(ui, |ui| self.login_form(ui, tx));
            return;
        }
        let waiting = matches!(phase, Phase::SigningIn | Phase::Loading) || self.account.reading();
        let action = if waiting && !self.has_account() {
            "Cancel"
        } else {
            "Sign out"
        };
        let mut sign_out = false;
        ui.horizontal(|ui| {
            let width = desktop::room_before_buttons(ui, &[action]);
            ui.allocate_ui(vec2(width, 22.0), |ui| {
                ui.set_width(width);
                if waiting {
                    ui.spinner();
                    ui.label(if phase != Phase::Loading {
                        "Signing in…"
                    } else {
                        "Loading achievements…"
                    });
                } else {
                    desktop::Icon::Trophy.show(ui);
                    let name = if !self.progress.user.is_empty() {
                        self.progress.user.as_str()
                    } else {
                        self.account
                            .token
                            .as_ref()
                            .map_or("RetroAchievements", LoginToken::username)
                    };
                    let mode = if self.progress.hardcore {
                        "Hardcore"
                    } else {
                        "Casual"
                    };
                    ui.add(
                        egui::Label::new(RichText::new(format!("{name} · {mode}")).strong())
                            .truncate(),
                    )
                    .on_hover_text(name);
                }
            });
            sign_out = ui.button(action).clicked();
        });
        if sign_out {
            Self::resize_default(ui.ctx(), LIST_SIZE, FORM_SIZE);
            self.account.clear();
            let in_game = self.in_game;
            self.detach(tx);
            self.open = in_game;
            if !in_game && let Some(message) = self.account.warning {
                self.notice = Some((Notice::plain(message), Instant::now() + NOTICE_TIME));
            }
            ui.ctx().request_repaint();
            return;
        }
        if !self.progress.message.is_empty() {
            ui.label(&self.progress.message);
        }
        if let Some(message) = self.account.warning {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
        if !waiting
            && (phase == Phase::Failed || (phase == Phase::SignedOut && self.in_game))
            && ui.button("Retry").clicked()
        {
            if self.account.token.is_some() {
                self.sign_in(tx);
            } else {
                self.account.restore();
                ui.ctx().request_repaint();
            }
        }
        if self.progress.disconnected {
            ui.colored_label(ui.visuals().warn_fg_color, "Offline. Retrying…");
        }
        if phase == Phase::Playing {
            self.game(ui);
        }
    }

    fn login_form(&mut self, ui: &mut Ui, tx: &mpsc::Sender<EmuCommand>) {
        ui.horizontal(|ui| {
            desktop::Icon::Trophy.show(ui);
            ui.strong("RetroAchievements");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak(if RA_RULES.hardcore() {
                    "Hardcore"
                } else {
                    "Casual"
                });
            });
        });
        ui.add_space(5.0);
        let columns = desktop::PropertyColumns::new(ui, &["Username", "Password"]);
        let width = (ui.available_width() - columns.field_offset()).max(80.0);
        let mut enter = false;
        let (name, password) = self.form.fields();
        columns.grid("achievement-login").show(ui, |ui| {
            let user_label = desktop::field_label(ui, "Username");
            let user = ui
                .add(desktop::entry(name).desired_width(width).char_limit(1024))
                .labelled_by(user_label.id);
            ui.end_row();
            let secret_label = desktop::field_label(ui, "Password");
            let mut secret = desktop::entry(password)
                .password(true)
                .desired_width(width)
                .char_limit(1024)
                .show(ui);
            // Masking a field doesn't clear the edit history. Never allow
            // Undo to recover an earlier password on a later sign-in.
            secret.state.clear_undoer();
            let secret = secret.response.response.labelled_by(secret_label.id);
            if desktop::submitted(&user) {
                secret.request_focus();
            } else {
                enter = desktop::submitted(&secret);
            }
            ui.end_row();
        });
        if !self.progress.message.is_empty() {
            crate::desktop::error(ui, &self.progress.message);
        }
        ui.add_space(4.0);
        if let Some(message) = self.account.warning {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
        ui.horizontal(|ui| {
            ui.add_space(columns.field_offset());
            ui.checkbox(&mut self.remember_me, "Remember me")
                .on_hover_text(
                    "Keep the login token in the system credential store after you quit.",
                );
        });
        let ready = self.form.complete();
        ui.horizontal(|ui| {
            ui.add_space(columns.field_offset());
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new("Sign in").min_size(vec2(76.0, 22.0)),
                )
                .clicked()
                || (enter && ready)
            {
                self.sign_in(tx);
            }
            ui.hyperlink_to(
                "Create account",
                "https://retroachievements.org/createaccount.php",
            );
        });
        ui.add_space(4.0);
        ui.weak("While signed in, vibeEmu sends each game’s ROM hash and your progress to RetroAchievements.");
    }

    fn game(&mut self, ui: &mut Ui) {
        let snapshot = &self.progress;
        let items = &snapshot.achievements;
        ui.separator();
        ui.hyperlink_to(
            &snapshot.game,
            format!("https://retroachievements.org/game/{}", snapshot.game_id),
        );
        if !snapshot.presence.is_empty() {
            ui.add(egui::Label::new(&snapshot.presence).truncate());
        }
        if !snapshot.leaderboards.is_empty() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.show_boards, false, "Achievements");
                ui.selectable_value(&mut self.show_boards, true, "Leaderboards");
            });
            if self.show_boards {
                egui::ScrollArea::vertical()
                    .id_salt(("leaderboards", snapshot.game_id))
                    .show(ui, |ui| {
                        for board in &snapshot.leaderboards {
                            ui.separator();
                            ui.strong(&board.title);
                            ui.weak(&board.description);
                            if !board.value.is_empty() {
                                ui.monospace(&board.value);
                            }
                        }
                    });
                return;
            }
        }
        if items.is_empty() {
            if snapshot.message.is_empty() {
                ui.weak("No achievements for this game.");
            }
            return;
        }
        let earned = items.iter().filter(|a| a.earned).count();
        let points: u64 = items
            .iter()
            .filter(|a| a.earned)
            .map(|a| u64::from(a.points))
            .sum();
        let total: u64 = items.iter().map(|a| u64::from(a.points)).sum();
        ui.horizontal(|ui| {
            ui.strong(format!("{earned} of {} unlocked", items.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak(format!("{points} / {total} pts"));
            });
        });
        ui.add(egui::ProgressBar::new(earned as f32 / items.len() as f32).desired_height(5.0));
        ui.add_space(3.0);
        let old = self.filter;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.filter, Filter::All, "All");
            ui.selectable_value(&mut self.filter, Filter::Locked, "Locked");
            ui.selectable_value(&mut self.filter, Filter::Unlocked, "Unlocked");
        });
        let search = ui.add(
            desktop::entry(&mut self.search)
                .hint_text("Find an achievement")
                .desired_width(f32::INFINITY),
        );
        let query = self.search.trim().to_lowercase();
        let mut scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("achievements", snapshot.game_id));
        if search.changed() || old != self.filter {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            let mut any = false;
            for item in items.iter().filter(|a| self.filter.matches(a, &query)) {
                any = true;
                ui.separator();
                ui.push_id(item.id, |ui| achievement_row(ui, item, &mut self.badges));
            }
            if !any {
                ui.weak("No matching achievements.");
            }
        });
    }
}

fn achievement_row(ui: &mut Ui, item: &Achievement, badges: &mut badges::Badges) {
    let (state, color) = if item.unsynced {
        ("Waiting to sync", ui.visuals().warn_fg_color)
    } else if item.earned {
        ("Unlocked", desktop::TraceColor::Lime.ink(ui))
    } else if item.unsupported {
        ("Unsupported", ui.visuals().weak_text_color())
    } else if item.challenge {
        ("Challenge active", desktop::TraceColor::Lime.ink(ui))
    } else if item.measured.is_empty() {
        ("Locked", ui.visuals().weak_text_color())
    } else {
        (item.measured.as_str(), ui.visuals().text_color())
    };
    let points = format!("{} pts", item.points);
    let width =
        desktop::label_width(ui, &["Unlocked", state, &points]).min(ui.available_width() * 0.4);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(40., 40.), egui::Sense::hover());
        badges.paint(ui, rect, &item.badge, item.earned, false);
        let left = (ui.available_width() - width - ui.spacing().item_spacing.x).max(1.0);
        ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left);
            ui.strong(&item.title);
            ui.weak(&item.description);
        });
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Max), |ui| {
            ui.set_width(width);
            ui.weak(points);
            ui.colored_label(color, state);
            if item.challenge && !item.measured.is_empty() {
                ui.label(&item.measured);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_indicators_do_not_queue_or_displace_an_unlock() {
        let feed = Arc::new(Feed::default());
        let mut panel = Panel {
            feed: Some(Arc::clone(&feed)),
            ..Panel::default()
        };
        let ctx = egui::Context::default();
        let tick = Instant::now();
        let live = |message: &str| Notice {
            message: message.into(),
            indicator: true,
            unlock: None,
        };
        feed.changes.lock().unwrap().indicator = Some(live("First · 2/5"));
        panel.collect_changes(&ctx, tick);
        assert!(panel.has_notice());
        assert!(panel.notice.is_none());
        feed.changes
            .lock()
            .unwrap()
            .notices
            .push_back(Notice::plain("Unlocked"));
        feed.changes.lock().unwrap().indicator = Some(live("First · 4/5"));
        panel.collect_changes(&ctx, tick);
        assert_eq!(panel.notice.as_ref().unwrap().0.message, "Unlocked");
        assert_eq!(panel.indicator.as_ref().unwrap().message, "First · 4/5");
        feed.changes.lock().unwrap().indicator = Some(live(""));
        panel.collect_changes(&ctx, tick);
        assert!(panel.indicator.is_none());
        assert!(panel.has_notice());
    }

    #[test]
    fn pending_sign_in_cannot_inspect_a_replacement_rom() {
        let mut panel = Panel {
            form: Credentials::new("guest".into(), "test".into()),
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        panel.sign_in(&tx);
        assert!(!panel.form.complete());
        assert_eq!(panel.progress.phase, Phase::SigningIn);
        let EmuCommand::Achievements(Request::SignIn(_, inbox)) = rx.recv().unwrap() else {
            panic!("missing sign-in");
        };
        assert!(inbox.upgrade().is_some());
        panel.detach(&tx);
        assert!(inbox.upgrade().is_none());
        assert!(matches!(
            rx.recv().unwrap(),
            EmuCommand::Achievements(Request::SignOut)
        ));
        assert_eq!(panel.progress.phase, Phase::SignedOut);
    }

    #[test]
    fn game_changes_use_the_session_token_until_sign_out_or_expiry() {
        let ctx = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        let mut panel = Panel::default();
        let token = LoginToken::from_bytes(b"test\0temporary".to_vec()).unwrap();
        panel.account.accept(token.clone(), false);
        panel.poll(&ctx, &tx, false);
        assert!(rx.try_recv().is_err());
        for _ in 0..2 {
            panel.poll(&ctx, &tx, true);
            let EmuCommand::Achievements(Request::SignIn(Login::Token(key), inbox)) =
                rx.recv().unwrap()
            else {
                panic!("missing token login");
            };
            assert!(key == token);
            panel.detach(&tx);
            assert!(inbox.upgrade().is_none());
            assert!(matches!(
                rx.recv().unwrap(),
                EmuCommand::Achievements(Request::SignOut)
            ));
            assert!(panel.has_account());
        }
        panel.poll(&ctx, &tx, true);
        let _ = rx.recv().unwrap();
        panel
            .feed
            .as_ref()
            .unwrap()
            .changes
            .lock()
            .unwrap()
            .progress = Some(Snapshot {
            phase: Phase::Expired,
            ..Default::default()
        });
        panel.poll(&ctx, &tx, true);
        assert!(!panel.has_account());
        panel.detach(&tx);
        let _ = rx.recv().unwrap();
        panel.poll(&ctx, &tx, true);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn closing_the_window_drops_the_form_but_keeps_unlock_notices() {
        let ctx = egui::Context::default();
        let feed = Arc::new(Feed::default());
        let mut panel = Panel {
            form: Credentials::new("guest".into(), "test".into()),
            feed: Some(feed.clone()),
            ..Default::default()
        };
        panel.open(&ctx);
        assert!(feed.visible.load(Ordering::Relaxed));
        panel.close();
        assert!(!panel.form.complete());
        assert!(!feed.visible.load(Ordering::Relaxed));
        feed.changes
            .lock()
            .unwrap()
            .notices
            .extend([Notice::plain("First"), Notice::plain("Second")]);
        panel.receive(&ctx);
        assert_eq!(panel.notice.as_ref().unwrap().0.message, "First");
        panel.receive(&ctx);
        assert_eq!(panel.notice.as_ref().unwrap().0.message, "First");
        panel.notice.as_mut().unwrap().1 = Instant::now();
        panel.receive(&ctx);
        assert_eq!(panel.notice.unwrap().0.message, "Second");
    }

    #[test]
    fn account_warnings_expire_even_without_a_cartridge() {
        let mut panel = Panel {
            notice: Some((Notice::plain("Locked"), Instant::now())),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        panel.poll(&ctx, &tx, false);
        assert!(panel.notice.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn local_login_errors_reach_a_paused_player_without_a_frame() {
        let gb = GameBoy::default();
        let frames = display::Frames::default();
        let feed = Arc::new(Feed::default());
        let mut worker = Worker::default();
        worker.command(
            Request::SignIn(Credentials::default().into(), Arc::downgrade(&feed)),
            &gb,
            &frames,
        );
        assert_eq!(
            feed.changes
                .lock()
                .unwrap()
                .progress
                .as_ref()
                .unwrap()
                .phase,
            Phase::Failed
        );
        assert!(!worker.active());
    }
}
