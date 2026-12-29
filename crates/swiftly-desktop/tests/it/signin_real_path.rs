//! The sign-in on the path the installed app takes: `Suite::new_live` with a real `Core`, the core's sign-in flow, real
//! HTTP to a small server in this test, taps and typing like a person's, and at the end the start page with a stored
//! account. `login_live_flows.rs` drives a scripted backend the desktop app no longer uses; it stayed green while Plex
//! did nothing in the app.
//!
//! Every test runs in a child process with a folder of its own (`SWIFTLY_CONFIG_DIR`); plex.tv is the test server too
//! (`SWIFTLY_PLEX_FIXTURE`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::local_services::{Service, reply};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::ServerKind;
use swiftly_layout::Size;
use swiftly_ui::window_rows::{self, metric};
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

/// What the test server is.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Jellyfin,
    Emby,
    Engine,
}

/// One server; a handle for the test to look at its requests and to switch it off.
#[derive(Clone)]
struct Server {
    url: String,
    log: Arc<Mutex<Vec<String>>>,
    down: Arc<AtomicBool>,
    /// The code of the other device was approved (Quick Connect, plex.tv).
    approved: Arc<AtomicBool>,
    /// Every stored token is refused (401), as after a sign-out from another device.
    refuses: Arc<AtomicBool>,
    /// plex.tv forgot the code (404), until the next one is asked for.
    expired: Arc<AtomicBool>,
    /// Where the Plex server of the account is, as plex.tv lists it (`None`: this server).
    plex_at: Arc<Mutex<Option<String>>>,
}

impl Server {
    fn asked(&self, part: &str) -> bool {
        self.log.lock().unwrap().iter().any(|l| l.contains(part))
    }
}

