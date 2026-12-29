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
//!   `perl -pi -e 's/settle\(&mut request,/settle(&mut request.clone(),/' <file>`
//! - no answer taken for a refusal, `no_answer_to_the_sign_in...` fails:
//!   `perl -pi -e 's/verdict\.of\((.*)\)$/let _ = verdict;\n        $1/' <file>`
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
    of_kind(core, ServerKind::Jellyfin)
}

fn of_kind(core: Core, kind: ServerKind) -> Arc<Core> {
    let session = Session {
        access_token: "t".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: MEDIA.into(),
        kind,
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
    // Known as the media server account's own session; the tests of an older one take the mark away (`unmarked`).
    core.settings
        .set(&mark_slot(), Value::Bool(false))
        .expect("stored");
    Arc::new(core)
}

fn mark_slot() -> String {
    swiftly_seerr::own_account_slot(&swiftly_accounts::identity_of_address(MEDIA), "tester")
}

/// Whose Seerr account the session is: another one than the media server account's own?
fn mark(core: &Core) -> Option<Value> {
    core.settings.get(&mark_slot())
}

/// As 1.1.1 left it: nobody noted whose the session is.
fn unmarked(core: &Core) {
    let _ = core.settings.remove(&mark_slot());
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

/// Seerr on https does not know the old session, and the sign-in there gets no answer: the requests stay on screen, and the
/// next look tries again.
#[test]
fn no_answer_to_the_sign_in_keeps_the_requests_on_screen() {
    if ran_as_child("no_answer_to_the_sign_in_keeps_the_requests_on_screen") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route("/api/v1/auth/me", 401, "{}")
            .route_error("/api/v1/auth/jellyfin", ErrorKind::Network { code: -1001 }),
    );
    for n in 1..=2 {
        let before = sign_ins(&core);
        let state = start(&core).state();
        assert_eq!(state.session, session_word(SeerrSessionState::Unreachable));
        assert!(
            state.connected && !swiftly_desktop::seerr_link::session_refused(),
            "look {n}"
        );
        assert!(sign_ins(&core) > before, "look {n} did not try again");
        assert_eq!(core.seerr_stored(), Some(old_session()));
        assert_eq!(
            core.seerr_password(MEDIA, "tester").as_deref(),
            Some("made-up")
        );
    }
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

/// The person signed in to Seerr with a Seerr account of its own: when that session ends, the media server account does not
/// take its place, although its password is stored. The address and the password stay, and the page asks.
/// Red: `false` for `core.seerr_own_account(e, &access.address)` in `LiveSeerr::check_once` (`seerr_link.rs`).
#[test]
fn an_ended_session_of_a_seerr_account_is_not_replaced() {
    if ran_as_child("an_ended_session_of_a_seerr_account_is_not_replaced") {
        return;
    }
    let core = core(refusing());
    let typed = SeerrServerConfig::typed("https://typed.example.de", &[]).expect("address");
    core.settings
        .set(
            &config_key(&core),
            Value::Data(typed.to_json().into_bytes()),
        )
        .expect("stored");
    core.seerr_set(Some(&SeerrAccess::new(
        "https://typed.example.de",
        "connect.sid=alt",
        &[],
    )));
    core.settings
        .set(
            &swiftly_seerr::own_account_slot(MEDIA, "tester"),
            Value::Bool(true),
        )
        .expect("stored");
    let link = start(&core);
    assert!(!link.state().connected, "{:?}", link.state());
    link.set_mode(SeerrMode::Manual);
    link.open(SeerrMode::Manual);
    page_shows(&link, |s| s.opened);
    let page = link.status().expect("status");
    assert_eq!(page.info.state, swiftly_vm::LinkState::Manual);
    assert_eq!(
        page.setup.address.as_deref(),
        Some("https://typed.example.de")
    );
    assert_eq!(sign_ins(&core), 0);
    assert_eq!(stored_address(&core), Some(typed));
    assert_eq!(
        core.seerr_password(MEDIA, "tester").as_deref(),
        Some("made-up")
    );
}

/// Seerr on https at a typed address; what it says about any session can be changed.
struct Says {
    me: Mutex<Result<HttpResponse, ErrorKind>>,
    seen: Mutex<Vec<String>>,
    /// What Seerr says about a session waits until this is taken back.
    hold: Mutex<bool>,
    turned: Condvar,
}

impl Says {
    fn now(&self, me: Result<HttpResponse, ErrorKind>) {
        *self.me.lock().unwrap() = me;
    }
    fn count(&self, path: &str) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|u| u.ends_with(path)).count()
    }
}

