//! The start with a Seerr session an earlier search left on http, next to a media server on https (`seerr_start::start`): when
//! Seerr is on https the session moves, else the account signs in there, else the session is given up; over http it is not used
//! again. Without Seerr on https it stays as it is. A scripted network, no server.
//!
//! Green: `cargo test -p swiftly-desktop --test it seerr_start_move`
//! Red: the same command after one of these, undone with `git checkout -- <file>`; <file> is
//! `crates/swiftly-desktop/src/seerr_start.rs`:
//! - no move, the `it_moves...` and `a_refused...` tests fail:
//!   `perl -pi -e 's/let \(account, old\) = core\.seerr_now\(\);/return None;\n        $&/' <file>`
//! - the move told to the settings sync, `it_moves_when...` fails:
//!   `perl -pi -e 's/core\.seerr_moved\(&moved\.access\)/core.seerr_set(Some(&moved.access))/' <file>`
//! - no gate, `the_first_requests_wait_for_the_move` fails:
//!   `perl -pi -e 's/self\.start\.wait\(\)\.await;//' <file>`
//! - the old session goes on over http, `a_screen_built_before_the_move_follows_it` and `it_tries_again...` fail:
//!   `perl -pi -e 's/self\.start\.moved\.follow.*//' <file>`
//! - a refused session stays, `a_refused_sign_in_gives_the_session_up` fails: `perl -pi -e 's/core\.seerr_drop\(\);//' <file>`
//! - no plex.tv token, `a_plex_account_moves_with_its_token` fails:
//!   `perl -pi -e 's/= self\.plex_token\.clone\(\)/= None::<String>/' <file>`
//! - the `..._meanwhile` tests fail with the answers taken unasked, as before:
//!   `git show 0581963c9:crates/swiftly-desktop/src/seerr_link.rs > crates/swiftly-desktop/src/seerr_link.rs`
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::{AppTransport, HostHttp};
use swiftly_desktop::seerr_desk::Desk;
use swiftly_desktop::seerr_link::{LiveSeerr, SeerrLink, session_word};
use swiftly_desktop::seerr_start;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, Method, MockTransport};
use swiftly_seerr::{SeerrAccess, SeerrMode, SeerrServerConfig, SeerrSessionState, SignInMethod};
use swiftly_settings::{KeyValueStore, Value};

const MEDIA: &str = "https://media.example.de";
const OLD: &str = "http://media.example.de:5055";
const NEW: &str = "https://media.example.de:5055";
const SEARCH: &str = "https://media.example.de:5055/api/v1/status";

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let test = format!("seerr_start_move::{name}");
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args(["--exact", &test, "--nocapture"])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .expect("child");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        // A name that matches nothing would end well too.
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

fn old_session() -> SeerrAccess {
    SeerrAccess::new(OLD, "connect.sid=alt", &[])
}

fn config_key(core: &Core) -> String {
    format!("seerrServer{}", core.seerr_suffix())
}

fn stored_address(core: &Core) -> Option<SeerrServerConfig> {
    match core.settings.get(&config_key(core)) {
        Some(Value::Data(d)) => SeerrServerConfig::from_json(&d),
        _ => None,
    }
}

/// The state after an update: signed in to the media server on https, the old session and its found address stored.
fn core(net: MockTransport) -> Arc<Core> {
    prepared(Core::open_with(Some(net)).expect("core"))
}

fn prepared(core: Core) -> Arc<Core> {
    let session = Session {
        access_token: "t".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: MEDIA.into(),
        kind: ServerKind::Jellyfin,
    };
    with_seerr(core, Account::new(session))
}

fn with_seerr(core: Core, account: Account) -> Arc<Core> {
    let mut all = ServerBundles::default();
    add_account(&mut all, account);
    save_bundles(&*core.secrets, &all);
    // The suffix is kept for a second; the account above has to be in it.
    let since = Instant::now();
    while core.seerr_suffix().is_empty() && since.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!core.seerr_suffix().is_empty());
    core.seerr_password_remember(MEDIA, "tester", "made-up");
    store_old(&core);
    Arc::new(core)
}