/// The routes: (status, body).
fn answer(
    is: Is,
    base: &str,
    approved: bool,
    method: &str,
    target: &str,
    body: &str,
) -> (u16, String) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = path.strip_prefix("/emby").unwrap_or(path);
    let ok = |s: &str| (200, s.to_owned());
    match (method, path) {
        ("GET", "/swiftly/v1/system") if is == Is::Engine => {
            ok(r#"{"product":"swiftly-engine","name":"Mein Engine","version":"0.9.1"}"#)
        }
        ("GET", "/swiftly/v1/system") => (404, "{}".into()),
        ("GET", "/System/Info/Public") => match is {
            Is::Emby => ok(r#"{"ServerName":"Emby Zuhause","Version":"4.8.8.0","Id":"e1"}"#),
            _ => ok(
                r#"{"ServerName":"Kino","Version":"10.11.5","ProductName":"Jellyfin Server","Id":"j1"}"#,
            ),
        },
        ("GET", "/Users/Public") => ok(r#"[{"Id":"u1","Name":"demo"},{"Id":"u2","Name":"gast"}]"#),
        ("GET", "/QuickConnect/Enabled") => ok("true"),
        ("POST" | "GET", "/QuickConnect/Initiate") => {
            ok(r#"{"Code":"482915","Secret":"s1","Authenticated":false}"#)
        }
        ("GET", "/QuickConnect/Connect") => ok(&format!(
            r#"{{"Code":"482915","Secret":"s1","Authenticated":{approved}}}"#
        )),
        ("POST", "/Users/AuthenticateWithQuickConnect") => {
            ok(r#"{"User":{"Id":"u1","Name":"demo"},"AccessToken":"tok-qc","ServerId":"j1"}"#)
        }
        ("POST", "/Users/AuthenticateByName") => {
            let gast = body.contains("gast");
            if !body.contains("geheim") {
                return (401, String::new());
            }
            let (id, name) = if gast { ("u2", "gast") } else { ("u1", "demo") };
            ok(&format!(
                r#"{{"User":{{"Id":"{id}","Name":"{name}"}},"AccessToken":"tok-{name}","ServerId":"j1"}}"#
            ))
        }
        // plex.tv
        ("POST", "/api/v2/pins") => ok(r#"{"id":7,"code":"K7QM","expiresIn":900}"#),
        ("GET", "/api/v2/pins/7") if approved => {
            ok(r#"{"id":7,"code":"K7QM","expiresIn":900,"authToken":"acct-token"}"#)
        }
        ("GET", "/api/v2/pins/7") => ok(r#"{"id":7,"code":"K7QM","expiresIn":900}"#),
        ("GET", "/api/v2/user") => {
            ok(r#"{"id":1,"uuid":"p1","title":"viewer@plex.test","username":"viewer"}"#)
        }
        ("GET", "/api/v2/home/users") => ok(
            r#"{"users":[{"id":"1","uuid":"p1","title":"Papa","protected":false,"admin":true},{"id":"2","uuid":"p2","title":"Mama","protected":true}]}"#,
        ),
        ("POST", "/api/v2/home/users/p2/switch") if !query.contains("pin=1234") => {
            (401, "{}".into())
        }
        ("POST", p) if p.starts_with("/api/v2/home/users/") => ok(r#"{"authToken":"mama-token"}"#),
        ("GET", "/api/v2/resources") => ok(&format!(
            r#"[{{"clientIdentifier":"plexfx","name":"Wohnzimmer","provides":"server","owned":true,"presence":true,"connections":[{{"uri":"{base}","local":true}}]}}]"#
        )),
        ("GET", "/identity") => ok(
            r#"{"MediaContainer":{"size":0,"claimed":false,"machineIdentifier":"plexfx","version":"1.43.0.0"}}"#,
        ),
        ("GET", p) if p.starts_with("/library") || p.starts_with("/hubs") => {
            ok(r#"{"MediaContainer":{"size":0}}"#)
        }
        _ => ok(r#"{"Items":[],"TotalRecordCount":0}"#),
    }
}

fn serve(is: Is) -> Server {
    serve_on(is, std::net::TcpListener::bind("127.0.0.1:0").unwrap())
}

fn serve_on(is: Is, l: std::net::TcpListener) -> Server {
    let s = Server {
        url: format!("http://{}", l.local_addr().unwrap()),
        log: Arc::default(),
        down: Arc::default(),
        approved: Arc::default(),
        refuses: Arc::default(),
        expired: Arc::default(),
        plex_at: Arc::default(),
    };
    let me = s.clone();
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let me = me.clone();
            std::thread::spawn(move || talk(is, &me, c));
        }
    });
    s
}

fn talk(is: Is, me: &Server, mut c: std::net::TcpStream) {
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    if me.down.load(SeqCst) {
        return;
    }
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    let (head, body) = loop {
        let Ok(n) = c.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        got.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&got).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let want = head
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())?
            })
            .unwrap_or(0);
        if body.len() >= want {
            break (head.to_owned(), body.to_owned());
        }
    };
    let mut first = head.lines().next().unwrap_or_default().split(' ');
    let (method, target) = (
        first.next().unwrap_or_default().to_owned(),
        first.next().unwrap_or_default().to_owned(),
    );
    let refused = me.refuses.load(SeqCst) && head.contains("tok-");
    me.log.lock().unwrap().push(head);
    if target == "/__approve" {
        me.approved.store(true, SeqCst);
    }
    if let Some(at) = target.strip_prefix("/__server?") {
        *me.plex_at.lock().unwrap() = Some(at.to_owned());
    }
    if target == "/__expire" {
        me.expired.store(true, SeqCst);
    }
    if method == "POST" && target.starts_with("/api/v2/pins") {
        me.expired.store(false, SeqCst);
    }
    let (status, out) = if refused {
        (401, String::new())
    } else if target.starts_with("/api/v2/pins/7") && me.expired.load(SeqCst) {
        (404, "{}".to_owned())
    } else {
        let plex_at = me.plex_at.lock().unwrap().clone();
        answer(
            is,
            plex_at.as_deref().unwrap_or(&me.url),
            me.approved.load(SeqCst),
            &method,
            &target,
            &body,
        )
    };
    let _ = write!(
        c,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
        out.len()
    );
}

/// Runs `name` again in a child process: a folder of its own, and plex.tv answered by a server of this process. `true`
/// in the parent (the child did the work), `false` in the child.
fn in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-real-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plex_tv = serve(Is::Jellyfin);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), name),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .env("SWIFTLY_CACHE_DIR", dir.join("cache"))
        .env("SWIFTLY_PLEX_FIXTURE", &plex_tv.url)
        .env("SWIFTLY_LANGUAGE", "de-DE")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    swiftly_test_support::assert_one_test_ran(&out);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

/// The running app and its clock.
struct App {
    s: Suite,
    core: Arc<Core>,
    now: f64,
}

impl App {
    fn open() -> App {
        let core = Arc::new(Core::open().unwrap());
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let s = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
        let mut a = App { s, core, now: 0.0 };
        a.run(500.0);
        a
    }

    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += STEP;
            let _ = self.s.frame(self.now);
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// What a screen reader reads on the page.
    fn labels(&self) -> Vec<String> {
        let (_, nodes) = self.s.a11y_nodes();
        swiftly_desktop::a11y_bridge::build("", &nodes, 1.0)
            .update
            .nodes
            .iter()
            // A static text is the value of its node, a control's name its label.
            .filter_map(|(_, x)| x.label().or(x.value()).map(str::to_owned))
            .collect()
    }

    fn says(&self, text: &str) -> bool {
        self.labels().iter().any(|l| l.contains(text))
    }

    fn wait(&mut self, what: &str, mut ready: impl FnMut(&App) -> bool) {
        let began = Instant::now();
        while !ready(self) {
            assert!(
                began.elapsed() < Duration::from_secs(12),
                "{what} never came; the page shows {:?}",
                self.labels()
            );
            self.run(50.0);
        }
    }

    fn until(&mut self, key: &str) {
        self.wait(&format!("control {key}"), |a| {
            a.s.top_frame_of(key).is_some()
        });
    }

    fn until_text(&mut self, text: &str) {
        self.wait(&format!("text {text:?}"), |a| a.says(text));
    }

    /// Waits for `text` in the strip at the bottom of the window.
    fn until_hint(&mut self, text: &str) {
        self.wait(&format!("strip {text:?}"), |a| {
            a.s.hint_text().is_some_and(|t| t.contains(text))
        });
    }

    /// A click in the middle of the control.
    fn tap(&mut self, key: &str) {
        self.until(key);
        self.run(100.0);
        let f = self.s.top_frame_of(key).unwrap();
        let (x, y) = (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5);
        self.s.pointer_move(x, y, self.now);
        self.s.touch_down(x, y, self.now);
        self.now += 60.0;
        self.s.touch_up(x, y, self.now);
        self.run(150.0);
    }

    fn type_into(&mut self, key: &str, text: &str) {
        self.tap(key);
        for c in text.chars() {
            self.s.type_text(&c.to_string());
            self.run(20.0);
        }
        self.run(100.0);
    }

    /// From the tile of the kind to the people of the server.
    fn open_who(&mut self, tile: &str, address: &str) {
        self.tap(tile);
        self.type_into("field:addr", address);
        self.tap("connect");
        self.until("otheruser");
    }

    /// The start page is in front and the account of `kind` is stored.
    fn ends_on_start(&mut self, kind: ServerKind, user: &str) {
        self.wait("the start page", |a| {
            // The account changes in the middle of the switch's stage, after the pages above Start are gone.
            // Right after the tap the stage has not begun yet, so the account in use counts as well.
            let there = a.core.active_entry().is_some_and(|e| e.name == user);
            there && a.s.form_open().is_none() && a.s.sidebar_shown() && !a.s.switch_stage_running()
        });
        let e = self.core.active_entry().expect("a stored account");
        // The account list files an Engine under Jellyfin (one bundle); the session itself knows what it is.
        let session = self.core.account().expect("an account in use").server_kind;
        assert_eq!((session, e.name.as_str()), (kind, user));
        assert_eq!(self.s.tab(), 0);
    }
}

/// Tiles: 0 Jellyfin, 1 Plex, 2 Emby, 3 Swiftly Engine.
const JELLYFIN: &str = "kind:0";
const PLEX: &str = "kind:1";
const EMBY: &str = "kind:2";
const ENGINE: &str = "kind:3";

#[test]
fn jellyfin_signs_in_and_ends_on_start() {
    if in_child("jellyfin_signs_in_and_ends_on_start") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
}

/// The name is typed too: letter by letter it has to stay in the name's field until the user leaves it.
#[test]
fn a_typed_name_and_password_sign_in() {
    if in_child("a_typed_name_and_password_sign_in") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("otheruser");
    a.type_into("field:user", "gast");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "gast");
}

/// A wrong password stays on the page, says so, and the right one still signs in.
#[test]
fn a_wrong_password_says_so_and_the_right_one_signs_in() {
    if in_child("a_wrong_password_says_so_and_the_right_one_signs_in") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "falsch");
    a.tap("signin");
    a.wait("the refusal", |_| server.asked("AuthenticateByName"));
    a.run(1500.0);
    assert!(a.core.active_entry().is_none());
    a.until("field:pass");
    // The refusal empties nothing by itself: what is still there goes first.
    a.tap("field:pass");
    for _ in 0.."falsch".len() {
        a.s.backspace();
        a.run(20.0);
    }
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
}