impl HostHttp for Says {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let url = request.url.to_string();
        self.seen.lock().unwrap().push(url.clone());
        if url.ends_with("/auth/me") {
            let hold = self.hold.lock().unwrap();
            drop(self.turned.wait_while(hold, |hold| *hold).unwrap());
            return self.me.lock().unwrap().clone();
        }
        if url.ends_with("/auth/jellyfin") {
            return Ok(signed_in());
        }
        Ok(HttpResponse::new(200, r#"{"version":"2.0.0"}"#))
    }
}

/// `auth/me` as Seerr writes it; the account on this device is `u1`.
fn account(theirs: &str) -> HttpResponse {
    let body = format!(r#"{{"id":7,"userType":3,"jellyfinUserId":{theirs}}}"#);
    HttpResponse::new(200, body.as_str())
}

fn typed_session() -> SeerrAccess {
    SeerrAccess::new("https://typed.example.de", "connect.sid=alt", &[])
}

/// A core over [`Says`] with a session at a typed address of which nobody noted whose it is.
fn unmarked_core() -> (Arc<Core>, Arc<Says>) {
    let net = Arc::new(Says {
        me: Mutex::new(Ok(HttpResponse::new(401, "{}"))),
        seen: Mutex::default(),
        hold: Mutex::default(),
        turned: Condvar::new(),
    });
    // As the app opens it, with its cache; the child has a folder of its own.
    let mut core = Core::open().expect("core");
    let host: Arc<dyn HostHttp> = Arc::<Says>::clone(&net);
    core.net = Arc::new(AppTransport::Host(host, core.runtime_handle()));
    let core = prepared(core);
    let typed = SeerrServerConfig::typed("https://typed.example.de", &[]).expect("address");
    core.settings
        .set(
            &config_key(&core),
            Value::Data(typed.to_json().into_bytes()),
        )
        .expect("stored");
    core.seerr_set(Some(&typed_session()));
    unmarked(&core);
    (core, net)
}

/// An old session that still works: Seerr says whose it is, and the next time it ends the app knows. No request of its own, and
/// nothing is noted when the answer does not say it (F-490).
/// Red: `perl -pi -e 's/core\.seerr_owner_learn\(e, whose\);//' crates/swiftly-desktop/src/seerr_link.rs`
#[test]
fn a_working_session_says_whose_it_is() {
    if ran_as_child("a_working_session_says_whose_it_is") {
        return;
    }
    let (core, net) = unmarked_core();
    for (me, noted) in [
        (Ok(account("\"u1\"")), Some(false)),
        (Ok(account("\"u2\"")), Some(true)),
        (Ok(account("null")), Some(true)),
        (Ok(HttpResponse::new(200, "<html>Sign in</html>")), None),
        (Ok(HttpResponse::new(503, "")), None),
        (Err(ErrorKind::Network { code: -1009 }), None),
    ] {
        let case = format!("{me:?}");
        unmarked(&core);
        net.now(me);
        let before = net.count("/auth/me");
        start(&core);
        assert_eq!(mark(&core), noted.map(Value::Bool), "{case}");
        assert_eq!(net.count("/auth/me"), before + 1, "{case}");
        assert_eq!(core.seerr_stored(), Some(typed_session()), "{case}");
    }
    assert_eq!(net.count("/auth/jellyfin"), 0);
}

/// Another account is in front by the time Seerr answers: nothing is noted, for nobody.
/// Red: `perl -0pi -e 's/None => return true,(\s+)Some\(\(_, now\)\) if now != access => return false,/None => {}/'
/// crates/swiftly-desktop/src/seerr_link.rs`
#[test]
fn an_answer_about_the_account_before_notes_nothing() {
    if ran_as_child("an_answer_about_the_account_before_notes_nothing") {
        return;
    }
    let (core, net) = unmarked_core();
    net.now(Ok(account("\"u1\"")));
    *net.hold.lock().unwrap() = true;
    let _link = LiveSeerr::new(Arc::clone(&core));
    let since = Instant::now();
    while net.count("/auth/me") == 0 {
        assert!(since.elapsed() < Duration::from_secs(10), "never asked");
        std::thread::sleep(Duration::from_millis(20));
    }
    switch_to_other(&core);
    *net.hold.lock().unwrap() = false;
    net.turned.notify_all();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(mark(&core), None);
    let other = swiftly_accounts::identity_of_address(OTHER);
    let slot = swiftly_seerr::own_account_slot(&other, "other");
    assert_eq!(core.settings.get(&slot), None);
}

/// Known as the media server account's own, the session is renewed by itself when it ends later; another one is not.
/// Red: `perl -pi -e 's/owner == SessionOwner::Another/owner != SessionOwner::Another/' crates/swiftly-desktop/src/live_accounts.rs`
#[test]
fn what_seerr_said_counts_when_the_session_ends() {
    if ran_as_child("what_seerr_said_counts_when_the_session_ends") {
        return;
    }
    let (core, net) = unmarked_core();
    for (theirs, renewed) in [("\"u2\"", false), ("\"u1\"", true)] {
        core.seerr_set(Some(&typed_session()));
        unmarked(&core);
        net.now(Ok(account(theirs)));
        assert!(start(&core).state().connected);
        net.now(Ok(HttpResponse::new(401, "{}")));
        let link = start(&core);
        assert_eq!(link.state().connected, renewed, "{theirs}");
        assert_eq!(net.count("/auth/jellyfin"), usize::from(renewed));
        let cookie = core.seerr_stored().expect("session").cookie;
        assert_eq!(cookie == typed_session().cookie, !renewed);
    }
}

/// The old session has ended before anybody could say whose it was: nothing signs in by itself, not at the check and not on the
/// page. The person signs in once with the media server account, and from then on it goes by itself again.
/// Red: `perl -pi -e 's/owner != SessionOwner::MediaAccount/false/' crates/swiftly-desktop/src/live_accounts.rs`
#[test]
fn an_ended_session_of_nobody_knows_whom_asks_once() {
    if ran_as_child("an_ended_session_of_nobody_knows_whom_asks_once") {
        return;
    }
    let (core, net) = unmarked_core();
    let link = start(&core);
    assert!(!link.state().connected);
    assert_eq!(core.seerr_stored(), Some(typed_session()));
    link.open(SeerrMode::Auto);
    page_shows(&link, |s| s.opened);
    assert_ne!(
        link.status().expect("status").info.state,
        swiftly_vm::LinkState::SignedIn
    );
    assert_eq!(net.count("/auth/jellyfin"), 0);
    let password = core.seerr_password(MEDIA, "tester");
    assert_eq!(password.as_deref(), Some("made-up"));

    net.now(Ok(account("\"u1\"")));
    link.sign_in(SignInMethod::Jellyfin, "", "tester", "made-up", vec![]);
    page_shows(&link, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
    assert_eq!(mark(&core), Some(Value::Bool(false)));
    assert_eq!(net.count("/auth/jellyfin"), 1);
    net.now(Ok(HttpResponse::new(401, "{}")));
    assert!(start(&core).state().connected, "goes on by itself");
    assert_eq!(net.count("/auth/jellyfin"), 2);
}

/// The same with a session on http next to Seerr on https: the move comes before the check and signs nobody in. The session is given
/// up then, and the device does not look like a new one afterwards: the page asks too.
/// Red: `perl -0pi -e 's/if let Some\(e\) = self\.active_entry\(\)\n\s*&& self\.seerr_own_account\(&e, ""\)/if let Some(e) = None::<Entry>/'
/// crates/swiftly-desktop/src/live_accounts.rs`
#[test]
fn the_move_signs_nobody_in_for_a_session_of_nobody_knows_whom() {
    if ran_as_child("the_move_signs_nobody_in_for_a_session_of_nobody_knows_whom") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_response("/api/v1/auth/jellyfin", signed_in())
            .route("/api/v1/auth/me", 401, "{}"),
    );
    unmarked(&core);
    seerr_start::start(&core);
    decided(&core);
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(mark(&core), Some(Value::Bool(true)));
    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.opened);
    assert_ne!(
        page.status().expect("status").info.state,
        swiftly_vm::LinkState::SignedIn
    );
    assert_eq!(sign_ins(&core), 0);
    let password = core.seerr_password(MEDIA, "tester");
    assert_eq!(password.as_deref(), Some("made-up"));
}

/// A device that never had a session signs in by itself on the page as ever, and that is noted.
/// Red: `perl -pi -e 's/self\.seerr_signed_in_by_itself\(access\);//' crates/swiftly-desktop/src/live_accounts.rs`
#[test]
fn a_device_without_a_session_signs_in_as_ever() {
    if ran_as_child("a_device_without_a_session_signs_in_as_ever") {
        return;
    }
    let (core, net) = unmarked_core();
    for name in ["seerr", "seerrSyncTime"] {
        let _ = core
            .settings
            .remove(&format!("{name}{}", core.seerr_suffix()));
    }
    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.opened);
    assert_eq!(net.count("/auth/jellyfin"), 1);
    assert!(core.seerr_stored().is_some());
    assert_eq!(mark(&core), Some(Value::Bool(false)));
}

