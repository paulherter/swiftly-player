//! Where the sessions and headers of the media servers are kept, and what a sign-out clears on the device. What counts
//! is what stands in the files of the settings folder after a restart.
//!
//! Every test runs in a process of its own (the table of the headers is one per process) with a settings folder of its own.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use swiftly_accounts::{Account, add_account, load_bundles, save_bundles};
use swiftly_desktop::live::{Core, image_disk_cache};
use swiftly_desktop::net::{AppTransport, HostHttp};
use swiftly_desktop::suite::Suite;
use swiftly_images::fixture::FixtureImages;
use swiftly_images::{Device, ImageLoader, Priority, Slot, Url};
use swiftly_jellyfin::{OwnHeader, OwnHeaders, ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse};
use swiftly_seerr::SeerrAccess;
use swiftly_settings::{KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};

const HOME: &str = "https://home.example.de";
const AWAY: &str = "https://away.example.de";
const GATE: &str = "made-up-gate-of";
const COOKIE: &str = "connect.sid=made-up-session-of";

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args([
            "--exact",
            &format!("sign_out_traces::{name}"),
            "--nocapture",
        ])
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

fn dir() -> PathBuf {
    std::env::var_os("SWIFTLY_CONFIG_DIR").expect("dir").into()
}

/// A media server that notes who signs out, with which gate header, and can keep the answer back.
#[derive(Default)]
struct Server {
    logouts: Mutex<Vec<(String, Option<String>)>>,
    holds: Mutex<bool>,
    turned: Condvar,
    refuses: Mutex<bool>,
}

impl Server {
    fn hold(&self, on: bool) {
        *self.holds.lock().unwrap() = on;
        self.turned.notify_all();
    }
}

impl HostHttp for Server {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if request.url.path().ends_with("Sessions/Logout") {
            let gate = request
                .headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("X-Gate"))
                .map(|(_, v)| v.clone());
            let host = request.url.host_str().unwrap().to_owned();
            self.logouts.lock().unwrap().push((host, gate));
            let holds = self.holds.lock().unwrap();
            drop(self.turned.wait_while(holds, |on| *on).unwrap());
            return Ok(HttpResponse::new(204, ""));
        }
        let refuses = *self.refuses.lock().unwrap();
        Ok(HttpResponse::new(if refuses { 401 } else { 404 }, "{}"))
    }
}

/// A start of the app over the folder, with `server` instead of a network.
fn start(server: &Arc<Server>) -> Core {
    OwnHeaders::load(None);
    // The process remembers for a second which server is in front.
    std::thread::sleep(Duration::from_millis(1100));
    let mut core = Core::open().expect("core");
    let host: Arc<dyn HostHttp> = Arc::<Server>::clone(server);
    core.net = Arc::new(AppTransport::Host(host, core.runtime_handle()));
    core
}

fn session(who: &str, server: &str) -> Session {
    Session {
        access_token: format!("token-{who}"),
        user_id: who.into(),
        user_name: who.into(),
        server_url: server.into(),
        kind: ServerKind::Jellyfin,
    }
}

fn key(who: &str, server: &str) -> String {
    format!("{server}|{who}")
}

fn gate(server: &str) -> String {
    format!("{GATE}-{}", Url::parse(server).unwrap().host_str().unwrap())
}

fn access(who: &str) -> SeerrAccess {
    let gate = OwnHeader::new("X-Seerr-Gate", &format!("{GATE}-seerr-{who}"));
    SeerrAccess::new(
        "https://seerr.example.de",
        &format!("{COOKIE}-{who}"),
        &[gate],
    )
}

/// The table of the headers as it stands in the settings file.
fn table(servers: &[&str]) -> String {
    let base = |s: &str| format!("{s}:443");
    let all: serde_json::Map<String, serde_json::Value> = servers
        .iter()
        .map(|s| {
            let header = serde_json::json!([{ "name": "X-Gate", "wert": gate(s) }]);
            (base(s), header)
        })
        .collect();
    serde_json::Value::Object(all).to_string()
}