/// The server does not answer: the page says so, and "Erneut versuchen" goes on once it is back.
#[test]
fn a_server_that_is_gone_can_be_tried_again() {
    if in_child("a_server_that_is_gone_can_be_tried_again") {
        return;
    }
    let server = serve(Is::Jellyfin);
    server.down.store(true, SeqCst);
    let mut a = App::open();
    a.tap(JELLYFIN);
    a.type_into("field:addr", &server.url);
    a.tap("connect");
    a.until("retry");
    server.down.store(false, SeqCst);
    a.tap("retry");
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
}

/// The disk is full: the app must not open as if the sign-in were kept. With room again "Erneut versuchen" goes on, and the
/// account is there after a restart.
#[test]
fn a_sign_in_that_could_not_be_written_says_so() {
    if in_child("a_sign_in_that_could_not_be_written_says_so") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    // A folder in the place of the file: every write fails.
    let file = swiftly_desktop::store::config_dir().join("secrets.json");
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir(&file).unwrap();
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.until_text("Deine Anmeldung ließ sich nicht speichern.");
    assert!(!a.s.sidebar_shown());
    std::fs::remove_dir(&file).unwrap();
    a.tap("retry");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    drop(a);
    App::open().ends_on_start(ServerKind::Jellyfin, "demo");
}

/// A server that sends every request on to `to` (307: a password goes along where the client allows it).
fn sends_on(to: String) -> Service {
    Service::http(move |raw| {
        let target = raw.split(' ').nth(1).unwrap_or("/").to_owned();
        reply(
            "307 Temporary Redirect",
            &format!("Location: {to}{target}\r\n"),
            "",
        )
    })
}

/// The server has moved, the name is the same: the sign-in goes on there without a word, and the account is stored under
/// the new address. Emby too, whose people are asked for under it.
#[test]
fn a_server_that_moved_under_its_name_is_signed_in_to_where_it_is() {
    if in_child("a_server_that_moved_under_its_name_is_signed_in_to_where_it_is") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let old = sends_on(server.url.clone());
    let mut a = App::open();
    a.open_who(JELLYFIN, &format!("http://127.0.0.1:{}", old.port));
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert_eq!(a.core.active_entry().unwrap().server, server.url);
    assert!(
        !old.seen().iter().any(|r| r.contains("Users/")),
        "only the check goes to the old address"
    );
}

/// The code of the other device is asked for and answered under the new address.
#[test]
fn quick_connect_goes_to_where_the_server_is() {
    if in_child("quick_connect_goes_to_where_the_server_is") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let old = sends_on(server.url.clone());
    let mut a = App::open();
    a.open_who(JELLYFIN, &format!("http://127.0.0.1:{}", old.port));
    a.tap("user:u1");
    a.tap("quick");
    a.wait("the code", |_| server.asked("QuickConnect/Initiate"));
    server.approved.store(true, SeqCst);
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert!(!old.seen().iter().any(|r| r.contains("QuickConnect")));
}

/// Another name answers: the check ends on the page that offers a new try, the typed address stays, nobody is asked who is
/// watching and no password goes anywhere.
#[test]
fn a_server_under_another_name_ends_the_check() {
    if in_child("a_server_under_another_name_ends_the_check") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let old = sends_on(server.url.replace("127.0.0.1", "localhost"));
    let mut a = App::open();
    a.tap(JELLYFIN);
    a.type_into("field:addr", &format!("127.0.0.1:{}", old.port));
    a.tap("connect");
    a.until("retry");
    a.run(1500.0);
    a.until("retry");
    assert!(a.core.active_entry().is_none());
    assert!(!server.asked("/Users/") && !server.asked("QuickConnect"));
    assert!(!old.seen().iter().any(|r| r.contains("/Users/")));
}

/// Headers typed under "Erweitert" are for the server they were typed for: on another port nobody gets them.
#[test]
fn typed_headers_stay_with_the_old_address() {
    if in_child("typed_headers_stay_with_the_old_address") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let old = sends_on(server.url.clone());
    let mut a = App::open();
    a.tap(JELLYFIN);
    a.type_into("field:addr", &format!("127.0.0.1:{}", old.port));
    a.tap("adv:toggle");
    a.type_into("field:hn0", "X-Tor");
    a.type_into("field:hv0", "auf");
    a.tap("connect");
    a.until("otheruser");
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert!(
        old.seen()
            .iter()
            .all(|r| r.to_lowercase().contains("x-tor: auf"))
    );
    assert!(
        !server
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.to_lowercase().contains("x-tor"))
    );
    let stored = swiftly_jellyfin::OwnHeaders::store();
    assert_eq!(stored, "{}", "nothing is kept for either address");
}