/// Seerr said it before, and the app kept that answer with the session: nothing has to be asked.
/// Red: `perl -pi -e 's/SeerrStash::owner_of\(&cache, address, cookie/SeerrStash::owner_of(&cache, address, "x"/'
/// crates/swiftly-desktop/src/live_accounts.rs`
#[test]
fn a_kept_answer_says_whose_the_ended_session_was() {
    if ran_as_child("a_kept_answer_says_whose_the_ended_session_was") {
        return;
    }
    let (core, net) = unmarked_core();
    let cache = core.host().cache.expect("cache");
    let old = typed_session();
    let kept = swiftly_vm::SeerrStash::for_connection(cache, &old.address, &old.cookie);
    for (body, renewed) in [
        ("cut off {", false),
        (r#"{"id":7,"userType":2,"jellyfinUserId":null}"#, false),
        (r#"{"id":7,"userType":3,"jellyfinUserId":"u1"}"#, true),
    ] {
        unmarked(&core);
        kept.put("auth/me", body.as_bytes());
        assert_eq!(start(&core).state().connected, renewed, "{body}");
        assert_eq!(net.count("/auth/jellyfin"), usize::from(renewed));
    }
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

/// F-589. "Verbindung trennen" in the automatic mode lasts: neither the page nor the next start signs in again, although the media
/// server's password is there once more. A sign-in by the person ends that.
/// Red: `perl -pi -e 's/auto_account\.filter\(\|_\| !disconnected\)/auto_account/' crates/swiftly-desktop/src/seerr_link.rs`
#[test]
fn a_disconnect_in_the_automatic_mode_lasts() {
    if ran_as_child("a_disconnect_in_the_automatic_mode_lasts") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_response(
                "/api/v1/auth/jellyfin",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route("/api/v1/auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#),
    );
    let there = "https://seerr.example.de";
    let typed = SeerrServerConfig::typed(there, &[])
        .expect("address")
        .to_json();
    core.settings
        .set(&config_key(&core), Value::Data(typed.into_bytes()))
        .expect("stored");
    core.seerr_set(Some(&SeerrAccess::new(there, "connect.sid=alt", &[])));
    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
    page.disconnect();
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(stored_address(&core).expect("address").address, there);

    let before = sign_ins(&core);
    core.seerr_password_remember(MEDIA, "tester", "made-up");
    for _ in 0..2 {
        seerr_start::start(&core);
        let page = LiveSeerr::new(Arc::clone(&core));
        page.open(SeerrMode::Auto);
        page_shows(&page, |s| s.opened);
        assert!(!page.state().connected);
        assert_eq!(core.seerr_stored(), None);
        assert_eq!(sign_ins(&core), before, "signed in by itself");
    }

    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.opened);
    page.sign_in(SignInMethod::Jellyfin, "", "tester", "made-up", vec![]);
    page_shows(&page, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
    assert!(core.seerr_stored().is_some());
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
    let own = swiftly_seerr::own_account_slot(MEDIA, "tester");
    assert_eq!(core.settings.get(&own), Some(Value::Bool(true)));

    page.disconnect();
    assert_eq!(core.settings.get(&own), None);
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
        // Another name's Jellyfin account is not this one's.
        let others = Value::Bool(name == "someone");
        assert_eq!(core.settings.get(&own), Some(others));
        page.disconnect();
    }
}

/// A disconnect is on record and the account's password is there again (typed for the media server): the opened page asks, it
/// does not sign in by itself, although the address is known.
#[test]
fn the_page_does_not_sign_in_by_itself_after_a_disconnect() {
    if ran_as_child("the_page_does_not_sign_in_by_itself_after_a_disconnect") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_response(
                "/api/v1/auth/jellyfin",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route("/api/v1/auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#),
    );
    let typed = SeerrServerConfig::typed(NEW, &[]).expect("address");
    let typed = Value::Data(typed.to_json().into_bytes());
    core.settings.set(&config_key(&core), typed).expect("set");
    core.seerr_set(None);
    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.opened);
    let state = page.status().expect("status").info.state;
    assert_ne!(state, swiftly_vm::LinkState::SignedIn);
    assert_eq!(core.seerr_stored(), None);
    assert_eq!(sign_ins(&core), 0);
}

/// After a sign-out took where Seerr is, or on a new device, and before the server's settings are there: a session the opened
/// page made by itself is noted as the app's own doing, one of a sign-in by hand as the person's.
#[test]
fn a_session_the_page_makes_after_a_sign_out_is_the_apps_own() {
    if ran_as_child("a_session_the_page_makes_after_a_sign_out_is_the_apps_own") {
        return;
    }
    let core = core(
        MockTransport::new()
            .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_response(
                "/api/v1/auth/jellyfin",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route("/api/v1/auth/me", 200, r#"{"id":1,"displayName":"Tester"}"#),
    );
    let time_key = format!("seerrSyncTime{}", core.seerr_suffix());
    let time = || match core.settings.get(&time_key) {
        Some(Value::Double(ms)) => ms,
        other => panic!("{other:?}"),
    };
    // The server's time the last run left: met, then taken by a sign-out, then none at all.
    let mut last = None;
    for (met, own_doing) in [(Some(5000.0), false), (Some(-5000.0), true), (None, true)] {
        core.settings.remove(&config_key(&core)).expect("address");
        core.settings
            .remove(&format!("seerr{}", core.seerr_suffix()))
            .expect("session");
        core.settings.remove(&time_key).expect("time");
        let remote = swiftly_vm::sync_keys::REMOTE;
        let noted = match met {
            Some(ms) => core.settings.set(remote, Value::Double(ms)),
            None => core.settings.remove(remote),
        };
        noted.expect("the server's time");

        let page = LiveSeerr::new(Arc::clone(&core));
        page.open(SeerrMode::Auto);
        page_shows(&page, |s| s.opened);
        let state = page.status().expect("status").info.state;
        assert_eq!(state, swiftly_vm::LinkState::SignedIn);
        assert!(core.seerr_stored().is_some());
        assert_eq!(time() < 0.0, own_doing, "{met:?}: {}", time());
        last = Some(page);
    }
    let page = last.expect("page");

    page.disconnect();
    page.set_mode(SeerrMode::Manual);
    page.open(SeerrMode::Manual);
    page_shows(&page, |s| s.opened);
    page.edit_address();
    page.sign_in(
        SignInMethod::Jellyfin,
        "seerr.example.de",
        "tester",
        "made-up",
        vec![],
    );
    page_shows(&page, |s| s.info.state == swiftly_vm::LinkState::SignedIn);
    assert!(core.seerr_stored().is_some());
    assert!(time() > 0.0, "{}", time());
}

/// Next to a Swiftly Engine the found session gives way to the Engine itself; the Seerr beside it hears nothing more.
#[test]
fn a_found_session_gives_way_to_the_engine() {
    if ran_as_child("a_found_session_gives_way_to_the_engine") {
        return;
    }
    let net = MockTransport::new()
        .route_response(
            "/api/v1/auth/jellyfin",
            HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
        )
        .route("/api/v1/auth/me", 200, ME);
    let core = of_kind(
        Core::open_with(Some(net)).expect("core"),
        ServerKind::Swiftly,
    );
    let link = start(&core);
    let now = core.seerr_stored().expect("session");
    assert_eq!(now.address, MEDIA);
    assert_eq!(now.cookie, "connect.sid=s%3Aneu");
    assert_eq!(stored_address(&core), SeerrServerConfig::found(MEDIA));
    assert_eq!(link.state().address, MEDIA);
    assert_not_synced(&core);
    let asked = asked(&core);
    assert!(
        asked
            .iter()
            .all(|(_, u)| u.starts_with(&format!("{MEDIA}/api/"))),
        "{asked:?}"
    );
}

/// A Seerr whose address a person typed stays, next to a Swiftly Engine too.
#[test]
fn a_typed_seerr_stays_next_to_an_engine() {
    if ran_as_child("a_typed_seerr_stays_next_to_an_engine") {
        return;
    }
    let net = MockTransport::new().route("/api/v1/auth/me", 200, ME);
    let core = of_kind(
        Core::open_with(Some(net)).expect("core"),
        ServerKind::Swiftly,
    );
    let typed = SeerrServerConfig::typed(OLD, &[]).expect("address");
    core.settings
        .set(
            &config_key(&core),
            Value::Data(typed.to_json().into_bytes()),
        )
        .expect("stored");
    let link = start(&core);
    assert_eq!(core.seerr_stored(), Some(old_session()));
    assert_eq!(stored_address(&core), Some(typed));
    assert_eq!(link.state().address, OLD);
    assert_eq!(sign_ins(&core), 0);
}

/// The answer of a sign-in that worked.
fn signed_in() -> HttpResponse {
    HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/")
}

/// A Swiftly Engine knows its own account: a session there that ran out is made new with it, whatever account the person used
/// at a Seerr before.
#[test]
fn an_engine_takes_its_own_account_again() {
    if ran_as_child("an_engine_takes_its_own_account_again") {
        return;
    }
    let core = of_kind(
        Core::open_with(Some(seerr(signed_in()))).expect("core"),
        ServerKind::Swiftly,
    );
    let found = SeerrServerConfig::found(MEDIA).expect("address").to_json();
    core.settings
        .set(&config_key(&core), Value::Data(found.into_bytes()))
        .expect("stored");
    core.seerr_set(Some(&SeerrAccess::new(MEDIA, "connect.sid=alt", &[])));
    let identity = swiftly_accounts::identity_of_address(MEDIA);
    core.settings
        .set(
            &swiftly_seerr::own_account_slot(&identity, "tester"),
            Value::Bool(true),
        )
        .expect("own account");
    let link = start(&core);
    assert!(link.state().connected);
    let now = core.seerr_stored().expect("session");
    assert_eq!(now.address, MEDIA);
    assert_eq!(now.cookie, "connect.sid=s%3Aneu");
    assert_eq!(sign_ins(&core), 1);
}

/// A Seerr next to a Swiftly Engine that nobody typed never gets the account's password, over https neither.
#[test]
fn the_password_stays_away_from_a_seerr_next_to_an_engine() {
    if ran_as_child("the_password_stays_away_from_a_seerr_next_to_an_engine") {
        return;
    }
    let core = of_kind(
        Core::open_with(Some(seerr(signed_in()))).expect("core"),
        ServerKind::Swiftly,
    );
    // Stored by a version that did not say where the address came from, and run out.
    core.settings.remove(&config_key(&core)).expect("address");
    core.seerr_set(Some(&SeerrAccess::new(NEW, "connect.sid=alt", &[])));
    let link = start(&core);
    assert_eq!(
        of(&asked(&core), "/auth/me"),
        vec![format!("{NEW}/api/v1/auth/me")]
    );
    assert_eq!(sign_ins(&core), 0);
    assert!(!link.state().connected, "the page asks");
}

/// The opened page looks for no Seerr next to a Swiftly Engine: the account signs in at the Engine, and its address takes the
/// place of the one an earlier search stored.
#[test]
fn the_page_goes_to_the_engine() {
    if ran_as_child("the_page_goes_to_the_engine") {
        return;
    }
    let net = MockTransport::new()
        .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
        .route_response("/api/v1/auth/jellyfin", signed_in())
        .route("/api/v1/auth/me", 200, ME);
    let core = of_kind(
        Core::open_with(Some(net)).expect("core"),
        ServerKind::Swiftly,
    );
    for name in ["seerr", "seerrSyncTime"] {
        core.settings
            .remove(&format!("{name}{}", core.seerr_suffix()))
            .expect("session");
    }
    let page = LiveSeerr::new(Arc::clone(&core));
    page.open(SeerrMode::Auto);
    page_shows(&page, |s| s.opened);
    let state = page.status().expect("status").info.state;
    assert_eq!(state, swiftly_vm::LinkState::SignedIn);
    assert_eq!(core.seerr_stored().expect("session").address, MEDIA);
    assert_eq!(stored_address(&core), SeerrServerConfig::found(MEDIA));
    let asked = asked(&core);
    assert!(
        asked
            .iter()
            .all(|(_, u)| u.starts_with(&format!("{MEDIA}/api/"))),
        "{asked:?}"
    );
}