fn json(value: &impl serde::Serialize) -> Value {
    Value::Data(serde_json::to_vec(value).unwrap())
}

/// A settings file from before the first start, with anna and ben at `HOME`, cleo at `AWAY`, written without the app.
fn old_settings() {
    let file = dir().join("settings.json");
    let store = swiftly_settings::JsonFileStore::open(&file).unwrap();
    let set = |k: String, v: Value| store.set(&k, v).unwrap();
    set("net.ownHeaders".into(), Value::Str(table(&[HOME, AWAY])));
    set(format!("seerrOwner|{HOME}"), Value::Str(key("anna", HOME)));
    set(format!("seerr|{HOME}"), json(&access("anna")));
    set(format!("seerrSyncTime|{HOME}"), Value::Double(5.0));
    set(
        format!("seerrParked|{HOME}|{}", key("ben", HOME)),
        json(&access("ben")),
    );
    set(format!("seerrOwner|{AWAY}"), Value::Str(key("cleo", AWAY)));
    set(format!("seerr|{AWAY}"), json(&access("cleo")));
    for server in [HOME, AWAY] {
        let config = serde_json::json!({
            "address": "https://seerr.example.de",
            "headers": [{ "name": "X-Seerr-Gate", "wert": gate(server) }],
            "source": "typed",
        });
        set(format!("seerrServer|{server}"), json(&config));
        set(format!("seerrModus|{server}"), Value::Str("manual".into()));
        set(
            format!("startReihenfolge|{server}"),
            Value::Str(server.into()),
        );
    }
    set("tonSprache".into(), Value::Str("deu".into()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
}

/// Signs everybody in (cleo at the other server); the first of `who` is in front.
fn sign_in(core: &Core, who: &[(&str, &str)]) {
    let mut all = load_bundles(&*core.secrets);
    for (who, server) in who.iter().rev() {
        add_account(&mut all, Account::new(session(who, server)));
    }
    save_bundles(&*core.secrets, &all);
}

const EVERYBODY: [(&str, &str); 3] = [("anna", HOME), ("ben", HOME), ("cleo", AWAY)];

/// Every text the files of the settings folder hold, data in the JSON files decoded, without the pictures.
fn on_disk() -> String {
    fn walk(dir: &Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
                continue;
            }
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            out.push_str(&with_data(&text));
        }
    }
    let mut out = String::new();
    walk(&dir(), &mut out);
    out
}

/// `text` and what its `$data` parts hold.
fn with_data(text: &str) -> String {
    let mut out = text.to_owned();
    for part in text.split("$data").skip(1) {
        let code: String = part
            .chars()
            .skip_while(|c| !c.is_ascii_alphanumeric())
            .take_while(|c| c.is_ascii_alphanumeric() || "+/=".contains(*c))
            .collect();
        let json = format!("{{\"$data\":\"{code}\"}}");
        let value = serde_json::from_str(&json)
            .ok()
            .and_then(|j| swiftly_settings::store::value_from_json(&j));
        if let Some(Value::Data(data)) = value {
            out.push_str(&String::from_utf8_lossy(&data));
        }
    }
    out
}

fn settings_text() -> String {
    with_data(&std::fs::read_to_string(dir().join("settings.json")).unwrap())
}

fn has_gate(server: &str) -> bool {
    OwnHeaders::fields(&Url::parse(server).unwrap()).get("X-Gate") == Some(&gate(server))
}