/// The older sign-in behind `Backend` (also the unattended one) keeps to the same.
#[test]
fn the_plain_backend_follows_the_same_name_only() {
    if in_child("the_plain_backend_follows_the_same_name_only") {
        return;
    }
    let core = Arc::new(Core::open().unwrap());
    let backend = core.sign_in_backend();
    for (is, emby) in [(Is::Jellyfin, false), (Is::Emby, true)] {
        let server = serve(is);
        let there = sends_on(server.url.clone());
        let elsewhere = sends_on(server.url.replace("127.0.0.1", "localhost"));
        let ask = |port: u16| {
            let typed = format!("http://127.0.0.1:{port}");
            let wait = Duration::from_secs(12);
            if emby {
                backend
                    .emby_connect(&typed)
                    .0
                    .recv_timeout(wait)
                    .unwrap()
                    .map(|f| f.address)
            } else {
                backend.connect(&typed).0.recv_timeout(wait).unwrap()
            }
        };
        assert_eq!(ask(there.port), Ok(server.url.clone()));
        assert!(ask(elsewhere.port).is_err());
    }
}

#[test]
fn emby_signs_in_and_ends_on_start() {
    if in_child("emby_signs_in_and_ends_on_start") {
        return;
    }
    let server = serve(Is::Emby);
    let mut a = App::open();
    a.open_who(EMBY, &server.url);
    a.tap("user:u2");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Emby, "gast");
}

#[test]
fn a_swiftly_engine_signs_in_from_its_own_tile_and_ends_on_start() {
    if in_child("a_swiftly_engine_signs_in_from_its_own_tile_and_ends_on_start") {
        return;
    }
    let server = serve(Is::Engine);
    let mut a = App::open();
    a.open_who(ENGINE, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Swiftly, "demo");
}

/// "Konto hinzufügen" asks who joins on the server in use; "Server hinzufügen" asks which server.
#[test]
fn the_two_add_rows_lead_to_the_used_server_and_to_the_picker() {
    if in_child("the_two_add_rows_lead_to_the_used_server_and_to_the_picker") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");

    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    a.tap("go:server");
    a.until(JELLYFIN);
    a.until_text("Server hinzufügen");
    a.tap("back");
    a.run(900.0);

    a.tap("go:account-add");
    a.until("user:u1");
    a.until_text("Wer kommt dazu?");
    assert!(a.s.top_frame_of(JELLYFIN).is_none(), "no picker");
    assert_eq!(a.core.accounts_list().len(), 1);
}

/// Both pages stand in the settings window, its areas stay beside them, as on the Mac: the way back at the page's left, the X
/// in the window's corner. The arrow of the first page leads to "Konto", the X to where the settings were opened from, an
/// area to its own page. "Wer kommt
/// dazu?" is not the first page: as on the Mac, the shared core has the choice of a server before it.
#[test]
fn the_add_pages_stand_beside_the_profiles_list_and_their_x_closes_it() {
    if in_child("the_add_pages_stand_beside_the_profiles_list_and_their_x_closes_it") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert!(a.s.sidebar_shown());

    for (row, control) in [("go:server", JELLYFIN), ("go:account-add", "user:u1")] {
        assert!(a.s.open_settings(a.now));
        a.run(900.0);
        a.tap(row);
        a.until(control);
        a.run(900.0);
        assert!(!a.s.sidebar_shown(), "{row}: no sidebar beside it");
        // Both discs stand in the middle of the window's head, the way back at the page's start, the X at its end.
        let page = window_rows::page_rect(Size::new(1280.0, 800.0));
        let middle = |f: [f32; 4]| (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5 - page.y);
        let back = a.s.top_frame_of("back").unwrap();
        let (x, y) = middle(back);
        assert!(
            (y - metric::HEADER / 2.0).abs() < 1.0 && (x - page.x - 32.0).abs() < 1.0,
            "{row}: back at {back:?}"
        );
        let close = a.s.top_frame_of("place:close").unwrap();
        let (x, y) = middle(close);
        let end = page.max_x() - metric::HEADER_TRAIL - metric::ROUND.0 / 2.0;
        assert!(
            (y - metric::HEADER / 2.0).abs() < 1.0 && (x - end).abs() < 1.0,
            "{row}: X at {close:?}"
        );
        let list = a.s.top_frame_of("go:tiles").expect("the areas stay");
        assert!(list[0] + list[2] <= page.x, "{row}: {list:?}");
        let there = a.s.top_frame_of(control).unwrap();
        assert!(
            there[0] >= page.x && there[0] + there[2] <= page.max_x(),
            "{row}: {there:?} is in the page"
        );

        a.tap("back");
        if row == "go:account-add" {
            a.until(JELLYFIN);
            a.run(900.0);
            a.tap("back");
        }
        a.run(900.0);
        assert!(
            a.s.top_frame_of(row).is_some(),
            "{row}: back to the profile"
        );
        // A row of the list beside the page opens its own page there.
        a.tap(row);
        a.until(control);
        a.run(900.0);
        a.tap("go:tiles");
        a.run(900.0);
        assert!(a.s.top_frame_of(control).is_none(), "{row}: the page went");
        assert!(a.s.top_frame_of("go:tiles").is_some(), "the profile stays");
        a.tap("col:account");
        a.tap(row);
        a.until("place:close");
        a.run(900.0);
        a.tap("place:close");
        a.run(1200.0);
        assert!(a.s.sidebar_shown(), "{row}: the X closes the profile too");
        assert_eq!(a.s.form_open(), None);
    }
}

