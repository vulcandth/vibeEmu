use super::*;

#[test]
fn fixed_agent_identifies_the_player_and_runtime() {
    let tag = ffi::user_agent();
    let version = option_env!("VIBEEMU_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let platform = std::env::consts::OS;
    assert_eq!(tag, format!("vibeEmu/{version} ({platform}) rcheevos/12.5"));
}

#[test]
fn opening_without_a_game_never_starts_a_request() {
    let machine = GameBoy::new(vibe_emu_core::Model::default());
    let mut client = Session::default();
    client.begin(
        &machine,
        Credentials::new("player".into(), "secret".into()),
        || panic!("transport opened"),
    );
    assert!(!client.active());
    assert_eq!(client.snapshot().phase, Phase::Failed);
}

use std::sync::mpsc::{self, Receiver, Sender};
use transport::{Body, Reply};
use vibe_emu_core::{
    Cartridge, Model,
    state_store::{Slot, StateStore},
};
use vibe_emu_frontend::states::Request;

struct Local(Sender<(Body, Sender<Reply>)>);
struct Server(Receiver<(Body, Sender<Reply>)>);

impl Transport for Local {
    fn submit(&self, form: Body) -> Receiver<Reply> {
        let (tx, rx) = mpsc::channel();
        let _ = self.0.send((form, tx));
        rx
    }
}

impl Server {
    fn reply(&self, verb: &str, status: i32, body: &str) -> String {
        let (form, tx) = self
            .0
            .try_recv()
            .expect("expected a request from the client");
        let form = String::from_utf8(form.to_vec()).unwrap();
        assert!(
            form.starts_with(&format!("r={verb}&")),
            "expected {verb}, saw {form}"
        );
        tx.send(Reply {
            status,
            body: Body::new(body.as_bytes().to_vec()),
        })
        .unwrap();
        form
    }
    fn ok(&self, verb: &str, body: &str) -> String {
        self.reply(verb, 200, body)
    }
    fn quiet(&self) {
        assert!(self.0.try_recv().is_err());
    }
}

fn sign_in() -> (GameBoy, Session, Server) {
    let game = Cartridge::try_from_bytes(vec![0; 32768]).unwrap();
    let machine = GameBoy::with_cartridge(Model::default(), game, None).unwrap();
    let mut session = Session::default();
    let (tx, rx) = mpsc::channel();
    session.begin(
        &machine,
        Credentials::new(" guest ".into(), "a&?=Z".into()),
        || Some(Box::new(Local(tx))),
    );
    assert_eq!(session.snapshot().phase, Phase::SigningIn);
    assert!(!session.client.as_ref().unwrap().hardcore());
    (machine, session, Server(rx))
}

const LOGIN: &str = r#"{"Success":true,"User":"guest","DisplayName":"Lark","Token":"test_token","Score":5,"SoftcoreScore":9,"Messages":0}"#;
const SET: &str = r#"{
    "Success":true, "GameId":42, "Title":"Cabin", "ConsoleId":4,
    "ImageIconUrl":"https://example.invalid/icon.png", "RichPresenceGameId":42, "RichPresencePatch":"",
    "Sets":[{"AchievementSetId":4,"GameId":42,"Type":"core","Title":null,
        "ImageIconUrl":"https://example.invalid/icon.png","Leaderboards":[],
        "Achievements":[
            {"ID":501,"Title":"Visitor","Description":"Reach the cabin","Flags":3,"Points":2,
             "MemAddr":"0xHC001=2","Author":"guest","BadgeName":"0501","Created":1,"Modified":2},
            {"ID":502,"Title":"Light the fire","Description":"Use a match","Flags":3,"Points":5,
             "MemAddr":"0xHC000=7","Author":"guest","BadgeName":"0502","Created":1,"Modified":2},
            {"ID":503,"Title":"Inventor","Description":"Fix the clock","Flags":3,"Points":4,
             "MemAddr":"0xHC002=9.3.","Author":"guest","BadgeName":"0503","Created":1,"Modified":2}
        ]}]
}"#;
const START: &str =
    r#"{"Success":true,"Unlocks":[{"ID":501,"When":1700000000}],"HardcoreUnlocks":[]}"#;
const AWARD: &str = r#"{"Success":true,"Score":5,"SoftcoreScore":14,"AchievementID":502,"AchievementsRemaining":1}"#;

