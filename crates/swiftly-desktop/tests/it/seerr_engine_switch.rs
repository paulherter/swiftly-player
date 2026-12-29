//! "Anfragen" at a Swiftly Engine: its administrator switches requests on and off for everybody (`seerr_engine`). On, the Engine
//! answers them itself with the account's own token; off, the whole side is hidden and nothing is deleted. A scripted network.
//!
//! Green: `cargo test -p swiftly-desktop --test it seerr_engine_switch`
//! Red, undone with `git checkout -- <file>`; <file> is `crates/swiftly-desktop/src/seerr_engine.rs`:
//! - the switch is not read, all but the `..._keeps_its_seerr` ones fail: `perl -pi -e 's/let on = system\.requests_on\(\);/let on: bool = return false;/' <file>`
//! - off does not hide, `off_hides_a_typed_seerr_and_keeps_it` fails: `perl -pi -e 's/Some\(false\) => None/Some(false) => stored/' <file>`
//! - a silent Engine turns requests on, `a_silent_engine_changes_nothing` fails:
//!   `perl -pi -e 's/Err\(_\) => return false,/Err(_) => { lock(&self.seerr_engine.said).clear(); return false; }/' <file>`
//! - Start keeps the Seerr before, `start_follows_a_change_of_seerr` fails:
//!   `perl -pi -e 's/if stored && moved \{/if false {/' crates/swiftly-desktop/src/suite.rs`
//! - the open profile keeps the Seerr before, `the_open_profile_follows_a_change_of_seerr` fails:
//!   `perl -pi -e 's/^(\s+)s\.follow_seerr\(&core\);/$1let _ = s;/' crates/swiftly-desktop/src/suite.rs`
//! - a first answer that comes late is no news, `a_found_seerr_gives_way_to_a_late_answer` fails:
//!   `perl -pi -e 's/before != Some\(true\)/before == Some(false)/' <file>`
//! - an Engine stored as Jellyfin counts as one, `an_engine_stored_as_jellyfin_is_recognised` fails:
//!   `perl -pi -e 's/== Some\(&true\)/== None/' <file>`
//! - a disconnect does not bring the Engine back, `a_seerr_of_ones_own_next_to_the_engine` fails:
//!   `perl -0pi -e 's/(again from now on\.\n\s+if )LiveSeerr::engine_answers\([^)]*\)/${1}false/' crates/swiftly-desktop/src/seerr_link.rs`
//! - a Seerr whose session is over keeps the Engine out (F-588), both `..._refused_seerr_...` and `requests_switched_on_...` fail:
//!   `perl -pi -e 's/\.filter\(\|s\| lock\(&self\.refused\).*//' <file>`
//! - no answer counts as a refusal, `a_silent_seerr_of_ones_own_stays` fails:
//!   `perl -0pi -e 's/AutoSignIn::SignedIn\(_\) \| swiftly_seerr::AutoSignIn::Unreachable/AutoSignIn::SignedIn(_)/' crates/swiftly-desktop/src/seerr_link.rs`
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::AppTransport;
use swiftly_desktop::seerr_engine::refresh;
use swiftly_desktop::seerr_link::{LiveSeerr, SeerrLink, set_session_refused};
use swiftly_desktop::seerr_start;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::{ErrorKind, HttpResponse, MockTransport};
use swiftly_seerr::{SeerrAccess, SeerrMode, SeerrServerConfig, SignInMethod};
use swiftly_settings::{KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{LinkState, SetupEntry};

const HOME: &str = "https://tv.example.de";
const OWN: &str = "https://seerr.example.de";
const SYSTEM: &str = "/swiftly/v1/system";
const ON: &str = r#"{"product":"swiftly-engine","features":["requests"],"requestsEnabled":true}"#;
const OFF: &str = r#"{"product":"swiftly-engine","features":["sync"],"requestsEnabled":false}"#;

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let test = format!("seerr_engine_switch::{name}");
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args(["--exact", &test, "--nocapture"])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .expect("child");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

/// Signed in to a server of `kind`, with the password at hand that a sign-in at Seerr would take.
fn core(net: MockTransport, kind: ServerKind) -> Arc<Core> {
    let core = Core::open_with(Some(net)).expect("core");
    let mut all = ServerBundles::default();
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "token-1".into(),
            user_id: "u1".into(),
            user_name: "tester".into(),
            server_url: HOME.into(),
            kind,
        }),
    );
    save_bundles(&*core.secrets, &all);
    until(|| !core.seerr_suffix().is_empty());
    core.seerr_password_remember(HOME, "tester", "made-up");
    Arc::new(core)
}