/// A second account from the profile page, back to the first, then out of both: the last one leads to the welcome page.
#[test]
fn two_accounts_switch_and_sign_out() {
    if in_child("two_accounts_switch_and_sign_out") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");

    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    a.tap("go:account-add");
    a.tap("user:u2");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "gast");
    assert_eq!(a.core.accounts_list().len(), 2);

    let first = a
        .core
        .accounts_list()
        .iter()
        .position(|e| e.name == "demo")
        .unwrap();
    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    a.tap(&format!("go:acct:{first}"));
    a.wait("the first account again", |a| {
        a.core.active_entry().is_some_and(|e| e.name == "demo")
    });
    a.run(3000.0);

    for left in [1, 0] {
        if a.s.form_open().is_none() {
            assert!(a.s.open_settings(a.now));
        }
        a.run(600.0);
        a.tap("go:signout");
        a.tap("pick.o.0");
        a.wait("the account is gone", |a| {
            a.core.accounts_list().len() == left
        });
        a.run(1500.0);
    }
    a.until(JELLYFIN);
}

/// Every command that leads to a page, from the keys, the menus and the scripts.
const PAGES: [&str; 14] = [
    "cmd.start",
    "cmd.movies",
    "cmd.series",
    "cmd.search",
    "cmd.watchlist",
    "cmd.downloads",
    "cmd.live_tv",
    "cmd.live_guide",
    "cmd.live_play",
    "cmd.settings",
    "cmd.profile",
    "cmd.sidebar",
    "cmd.context",
    "cmd.forward",
];

/// The sign-in stays the whole window: no key, menu or script leads past it, and the page is the same one afterwards.
fn the_sign_in_stays(a: &mut App, key: &str) {
    a.until(key);
    a.run(1000.0);
    let before = a.labels();
    let mut left = Vec::new();
    let mut look = |a: &mut App, way: &str, did: bool| {
        a.run(700.0);
        if did || a.s.sidebar_shown() || a.labels() != before {
            left.push(way.to_owned());
        }
    };
    for n in 0..5 {
        let did = a.s.goto_tab(n, a.now);
        look(a, &format!("section {n}"), did);
    }
    let did = a.s.open_settings(a.now);
    look(a, "settings", did);
    for cmd in PAGES {
        let did = a.s.run_command(cmd, a.now);
        look(a, cmd, did);
    }
    assert!(left.is_empty(), "these leave the sign-in: {left:?}");
}

/// The first page of the sign-in has nothing before it: Escape and the other ways back leave it where it is.
fn nothing_is_before(a: &mut App, key: &str) {
    a.until(key);
    a.run(1000.0);
    let before = a.labels();
    for way in ["Escape", "back", "Escape again"] {
        if way == "back" {
            let _ = a.s.run_command("cmd.back", a.now);
        } else {
            let _ = a.s.nav_key(swiftly_ui::NavKey::Escape, true, a.now);
            let _ = a.s.nav_key(swiftly_ui::NavKey::Escape, false, a.now);
        }
        a.run(900.0);
        assert!(!a.s.sidebar_shown() && a.labels() == before, "{way}");
    }
}

/// Once somebody is signed in, the sections open again.
fn the_sections_open(a: &mut App) {
    for (cmd, tab) in [
        ("cmd.movies", 1),
        ("cmd.series", 2),
        ("cmd.search", 3),
        ("cmd.start", 0),
    ] {
        assert!(a.s.run_command(cmd, a.now), "{cmd}");
        a.run(700.0);
        assert_eq!(a.s.tab(), tab, "{cmd}");
    }
}

/// The commands wait for an account: at the first start and after the last account is signed out.
#[test]
fn no_command_leads_past_the_sign_in() {
    if in_child("no_command_leads_past_the_sign_in") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    the_sign_in_stays(&mut a, JELLYFIN);
    nothing_is_before(&mut a, JELLYFIN);
    for _ in 0..2 {
        a.open_who(JELLYFIN, &server.url);
        a.tap("user:u1");
        a.type_into("field:pass", "geheim");
        a.tap("signin");
        a.ends_on_start(ServerKind::Jellyfin, "demo");
        the_sections_open(&mut a);

        assert!(a.s.open_settings(a.now));
        a.run(600.0);
        a.tap("go:signout");
        a.tap("pick.o.0");
        a.wait("the account is gone", |a| a.core.accounts_list().is_empty());
        a.run(1500.0);
        the_sign_in_stays(&mut a, JELLYFIN);
        nothing_is_before(&mut a, JELLYFIN);
    }
}

/// The same while the sign-in asks again for an account the server refused.
#[test]
fn no_command_leads_past_signing_in_again() {
    if in_child("no_command_leads_past_signing_in_again") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    drop(a);

    server.refuses.store(true, SeqCst);
    let mut a = App::open();
    let row = format!("needs:{}", a.core.sign_in_rows()[0].row_key());
    a.until_text("Die Anmeldung gilt nicht mehr.");
    the_sign_in_stays(&mut a, &row);
    nothing_is_before(&mut a, &row);
    server.refuses.store(false, SeqCst);
    a.tap(&row);
    the_sign_in_stays(&mut a, "again");
    a.tap("again");
    the_sign_in_stays(&mut a, "field:pass");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    the_sections_open(&mut a);
}

/// Takes `secrets.json` away and puts a folder in its place, so that every write fails as on a full disk. The returned
/// function gives the file back as it was.
fn no_write() -> impl FnOnce() {
    let file = swiftly_desktop::store::config_dir().join("secrets.json");
    let aside = file.with_extension("aside");
    std::fs::rename(&file, &aside).unwrap();
    std::fs::create_dir(&file).unwrap();
    move || {
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&aside, &file).unwrap();
    }
}