fn start() -> (GameBoy, Session, Server) {
    let (mut machine, mut session, server) = sign_in();
    machine.edit().write(0xc000, 0).unwrap();
    machine.edit().write(0xc002, 0).unwrap();
    let form = server.ok("login2", LOGIN);
    assert_eq!(form.to_ascii_lowercase(), "r=login2&u=guest&p=a%26%3f%3dz");
    session.idle(&machine);
    assert_eq!(session.snapshot().phase, Phase::Loading);
    let form = server.ok("achievementsets", SET);
    assert!(
        form.ends_with("&m=bb7df04e1b0a2570657527a7e108ae23"),
        "{form}"
    );
    session.idle(&machine);
    assert!(server.ok("startsession", START).contains("&g=42&h=0&"));
    session.idle(&machine);
    let s = session.snapshot();
    assert_eq!(s.phase, Phase::Playing, "{s:?}");
    assert_eq!(s.game_id, 42);
    assert_eq!(s.achievements.len(), 3);
    assert!(
        s.achievements
            .iter()
            .any(|a| a.id == 501 && a.earned && a.badge == "0501.png")
    );
    assert!(
        s.achievements
            .iter()
            .any(|a| a.id == 502 && !a.earned && a.badge == "0502_lock.png")
    );
    assert!(
        session.take_notice().is_none(),
        "old unlocks should be silent"
    );
    assert!(!session.client.as_ref().unwrap().hardcore());
    session.frame(&machine);
    server.quiet();
    (machine, session, server)
}

#[test]
fn local_server_drives_login_memory_unlock_and_sign_out() {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc000, 7).unwrap();
    session.idle(&gb);
    server.quiet();
    session.frame(&gb);
    let form = server.ok("awardachievement", AWARD);
    assert!(form.contains("&a=502&h=0&"));
    session.idle(&gb);
    assert!(
        session
            .snapshot()
            .achievements
            .iter()
            .any(|a| a.id == 502 && a.earned && a.badge == "0502.png")
    );
    let notice = session.take_notice().unwrap();
    assert_eq!(notice.message, "Unlocked Light the fire · 5 pts");
    assert_eq!(
        notice.unlock.unwrap(),
        Unlock {
            title: "Light the fire".into(),
            points: 5,
            badge: "0502.png".into(),
        }
    );
    assert!(session.take_notice().is_none());
    session.frame(&gb);
    session.reset();
    session.frame(&gb);
    server.quiet();
    let public = serde_json::to_string(&session.snapshot()).unwrap();
    assert!(!public.contains("test_token") && !public.contains("a&?=Z"));
    session.sign_out();
    assert_eq!(session.snapshot(), Snapshot::default());
    assert!(!session.active());
}

#[test]
fn machine_reset_clears_partial_hit_counts_and_idle_never_earns() {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc002, 9).unwrap();
    session.frame(&gb);
    session.frame(&gb);
    for _ in 0..10 {
        session.idle(&gb);
    }
    server.quiet();
    session.reset();
    gb.edit().write(0xc002, 0).unwrap();
    session.frame(&gb);
    gb.edit().write(0xc002, 9).unwrap();
    session.frame(&gb);
    session.frame(&gb);
    server.quiet();
    session.frame(&gb);
    assert!(server.ok("awardachievement", AWARD).contains("&a=503&h=0&"));
}

#[test]
fn access_denied_points_to_email_verification_without_echoing_server_data() {
    let (gb, mut session, server) = sign_in();
    server.reply(
        "login2",
        403,
        r#"{"Success":false,"Code":"access_denied","Error":"test_token a&?=Z"}"#,
    );
    session.idle(&gb);
    let snapshot = session.snapshot();
    assert_eq!(snapshot.phase, Phase::Failed);
    assert!(snapshot.message.contains("email"));
    assert!(!snapshot.message.contains("test_token"));
    assert!(session.take_token().is_none());
    server.quiet();
}

#[test]
fn failed_sign_in_clears_credentials_and_hides_server_messages() {
    for code in [200, 401, 500, -2] {
        let (gb, mut session, server) = sign_in();
        server.reply(
            "login2",
            code,
            r#"{"Success":false,"Code":"invalid_credentials","Error":"test_token a&?=Z"}"#,
        );
        session.idle(&gb);
        let s = session.snapshot();
        assert_eq!(s.phase, Phase::Failed);
        assert!(!s.message.is_empty() && !s.message.contains("test_token"));
        assert!(!session.active());
        server.quiet();
    }
}

