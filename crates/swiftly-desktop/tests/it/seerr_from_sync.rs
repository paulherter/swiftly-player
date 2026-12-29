//! A Seerr session on http that the settings sync brings after the start, next to a media server on https. It moves to
//! the Seerr on https before anything asks Seerr with it. The sync thread of the app (`settings_run::start_sync`) runs over a
//! scripted server.
//!
//! Every test runs in a process of its own (the sync thread starts once per process) with a settings folder of its own.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use swiftly_accounts::{Account, add_account, load_bundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::{AppTransport, HostHttp};
use swiftly_desktop::seerr_desk::Desk;
use swiftly_desktop::suite::Suite;
use swiftly_desktop::{seerr_start, settings_run};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, MockTransport};
use swiftly_seerr::{SeerrAccess, SeerrServerConfig};
use swiftly_settings::{KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};

const MEDIA: &str = "https://media.example.de";
const OLD: &str = "http://media.example.de:5055";
const NEW: &str = "https://media.example.de:5055";
const ANNA: &str = "anna";
const BEN: &str = "ben";
const SOON: Duration = Duration::from_secs(10);
/// Longer than the look of the sync loop and its wait after a change; shorter than its poll.
const QUIET: Duration = Duration::from_secs(4);

type Doc = BTreeMap<String, String>;

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let test = format!("seerr_from_sync::{name}");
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

#[derive(Default)]
struct State {
    /// The synced settings of each profile.
    docs: BTreeMap<String, Doc>,
    /// Everything written to anybody's settings, in order.
    writes: Vec<Doc>,
    /// The addresses asked for Seerr.
    seerr: Vec<String>,
    /// Seerr on https answers the search only when it is let go.
    open: bool,
    /// The next read of somebody's settings waits until this is taken back; `held` once one does.
    hold: bool,
    held: bool,
}

/// A media server that keeps the synced settings, and Seerr, which takes the same session on http and https.
#[derive(Default)]
struct Server {
    state: Mutex<State>,
    turned: Condvar,
}