/// The old session and its found address, as an earlier version left them.
fn store_old(core: &Core) {
    core.seerr_set(Some(&old_session()));
    let found = SeerrServerConfig::found(OLD).expect("address").to_json();
    core.settings
        .set(&config_key(core), Value::Data(found.into_bytes()))
        .expect("stored");
}

/// Starts the way the app does, then looks the session up like the settings do and waits for the verdict.
fn start(core: &Arc<Core>) -> LiveSeerr {
    seerr_start::start(core);
    let link = LiveSeerr::new(Arc::clone(core));
    let since = Instant::now();
    while link.state().session.is_empty() {
        assert!(since.elapsed() < Duration::from_secs(10), "no verdict");
        std::thread::sleep(Duration::from_millis(20));
    }
    link
}

/// The change time of the session is below zero: the settings sync does not hand it to the other devices.
fn assert_not_synced(core: &Core) {
    let time = core
        .settings
        .get(&format!("seerrSyncTime{}", core.seerr_suffix()));
    assert!(
        matches!(time, Some(Value::Double(t)) if t < 0.0),
        "{time:?}"
    );
}

/// The Seerr requests: method and address.
fn asked(core: &Core) -> Vec<(Method, String)> {
    let all = requests(core);
    all.iter()
        .map(|r| (r.method, r.url.to_string()))
        .filter(|(_, url)| url.contains("/api/v1/"))
        .collect()
}

/// Everything the scripted network was asked.
fn requests(core: &Core) -> Vec<swiftly_net::Recorded> {
    let mut net = &*core.net;
    while let AppTransport::Watched(inner, _) = net {
        net = inner;
    }
    let AppTransport::Mock(mock) = net else {
        panic!("not the scripted network")
    };
    mock.requests()
}

fn of(asked: &[(Method, String)], path: &str) -> Vec<String> {
    let urls = asked.iter().map(|(_, url)| url);
    urls.filter(|u| u.ends_with(path)).cloned().collect()
}

const ME: &str = r#"{"id":1,"displayName":"Tester"}"#;

/// Seerr on https that does not know the old session, only the one it gives out itself.
fn seerr(sign_in: HttpResponse) -> MockTransport {
    MockTransport::new()
        .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
        .route_response("/api/v1/auth/jellyfin", sign_in)
        .route("/api/v1/auth/me", 401, "{}")
        .route("/api/v1/auth/me", 200, ME)
}

/// Seerr on https that refuses the old session and the account.
fn refusing() -> MockTransport {
    MockTransport::new()
        .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
        .route("/api/v1/auth/jellyfin", 401, "{}")
        .route("/api/v1/auth/me", 401, "{}")
}

fn assert_nothing_over_http(core: &Core) {
    let asked = asked(core);
    assert!(
        asked.iter().all(|(_, u)| u.starts_with("https://")),
        "{asked:?}"
    );
}

/// The old session goes on as before: still stored, still the one that is asked, the found address untouched.
fn assert_unchanged(core: &Core, link: &LiveSeerr) {
    assert_eq!(core.seerr_stored(), Some(old_session()));
    assert_eq!(stored_address(core), SeerrServerConfig::found(OLD));
    let state = link.state();
    assert!(state.connected);
    assert_eq!(state.address, OLD);
    assert_eq!(state.session, session_word(SeerrSessionState::Valid));
    assert_eq!(
        of(&asked(core), "/auth/me"),
        vec![format!("{OLD}/api/v1/auth/me")]
    );
}

#[test]
fn it_moves_when_seerr_is_on_https_and_takes_the_account() {
    if ran_as_child("it_moves_when_seerr_is_on_https_and_takes_the_account") {
        return;
    }
    let core = core(seerr(
        HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
    ));
    let link = start(&core);
    let now = core.seerr_stored().expect("session");
    assert_eq!(now.address, NEW);
    assert_eq!(now.cookie, "connect.sid=s%3Aneu");
    assert_eq!(stored_address(&core), SeerrServerConfig::found(NEW));
    assert_eq!(link.state().address, NEW);
    assert_not_synced(&core);
    let asked = asked(&core);
    assert!(
        asked.iter().all(|(_, u)| u.starts_with("https://")),
        "{asked:?}"
    );
}