#[test]
fn cancelling_outstanding_requests_discards_late_replies() {
    for cancel_at in 0..=3 {
        let (gb, mut session, server) = sign_in();
        for (verb, reply) in [
            ("login2", LOGIN),
            ("achievementsets", SET),
            ("startsession", START),
        ]
        .into_iter()
        .take(cancel_at)
        {
            server.ok(verb, reply);
            session.idle(&gb);
        }
        session.sign_out();
        if cancel_at < 3 {
            let (_, send) = server.0.try_recv().unwrap();
            assert!(send.send(Reply::failed(true)).is_err());
        }
        session.idle(&gb);
        assert_eq!(session.snapshot(), Snapshot::default());
    }
}

#[test]
fn unknown_cartridge_never_submits_an_attempt() {
    let (gb, mut session, server) = sign_in();
    server.ok("login2", LOGIN);
    session.idle(&gb);
    server.reply(
        "achievementsets",
        404,
        r#"{"Success":false,"Error":"No match","Code":"not_found","Status":404}"#,
    );
    session.idle(&gb);
    session.frame(&gb);
    let state = session.snapshot();
    assert_eq!(state.phase, Phase::Unknown, "{state:?}");
    assert!(!session.active());
    assert!(state.achievements.is_empty());
    server.quiet();
}

#[test]
fn cancelling_an_award_detaches_the_transport() {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc000, 7).unwrap();
    session.frame(&gb);
    let (_, send) = server.0.try_recv().unwrap();
    session.sign_out();
    assert!(send.send(Reply::failed(true)).is_err());
    assert_eq!(session.take_notice(), None);
    server.quiet();
}

#[test]
fn invalid_credentials_do_not_open_a_socket() {
    let cart = Cartridge::try_from_bytes(vec![0; 32768]).unwrap();
    let gb = GameBoy::with_cartridge(Model::default(), cart, None).unwrap();
    let mut session = Session::default();
    for (user, pass) in [(" ", "p"), ("u", ""), ("u\0x", "abc"), ("u", "ab\0cd")] {
        session.begin(
            &gb,
            Credentials::new(user.to_owned(), pass.to_owned()),
            || panic!("unexpected connection"),
        );
        assert_eq!(session.snapshot().phase, Phase::Failed);
        assert!(!session.active());
    }
}

#[test]
fn a_server_error_keeps_secret_details_out_of_notifications() {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc000, 7).unwrap();
    session.frame(&gb);
    server.reply(
        "awardachievement",
        403,
        r#"{"Success":false,"Error":"test_token","Code":"access_denied"}"#,
    );
    session.idle(&gb);
    let snapshot = session.snapshot();
    assert!(!snapshot.message.is_empty());
    assert!(!snapshot.message.contains("test_token"));
    while let Some(message) = session.take_notice() {
        assert!(!message.message.contains("test_token"));
    }
}

#[test]
fn client_can_move_between_serialized_calls_with_a_request_pending() {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc000, 7).unwrap();
    session.frame(&gb);
    server.ok("awardachievement", AWARD);
    let mut session = std::thread::scope(|scope| {
        scope
            .spawn(move || {
                session.idle(&gb);
                assert_eq!(session.phase(), Phase::Playing);
                assert!(
                    session
                        .snapshot()
                        .achievements
                        .iter()
                        .any(|a| a.id == 502 && a.earned)
                );
                session
            })
            .join()
            .unwrap()
    });
    session.sign_out();
    assert_eq!(session.snapshot(), Snapshot::default());
}

#[test]
fn preview_is_the_same_public_schema_used_by_the_players() {
    let data = include_str!("../tests/fixtures/achievements.json");
    let preview: Snapshot = serde_json::from_str(data).unwrap();
    assert_eq!(preview.phase, Phase::Playing);
    assert_eq!(preview.game_id, 0);
    assert_eq!(
        serde_json::to_value(preview).unwrap(),
        serde_json::from_str::<serde_json::Value>(data).unwrap()
    );
}

fn use_token(gb: &GameBoy, session: &mut Session, token: LoginToken) -> Server {
    let (tx, rx) = mpsc::channel();
    session.begin(gb, token, || Some(Box::new(Local(tx))));
    Server(rx)
}

#[test]
fn login_token_is_returned_once_and_renewed_without_a_password() {
    let (gb, mut session, server) = sign_in();
    assert!(session.take_token().is_none());
    server.ok("login2", LOGIN);
    session.idle(&gb);
    let token = session.take_token().unwrap();
    assert!(session.take_token().is_none());
    assert_eq!(token.username(), "guest");
    let restored = LoginToken::from_bytes(token.as_bytes().to_vec()).unwrap();
    assert!(restored == token);
    session.sign_out();
    let server = use_token(&gb, &mut session, restored);
    let form = server.ok("login2", &LOGIN.replace("test_token", "rotated"));
    assert_eq!(form, "r=login2&u=guest&t=test_token");
    session.idle(&gb);
    let next = session.take_token().unwrap();
    assert!(next != token);
    assert_eq!(session.phase(), Phase::Loading);
    assert!(server.ok("achievementsets", SET).contains("&t=rotated&"));
    assert!(
        !serde_json::to_string(&session.snapshot())
            .unwrap()
            .contains("rotated")
    );
    session.sign_out();
    assert!(session.take_token().is_none());
}