impl HostHttp for Server {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let mut state = self.state.lock().unwrap();
        if request.url.path().starts_with("/api/v1/") {
            let url = request.url.to_string();
            state.seerr.push(url.clone());
            if url.starts_with("https://") && url.ends_with("/status") {
                drop(self.turned.wait_while(state, |s| !s.open).unwrap());
                return Ok(HttpResponse::new(200, r#"{"version":"2.0.0"}"#));
            }
            return Ok(HttpResponse::new(200, r#"{"id":1,"displayName":"Anna"}"#));
        }
        if !request.url.path().contains("DisplayPreferences/") {
            return Ok(HttpResponse::new(404, "{}"));
        }
        let mut pairs = request.url.query_pairs();
        let user = pairs.find(|(k, _)| k == "userId").unwrap().1.into_owned();
        if let Some(body) = &request.body {
            let all: serde_json::Value = serde_json::from_slice(body).unwrap();
            let doc: Doc = serde_json::from_value(all["CustomPrefs"].clone()).unwrap();
            state.writes.push(doc.clone());
            state.docs.insert(user, doc);
            return Ok(HttpResponse::new(204, ""));
        }
        let doc = state.docs.get(&user).cloned().unwrap_or_default();
        if state.hold {
            state.held = true;
            drop(self.turned.wait_while(state, |s| s.hold).unwrap());
        }
        let body = serde_json::json!({ "CustomPrefs": doc }).to_string();
        Ok(HttpResponse::new(200, body))
    }
}

impl Server {
    fn let_go(&self) {
        self.state.lock().unwrap().open = true;
        self.turned.notify_all();
    }

    /// The Seerr requests that went out over http.
    fn over_http(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        let http = state.seerr.iter().filter(|u| u.starts_with("http://"));
        http.cloned().collect()
    }

    fn searched(&self) -> bool {
        let state = self.state.lock().unwrap();
        state
            .seerr
            .iter()
            .any(|u| *u == format!("{NEW}/api/v1/status"))
    }
}

fn key(who: &str) -> String {
    format!("{MEDIA}|{who}")
}

fn until(what: &str, there: impl Fn() -> bool) {
    let since = Instant::now();
    while !there() {
        assert!(since.elapsed() < SOON, "not within {SOON:?}: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn old_session() -> SeerrAccess {
    SeerrAccess::new(OLD, "connect.sid=alt", &[])
}

/// What an earlier version left in the synced settings: the session and where Seerr is.
fn left_behind(config: &SeerrServerConfig) -> Doc {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let at = (now.as_millis() + 2).to_string();
    let session = serde_json::to_string(&old_session()).unwrap();
    [
        ("seerr", session),
        ("seerrChanged", at.clone()),
        ("seerrServer", config.to_json()),
        ("changed", at),
        ("format", "1".to_owned()),
    ]
    .into_iter()
    .map(|(name, value)| (format!("swiftly.{name}"), value))
    .collect()
}

fn found() -> SeerrServerConfig {
    SeerrServerConfig::found(OLD).expect("address")
}

struct Device {
    core: Arc<Core>,
    server: Arc<Server>,
    _rt: tokio::runtime::Runtime,
}

/// `people` are signed in to `media`, the last one is in front; no Seerr here yet, and no sync runs.
fn device(media: &str, people: &[&str]) -> Device {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let server = Arc::new(Server::default());
    let mut core = Core::open_with(Some(MockTransport::new())).expect("core");
    let host: Arc<dyn HostHttp> = Arc::<Server>::clone(&server);
    core.net = Arc::new(AppTransport::Host(host, rt.handle().clone()));
    for who in people {
        let mut all = load_bundles(&*core.secrets);
        add_account(
            &mut all,
            Account::new(Session {
                access_token: format!("token-{who}"),
                user_id: (*who).into(),
                user_name: (*who).into(),
                server_url: media.into(),
                kind: ServerKind::Jellyfin,
            }),
        );
        save_bundles(&*core.secrets, &all);
    }
    let front = people.last().expect("somebody");
    assert!(core.switch_account(&format!("{media}|{front}")));
    Device {
        core: Arc::new(core),
        server,
        _rt: rt,
    }
}

impl Device {
    fn put(&self, who: &str, doc: Doc) {
        self.server
            .state
            .lock()
            .unwrap()
            .docs
            .insert(who.into(), doc);
    }

    /// The app starts, then the sync runs for the first time.
    fn start(&self) {
        seerr_start::start(&self.core);
        settings_run::start_sync(Arc::clone(&self.core));
    }

    fn has_session(&self, address: &str) -> bool {
        self.core
            .seerr_stored()
            .is_some_and(|a| a.address == address)
    }

    /// Asks Seerr the way every screen does, as soon as there is a session. `true` once it came back.
    fn asks_at_once(&self) -> impl Fn(Duration) -> bool + use<> {
        let since = Instant::now();
        let desk = loop {
            if let Some(desk) = Desk::stored(&self.core) {
                break desk;
            }
            assert!(since.elapsed() < SOON, "no session came");
            std::thread::yield_now();
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let hub = Arc::clone(desk.hub());
        desk.run(async move {
            hub.ensure().await;
            let _ = tx.send(());
        });
        move |limit| rx.recv_timeout(limit).is_ok()
    }

    /// The other devices were told nothing of the move: nobody wrote another session into the synced settings.
    fn assert_session_not_told(&self) {
        let state = self.server.state.lock().unwrap();
        let old = serde_json::to_string(&old_session()).unwrap();
        for doc in state.docs.values().chain(&state.writes) {
            if let Some(told) = doc.get("swiftly.seerr") {
                assert_eq!(*told, old);
            }
        }
    }
}

fn suite(d: &Device) -> Suite {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    Suite::new_live(env, Cx::deterministic(), Arc::clone(&d.core))
}

/// Draws the app until `there` holds.
fn draw_until(s: &mut Suite, now: &mut f64, what: &str, there: impl Fn(&Suite) -> bool) {
    let since = Instant::now();
    while !there(s) {
        assert!(since.elapsed() < SOON, "not within {SOON:?}: {what}");
        draw(s, now, 1);
    }
}

fn draw(s: &mut Suite, now: &mut f64, frames: usize) {
    for _ in 0..frames {
        *now += 1000.0 / 60.0;
        let _ = s.frame(*now);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_session_the_sync_brings_moves_before_seerr_is_asked() {
    if ran_as_child("a_session_the_sync_brings_moves_before_seerr_is_asked") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    d.put(ANNA, left_behind(&found()));
    d.start();
    let came_back = d.asks_at_once();
    // Let go before the assertions, so a red run ends too.
    let waited = !came_back(Duration::from_millis(1500));
    let early = d.server.over_http();
    d.server.let_go();
    assert_eq!(early, Vec::<String>::new());
    assert!(waited, "it did not wait");
    assert!(came_back(SOON), "never went on");
    until("the session on https", || d.has_session(NEW));
    std::thread::sleep(QUIET);
    assert!(d.has_session(NEW), "the next sync leaves it");
    assert_eq!(d.server.over_http(), Vec::<String>::new());
    d.assert_session_not_told();
}

/// Signed in to Seerr with a Seerr account of its own, and another device disconnects: the mark goes with the session.
#[test]
fn a_disconnect_on_another_device_ends_the_own_seerr_account() {
    if ran_as_child("a_disconnect_on_another_device_ends_the_own_seerr_account") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    let own = swiftly_seerr::own_account_slot(MEDIA, ANNA);
    d.core.settings.set(&own, Value::Bool(true)).unwrap();
    let mut session = old_session();
    NEW.clone_into(&mut session.address);
    d.core.seerr_set(Some(&session));
    let later = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() + Duration::from_mins(1);
    let gone = [
        ("swiftly.seerr", String::new()),
        ("swiftly.seerrChanged", later.as_millis().to_string()),
    ];
    d.put(ANNA, gone.map(|(n, v)| (n.to_owned(), v)).into());
    d.server.let_go();
    d.start();
    until("the disconnect arrives", || d.core.seerr_stored().is_none());
    until("the mark is gone", || d.core.settings.get(&own).is_none());
}

/// Another device tells of its Seerr while this one is signed in with a session noted as the media server account's own.
/// The mark after that.
fn mark_after(cookie: &str) -> Option<Value> {
    let d = device(MEDIA, &[ANNA]);
    let own = swiftly_seerr::own_account_slot(MEDIA, ANNA);
    d.core.settings.set(&own, Value::Bool(false)).unwrap();
    d.core
        .seerr_set(Some(&SeerrAccess::new(NEW, "connect.sid=here", &[])));
    let later = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() + Duration::from_mins(1);
    // The header shows when it has arrived.
    let gate = swiftly_jellyfin::OwnHeader {
        name: "X-Gate".into(),
        value: "made-up".into(),
    };
    let theirs = SeerrAccess::new(NEW, cookie, &[gate]);
    let told = [
        ("swiftly.seerr", serde_json::to_string(&theirs).unwrap()),
        ("swiftly.seerrChanged", later.as_millis().to_string()),
    ];
    d.put(ANNA, told.map(|(n, v)| (n.to_owned(), v)).into());
    d.server.let_go();
    d.start();
    until("their Seerr arrives", || {
        d.core.seerr_stored().is_some_and(|a| !a.headers.is_empty())
    });
    std::thread::sleep(QUIET);
    let kept = d.core.seerr_stored().expect("session").cookie;
    let expected = if cookie.is_empty() {
        "connect.sid=here"
    } else {
        cookie
    };
    assert_eq!(kept, expected);
    d.core.settings.get(&own)
}

/// A device on 1.1.1 sends its session along: nobody knows whose that one is, so the mark of the one before goes (F-490).
/// Red: `perl -pi -e 's/let _ = self\.store\.remove\(mark\);//' crates/swiftly-vm/src/settings_sync_run.rs`
#[test]
fn a_session_from_another_device_ends_the_mark() {
    if ran_as_child("a_session_from_another_device_ends_the_mark") {
        return;
    }
    assert_eq!(mark_after("connect.sid=theirs"), None);
}

/// Only an address comes: the session here stays, and so does its mark.
/// Red: `perl -pi -e 's/!self\.cookie\.is_empty\(\) && .*/true/' crates/swiftly-seerr/src/https_move.rs`
#[test]
fn an_address_from_another_device_leaves_the_mark() {
    if ran_as_child("an_address_from_another_device_leaves_the_mark") {
        return;
    }
    assert_eq!(mark_after(""), Some(Value::Bool(false)));
}

/// A device without a session where the account's password waits for a sign-in by itself, and the server says that somebody
/// disconnected: the password goes, as after a disconnect here, although the address is known.
#[test]
fn a_disconnect_on_another_device_ends_the_sign_in_by_itself() {
    if ran_as_child("a_disconnect_on_another_device_ends_the_sign_in_by_itself") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    d.core.seerr_password_remember(MEDIA, ANNA, "made-up");
    let mut doc = left_behind(&SeerrServerConfig::typed(NEW, &[]).expect("address"));
    doc.insert("swiftly.seerr".into(), String::new());
    d.put(ANNA, doc);
    d.server.let_go();
    d.start();
    until("the password goes", || {
        d.core.seerr_password(MEDIA, ANNA).is_none()
    });
    std::thread::sleep(QUIET);
    assert_eq!(d.core.seerr_stored(), None);
    let state = d.server.state.lock().unwrap();
    assert!(state.docs[ANNA]["swiftly.seerr"].is_empty());
    assert_eq!(state.seerr, Vec::<String>::new());
}

/// The whole app: Start gets its Seerr rows only when it is decided where Seerr is.
#[test]
fn start_shows_seerr_only_after_the_decision() {
    if ran_as_child("start_shows_seerr_only_after_the_decision") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    d.put(ANNA, left_behind(&found()));
    let (mut s, mut now) = (suite(&d), 0.0);
    draw_until(&mut s, &mut now, "a session", |_| {
        d.core.seerr_stored().is_some()
    });
    draw(&mut s, &mut now, 200);
    let (early, shown) = (d.server.over_http(), s.start_has_seerr());
    d.server.let_go();
    assert_eq!(early, Vec::<String>::new());
    assert!(!shown, "Seerr is on Start before the decision");
    draw_until(&mut s, &mut now, "Seerr on Start", Suite::start_has_seerr);
    draw(&mut s, &mut now, 200);
    assert!(d.has_session(NEW));
    assert_eq!(d.server.over_http(), Vec::<String>::new());
}

/// Seerr is on Start already when another device's session arrives.
#[test]
fn a_session_that_changes_under_the_open_page_moves_too() {
    if ran_as_child("a_session_that_changes_under_the_open_page_moves_too") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    let typed = SeerrAccess::new("https://typed.example.de", "connect.sid=hand", &[]);
    d.core.seerr_set(Some(&typed));
    d.put(ANNA, left_behind(&found()));
    let (mut s, mut now) = (suite(&d), 0.0);
    draw(&mut s, &mut now, 2);
    assert!(s.start_has_seerr(), "premise");
    draw_until(&mut s, &mut now, "the other session", |_| {
        d.core.seerr_stored().as_ref() != Some(&typed)
    });
    let came_back = d.asks_at_once();
    draw(&mut s, &mut now, 200);
    let early = d.server.over_http();
    d.server.let_go();
    assert_eq!(early, Vec::<String>::new());
    assert!(came_back(SOON), "never went on");
    until("the session on https", || d.has_session(NEW));
    draw(&mut s, &mut now, 200);
    assert_eq!(d.server.over_http(), Vec::<String>::new());
}

/// Somebody changes a setting here while the first answer is on its way: its values wait for a later run, the session is
/// there at once. It finds where Seerr is all the same.
#[test]
fn a_setting_changed_during_the_first_sync() {
    if ran_as_child("a_setting_changed_during_the_first_sync") {
        return;
    }
    let d = device(MEDIA, &[ANNA]);
    let mut doc = left_behind(&found());
    doc.insert("swiftly.vorSek".into(), "60".into());
    d.put(ANNA, doc);
    d.server.state.lock().unwrap().hold = true;
    d.start();
    until("the first sync", || d.server.state.lock().unwrap().held);
    d.core.settings.set("vorSek", Value::Int(45)).unwrap();
    d.server.state.lock().unwrap().hold = false;
    d.server.turned.notify_all();
    let came_back = d.asks_at_once();
    let waited = !came_back(Duration::from_millis(1500));
    let early = d.server.over_http();
    d.server.let_go();
    assert_eq!(early, Vec::<String>::new());
    assert!(waited, "it did not wait");
    assert!(came_back(SOON), "never went on");
    until("the session on https", || d.has_session(NEW));
    until("the change on the server", || {
        let state = d.server.state.lock().unwrap();
        state.docs[ANNA].get("swiftly.vorSek").map(String::as_str) == Some("45")
    });
    std::thread::sleep(QUIET);
    assert!(d.has_session(NEW), "still connected");
    assert_eq!(d.core.settings.get("vorSek"), Some(Value::Int(45)));
    assert_eq!(d.server.over_http(), Vec::<String>::new());
    d.assert_session_not_told();
}

/// Another profile comes to the front while Seerr is still being looked for: it gets nothing of the move, and the session
/// moves when its own profile is back.
#[test]
fn a_switch_of_the_profile_during_the_move() {
    if ran_as_child("a_switch_of_the_profile_during_the_move") {
        return;
    }
    let d = device(MEDIA, &[BEN, ANNA]);
    d.put(ANNA, left_behind(&found()));
    d.start();
    let _asked = d.asks_at_once();
    until("the search on https", || d.server.searched());
    let front = |who: &str| {
        assert!(d.core.switch_account(&key(who)), "{who}");
        seerr_start::start(&d.core);
    };
    front(BEN);
    d.server.let_go();
    std::thread::sleep(QUIET);
    assert_eq!(d.core.seerr_stored(), None, "ben has no Seerr");
    front(ANNA);
    until("the session on https", || d.has_session(NEW));
    assert_eq!(d.server.over_http(), Vec::<String>::new());
    d.assert_session_not_told();
}

/// The session goes on over http as it is, and nobody looks for another Seerr with it.
fn stays_on_http(media: &str, doc: Doc) {
    let d = device(media, &[ANNA]);
    d.put(ANNA, doc);
    d.server.let_go();
    d.start();
    let came_back = d.asks_at_once();
    assert!(came_back(SOON), "never went on");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(d.core.seerr_stored(), Some(old_session()));
    assert!(!d.server.over_http().is_empty(), "asked where it is");
}

#[test]
fn an_address_typed_on_another_device_stays_on_http() {
    if ran_as_child("an_address_typed_on_another_device_stays_on_http") {
        return;
    }
    let typed = SeerrServerConfig::typed(OLD, &[]).expect("address");
    stays_on_http(MEDIA, left_behind(&typed));
}

#[test]
fn the_manual_mode_of_another_device_stays_on_http() {
    if ran_as_child("the_manual_mode_of_another_device_stays_on_http") {
        return;
    }
    let mut doc = left_behind(&found());
    doc.insert("swiftly.seerrModus".into(), "manual".into());
    stays_on_http(MEDIA, doc);
}

#[test]
fn next_to_a_media_server_on_http_it_stays() {
    if ran_as_child("next_to_a_media_server_on_http_it_stays") {
        return;
    }
    stays_on_http("http://media.example.de", left_behind(&found()));
}