fn until(what: &str, there: impl Fn() -> bool) {
    let since = Instant::now();
    while !there() {
        assert!(since.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn cookie(core: &Core) -> Option<String> {
    core.seerr_stored().map(|a| a.cookie)
}

/// The first start moves the sessions and headers; nothing is lost and nothing else changes.
#[test]
fn the_first_start_moves_sessions_and_headers_out_of_the_settings_file() {
    if ran_as_child("the_first_start_moves_sessions_and_headers_out_of_the_settings_file") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    assert!(settings_text().contains(GATE) && settings_text().contains(COOKIE));
    for round in 0..2 {
        let core = start(&server);
        if round == 0 {
            sign_in(&core, &EVERYBODY);
        }
        assert!(has_gate(HOME) && has_gate(AWAY), "{round}");
        assert!(core.switch_account(&key("anna", HOME)));
        std::thread::sleep(Duration::from_millis(1100));
        assert_eq!(cookie(&core), Some(format!("{COOKIE}-anna")), "{round}");
        assert!(core.switch_account(&key("ben", HOME)));
        std::thread::sleep(Duration::from_millis(1100));
        assert_eq!(cookie(&core), Some(format!("{COOKIE}-ben")), "{round}");
        assert!(core.settings.get(&format!("seerrServer|{AWAY}")).is_some());
        assert_eq!(
            core.settings.get("tonSprache"),
            Some(Value::Str("deu".into()))
        );
        let file = settings_text();
        assert!(!file.contains(GATE), "{round}: no header");
        assert!(!file.contains(COOKIE), "{round}: no session");
        assert!(file.contains("tonSprache"));
    }
}

/// While the place of the accounts cannot take anything the settings file stays as it was and counts; a later start moves.
#[test]
fn nothing_moves_while_the_protected_place_fails() {
    if ran_as_child("nothing_moves_while_the_protected_place_fails") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    // Neither the file of the secrets nor the one of waiting changes can be read or written.
    let blocked = ["secrets.json", "secrets.json.waiting"].map(|f| dir().join(f));
    for path in &blocked {
        std::fs::create_dir(path).unwrap();
    }
    let core = start(&server);
    assert!(has_gate(HOME) && has_gate(AWAY));
    let kept = || match core.settings.get(&format!("seerr|{HOME}")) {
        Some(Value::Data(d)) => serde_json::from_slice::<SeerrAccess>(&d).ok(),
        _ => None,
    };
    assert_eq!(kept(), Some(access("anna")));
    drop(core);
    assert!(settings_text().contains(&gate(HOME)), "still where it was");
    assert!(settings_text().contains(&format!("{COOKIE}-anna")));
    for path in &blocked {
        std::fs::remove_dir(path).unwrap();
    }
    for _ in 0..2 {
        let core = start(&server);
        assert!(has_gate(HOME) && has_gate(AWAY));
        assert!(core.settings.get(&format!("seerr|{HOME}")).is_some());
        assert!(!settings_text().contains(GATE) && !settings_text().contains(COOKIE));
    }
}

/// The protected place holds the values but cannot be read at this start: that is not "nothing stored", and headers of
/// another server that are set meanwhile join them.
#[test]
fn a_protected_place_that_fails_later_loses_nothing() {
    if ran_as_child("a_protected_place_that_fails_later_loses_nothing") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    drop(start(&server));
    let (path, away) = (dir().join("secrets.json"), dir().join("elsewhere"));
    std::fs::rename(&path, &away).unwrap();
    std::fs::create_dir(&path).unwrap();
    let core = start(&server);
    assert!(!has_gate(HOME), "premise: it cannot be read");
    swiftly_vm::scope_seerr(&*core.settings, &format!("|{HOME}"), &key("ben", HOME));
    assert!(core.settings.keys().contains(&format!("seerr|{HOME}")));
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&away, &path).unwrap();
    until("the headers come back", || has_gate(HOME) && has_gate(AWAY));
    let owner = core.settings.get(&format!("seerrOwner|{HOME}"));
    assert_eq!(owner, Some(Value::Str(key("anna", HOME))));
    assert!(core.settings.get(&format!("seerr|{HOME}")).is_some());
    drop(core);
    let core = start(&server);
    assert!(has_gate(HOME) && has_gate(AWAY));
    assert!(core.settings.get(&format!("seerr|{HOME}")).is_some());
}

/// Only the person may read the settings and what lies beside them, whatever rights the files had.
#[cfg(unix)]
#[test]
fn the_settings_are_readable_by_the_person_only() {
    use std::os::unix::fs::PermissionsExt;
    if ran_as_child("the_settings_are_readable_by_the_person_only") {
        return;
    }
    let mode = |name: &str| {
        let meta = std::fs::metadata(dir().join(name)).expect(name);
        meta.permissions().mode() & 0o777
    };
    old_settings();
    for name in [
        "settings.json.broken-1",
        "settings.json.tmp",
        "library.json",
    ] {
        std::fs::write(dir().join(name), "{}").unwrap();
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(dir().join(name), open).unwrap();
    }
    let core = start(&Arc::default());
    assert_eq!(mode("settings.json.broken-1"), 0o600);
    assert_eq!(mode("library.json"), 0o600);
    assert_eq!(mode("settings.json"), 0o600);
    core.settings
        .set("tonSprache", Value::Str("eng".into()))
        .unwrap();
    assert_eq!(mode("settings.json"), 0o600);
    assert_eq!(mode("secrets.json"), 0o600);
}

fn picture(server: &str, id: &str) -> Url {
    Url::parse(&format!(
        "{server}/Items/{id}/Images/Primary?tag=1&ApiKey=made-up-token"
    ))
    .unwrap()
}

/// Shows a picture of each address, as the pages do, until it is on the disk.
fn show(urls: &[Url]) {
    let plate = image_disk_cache(Device::Mac);
    let loader = ImageLoader::new(
        Arc::new(FixtureImages),
        Some(Arc::clone(&plate)),
        Device::Mac,
    );
    for url in urls {
        let _ = loader.request(url, 300, Priority::Visible);
    }
    loader.settle();
    let _ = loader.poll();
    for url in urls {
        assert!(matches!(loader.known(url), Slot::Ready(_)), "{url}");
        until("on the disk", || is_kept(url));
    }
}

fn is_kept(url: &Url) -> bool {
    let name = swiftly_images::name(url).unwrap();
    dir().join("cache/images").join(name).is_file()
}

/// One of two on a server signs out: only what is theirs goes, and at once. Then the last one there: everything of that
/// server goes, the headers after its answer, and the other server keeps all of its own.
#[test]
fn the_last_account_takes_everything_of_its_server_along() {
    if ran_as_child("the_last_account_takes_everything_of_its_server_along") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let core = start(&server);
    sign_in(&core, &EVERYBODY);
    let (home, away) = (picture(HOME, "film1"), picture(AWAY, "film2"));
    show(&[home.clone(), away.clone()]);
    std::fs::write(dir().join("liste.json"), "[]").unwrap();

    server.hold(true);
    assert!(core.sign_out_account(&key("anna", HOME)));
    assert!(!on_disk().contains(&format!("{COOKIE}-anna")), "at once");
    assert!(on_disk().contains(&format!("{COOKIE}-ben")));
    server.hold(false);
    until("the first answer", || {
        !on_disk().contains("signOutUnfinished")
    });
    assert!(has_gate(HOME), "ben still needs them");
    assert!(is_kept(&home));
    std::thread::sleep(Duration::from_millis(1100));
    assert!(core.switch_account(&key("ben", HOME)));
    assert_eq!(cookie(&core), Some(format!("{COOKIE}-ben")));

    server.hold(true);
    assert!(core.sign_out_account(&key("ben", HOME)));
    let left = on_disk();
    assert!(!left.contains(&format!("{COOKIE}-ben")), "at once");
    assert!(!left.contains(&format!("seerrServer|{HOME}")));
    until("the sign-out reaches the server", || {
        server.logouts.lock().unwrap().len() == 2
    });
    assert!(has_gate(HOME), "the sign-out itself needs them");
    let asked = server.logouts.lock().unwrap().clone();
    let through = ("home.example.de".to_owned(), Some(gate(HOME)));
    assert_eq!(asked, [through.clone(), through]);
    server.hold(false);
    until("the headers go", || !has_gate(HOME));
    until("the rest", || !on_disk().contains("signOutUnfinished"));
    assert!(!is_kept(&home));

    let left = on_disk();
    assert!(!left.contains(&gate(HOME)));
    assert!(has_gate(AWAY) && is_kept(&away));
    assert!(left.contains(&gate(AWAY)) && left.contains(&format!("{COOKIE}-cleo")));
    let core = {
        drop(core);
        start(&server)
    };
    assert!(!has_gate(HOME) && has_gate(AWAY));
    assert_eq!(cookie(&core), Some(format!("{COOKIE}-cleo")));
    let order = core.settings.get(&format!("startReihenfolge|{HOME}"));
    assert_eq!(order, Some(Value::Str(HOME.into())), "a setting stays");
    assert!(dir().join("liste.json").is_file(), "the downloads stay");
}

/// What Seerr answered goes with the person it answered, and nobody else's: anna and ben share a server, cleo is at another one, and
/// somebody signed out with an earlier version.
#[test]
fn a_sign_out_takes_the_seerr_answers_of_that_person_only() {
    if ran_as_child("a_sign_out_takes_the_seerr_answers_of_that_person_only") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let core = start(&server);
    sign_in(&core, &EVERYBODY);
    let cache = core.host().cache.expect("cache");
    let stash = |cookie: &str| {
        swiftly_vm::SeerrStash::for_connection(cache.clone(), "https://seerr.example.de", cookie)
    };
    // A Swiftly Engine knows an account by its token.
    let names = |who: &str| {
        [
            format!("{COOKIE}-{who}"),
            format!("connect.sid=token-{who}"),
        ]
    };
    let has = |who: &str| names(who).map(|c| stash(&c).get("movie/9").is_some());
    let everybody = ["anna", "ben", "cleo", "gone"];
    for cookie in everybody.iter().flat_map(|who| names(who)) {
        stash(&cookie).put("movie/9", b"{}");
    }
    let (yes, no) = ([true; 2], [false; 2]);
    let on_its_way = stash(&format!("{COOKIE}-anna"));
    server.hold(true);
    assert!(core.sign_out_account(&key("anna", HOME)));
    assert_eq!(everybody.map(has), [no, yes, yes, no], "before any answer");
    on_its_way.put("movie/9", b"{}");
    assert_eq!(has("anna"), no, "late");
    server.hold(false);
    assert!(core.sign_out_account(&key("ben", HOME)));
    assert!(core.sign_out_account(&key("cleo", AWAY)));
    assert_eq!(everybody.map(has), [no; 4]);
    until("the rest", || !on_disk().contains("signOutUnfinished"));
}

/// The stash of `who` at the one Seerr; a Swiftly Engine knows an account by its token.
fn answers(cache: &swiftly_vm::ViewCache, who: &str) -> Arc<dyn swiftly_seerr::BodyStash> {
    swiftly_vm::SeerrStash::for_connection(
        cache.clone(),
        "https://seerr.example.de",
        &format!("connect.sid=token-{who}"),
    )
}

fn opened(core: Core) -> Suite {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    Suite::new_live(env, Cx::deterministic(), Arc::new(core))
}

/// The last account left with an earlier version: the app opens on the sign-in, and what Seerr answered goes all the same.
#[test]
fn a_start_with_nobody_signed_in_takes_the_seerr_answers_left_behind() {
    if ran_as_child("a_start_with_nobody_signed_in_takes_the_seerr_answers_left_behind") {
        return;
    }
    let core = start(&Arc::default());
    assert!(core.account().is_none(), "premise");
    let cache = core.host().cache.expect("cache");
    answers(&cache, "gone").put("movie/9", b"{}");
    assert!(answers(&cache, "gone").get("movie/9").is_some(), "premise");
    let _suite = opened(core);
    until("the answers go", || {
        answers(&cache, "gone").get("movie/9").is_none()
    });
}

/// The sign-in also opens while the accounts cannot be read. That is not nobody: anna is still here.
#[test]
fn a_start_with_unreadable_accounts_keeps_the_seerr_answers() {
    if ran_as_child("a_start_with_unreadable_accounts_keeps_the_seerr_answers") {
        return;
    }
    let server = Arc::new(Server::default());
    let core = start(&server);
    sign_in(&core, &[("anna", HOME)]);
    let cache = core.host().cache.expect("cache");
    answers(&cache, "anna").put("movie/9", b"{}");
    drop((core, cache));
    let path = dir().join("secrets.json");
    std::fs::rename(&path, dir().join("elsewhere")).unwrap();
    std::fs::create_dir(&path).unwrap();
    let core = start(&server);
    assert!(load_bundles(&*core.secrets).any_unreadable(), "premise");
    assert!(core.account().is_none(), "premise");
    let cache = core.host().cache.expect("cache");
    let _suite = opened(core);
    // Long enough for the clean-up of the test above.
    std::thread::sleep(Duration::from_secs(2));
    assert!(answers(&cache, "anna").get("movie/9").is_some());
}

/// The app ends while the server has not answered yet: the next start finishes.
#[test]
fn a_sign_out_the_app_did_not_finish_is_finished_at_the_next_start() {
    if ran_as_child("a_sign_out_the_app_did_not_finish_is_finished_at_the_next_start") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let core = start(&server);
    sign_in(&core, &EVERYBODY[2..]);
    show(&[picture(AWAY, "film2")]);
    server.hold(true);
    assert!(core.sign_out_account(&key("cleo", AWAY)));
    until("the sign-out reaches the server", || {
        !server.logouts.lock().unwrap().is_empty()
    });
    assert!(has_gate(AWAY) && on_disk().contains(&gate(AWAY)));
    drop(core);

    let core = start(&Arc::default());
    assert!(!has_gate(AWAY));
    let left = on_disk();
    assert!(!left.contains(&gate(AWAY)) && !left.contains(&format!("{COOKIE}-cleo")));
    assert!(!left.contains("signOutUnfinished"));
    assert!(!is_kept(&picture(AWAY, "film2")));
    // Nobody signed out of the other server.
    assert!(has_gate(HOME) && left.contains(&format!("{COOKIE}-anna")));
    drop(core);
    server.hold(false);
}

/// Signed in again before the server had answered: the headers are the new sign-in's.
#[test]
fn a_new_sign_in_keeps_the_headers() {
    if ran_as_child("a_new_sign_in_keeps_the_headers") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let core = start(&server);
    sign_in(&core, &EVERYBODY[2..]);
    server.hold(true);
    assert!(core.sign_out_account(&key("cleo", AWAY)));
    sign_in(&core, &EVERYBODY[2..]);
    server.hold(false);
    until("the answer", || !on_disk().contains("signOutUnfinished"));
    assert!(has_gate(AWAY));
    drop(core);
    let _core = start(&server);
    assert!(has_gate(AWAY));
}

/// anna's sign-in ran out and ben takes the place at the same server: he has nothing of her Seerr, she has it again when she is
/// back. Once the last one signs out, her password for Seerr goes as well.
#[test]
fn a_refused_account_keeps_its_seerr_to_itself() {
    if ran_as_child("a_refused_account_keeps_its_seerr_to_itself") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let core = start(&server);
    core.settings
        .remove(&format!("seerrParked|{HOME}|{}", key("ben", HOME)))
        .unwrap();
    sign_in(&core, &[("anna", HOME)]);
    core.seerr_password_remember(HOME, "anna", "made-up-word");
    core.seerr_password_remember(AWAY, "cleo", "made-up-word");
    assert_eq!(cookie(&core), Some(format!("{COOKIE}-anna")));

    let refuse = || {
        let mut all = load_bundles(&*core.secrets);
        assert!(swiftly_accounts::sign_out_revoked(&mut all, &key("anna", HOME)).is_some());
        save_bundles(&*core.secrets, &all);
        // Which server is in front is remembered for a second.
        std::thread::sleep(Duration::from_millis(1100));
    };
    refuse();
    assert_eq!(cookie(&core), None, "nobody is signed in");
    sign_in(&core, &[("ben", HOME)]);
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(cookie(&core), None, "ben has no Seerr");
    assert_eq!(core.seerr_password(HOME, "ben"), None);
    sign_in(&core, &[("anna", HOME)]);
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(cookie(&core), Some(format!("{COOKIE}-anna")));

    refuse();
    assert!(core.seerr_password(HOME, "anna").is_some());
    assert!(core.sign_out_account(&key("ben", HOME)));
    until("the password goes", || {
        core.seerr_password(HOME, "anna").is_none()
    });
    until("the headers go", || !has_gate(HOME));
    until("her session goes", || {
        !on_disk().contains(&format!("{COOKIE}-anna"))
    });
    assert!(core.seerr_password(AWAY, "cleo").is_some());
}

/// The server refuses the sign-in: "sign in again" needs the headers, now and after a restart.
#[test]
fn a_refused_account_keeps_the_headers() {
    if ran_as_child("a_refused_account_keeps_the_headers") {
        return;
    }
    let server = Arc::new(Server::default());
    old_settings();
    let mut core = start(&server);
    // The watch on refused tokens is part of the transport `Core::open` builds.
    core.net = {
        let host: Arc<dyn HostHttp> = Arc::<Server>::clone(&server);
        let secrets = Arc::clone(&core.secrets);
        Arc::new(AppTransport::Watched(
            Box::new(AppTransport::Host(host, core.runtime_handle())),
            Arc::new(move |_| {
                let mut all = load_bundles(&*secrets);
                let key = key("cleo", AWAY);
                assert!(swiftly_accounts::sign_out_revoked(&mut all, &key).is_some());
                save_bundles(&*secrets, &all);
            }),
        ))
    };
    sign_in(&core, &[("cleo", AWAY), ("dora", HOME)]);
    *server.refuses.lock().unwrap() = true;
    core.check_session();
    until("refused", || core.accounts_list().len() == 1);
    assert!(has_gate(AWAY));
    // Also when somebody signs out of another server meanwhile.
    assert!(core.sign_out_account(&key("dora", HOME)));
    until("the other server", || !has_gate(HOME));
    assert!(has_gate(AWAY));
    drop(core);
    let core = start(&server);
    assert_eq!(core.sign_in_rows().len(), 1);
    assert!(has_gate(AWAY));
}

/// `konten.json` as the app before this one wrote it; the first of `who` is in front. Only on Linux and Windows is there
/// such an app whose files are taken over (`legacy_import`).
#[cfg(not(target_os = "macos"))]
fn old_accounts(who: &[(&str, &str)]) -> String {
    let all: Vec<_> = who
        .iter()
        .map(|(who, server)| {
            serde_json::json!({
                "accessToken": format!("token-{who}"), "userID": who, "userName": who, "serverURL": server,
            })
        })
        .collect();
    serde_json::json!({ "konten": all, "aktiveKennung": who[0].0 }).to_string()
}

#[cfg(not(target_os = "macos"))]
fn put(name: &str, text: &str) {
    std::fs::write(dir().join(name), text).unwrap();
}

#[cfg(not(target_os = "macos"))]
fn text_of(name: &str) -> Option<String> {
    std::fs::read_to_string(dir().join(name)).ok()
}

#[cfg(not(target_os = "macos"))]
fn signed_in(core: &Core) -> Vec<String> {
    core.accounts_list().into_iter().map(|e| e.key).collect()
}

/// The app before this one ran beside it, after its first start: its files were never taken over. Who signs out here does not
/// come back out of them, also when the app ends before it could change them. The others there still come over.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_signed_out_account_does_not_come_back_from_the_old_app() {
    if ran_as_child("a_signed_out_account_does_not_come_back_from_the_old_app") {
        return;
    }
    let server = Arc::new(Server::default());
    let core = start(&server);
    let old = old_accounts(&EVERYBODY);
    put("konten.json", &old);
    sign_in(&core, &EVERYBODY[2..]);
    server.hold(true);
    assert!(core.sign_out_account(&key("cleo", AWAY)));
    // As if the app had ended right after the account was gone.
    put("konten.json", &old);
    drop(core);
    let core = start(&Arc::default());
    server.hold(false);
    assert_eq!(signed_in(&core), [key("anna", HOME), key("ben", HOME)]);
    let left = text_of("konten.json").unwrap();
    assert!(!left.contains("token-cleo") && left.contains("token-anna"));
}

/// The files of the app before this one hold the same sign-ins: they go with the account, everything else there stays.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_sign_out_clears_the_files_of_the_old_app() {
    if ran_as_child("a_sign_out_clears_the_files_of_the_old_app") {
        return;
    }
    let server = Arc::new(Server::default());
    put("konten.json", &old_accounts(&EVERYBODY));
    let session = serde_json::to_string(&access("anna")).unwrap();
    put("seerr.json", &session);
    put("eigenkoepfe.json", &table(&[HOME, AWAY]));
    put("konten.plex.json", "{ damaged");
    // The downloads with their list, and the settings.
    let stays = [
        ("downloads.json", "[ ]"),
        ("wahlen.json", r#"{ "a" : 1 }"#),
        ("support.json", "{ }"),
        (
            "server.json",
            r#"{ "serverURL" : "https://home.example.de" }"#,
        ),
        ("Downloads/anna-film.mkv", "a film"),
        ("konten.plex.json", "{ damaged"),
    ];
    std::fs::create_dir(dir().join("Downloads")).unwrap();
    for (name, text) in stays {
        put(name, text);
    }
    #[cfg(unix)]
    for name in ["konten.json", "seerr.json", "eigenkoepfe.json"] {
        use std::os::unix::fs::PermissionsExt;
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(dir().join(name), open).unwrap();
    }
    let core = start(&server);
    assert_eq!(signed_in(&core).len(), 3, "taken over");
    #[cfg(unix)]
    for name in ["konten.json", "seerr.json", "eigenkoepfe.json"] {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir().join(name)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
    }
    assert_eq!(cookie(&core), Some(format!("{COOKIE}-anna")));

    assert!(core.sign_out_account(&key("anna", HOME)));
    let accounts = text_of("konten.json").unwrap();
    assert!(!accounts.contains("token-anna"));
    assert!(accounts.contains("token-ben") && accounts.contains("token-cleo"));
    assert_eq!(text_of("seerr.json"), None);
    until("the answer", || !on_disk().contains("signOutUnfinished"));
    assert!(
        text_of("eigenkoepfe.json").unwrap().contains(&gate(HOME)),
        "ben needs them"
    );

    assert!(core.sign_out_account(&key("ben", HOME)));
    until("the answer", || !on_disk().contains("signOutUnfinished"));
    let headers = text_of("eigenkoepfe.json").unwrap();
    assert!(!headers.contains(&gate(HOME)) && headers.contains(&gate(AWAY)));
    assert!(text_of("konten.json").unwrap().contains("token-cleo"));

    assert!(core.sign_out_account(&key("cleo", AWAY)));
    until("the answer", || !on_disk().contains("signOutUnfinished"));
    let left = on_disk();
    assert!(!left.contains("token-") && !left.contains(GATE) && !left.contains(COOKIE));
    for (name, text) in stays {
        assert_eq!(text_of(name).as_deref(), Some(text), "{name}");
    }
    drop(core);
    assert!(signed_in(&start(&server)).is_empty());
}