#[test]
fn invalid_local_records_are_never_used_for_login() {
    for invalid in [
        b"".as_slice(),
        b"a",
        b"\0key",
        b" \0key",
        b"guest\0",
        b"user\0key\0key",
        b"guest\0\xff",
        &[b'u'; 2049],
    ] {
        assert!(LoginToken::from_bytes(invalid.to_vec()).is_none());
    }
    assert!(LoginToken::new("a", &"t".repeat(1025)).is_none());
    assert!(LoginToken::new("bad\0name", "value").is_none());
}

#[test]
fn only_rejected_tokens_expire_and_failed_logins_never_send_a_hash() {
    let (gb, mut session, _) = sign_in();
    for (status, code, expected) in [
        (401, "expired_token", Phase::Expired),
        (200, "invalid_credentials", Phase::Expired),
        (502, "unavailable", Phase::Failed),
        (-2, "offline", Phase::Failed),
    ] {
        let token = LoginToken::new("user", "local").unwrap();
        let server = use_token(&gb, &mut session, token);
        server.reply(
            "login2",
            status,
            &format!(r#"{{"Success":false,"Code":"{code}","Error":"do not display local"}}"#),
        );
        session.idle(&gb);
        assert_eq!(session.phase(), expected);
        assert!(!session.snapshot().message.contains("local"));
        assert!(!session.active());
        assert!(session.take_token().is_none());
        server.quiet();
    }
}

#[test]
fn pending_unlock_retries_while_paused_or_is_cancelled_on_sign_out() {
    for cancel in [true, false] {
        let (mut gb, mut session, server) = start();
        gb.edit().write(0xc000, 7).unwrap();
        session.frame(&gb);
        for code in [503, -2] {
            assert!(
                server
                    .reply("awardachievement", code, "")
                    .contains("&a=502&h=0&")
            );
            session.idle(&gb);
        }
        assert!(session.snapshot().disconnected);
        server.quiet();
        if cancel {
            session.sign_out();
            server.quiet();
            continue;
        }
        session.client.as_ref().unwrap().advance_time(2_000);
        session.idle(&gb);
        assert!(server.ok("awardachievement", AWARD).contains("&a=502&h=0&"));
        session.idle(&gb);
        assert!(!session.snapshot().disconnected);
        assert!(session.take_notice().unwrap().unlock.is_some());
        assert!(
            session
                .take_notice()
                .unwrap()
                .message
                .contains("disconnected")
        );
        assert!(
            session
                .take_notice()
                .unwrap()
                .message
                .contains("reconnected")
        );
        assert!(session.take_notice().is_none());
        server.quiet();
    }
}

fn two_hits() -> (GameBoy, Session, Server) {
    let (mut gb, mut session, server) = start();
    gb.edit().write(0xc002, 9).unwrap();
    session.frame(&gb);
    session.frame(&gb);
    server.quiet();
    (gb, session, server)
}

fn earned_inventor(server: &Server) {
    let response = AWARD.replace("502", "503");
    assert!(
        server
            .ok("awardachievement", &response)
            .contains("&a=503&h=0&")
    );
}

#[test]
fn quick_load_and_undo_restore_the_correct_attempt_but_never_revoke_an_unlock() {
    let (mut gb, mut session, server) = start();
    let dir = tempfile::tempdir().unwrap();
    let store = StateStore::new(dir.path(), &gb).unwrap();
    gb.edit().write(0xc002, 9).unwrap();
    session.frame(&gb);
    assert!(
        !session
            .state_operation(&Request::Save(Slot::Quick), &store, &mut gb)
            .unwrap()
    );
    session.frame(&gb);
    assert!(
        session
            .state_operation(&Request::Load(Slot::Quick), &store, &mut gb)
            .unwrap()
    );
    session.idle(&gb);
    server.quiet();
    assert!(
        session
            .state_operation(&Request::Load(Slot::Recovery), &store, &mut gb)
            .unwrap()
    );
    session.frame(&gb);
    earned_inventor(&server);
    session.idle(&gb);
    assert_eq!(
        session.take_notice().unwrap().message,
        "Unlocked Inventor · 4 pts"
    );
    session
        .state_operation(&Request::Load(Slot::Quick), &store, &mut gb)
        .unwrap();
    for _ in 0..4 {
        session.frame(&gb);
    }
    server.quiet();
    assert!(
        session
            .snapshot()
            .achievements
            .iter()
            .any(|a| a.id == 503 && a.earned)
    );
}

#[test]
fn exported_progress_survives_a_fresh_session_and_waits_for_game_identification() {
    let (mut gb, mut session, _server) = two_hits();
    let dir = tempfile::tempdir().unwrap();
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let file = dir.path().join("export.vstate");
    session
        .state_operation(&Request::Export(file.clone()), &store, &mut gb)
        .unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes[44..]).unwrap();
    let record: Vec<u8> = serde_json::from_value(json["frontend"].clone()).unwrap();
    assert!(!record.is_empty());
    for secret in ["guest", "Lark", "test_token", "a&?=Z"] {
        assert!(!record.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    session.sign_out();
    session
        .state_operation(&Request::Import(file.clone()), &store, &mut gb)
        .unwrap();
    assert!(!session.active());
    assert_eq!(session.phase(), Phase::SignedOut);
    assert!(session.take_token().is_none());
    session.sign_out();
    assert!(session.pending_progress.is_none());
    let (mut gb, mut session, server) = sign_in();
    session
        .state_operation(&Request::Import(file), &store, &mut gb)
        .unwrap();
    server.ok("login2", LOGIN);
    session.idle(&gb);
    server.ok("achievementsets", SET);
    session.idle(&gb);
    server.ok("startsession", START);
    session.frame(&gb);
    earned_inventor(&server);
    assert!(session.pending_progress.is_none());
}

#[test]
fn a_failed_import_cannot_reset_an_attempt() {
    let (mut gb, mut session, server) = two_hits();
    let dir = tempfile::tempdir().unwrap();
    let store = StateStore::new(dir.path(), &gb).unwrap();
    let file = dir.path().join("bad.vstate");
    std::fs::write(&file, b"incomplete").unwrap();
    assert!(
        session
            .state_operation(&Request::Import(file), &store, &mut gb)
            .is_err()
    );
    session.frame(&gb);
    earned_inventor(&server);
}

#[test]
fn plain_incompatible_and_incomplete_progress_start_a_new_attempt() {
    for record in [
        Vec::new(),
        b"VRA\x01\x29\0\0\0RAP\n".to_vec(),
        b"VRA\x01\x2a\0\0\0RAP\nDONE\x10\0\0\0".to_vec(),
    ] {
        let (mut gb, mut session, server) = two_hits();
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::new(dir.path(), &gb).unwrap();
        gb.edit().write(0xc002, 0).unwrap();
        store
            .with_frontend_data(&record)
            .save(&gb, Slot::Number(1))
            .unwrap();
        session
            .state_operation(&Request::Load(Slot::Number(1)), &store, &mut gb)
            .unwrap();
        assert_eq!(session.take_notice().is_some(), !record.is_empty());
        session.frame(&gb);
        gb.edit().write(0xc002, 9).unwrap();
        session.frame(&gb);
        session.frame(&gb);
        server.quiet();
        session.frame(&gb);
        earned_inventor(&server);
    }
}

#[test]
fn android_startup_can_restore_a_slot_before_the_saved_token_is_available() {
    let (mut gb, mut session, _) = two_hits();
    let token = session.take_token().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let store = StateStore::new(dir.path(), &gb).unwrap();
    session
        .state_operation(&Request::Save(Slot::Quick), &store, &mut gb)
        .unwrap();
    session.sign_out();

    let mut startup = Session::default();
    startup
        .state_operation(&Request::Load(Slot::Quick), &store, &mut gb)
        .unwrap();
    assert!(!startup.active());
    // A save made while signed out must not copy the old record.
    startup
        .state_operation(&Request::Save(Slot::Number(2)), &store, &mut gb)
        .unwrap();
    let mut other = gb.prepare_state(&gb.save_state().unwrap()).unwrap();
    assert!(
        store
            .with_frontend_data(&[])
            .load(&mut other, Slot::Number(2))
            .unwrap()
            .is_empty()
    );
    let server = use_token(&gb, &mut startup, token);
    server.ok("login2", LOGIN);
    startup.idle(&gb);
    server.ok("achievementsets", SET);
    startup.idle(&gb);
    server.ok("startsession", START);
    startup.frame(&gb);
    earned_inventor(&server);
}