/// The disk is full while signing out: the account stays, the page says that it did not work, and the server keeps the
/// sign-in. An account that is gone from the list and back after a restart would be a sign-in nobody knows of. With room
/// again it goes, and stays gone.
#[test]
fn a_sign_out_that_could_not_be_written_says_so_and_keeps_the_account() {
    if in_child("a_sign_out_that_could_not_be_written_says_so_and_keeps_the_account") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    let user = a.core.active_entry().unwrap();
    assert!(a.core.secrets.flush());

    let room = no_write();
    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    for _ in 0..2 {
        a.tap("go:signout");
        a.tap("pick.o.0");
        a.until_hint("Das hat nicht geklappt.");
        assert_eq!(
            a.core.active_entry().as_ref(),
            Some(&user),
            "still signed in"
        );
        assert_eq!(a.s.form_open(), Some("settings"), "the profile stays");
        a.wait("the strip goes", |a| a.s.hint_text().is_none());
    }
    assert_eq!(a.core.accounts_list().len(), 1);
    a.run(500.0);
    assert!(!server.asked("/Sessions/Logout"), "the token still works");

    room();
    a.tap("go:signout");
    a.tap("pick.o.0");
    a.until(JELLYFIN);
    assert!(a.core.accounts_list().is_empty());
    a.wait("the server is told", |_| server.asked("/Sessions/Logout"));
    drop(a);
    let mut again = App::open();
    again.until(JELLYFIN);
    assert!(again.core.accounts_list().is_empty(), "it stays gone");
}

/// The disk is full while changing the account: the account before stays and the app says that it did not work.
#[test]
fn a_switch_that_could_not_be_written_says_so() {
    if in_child("a_switch_that_could_not_be_written_says_so") {
        return;
    }
    let server = serve(Is::Jellyfin);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    a.tap("go:account-add");
    a.tap("user:u2");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "gast");

    let to = |a: &App, name: &str| {
        let list = a.core.accounts_list();
        let at = list.iter().position(|e| e.name == name).unwrap();
        format!("go:acct:{at}")
    };
    let room = no_write();
    assert!(a.s.open_settings(a.now));
    a.run(600.0);
    let demo = to(&a, "demo");
    a.tap(&demo);
    a.until_hint("Das hat nicht geklappt.");
    assert_eq!(a.s.form_open(), Some("settings"), "the profile is back");
    assert_eq!(a.core.active_entry().unwrap().name, "gast");

    // With room again the same row of the profile switches, and the next start opens with that account.
    room();
    a.tap(&demo);
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    drop(a);
    App::open().ends_on_start(ServerKind::Jellyfin, "demo");
}

/// The server refuses the stored account at the next start: the app says so, the row opens that server's sign-in with the
/// address filled in, and the same person is back on Start.
fn signs_in_again(is: Is, tile: &str, first: ServerKind) {
    let server = serve(is);
    let mut a = App::open();
    a.open_who(tile, &server.url);
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(first, "demo");
    drop(a);

    server.refuses.store(true, SeqCst);
    let mut a = App::open();
    let row = format!("needs:{}", a.core.sign_in_rows()[0].row_key());
    a.until(&row);
    a.until_text("Die Anmeldung gilt nicht mehr.");
    assert!(a.core.active_entry().is_none());
    server.refuses.store(false, SeqCst);
    a.tap(&row);
    // Nothing is typed: the page names the server and the account the core kept.
    a.until("again");
    a.until_text(&server.url);
    // And whose account it was (F-263), so nobody is asked who is watching: the password is next.
    a.until_text("demo");
    a.tap("again");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    // Refused accounts of an Engine are listed as Jellyfin (one bundle), so that is what the new sign-in is, as on the Mac.
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert!(a.core.needs_sign_in().is_empty());
    assert_eq!(a.core.accounts_list().len(), 1);
}

#[test]
fn a_refused_account_signs_in_again() {
    if in_child("a_refused_account_signs_in_again") {
        return;
    }
    signs_in_again(Is::Jellyfin, JELLYFIN, ServerKind::Jellyfin);
}

#[test]
fn a_refused_engine_account_signs_in_again() {
    if in_child("a_refused_engine_account_signs_in_again") {
        return;
    }
    signs_in_again(Is::Engine, ENGINE, ServerKind::Swiftly);
}

/// A Jellyfin that is reached over http until `moved`, and from then on sends every request on to its https port.
struct MovedToHttps {
    old: Service,
    new: Service,
    moved: Arc<AtomicBool>,
    /// The tokens of before are refused.
    refuses: Arc<AtomicBool>,
}

impl MovedToHttps {
    /// Sends on with 301, as most of the services in front of a server do.
    fn start() -> Self {
        Self::with("301 Moved Permanently")
    }

    fn with(status: &'static str) -> Self {
        let (moved, refuses) = (Arc::<AtomicBool>::default(), Arc::<AtomicBool>::default());
        let speaks = |raw: &str, refused: bool| {
            let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
            let mut first = head.split(' ');
            let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
            let (status, out) = if refused && head.contains("tok-") {
                (401, String::new())
            } else {
                answer(Is::Jellyfin, "", false, method, target, body)
            };
            reply(&format!("{status} X"), "", &out)
        };
        let refused = Arc::clone(&refuses);
        let new = Service::https(move |raw| speaks(raw, refused.load(SeqCst)));
        let (to, gone) = (new.port, Arc::clone(&moved));
        let old = Service::http(move |raw| {
            if !gone.load(SeqCst) {
                return speaks(raw, false);
            }
            let target = raw.split(' ').nth(1).unwrap_or("/");
            let there = format!("Location: https://127.0.0.1:{to}{target}\r\n");
            reply(status, &there, "")
        });
        // Its certificate is its own; the settings name it as one to trust.
        let ca = swiftly_desktop::store::config_dir().join("server.pem");
        let core = Core::open().unwrap();
        std::fs::write(&ca, &new.certificate).unwrap();
        swiftly_settings::KeyValueStore::set(
            &*core.settings,
            "tls.ca",
            swiftly_settings::Value::Str(ca.to_string_lossy().into_owned()),
        )
        .unwrap();
        Self {
            old,
            new,
            moved,
            refuses,
        }
    }