/// The same server takes its own session on https as well: nobody notices, no password is needed.
#[test]
fn it_moves_with_the_old_session_alone() {
    if ran_as_child("it_moves_with_the_old_session_alone") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route("/api/v1/auth/me", 200, ME),
    );
    core.seerr_password_forget(MEDIA, "tester");
    let link = start(&core);
    let same = SeerrAccess::new(NEW, &old_session().cookie, &[]);
    assert_eq!(core.seerr_stored(), Some(same));
    assert_eq!(stored_address(&core), SeerrServerConfig::found(NEW));
    assert!(link.state().connected);
    assert_eq!(sign_ins(&core), 0);
    assert_nothing_over_http(&core);
}

#[test]
fn it_stays_when_seerr_is_only_on_http() {
    if ran_as_child("it_stays_when_seerr_is_only_on_http") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route_error("/api/v1/status", ErrorKind::Network { code: -1004 })
            .route("/api/v1/auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#),
    );
    let link = start(&core);
    let asked = asked(&core);
    let searched = of(&asked, "/status");
    assert!(!searched.is_empty(), "Seerr was looked for on https");
    assert!(
        searched.iter().all(|u| u.starts_with("https://")),
        "{searched:?}"
    );
    assert!(asked.iter().all(|(m, _)| *m != Method::Post), "{asked:?}");
    assert_unchanged(&core, &link);
}

/// The session is not used over http any more, and nobody signed out: the password stays, the settings sync hears nothing.
#[test]
fn a_refused_sign_in_gives_the_session_up() {
    if ran_as_child("a_refused_sign_in_gives_the_session_up") {
        return;
    }
    let core = core(refusing());
    // Built before, as the Start page does it.
    let desk = Desk::stored(&core).expect("desk");
    seerr_start::start(&core);
    decided(&core);
    assert_eq!(
        of(&asked(&core), "/auth/jellyfin"),
        vec![format!("{NEW}/api/v1/auth/jellyfin")]
    );
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(
        core.seerr_password(MEDIA, "tester").as_deref(),
        Some("made-up")
    );
    let time = core
        .settings
        .get(&format!("seerrSyncTime{}", core.seerr_suffix()));
    assert!(
        matches!(time, Some(Value::Double(t)) if t < 0.0),
        "{time:?}"
    );
    let link = LiveSeerr::new(Arc::clone(&core));
    assert!(!link.state().connected, "the page asks");
    assert!(ask(&desk)(Duration::from_secs(10)), "never went on");
    assert_nothing_over_http(&core);
}

/// Waits until the start has decided (`Desk` requests would go out now).
fn decided(core: &Core) {
    futures_executor::block_on(core.seerr_start.wait());
}

fn sign_ins(core: &Core) -> usize {
    of(&asked(core), "/auth/jellyfin").len()
}

#[test]
fn a_refused_sign_in_is_not_repeated_at_the_next_start() {
    if ran_as_child("a_refused_sign_in_is_not_repeated_at_the_next_start") {
        return;
    }
    let core = core(refusing());
    // Every start has the old session again: the account is known to be refused all the same.
    let start_again = |sign_ins_then: usize| {
        store_old(&core);
        seerr_start::start(&core);
        decided(&core);
        assert_eq!(sign_ins(&core), sign_ins_then);
        assert_eq!(core.seerr_stored(), None);
    };
    start_again(1);
    start_again(1);
    // The password saved again: once more.
    core.seerr_password_remember(MEDIA, "tester", "made-up-2");
    start_again(2);
    start_again(2);
    // The Seerr page opened: the next start tries again (the page's own sign-in is one more).
    let link = LiveSeerr::new(Arc::clone(&core));
    store_old(&core);
    link.open(SeerrMode::Auto);
    let since = Instant::now();
    while !link.status().is_some_and(|s| s.opened) {
        assert!(since.elapsed() < Duration::from_secs(10), "never opened");
        std::thread::sleep(Duration::from_millis(20));
    }
    let before = sign_ins(&core);
    start_again(before + 1);
}