fn until(mut done: impl FnMut() -> bool) {
    let since = Instant::now();
    while !done() {
        assert!(since.elapsed() < Duration::from_secs(10), "never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The app starts, and what it decides first is decided.
fn start(core: &Arc<Core>) {
    seerr_start::start(core);
    until(|| core.seerr_start.is_decided());
}

fn typed(core: &Core) -> SeerrAccess {
    let own = SeerrAccess::new(OWN, "connect.sid=own", &[]);
    core.seerr_set(Some(&own));
    let config = SeerrServerConfig::typed(OWN, &[])
        .expect("address")
        .to_json();
    let key = format!("seerrServer{}", core.seerr_suffix());
    core.settings
        .set(&key, Value::Data(config.into_bytes()))
        .expect("stored");
    own
}

fn asked(core: &Core) -> Vec<String> {
    let mut net = &*core.net;
    while let AppTransport::Watched(inner, _) = net {
        net = inner;
    }
    let AppTransport::Mock(mock) = net else {
        panic!("not the scripted network")
    };
    mock.requests().iter().map(|r| r.url.to_string()).collect()
}

fn the_engine() -> SeerrAccess {
    SeerrAccess::new(HOME, "connect.sid=token-1", &[])
}

/// On: a fresh account needs no Seerr page and no second sign-in, and the Engine's own session is never stored.
#[test]
fn on_the_engine_answers_with_the_accounts_token() {
    if ran_as_child("on_the_engine_answers_with_the_accounts_token") {
        return;
    }
    let core = core(
        MockTransport::new().route(SYSTEM, 200, ON),
        ServerKind::Swiftly,
    );
    start(&core);
    assert_eq!(core.seerr_access(), Some(the_engine()));
    assert_eq!(core.seerr_stored(), None);
    let link = LiveSeerr::new(Arc::clone(&core));
    assert!(link.offered() && link.state().connected);
    assert_eq!(link.state().address, HOME);
    let asked = asked(&core);
    assert!(asked.iter().all(|u| u.ends_with(SYSTEM)), "{asked:?}");
    // No connection a person made, unlike a Seerr of their own.
    assert!(link.state().by_engine);
    let own = typed(&core);
    let state = LiveSeerr::new(Arc::clone(&core)).state();
    assert!(state.connected && !state.by_engine);
    assert_eq!(state.address, own.address);
}

/// "Adresse ändern" at the Engine: leaving the form or a refused sign-in changes nothing, a sign-in that worked takes over, and
/// after "Verbindung trennen" the Engine answers again.
#[test]
fn a_seerr_of_ones_own_next_to_the_engine() {
    if ran_as_child("a_seerr_of_ones_own_next_to_the_engine") {
        return;
    }
    let signed = HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=own; Path=/");
    let core = core(
        MockTransport::new()
            .route(SYSTEM, 200, ON)
            .route("auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#)
            .route("auth/jellyfin", 403, r#"{"message":"Access denied."}"#)
            .route_response("auth/local", signed),
        ServerKind::Swiftly,
    );
    start(&core);
    let link = LiveSeerr::new(Arc::clone(&core));
    let status = || link.status().expect("the page is open");
    let open = || {
        link.open(SeerrMode::Manual);
        until(|| status().opened);
    };
    let config = || {
        core.settings
            .get(&format!("seerrServer{}", core.seerr_suffix()))
    };
    let engine = || {
        assert!(link.state().connected && link.state().by_engine);
        assert_eq!(core.seerr_access(), Some(the_engine()));
        assert_eq!(core.seerr_stored(), None);
        assert_eq!(status().info.state, LinkState::SignedIn);
    };
    open();
    engine();
    assert!(!status().changing);

    // The form, also when it is asked for before the page knows anything; opening the page again takes it back.
    link.open(SeerrMode::Manual);
    link.edit_address();
    until(|| status().opened);
    assert!(status().changing);
    assert_eq!(status().setup.entry, SetupEntry::AskAddress);
    engine();
    open();
    assert!(!status().changing);
    engine();

    // Refused.
    link.edit_address();
    let sign_in = |way| {
        link.sign_in(way, "seerr.example.de", "tester", "other", vec![]);
        until(|| !link.state().busy);
    };
    sign_in(SignInMethod::Jellyfin);
    assert!(status().changing && status().error.is_some());
    assert_eq!(config(), None);
    assert_eq!(
        core.seerr_password(HOME, "tester").as_deref(),
        Some("made-up")
    );
    engine();

    // Taken.
    sign_in(SignInMethod::Local);
    assert!(!status().changing);
    assert!(link.state().connected && !link.state().by_engine);
    assert_eq!(link.state().address, OWN);
    assert_eq!(core.seerr_stored().map(|a| a.address).as_deref(), Some(OWN));
    assert_eq!(core.seerr_access(), core.seerr_stored());
    assert!(config().is_some());

    // Back to the Engine at once.
    link.disconnect();
    assert!(link.state().by_engine);
    until(|| status().opened);
    engine();
}

/// Off, on again: what a person connected by hand is out of sight, asked nothing, and back afterwards as it was. The password
/// stays too.
#[test]
fn off_hides_a_typed_seerr_and_keeps_it() {
    if ran_as_child("off_hides_a_typed_seerr_and_keeps_it") {
        return;
    }
    let net = MockTransport::new()
        .route(SYSTEM, 200, OFF)
        .route(SYSTEM, 200, ON);
    let core = core(net, ServerKind::Swiftly);
    let own = typed(&core);
    start(&core);
    assert_eq!(core.seerr_access(), None);
    let link = LiveSeerr::new(Arc::clone(&core));
    link.look_up();
    std::thread::sleep(Duration::from_millis(200));
    assert!(!link.offered() && !link.state().connected);
    assert_eq!(core.seerr_stored(), Some(own.clone()));
    assert!(core.seerr_password(HOME, "tester").is_some());
    let before = asked(&core);
    assert!(before.iter().all(|u| u.ends_with(SYSTEM)), "{before:?}");

    refresh(&core);
    until(|| core.seerr_access().is_some());
    assert_eq!(core.seerr_access(), Some(own));
    assert!(link.offered());
}

/// The switch "Anfragen" and the Seerr row stand at an Engine only where requests work: not before it answered, not when it says
/// nothing of them, and as soon as it says yes they work without another sign-in. A Seerr of one's own works before the answer.
/// Red: `perl -pi -e 's/self\.core\.requests_in_settings\(\)/self.core.requests_offered()/' crates/swiftly-desktop/src/seerr_link.rs`
#[test]
fn the_settings_offer_requests_only_where_they_work() {
    if ran_as_child("the_settings_offer_requests_only_where_they_work") {
        return;
    }
    let silent = || ErrorKind::Network { code: -1004 };
    let net = MockTransport::new()
        .route_error(SYSTEM, silent())
        .route(
            SYSTEM,
            200,
            r#"{"product":"swiftly-engine","features":["sync"]}"#,
        )
        .route(SYSTEM, 200, ON)
        .route(SYSTEM, 200, OFF);
    let core = core(net, ServerKind::Swiftly);
    let link = LiveSeerr::new(Arc::clone(&core));
    assert!(!link.offered(), "before the first question");
    start(&core);
    let ask = |n: usize| {
        refresh(&core);
        until(|| asked(&core).iter().filter(|u| u.ends_with(SYSTEM)).count() >= n);
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(!link.offered(), "no answer");
    let own = typed(&core);
    assert!(link.offered(), "a Seerr of one's own");
    core.seerr_set(None);
    assert!(!link.offered());
    ask(2);
    assert!(!link.offered(), "an old Engine without the word");
    ask(3);
    assert!(link.offered());
    assert_eq!(core.seerr_access(), Some(the_engine()));
    ask(4);
    assert!(!link.offered());
    assert_ne!(own, the_engine());
}

/// The Engine is not reached at the start and a Seerr of one's own is stored: the row stands. Then the Engine says that requests are
/// off: the row goes, and the Seerr stays stored. At every other server it stands (`keeps_its_seerr`).
/// Red: `perl -pi -e 's/unwrap_or\(stored\.is_some\(\)\)/is_some() || stored.is_some()/' crates/swiftly-desktop/src/seerr_engine.rs`
#[test]
fn a_late_no_takes_the_row_of_ones_own_seerr() {
    if ran_as_child("a_late_no_takes_the_row_of_ones_own_seerr") {
        return;
    }
    let net = MockTransport::new()
        .route_error(SYSTEM, ErrorKind::Network { code: -1004 })
        .route(SYSTEM, 200, OFF);
    let core = core(net, ServerKind::Swiftly);
    let own = typed(&core);
    start(&core);
    let link = LiveSeerr::new(Arc::clone(&core));
    assert!(link.offered(), "nobody answered yet");
    refresh(&core);
    until(|| !link.offered());
    assert_eq!(core.seerr_stored(), Some(own));
}

/// No answer is no verdict: off stays off, on stays on.
#[test]
fn a_silent_engine_changes_nothing() {
    if ran_as_child("a_silent_engine_changes_nothing") {
        return;
    }
    let silent = || ErrorKind::Network { code: -1004 };
    let net = MockTransport::new()
        .route(SYSTEM, 200, OFF)
        .route_error(SYSTEM, silent())
        .route(SYSTEM, 200, ON)
        .route_error(SYSTEM, silent());
    let core = core(net, ServerKind::Swiftly);
    let own = typed(&core);
    start(&core);
    let ask = |n: usize| {
        refresh(&core);
        until(|| asked(&core).iter().filter(|u| u.ends_with(SYSTEM)).count() >= n);
        std::thread::sleep(Duration::from_millis(200));
    };
    ask(2);
    assert_eq!(core.seerr_access(), None);
    ask(3);
    assert_eq!(core.seerr_access(), Some(own.clone()));
    ask(4);
    assert_eq!(core.seerr_access(), Some(own));
}

/// The Seerr an earlier search found next to the Engine gives way to it, without a password going anywhere.
#[test]
fn a_found_seerr_gives_way_without_a_sign_in() {
    if ran_as_child("a_found_seerr_gives_way_without_a_sign_in") {
        return;
    }
    let core = core(
        MockTransport::new().route(SYSTEM, 200, ON),
        ServerKind::Swiftly,
    );
    core.seerr_set(Some(&SeerrAccess::new(OWN, "connect.sid=old", &[])));
    let found = SeerrServerConfig::found(OWN).expect("address").to_json();
    let key = format!("seerrServer{}", core.seerr_suffix());
    core.settings
        .set(&key, Value::Data(found.into_bytes()))
        .expect("stored");
    start(&core);
    assert_eq!(core.seerr_access(), Some(the_engine()));
    let asked = asked(&core);
    assert!(asked.iter().all(|u| u.ends_with(SYSTEM)), "{asked:?}");
}

/// The Engine answers only after the start: the found Seerr gives way then, and until then nothing of it is lost, also without a
/// password at hand.
#[test]
fn a_found_seerr_gives_way_to_a_late_answer() {
    if ran_as_child("a_found_seerr_gives_way_to_a_late_answer") {
        return;
    }
    let net = MockTransport::new()
        .route_error(SYSTEM, ErrorKind::Network { code: -1004 })
        .route(SYSTEM, 200, ON);
    let core = core(net, ServerKind::Swiftly);
    core.seerr_password_forget(HOME, "tester");
    let old = SeerrAccess::new(OWN, "connect.sid=old", &[]);
    core.seerr_set(Some(&old));
    let found = SeerrServerConfig::found(OWN).expect("address").to_json();
    let key = format!("seerrServer{}", core.seerr_suffix());
    core.settings
        .set(&key, Value::Data(found.into_bytes()))
        .expect("stored");
    start(&core);
    assert_eq!(core.seerr_stored(), Some(old), "no answer takes nothing");
    refresh(&core);
    until(|| core.seerr_access() == Some(the_engine()));
}

/// An Engine whose address was given under "Jellyfin": it says what it is, and its switch counts there too.
#[test]
fn an_engine_stored_as_jellyfin_is_recognised() {
    if ran_as_child("an_engine_stored_as_jellyfin_is_recognised") {
        return;
    }
    let net = MockTransport::new()
        .route(SYSTEM, 200, OFF)
        .route(SYSTEM, 200, ON);
    let core = core(net, ServerKind::Jellyfin);
    let own = typed(&core);
    start(&core);
    assert_eq!(core.seerr_access(), Some(own.clone()), "not asked yet");
    refresh(&core);
    until(|| core.seerr_access().is_none());
    assert_eq!(core.seerr_stored(), Some(own.clone()));
    refresh(&core);
    until(|| core.seerr_access().is_some());
    assert_eq!(core.seerr_access(), Some(own));
    core.seerr_set(None);
    assert_eq!(core.seerr_access(), Some(the_engine()));
}

/// The stored connection counts as ever at a server of `kind`, which is asked `times` times what it is. One app per process:
/// the account in front is kept for a second for the whole process.
fn keeps_its_seerr(name: &str, kind: ServerKind, times: usize) {
    if ran_as_child(name) {
        return;
    }
    let core = core(MockTransport::new().route(SYSTEM, 404, ""), kind);
    let own = typed(&core);
    start(&core);
    for _ in 0..3 {
        refresh(&core);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(core.seerr_access(), Some(own), "{kind:?}");
    assert!(LiveSeerr::new(Arc::clone(&core)).offered(), "{kind:?}");
    let asked = asked(&core);
    let n = asked.iter().filter(|u| u.ends_with(SYSTEM)).count();
    assert_eq!(n, times, "{kind:?}: {asked:?}");
}

/// A real Jellyfin is asked once what it is.
#[test]
fn a_jellyfin_keeps_its_seerr() {
    keeps_its_seerr("a_jellyfin_keeps_its_seerr", ServerKind::Jellyfin, 1);
}

/// Plex and Emby are never asked.
#[test]
fn a_plex_server_keeps_its_seerr() {
    keeps_its_seerr("a_plex_server_keeps_its_seerr", ServerKind::Plex, 0);
}

#[test]
fn an_emby_server_keeps_its_seerr() {
    keeps_its_seerr("an_emby_server_keeps_its_seerr", ServerKind::Emby, 0);
}

/// The open app: Start speaks to the person's Seerr, after a disconnect to the Engine, and to the person's again after a
/// sign-in. A refused session hides only the Seerr it belongs to.
#[test]
fn start_follows_a_change_of_seerr() {
    if ran_as_child("start_follows_a_change_of_seerr") {
        return;
    }
    let core = core(
        MockTransport::new().route(SYSTEM, 200, ON),
        ServerKind::Swiftly,
    );
    let own = typed(&core);
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
    let mut now = 0.0;
    let mut speaks_to = |at: Option<&str>| {
        let since = Instant::now();
        while s.start_speaks_to() != at {
            assert!(since.elapsed() < Duration::from_secs(10), "never {at:?}");
            now += 1000.0 / 60.0;
            let _ = s.frame(now);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    speaks_to(Some(OWN));
    core.seerr_set(None);
    speaks_to(Some(HOME));
    core.seerr_set(Some(&own));
    speaks_to(Some(OWN));
    set_session_refused(true);
    speaks_to(None);
    core.seerr_set(None);
    speaks_to(Some(HOME));
}

/// The Engine is asked when the window comes to the front and every minute, but not during a film.
/// Red: `perl -pi -e 's/^        if self\.player\.is_none\(\)$/        if true/' crates/swiftly-desktop/src/suite.rs`
#[test]
fn nothing_is_asked_during_a_film() {
    use swiftly_desktop::player_screen::{NoReports, PlayerScreen, SimEngine};
    if ran_as_child("nothing_is_asked_during_a_film") {
        return;
    }
    let core = core(
        MockTransport::new().route(SYSTEM, 200, ON),
        ServerKind::Swiftly,
    );
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let cx = Cx::deterministic();
    let mut s = Suite::new_live(env, cx.clone(), Arc::clone(&core));
    let times = || asked(&core).iter().filter(|u| u.ends_with(SYSTEM)).count();
    let settled = || {
        let mut before = usize::MAX;
        until(|| {
            std::thread::sleep(Duration::from_millis(300));
            let now = times();
            now > 0 && std::mem::replace(&mut before, now) == now
        });
        times()
    };
    let first = settled();
    s.window_activated();
    until(|| times() > first);
    let before = settled();
    let _ = s.frame(61_000.0);
    until(|| times() > before);
    let before = settled();

    s.show_player(PlayerScreen::live(
        env,
        cx,
        61_000.0,
        crate::start_frames::spec(),
        ("Film".into(), String::new()),
        Arc::new(SimEngine::default()),
        Arc::new(crate::start_frames::Opening::default()),
        Arc::new(NoReports),
        |_| {},
    ));
    s.window_activated();
    let _ = s.frame(130_000.0);
    assert!(
        s.player().is_some(),
        "the film is over, this proves nothing"
    );
    assert_eq!(settled(), before);
}

/// The open profile: "Verbindung trennen" and a sign-in happen on it, and its row "Meine Anfragen" is there without opening it again.
#[test]
fn the_open_profile_follows_a_change_of_seerr() {
    if ran_as_child("the_open_profile_follows_a_change_of_seerr") {
        return;
    }
    let core = core(
        MockTransport::new().route(SYSTEM, 200, ON),
        ServerKind::Swiftly,
    );
    let own = typed(&core);
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
    let mut now = 0.0;
    let since = Instant::now();
    while s.start_speaks_to() != Some(OWN) {
        assert!(since.elapsed() < Duration::from_secs(10), "never started");
        now += 1000.0 / 60.0;
        let _ = s.frame(now);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(s.open_settings(now));
    let mut speaks_to = |at: Option<&str>| {
        let since = Instant::now();
        while s.profile_speaks_to() != at {
            assert!(since.elapsed() < Duration::from_secs(10), "never {at:?}");
            now += 1000.0 / 60.0;
            let _ = s.frame(now);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    speaks_to(Some(OWN));
    core.seerr_set(None);
    speaks_to(Some(HOME));
    core.seerr_set(Some(&own));
    speaks_to(Some(OWN));
    set_session_refused(true);
    speaks_to(None);
    core.seerr_set(None);
    speaks_to(Some(HOME));
}

/// "Vom Server löschen" follows the connection: there at the person's own Seerr, not at the Engine, and there again.
#[test]
fn the_delete_entry_follows_a_change_of_seerr() {
    if ran_as_child("the_delete_entry_follows_a_change_of_seerr") {
        return;
    }
    // Under a path of its own, so that the scripted network tells the two apart.
    const WISH: &str = "https://seerr.example.de/wish";
    let core = core(
        MockTransport::new()
            .route("/wish/swiftly/v1/system", 404, "")
            .route(SYSTEM, 200, ON)
            .route(
                "/api/v1/auth/me",
                200,
                r#"{"id":2,"displayName":"tester","permissions":2}"#,
            ),
        ServerKind::Swiftly,
    );
    let own = SeerrAccess::new(WISH, "connect.sid=own", &[]);
    core.seerr_set(Some(&own));
    let config = SeerrServerConfig::typed(WISH, &[])
        .expect("address")
        .to_json();
    let key = format!("seerrServer{}", core.seerr_suffix());
    core.settings
        .set(&key, Value::Data(config.into_bytes()))
        .expect("stored");
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
    let mut now = 0.0;
    let mut shows = |at: &str, delete: bool| {
        let since = Instant::now();
        // The report entry says that the rights at this address are in.
        while s.report_speaks_to() != Some(at)
            || !swiftly_desktop::desk::report_offered()
            || swiftly_desktop::desk::delete_offered() != delete
        {
            assert!(since.elapsed() < Duration::from_secs(10), "never {at}");
            now += 1000.0 / 60.0;
            let _ = s.frame(now);
            std::thread::sleep(Duration::from_millis(2));
        }
        // And it stays so once every answer is in.
        for _ in 0..200 {
            now += 1000.0 / 60.0;
            let _ = s.frame(now);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(swiftly_desktop::desk::delete_offered(), delete, "{at}");
    };
    shows(WISH, true);
    core.seerr_set(None);
    shows(HOME, false);
    core.seerr_set(Some(&own));
    shows(WISH, true);
}

/// The app starts in a Plex profile whose Seerr address was typed as the Engine of another account: the stored accounts say so
/// before anybody is asked.
#[test]
fn a_plex_profile_at_the_address_of_a_stored_engine_has_no_delete_entry() {
    if ran_as_child("a_plex_profile_at_the_address_of_a_stored_engine_has_no_delete_entry") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route_error(SYSTEM, ErrorKind::Network { code: -1004 })
            .route(
                "/api/v1/auth/me",
                200,
                r#"{"id":2,"displayName":"tester","permissions":2}"#,
            ),
        ServerKind::Swiftly,
    );
    let mut all = swiftly_accounts::load_bundles(&*core.secrets);
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "token-2".into(),
            user_id: "u2".into(),
            user_name: "tester".into(),
            server_url: "https://plex.example.de".into(),
            kind: ServerKind::Plex,
        }),
    );
    save_bundles(&*core.secrets, &all);
    until(|| core.seerr_suffix().contains("plex"));
    core.seerr_set(Some(&SeerrAccess::new(HOME, "connect.sid=typed", &[])));
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
    let since = Instant::now();
    let (mut now, mut after) = (0.0, 0);
    // The report entry says that the rights are in; the delete is never there, before and after.
    while after < 200 {
        assert!(since.elapsed() < Duration::from_secs(20), "never came");
        now += 1000.0 / 60.0;
        let _ = s.frame(now);
        assert!(!swiftly_desktop::desk::delete_offered());
        if s.report_speaks_to() == Some(HOME) && swiftly_desktop::desk::report_offered() {
            after += 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Under a path of its own, so that the scripted network tells it from the Engine.
const BESIDE: &str = "https://seerr.example.de/wish";
const BESIDE_ME: &str = "/wish/api/v1/auth/me";

/// The app at a start, next to a Seerr whose address a person typed. A second call is the next start: the same settings folder,
/// nothing in memory.
fn beside(net: MockTransport, kind: ServerKind) -> (Arc<Core>, SeerrAccess) {
    let core = core(net.route("/wish/api/v1/auth/jellyfin", 403, "{}"), kind);
    let own = SeerrAccess::new(BESIDE, "connect.sid=own", &[]);
    if core.seerr_stored().is_none() {
        core.seerr_set(Some(&own));
        let config = SeerrServerConfig::typed(BESIDE, &[]).expect("address");
        let key = format!("seerrServer{}", core.seerr_suffix());
        core.settings
            .set(&key, Value::Data(config.to_json().into_bytes()))
            .expect("stored");
    }
    (core, own)
}

/// Each session went to its own server only.
fn sessions_stay_home(core: &Core) {
    let mut net = &*core.net;
    while let AppTransport::Watched(inner, _) = net {
        net = inner;
    }
    let AppTransport::Mock(mock) = net else {
        panic!("not the scripted network")
    };
    for r in mock.requests() {
        let (at, all) = (r.url.to_string(), format!("{:?}", r.headers));
        assert!(!all.contains("token-1") || at.starts_with(HOME), "{at}");
        assert!(!all.contains("sid=own") || at.starts_with(BESIDE), "{at}");
    }
}

fn asked_beside(core: &Core) -> usize {
    asked(core)
        .iter()
        .filter(|u| u.ends_with(BESIDE_ME))
        .count()
}

/// F-588: the session of a typed Seerr is over. The Engine answers, at this start and at the next, and what was stored stays.
fn a_refused_seerr(name: &str, kind: ServerKind) {
    if ran_as_child(name) {
        return;
    }
    for start_no in 1..=2 {
        let net = MockTransport::new()
            .route(BESIDE_ME, 401, "{}")
            .route(SYSTEM, 200, ON);
        let (core, own) = beside(net, kind);
        start(&core);
        if kind == ServerKind::Jellyfin {
            refresh(&core);
        }
        until(|| core.seerr_access() == Some(the_engine()));
        assert_eq!(core.seerr_stored(), Some(own), "start {start_no}");
        let link = LiveSeerr::new(Arc::clone(&core));
        assert!(link.offered() && link.state().connected && link.state().by_engine);
        sessions_stay_home(&core);
        // Signed in there again: the person's own counts.
        if start_no == 2 {
            let new = SeerrAccess::new(BESIDE, "connect.sid=new", &[]);
            core.seerr_set(Some(&new));
            assert_eq!(core.seerr_access(), Some(new));
        }
    }
}

#[test]
fn a_refused_seerr_gives_way_to_the_engine() {
    a_refused_seerr(
        "a_refused_seerr_gives_way_to_the_engine",
        ServerKind::Swiftly,
    );
}

#[test]
fn a_refused_seerr_gives_way_to_an_engine_stored_as_jellyfin() {
    a_refused_seerr(
        "a_refused_seerr_gives_way_to_an_engine_stored_as_jellyfin",
        ServerKind::Jellyfin,
    );
}

/// The switch was off at the start and goes on while the app is open: the refused Seerr does not keep the Engine out then either.
#[test]
fn requests_switched_on_later_reach_the_engine() {
    if ran_as_child("requests_switched_on_later_reach_the_engine") {
        return;
    }
    let net = MockTransport::new()
        .route(BESIDE_ME, 401, "{}")
        .route(SYSTEM, 200, OFF)
        .route(SYSTEM, 200, ON);
    let (core, own) = beside(net, ServerKind::Swiftly);
    start(&core);
    assert_eq!(core.seerr_access(), None, "switched off");
    assert_eq!(asked_beside(&core), 0, "nothing is asked while it is off");
    refresh(&core);
    until(|| core.seerr_access() == Some(the_engine()));
    assert_eq!(core.seerr_stored(), Some(own));
    sessions_stay_home(&core);
}

/// A good session of one's own keeps the upper hand and is asked about once.
#[test]
fn a_good_seerr_of_ones_own_stays() {
    if ran_as_child("a_good_seerr_of_ones_own_stays") {
        return;
    }
    let net = MockTransport::new()
        .route(BESIDE_ME, 200, r#"{"id":1,"displayName":"Tester"}"#)
        .route(SYSTEM, 200, ON);
    let (core, own) = beside(net, ServerKind::Swiftly);
    start(&core);
    until(|| asked_beside(&core) == 1);
    for _ in 0..3 {
        refresh(&core);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(core.seerr_access(), Some(own));
    assert_eq!(asked_beside(&core), 1);
    sessions_stay_home(&core);
}

/// Not reached is not refused: nothing changes, and it is asked again.
#[test]
fn a_silent_seerr_of_ones_own_stays() {
    if ran_as_child("a_silent_seerr_of_ones_own_stays") {
        return;
    }
    let net = MockTransport::new()
        .route_error(BESIDE_ME, ErrorKind::Network { code: -1004 })
        .route(SYSTEM, 200, ON);
    let (core, own) = beside(net, ServerKind::Swiftly);
    start(&core);
    until(|| asked_beside(&core) >= 1);
    for _ in 0..3 {
        refresh(&core);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(asked_beside(&core) >= 2);
    assert_eq!(core.seerr_access(), Some(own.clone()));
    assert_eq!(core.seerr_stored(), Some(own));
    sessions_stay_home(&core);
}