    fn http(&self) -> String {
        format!("http://127.0.0.1:{}", self.old.port)
    }

    fn https(&self) -> String {
        format!("https://127.0.0.1:{}", self.new.port)
    }
}

/// The server moved to https and refuses the old sign-in. Signed in again, the account is the one it was: its downloads and
/// what is set for its server are there.
#[test]
fn a_refused_account_keeps_its_downloads_and_settings_when_the_server_moved_to_https() {
    if in_child("a_refused_account_keeps_its_downloads_and_settings_when_the_server_moved_to_https")
    {
        return;
    }
    signs_in_again_after_the_move(&MovedToHttps::start());
}

#[test]
fn a_refused_account_keeps_everything_when_the_server_moved_with_307() {
    if in_child("a_refused_account_keeps_everything_when_the_server_moved_with_307") {
        return;
    }
    signs_in_again_after_the_move(&MovedToHttps::with("307 Temporary Redirect"));
}

fn signs_in_again_after_the_move(server: &MovedToHttps) {
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.http());
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    let before = a.core.active_entry().unwrap();
    let limit = |server: &str| swiftly_settings::server_key("bitratenGrenze", server);
    swiftly_settings::KeyValueStore::set(
        &*a.core.settings,
        &limit(&before.server),
        swiftly_settings::Value::Int(8),
    )
    .unwrap();
    // Signed in to Seerr with an account of its own there; nobody answers at the address.
    let own = swiftly_seerr::SeerrAccess::new("http://127.0.0.1:9", "connect.sid=made-up", &[]);
    a.core.seerr_set(Some(&own));
    drop(a);
    let dir = swiftly_desktop::live_downloads::downloads_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let film = serde_json::json!([{
        "id": "f1", "konto": before.key, "art": "film", "titel": "Film", "laufzeitTicks": 72_000_000_000_i64,
        "container": "mp4", "bytes": 4, "geladen": 4, "stand": "fertig", "gesehen": false,
        "angelegt": 819_650_463.5, "nochAufDemServer": true
    }]);
    std::fs::write(dir.join("liste.json"), film.to_string()).unwrap();
    let films = || {
        swiftly_downloads::load_list(std::fs::read(dir.join("liste.json")).ok().as_deref()).items
    };
    std::fs::write(dir.join(films()[0].file_name()), b"film").unwrap();

    server.moved.store(true, SeqCst);
    server.refuses.store(true, SeqCst);
    let mut a = App::open();
    a.wait("the refusal", |a| !a.core.sign_in_rows().is_empty());
    let row = format!("needs:{}", a.core.sign_in_rows()[0].row_key());
    a.until(&row);
    server.refuses.store(false, SeqCst);
    a.tap(&row);
    a.tap("again");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");

    let after = a.core.active_entry().unwrap();
    assert_eq!((&after.key, &after.server), (&before.key, &before.server));
    let of_mine: Vec<_> = films()
        .into_iter()
        .filter(|f| f.account == after.key)
        .collect();
    assert_eq!(of_mine.len(), 1);
    assert!(dir.join(of_mine[0].file_name()).exists());
    assert_eq!(
        swiftly_settings::KeyValueStore::get(&*a.core.settings, &limit(&after.server)),
        Some(swiftly_settings::Value::Int(8))
    );
    assert!(a.core.sign_in_rows().is_empty());
    let cookie = a.core.seerr_stored().map(|access| access.cookie);
    assert_eq!(cookie.as_deref(), Some("connect.sid=made-up"));
    let seerr = |server: &str| a.core.seerr_password(server, "demo");
    assert_eq!(seerr(&after.server).as_deref(), Some("geheim"));
    assert_eq!(seerr(&server.https()), None, "one place for the password");
    let password = |s: &Service| s.seen().iter().any(|r| r.contains("geheim"));
    assert!(password(&server.new), "signed in where the server is");
    let gave = |r: &String| r.contains("geheim");
    assert_eq!(server.old.seen().iter().filter(|r| gave(r)).count(), 1);

    // What the account changes from now on starts at the kept address and arrives as it was sent.
    let client = a.core.client_for(&a.core.account().unwrap()).unwrap();
    let done = futures_executor::block_on(async {
        client.set_watched("f1", true).await?;
        client.set_watchlist("f1", true).await?;
        client.quick_connect_share("482915").await?;
        client.set_watchlist("f1", false).await
    });
    assert_eq!(done, Ok(()));
    let arrived = |call: &str| server.new.seen().iter().any(|r| r.starts_with(call));
    for call in [
        "POST /UserPlayedItems/f1",
        "POST /UserFavoriteItems/f1",
        "POST /QuickConnect/Authorize",
        "DELETE /UserFavoriteItems/f1",
    ] {
        assert!(arrived(call), "{call}");
    }
}

/// With "any certificate on every host" nothing proves whose server answers at the https address, and the way there is followed
/// without the access: the account goes to the https address, where it works.
#[test]
fn an_unproven_https_address_is_the_one_that_is_kept() {
    if in_child("an_unproven_https_address_is_the_one_that_is_kept") {
        return;
    }
    let server = MovedToHttps::start();
    let core = Core::open().unwrap();
    swiftly_settings::KeyValueStore::set(
        &*core.settings,
        "tls.acceptSelfSigned",
        swiftly_settings::Value::Bool(true),
    )
    .unwrap();
    drop(core);
    let core = Arc::new(Core::open().unwrap());
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(12);
    for (moved, at) in [(false, server.http()), (true, server.https())] {
        server.moved.store(moved, SeqCst);
        let asked = backend.connect(&server.http()).0.recv_timeout(wait);
        assert_eq!(asked.unwrap(), Ok(at.clone()));
        let signed = backend.password("demo", "geheim").0.recv_timeout(wait);
        assert_eq!(signed.unwrap().as_deref(), Ok("demo"));
        assert_eq!(core.active_entry().unwrap().server, at);
    }
}