#[test]
fn it_tries_again_when_there_was_no_answer() {
    if ran_as_child("it_tries_again_when_there_was_no_answer") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_error("/api/v1/auth/jellyfin", ErrorKind::Network { code: -1001 }),
    );
    for n in 1..=2 {
        seerr_start::start(&core);
        decided(&core);
        assert_eq!(sign_ins(&core), n);
        assert_eq!(core.seerr_stored(), Some(old_session()));
    }
    // Until then the session is asked about on https only.
    let desk = Desk::stored(&core).expect("desk");
    assert!(ask(&desk)(Duration::from_secs(10)), "never went on");
    assert_nothing_over_http(&core);
}

/// Seerr on http and https; https answers the search only when it is let go.
#[derive(Default)]
struct Slow {
    open: Mutex<bool>,
    turned: Condvar,
    seen: Mutex<Vec<String>>,
    /// Seerr on http says the old session has ended.
    ended: std::sync::atomic::AtomicBool,
}

impl Slow {
    /// Waits until the search on https has been asked `n` times.
    fn searched(&self, n: usize) {
        let since = Instant::now();
        loop {
            let seen = self.seen.lock().unwrap().clone();
            if seen.iter().filter(|u| *u == SEARCH).count() >= n {
                return;
            }
            assert!(since.elapsed() < Duration::from_secs(10), "{seen:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn let_go(&self) {
        *self.open.lock().unwrap() = true;
        self.turned.notify_all();
    }
    /// The Seerr requests over http.
    fn over_http(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        let old = seen.iter().filter(|u| u.starts_with(OLD));
        old.cloned().collect()
    }
}

impl HostHttp for Slow {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let url = request.url.to_string();
        self.seen.lock().unwrap().push(url.clone());
        if url.ends_with("/api/v1/status") && url.starts_with("https://") {
            let open = self.open.lock().unwrap();
            drop(self.turned.wait_while(open, |open| !*open).unwrap());
            return Ok(HttpResponse::new(200, r#"{"version":"2.0.0"}"#));
        }
        if url == format!("{OLD}/api/v1/auth/me")
            && self.ended.load(std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(HttpResponse::new(401, "{}"));
        }
        if url.ends_with("/auth/jellyfin") {
            return Ok(HttpResponse::new(200, "{}")
                .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"));
        }
        Ok(HttpResponse::new(200, r#"{"id":1,"displayName":"Tester"}"#))
    }
}

/// A core over [`Slow`], and the runtime its calls run on.
fn slow_core() -> (Arc<Core>, Arc<Slow>, tokio::runtime::Runtime) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let net = Arc::new(Slow::default());
    let mut core = Core::open_with(Some(MockTransport::new())).expect("core");
    let host: Arc<dyn HostHttp> = Arc::<Slow>::clone(&net);
    core.net = Arc::new(AppTransport::Host(host, rt.handle().clone()));
    (prepared(core), net, rt)
}

/// One request of the Seerr screens; `true` once it came back.
fn ask(desk: &Desk) -> impl Fn(Duration) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let hub = Arc::clone(desk.hub());
    desk.run(async move {
        hub.ensure().await;
        let _ = tx.send(());
    });
    move |limit| rx.recv_timeout(limit).is_ok()
}

#[test]
fn the_first_requests_wait_for_the_move() {
    if ran_as_child("the_first_requests_wait_for_the_move") {
        return;
    }
    let (core, net, _rt) = slow_core();
    seerr_start::start(&core);
    // Built with the old session, as the Start page does it.
    let desk = Desk::stored(&core).expect("desk");
    let came_back = ask(&desk);
    // Let go before the assertions, so a red run ends too.
    // Longer than the three seconds after which they once went out over http.
    let waited = !came_back(Duration::from_millis(3500));
    let early = net.over_http();
    net.let_go();
    assert!(waited, "it did not wait");
    assert_eq!(early, Vec::<String>::new());
    assert!(came_back(Duration::from_secs(10)), "never went on");
    assert_eq!(core.seerr_stored().expect("session").address, NEW);
    assert_eq!(net.over_http(), Vec::<String>::new());
}

/// The screens that are already there use the new address from then on.
#[test]
fn a_screen_built_before_the_move_follows_it() {
    if ran_as_child("a_screen_built_before_the_move_follows_it") {
        return;
    }
    let (core, net, _rt) = slow_core();
    let desk = Desk::stored(&core).expect("desk");
    seerr_start::start(&core);
    net.let_go();
    decided(&core);
    assert_ne!(core.seerr_stored(), Some(old_session()), "moved");
    let title = desk.title("movie", 77);
    let (tx, rx) = std::sync::mpsc::channel();
    desk.run(async move {
        let _ = title.load().await;
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(10)).expect("answer");
    assert_eq!(net.over_http(), Vec::<String>::new());
    let seen = net.seen.lock().unwrap().clone();
    let asked = |u: &String| u.starts_with(NEW) && u.contains("/movie/77");
    assert!(seen.iter().any(asked), "{seen:?}");
}

#[test]
fn a_plex_account_moves_with_its_token() {
    if ran_as_child("a_plex_account_moves_with_its_token") {
        return;
    }
    let net = MockTransport::new()
        .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
        .route_response(
            "/api/v1/auth/plex",
            HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
        )
        // The old session is not known there.
        .route("/api/v1/auth/me", 401, "{}")
        .route("/api/v1/auth/me", 200, ME);
    let core = Core::open_with(Some(net)).expect("core");
    let mut account = Account::new(Session {
        access_token: "t".into(),
        user_id: "p1".into(),
        user_name: "tester".into(),
        server_url: MEDIA.into(),
        kind: ServerKind::Plex,
    });
    account.plex = Some(swiftly_plex::PlexSessionDetails::new(
        "M1",
        "Home",
        "made-up-token",
    ));
    let core = with_seerr(core, account);
    seerr_start::start(&core);
    decided(&core);
    assert_eq!(core.seerr_stored().expect("session").address, NEW);
    let asked = asked(&core);
    assert_eq!(
        of(&asked, "/auth/plex"),
        vec![format!("{NEW}/api/v1/auth/plex")]
    );
    assert!(
        asked.iter().all(|(_, u)| u.starts_with("https://")),
        "{asked:?}"
    );
}

/// A second account, on a media server on http, with a password of its own; it is the active one now.
fn switch_to_other(core: &Core) {
    let mut all = swiftly_accounts::load_bundles(&*core.secrets);
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "t2".into(),
            user_id: "u2".into(),
            user_name: "other".into(),
            server_url: OTHER.into(),
            kind: ServerKind::Jellyfin,
        }),
    );
    save_bundles(&*core.secrets, &all);
    core.seerr_password_remember(OTHER, "other", "made-up-other");
    let key = core.accounts_list().into_iter().find(|e| e.name == "other");
    assert!(core.switch_account(&key.expect("entry").key));
}

const OTHER: &str = "http://other.example.de";

fn by_hand() -> SeerrAccess {
    SeerrAccess::new("https://typed.example.de", "connect.sid=hand", &[])
}

/// The check of the settings page while its own search on https is under way, over a Seerr that says the old session ended.
fn checking() -> (Arc<Core>, Arc<Slow>, LiveSeerr, tokio::runtime::Runtime) {
    let (core, net, rt) = slow_core();
    net.ended.store(true, std::sync::atomic::Ordering::SeqCst);
    let link = LiveSeerr::new(Arc::clone(&core));
    net.searched(1);
    (core, net, link, rt)
}

/// Lets Seerr answer and gives everything time to run to its end.
fn answered(net: &Slow) {
    net.let_go();
    std::thread::sleep(Duration::from_millis(700));
}

#[test]
fn another_account_active_meanwhile() {
    if ran_as_child("another_account_active_meanwhile") {
        return;
    }
    let (core, net, _link, _rt) = checking();
    switch_to_other(&core);
    answered(&net);
    assert_eq!(
        net.over_http(),
        Vec::<String>::new(),
        "the other account's password does not meet this session"
    );
    let password = core.seerr_password(OTHER, "other");
    assert_eq!(password.as_deref(), Some("made-up-other"));
    // The first account is as it was left.
    let first = core
        .accounts_list()
        .into_iter()
        .find(|e| e.name == "tester");
    assert!(core.switch_account(&first.expect("entry").key));
    std::thread::sleep(Duration::from_millis(1100)); // the suffix is kept for a second
    assert_eq!(core.seerr_stored(), Some(old_session()));
}

#[test]
fn signed_in_by_hand_meanwhile() {
    if ran_as_child("signed_in_by_hand_meanwhile") {
        return;
    }
    let (core, net, link, _rt) = checking();
    core.seerr_set(Some(&by_hand()));
    answered(&net);
    assert_eq!(core.seerr_stored(), Some(by_hand()));
    let state = link.state();
    assert!(state.connected, "the new session shows");
    assert_eq!(state.address, by_hand().address);
    assert_eq!(state.session, session_word(SeerrSessionState::Valid));
    assert_eq!(net.over_http(), Vec::<String>::new());
}

#[test]
fn disconnected_meanwhile() {
    if ran_as_child("disconnected_meanwhile") {
        return;
    }
    let (core, net, link, _rt) = checking();
    link.disconnect();
    answered(&net);
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(
        link.state(),
        swiftly_desktop::seerr_link::SeerrConn::default()
    );
    assert_eq!(core.seerr_password(MEDIA, "tester"), None);
    assert_eq!(net.over_http(), Vec::<String>::new());
}

/// Seerr came to https after the start: the opened page moves the session as the start does. The other devices are not told,
/// and a screen built before does not go on over http.
/// Red: pass `None` for `left.as_ref()` in `LiveSeerr::open` (`seerr_link.rs`).
#[test]
fn a_page_that_moves_the_session_does_it_like_the_start() {
    if ran_as_child("a_page_that_moves_the_session_does_it_like_the_start") {
        return;
    }
    let (core, net, _rt) = slow_core();
    let desk = Desk::stored(&core).expect("desk");
    // Built without a session, so only the page asks.
    core.seerr_set(None);
    let page = LiveSeerr::new(Arc::clone(&core));
    core.seerr_set(Some(&old_session()));
    page.open(SeerrMode::Auto);
    net.let_go();
    page_shows(&page, |s| s.opened);
    assert_eq!(core.seerr_stored().expect("session").address, NEW);
    assert_not_synced(&core);
    let title = desk.title("movie", 77);
    let (tx, rx) = std::sync::mpsc::channel();
    desk.run(async move {
        let _ = title.load().await;
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(10)).expect("answer");
    assert_eq!(net.over_http(), Vec::<String>::new());
}

/// Seerr behind a gateway that wants the person's own header: an ended session is renewed with it, and the stored password
/// is not deleted because the gateway refused.
/// Red: `&[]` for `&access.headers` in `LiveSeerr::check_once` (`seerr_link.rs`).
#[test]
fn an_ended_session_is_renewed_with_the_own_headers() {
    if ran_as_child("an_ended_session_is_renewed_with_the_own_headers") {
        return;
    }
    let core = core(seerr(
        HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
    ));
    let own = [swiftly_jellyfin::OwnHeader::new("X-Gate", "made-up")];
    let typed = SeerrServerConfig::typed("https://typed.example.de", &own).expect("address");
    core.settings
        .set(
            &config_key(&core),
            Value::Data(typed.to_json().into_bytes()),
        )
        .expect("stored");
    core.seerr_set(Some(&SeerrAccess::new(
        "https://typed.example.de",
        "connect.sid=alt",
        &own,
    )));
    let link = start(&core);
    assert!(link.state().connected, "{:?}", link.state());
    let now = core.seerr_stored().expect("session");
    assert_eq!(now.cookie, "connect.sid=s%3Aneu");
    assert_eq!(now.headers.len(), 1);
    let sent = requests(&core);
    let sign_in = sent
        .iter()
        .find(|r| r.url.path().ends_with("/auth/jellyfin"))
        .expect("sign-in");
    assert_eq!(sign_in.header("X-Gate"), Some("made-up"));
}

/// The page opens on the old session and searches; `change` happens before Seerr answers.
fn page_with(change: impl FnOnce(&Core)) -> (Arc<Core>, tokio::runtime::Runtime) {
    let (core, net, rt) = slow_core();
    // Built without a session, so only the page asks.
    core.seerr_set(None);
    let page = LiveSeerr::new(Arc::clone(&core));
    core.seerr_set(Some(&old_session()));
    page.open(SeerrMode::Auto);
    net.searched(1);
    change(&core);
    net.let_go();
    let since = Instant::now();
    while !page.status().is_some_and(|s| s.opened) {
        assert!(since.elapsed() < Duration::from_secs(10), "never opened");
        std::thread::sleep(Duration::from_millis(20));
    }
    (core, rt)
}

#[test]
fn the_page_keeps_a_session_stored_meanwhile() {
    if ran_as_child("the_page_keeps_a_session_stored_meanwhile") {
        return;
    }
    let (core, _rt) = page_with(|core| core.seerr_set(Some(&by_hand())));
    assert_eq!(core.seerr_stored(), Some(by_hand()));
}

#[test]
fn the_page_changes_nothing_of_an_account_active_meanwhile() {
    if ran_as_child("the_page_changes_nothing_of_an_account_active_meanwhile") {
        return;
    }
    let (core, _rt) = page_with(switch_to_other);
    std::thread::sleep(Duration::from_millis(1100)); // the suffix is kept for a second
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(stored_address(&core), None);
}

/// Waits until `done` holds for what the page shows.
fn page_shows(page: &LiveSeerr, done: impl Fn(&swiftly_desktop::seerr_link::SeerrStatus) -> bool) {
    let since = Instant::now();
    while page.state().busy || !page.status().is_some_and(|s| done(&s)) {
        assert!(since.elapsed() < Duration::from_secs(10), "never came");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The manual sign-in goes through the core's screen: a Seerr e-mail account signs in with `auth/local`, its password is not
/// kept, "Verbindung trennen" leaves the address as a line and "Adresse ändern" asks for it again.
#[test]
fn a_seerr_account_signs_in_by_hand_with_its_e_mail() {
    if ran_as_child("a_seerr_account_signs_in_by_hand_with_its_e_mail") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route_response(
                "/api/v1/auth/local",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route_response(
                "/api/v1/auth/jellyfin",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route("/api/v1/auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#),
    );
    // Nothing set up yet, and no password for a sign-in by itself.
    core.seerr_set(None);
    let _ = core.settings.remove(&config_key(&core));
    core.seerr_password_forget(MEDIA, "tester");
    let page = LiveSeerr::new(Arc::clone(&core));
    page.set_mode(SeerrMode::Manual);
    page.open(SeerrMode::Manual);
    page_shows(&page, |s| s.opened);
    let form = page.status().expect("status");
    assert_eq!(form.setup.entry, swiftly_vm::SetupEntry::AskAddress);
    let ways: Vec<SignInMethod> = form.ways().iter().map(|w| w.method).collect();
    assert_eq!(ways, [SignInMethod::Jellyfin, SignInMethod::Local]);

    page.sign_in(
        SignInMethod::Local,
        "seerr.example.de",
        "a@example.de",
        "made-up",
        vec![],
    );
    page_shows(&page, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
    let state = page.state();
    assert!(state.connected && state.error.is_none(), "{state:?}");
    let kept = core.seerr_stored().expect("session");
    assert_eq!(kept.address, "https://seerr.example.de");
    assert_eq!(kept.cookie, "connect.sid=s%3Aneu");
    assert_eq!(
        stored_address(&core).expect("address").address,
        kept.address
    );
    assert_eq!(core.seerr_password(MEDIA, "tester"), None);
    assert!(of(&asked(&core), "/auth/jellyfin").is_empty());

    page.disconnect();
    assert_eq!(core.seerr_stored(), None);
    let form = page.status().expect("status").setup;
    assert_eq!(form.entry, swiftly_vm::SetupEntry::KnownAddress);
    assert_eq!(form.address.as_deref(), Some("https://seerr.example.de"));
    assert!(form.can_edit_address);
    page.edit_address();
    let form = page.status().expect("status").setup;
    assert_eq!(form.entry, swiftly_vm::SetupEntry::AskAddress);

    // A media server name signs in too. The password stays only when it is this account's: nothing would ever use or delete
    // another one's.
    for (name, kept) in [("someone", None), ("Tester", Some("made-up"))] {
        page.sign_in(
            SignInMethod::Jellyfin,
            "seerr.example.de",
            name,
            "made-up",
            vec![],
        );
        page_shows(&page, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
        assert_eq!(core.seerr_password(MEDIA, "someone"), None);
        assert_eq!(core.seerr_password(MEDIA, "tester").as_deref(), kept);
        page.disconnect();
    }
}