/// Nobody knew the http address: the account is the one of the https address.
#[test]
fn a_first_sign_in_stays_on_https() {
    if in_child("a_first_sign_in_stays_on_https") {
        return;
    }
    let server = MovedToHttps::start();
    server.moved.store(true, SeqCst);
    let mut a = App::open();
    a.open_who(JELLYFIN, &server.http());
    a.tap("user:u1");
    a.type_into("field:pass", "geheim");
    a.tap("signin");
    a.ends_on_start(ServerKind::Jellyfin, "demo");
    assert_eq!(a.core.active_entry().unwrap().server, server.https());
}

/// A second person on a server that moved meanwhile is on the same server, and the headers typed for the sign-in are kept for it.
#[test]
fn a_second_person_is_on_the_same_server_and_typed_headers_stand_there() {
    if in_child("a_second_person_is_on_the_same_server_and_typed_headers_stand_there") {
        return;
    }
    let server = MovedToHttps::start();
    let core = Arc::new(Core::open().unwrap());
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(12);
    let sign = |user: &str| {
        let at = backend
            .connect(&server.http())
            .0
            .recv_timeout(wait)
            .unwrap();
        let signed = backend
            .password(user, "geheim")
            .0
            .recv_timeout(wait)
            .unwrap();
        assert_eq!(signed.as_deref(), Ok(user));
        at.unwrap()
    };
    assert_eq!(sign("demo"), server.http());
    server.moved.store(true, SeqCst);
    backend.set_headers(&[("X-Gate".into(), "made-up".into())]);
    assert_eq!(sign("gast"), server.https());
    let list = core.accounts_list();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|e| e.server == server.http()), "{list:?}");
    let table = swiftly_settings::KeyValueStore::get(&*core.settings, swiftly_vm::OWN_HEADERS_KEY);
    let Some(swiftly_settings::Value::Str(table)) = table else {
        panic!("no headers are kept");
    };
    assert!(table.contains(&server.http()), "{table}");
}

/// plex.tv is a server of the parent process (the variable has to stand before the child begins); the child tells it here
/// what happened there: `approve` (the code was confirmed in the browser) or `expire` (its time ran out).
fn plex_tv(what: &str) {
    let base = std::env::var("SWIFTLY_PLEX_FIXTURE").unwrap();
    let mut c = std::net::TcpStream::connect(base.trim_start_matches("http://")).unwrap();
    write!(c, "GET /__{what} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let _ = c.read_to_end(&mut Vec::new());
}

#[test]
fn plex_shows_the_code_asks_for_the_pin_and_ends_on_start() {
    if in_child("plex_shows_the_code_asks_for_the_pin_and_ends_on_start") {
        return;
    }
    let mut a = App::open();
    a.tap(PLEX);
    // The code of plex.tv is on the page, with the button that opens plex.tv/link.
    a.until("plexopen");
    a.wait("the code K7QM", |a| {
        let all = a.labels().join("").replace(' ', "");
        all.contains("K7QM")
    });
    // Left and come back: a new code each time, and the one before is no longer waited for.
    for _ in 0..2 {
        a.tap("back");
        a.tap(PLEX);
        a.until("plexopen");
    }
    plex_tv("approve");
    // The profiles of the Plex Home; the protected one asks for its PIN and says when it is wrong.
    a.tap("profile:p2");
    a.until("pinboxes");
    a.s.type_text("0000");
    a.until_text("Die PIN passt nicht");
    a.run(700.0);
    a.s.type_text("1234");
    a.tap("server:plexfx");
    a.ends_on_start(ServerKind::Plex, "Mama");
}

/// A Plex server that is switched off (it takes the connection and never answers): the row says that it is tried, then that
/// it does not answer, and the next click tries again. Before, a click on it showed nothing at all.
#[test]
fn a_plex_server_that_is_off_says_so_and_the_next_click_tries_again() {
    if in_child("a_plex_server_that_is_off_says_so_and_the_next_click_tries_again") {
        return;
    }
    let off = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = off.local_addr().unwrap();
    plex_tv(&format!("server?http://{at}"));
    let mut a = App::open();
    a.tap(PLEX);
    a.until("plexopen");
    plex_tv("approve");
    a.tap("profile:p1");
    a.until("server:plexfx");
    a.until_text("Dein Server \u{b7} im WLAN");
    a.tap("server:plexfx");
    a.until_text("Verbinden\u{2026}");
    a.until_text("Antwortet gerade nicht. Versuch es noch mal.");
    // Switched on again, on the same address.
    drop(off);
    let _on = serve_on(Is::Jellyfin, std::net::TcpListener::bind(at).unwrap());
    a.tap("server:plexfx");
    a.ends_on_start(ServerKind::Plex, "Papa");
}

/// The code ran out: the page says so, "Erneut versuchen" gets a new one, as often as it takes, and the newest signs in.
#[test]
fn an_expired_plex_code_is_replaced_by_a_new_one() {
    if in_child("an_expired_plex_code_is_replaced_by_a_new_one") {
        return;
    }
    let mut a = App::open();
    a.tap(PLEX);
    for _ in 0..2 {
        a.until("plexopen");
        plex_tv("expire");
        a.tap("retry");
    }
    a.until("plexopen");
    plex_tv("approve");
    a.tap("profile:p1");
    a.tap("server:plexfx");
    a.ends_on_start(ServerKind::Plex, "Papa");
}
