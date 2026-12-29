//! F-405: the settings sync and a switch of the profile, with the sync thread of the app (`settings_run::start_sync`) over a
//! server that keeps one document per profile. What counts is what was written into whose document.
//!
//! Every test runs in a process of its own (the sync thread starts once per process) with a settings folder of its own.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use swiftly_accounts::{Account, add_account, load_bundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::live_play::SettingsMemory;
use swiftly_desktop::net::{AppTransport, HostHttp};
use swiftly_desktop::settings_screen::Mem;
use swiftly_desktop::{seerr_start, settings_run};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_model::switches;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, Method, MockTransport};
use swiftly_settings::sync::{ENTRIES, Kind, NEVER_INHERITED, Owner, SyncValue, apply_to_store};
use swiftly_settings::{JsonFileStore, KeyValueStore, Settings, Value};
use swiftly_vm::{TrackMemoryStore as _, load_core_switches, synced_values};

const MEDIA: &str = "https://media.example.de";
const ANNA: &str = "anna";
const BEN: &str = "ben";
const CARLA: &str = "carla";
/// Longer than the look of the loop, its wait after a change and the exchange together; shorter than its poll.
const QUIET: Duration = Duration::from_secs(4);

type Doc = BTreeMap<String, String>;

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let test = format!("profile_switch_sync::{name}");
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

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

#[derive(Default)]
struct State {
    docs: BTreeMap<String, Doc>,
    /// Every write in order: whose document, and all of it.
    writes: Vec<(String, Doc)>,
    reads: Vec<String>,
    offline: bool,
    /// The next request of this profile with this method waits until it is let go.
    hold: Option<(&'static str, Method)>,
    held: bool,
}

/// A media server that keeps one display-preferences document per profile.
#[derive(Default)]
struct Server {
    state: Mutex<State>,
    turned: Condvar,
}

impl HostHttp for Server {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if !request.url.path().contains("DisplayPreferences/") {
            return Ok(HttpResponse::new(404, "{}"));
        }
        let user = request
            .url
            .query_pairs()
            .find(|(k, _)| k == "userId")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        let mut state = self.state.lock().unwrap();
        let mine = |s: &State| {
            s.hold
                .as_ref()
                .is_some_and(|(who, method)| *who == user && *method == request.method)
        };
        if mine(&state) {
            state.held = true;
            state = self.turned.wait_while(state, |s| mine(s)).unwrap();
        }
        if state.offline {
            return Err(ErrorKind::Network { code: -1009 });
        }
        if let Some(body) = &request.body {
            let all: serde_json::Value = serde_json::from_slice(body).unwrap();
            let doc: Doc = serde_json::from_value(all["CustomPrefs"].clone()).unwrap();
            state.writes.push((user.clone(), doc.clone()));
            state.docs.insert(user, doc);
            return Ok(HttpResponse::new(204, ""));
        }
        let doc = state.docs.get(&user).cloned().unwrap_or_default();
        state.reads.push(user);
        let body = serde_json::json!({ "CustomPrefs": doc }).to_string();
        Ok(HttpResponse::new(200, body))
    }
}

/// The app on one device: anna and ben are signed in on the same server.
struct Device {
    core: Arc<Core>,
    server: Arc<Server>,
    kind: ServerKind,
    _rt: tokio::runtime::Runtime,
}

fn key(who: &str) -> String {
    format!("{MEDIA}|{who}")
}

fn until(what: &str, limit: Duration, there: impl Fn() -> bool) {
    let since = Instant::now();
    while !there() {
        assert!(since.elapsed() < limit, "not within {limit:?}: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

const SOON: Duration = Duration::from_secs(10);

impl Device {
    /// Anna and ben are signed in, anna last. Nothing is stored, nobody is in front yet and no sync runs.
    fn bare() -> Device {
        Device::bare_at(ServerKind::Jellyfin)
    }

    /// [`Self::bare`] on a server of this kind.
    fn bare_at(kind: ServerKind) -> Device {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("runtime");
        let server = Arc::new(Server::default());
        let mut core = Core::open_with(Some(MockTransport::new())).expect("core");
        let host: Arc<dyn HostHttp> = Arc::<Server>::clone(&server);
        core.net = Arc::new(AppTransport::Host(host, rt.handle().clone()));
        let d = Device {
            core: Arc::new(core),
            server,
            kind,
            _rt: rt,
        };
        d.sign_in(BEN);
        d.sign_in(ANNA);
        d
    }

    /// Both profiles have values of their own, here and on the server, and nothing waits. Anna is in front.
    fn open() -> Device {
        let d = Device::bare();
        d.front(ANNA);
        settings_run::start_sync(Arc::clone(&d.core));
        d.read_by(ANNA, 0);
        d.set("vorSek", Value::Int(45));
        d.set("tonSprache", Value::Str(ANNA.into()));
        d.until_doc(ANNA, "tonSprache", ANNA);
        d.visit(BEN);
        d.set("vorSek", Value::Int(10));
        d.set("tonSprache", Value::Str(BEN.into()));
        d.until_doc(BEN, "tonSprache", BEN);
        d.visit(ANNA);
        std::thread::sleep(QUIET);
        assert_eq!(d.doc(ANNA, "vorSek").as_deref(), Some("45"), "premise");
        assert_eq!(d.doc(BEN, "vorSek").as_deref(), Some("10"), "premise");
        assert_eq!(d.now("vorSek"), Some(Value::Int(45)), "premise");
        d.server.state.lock().unwrap().writes.clear();
        d
    }

    fn sign_in(&self, who: &str) {
        let mut all = load_bundles(&*self.core.secrets);
        add_account(
            &mut all,
            Account::new(Session {
                access_token: format!("token-{who}"),
                user_id: who.into(),
                user_name: who.into(),
                server_url: MEDIA.into(),
                kind: self.kind,
            }),
        );
        save_bundles(&*self.core.secrets, &all);
    }

    /// The person picks a profile; the pages of the app are built for it.
    fn front(&self, who: &str) {
        assert!(self.core.switch_account(&key(who)), "{who}");
        seerr_start::start(&self.core);
    }

    /// [`Self::front`], and the first run for the profile has asked the server.
    fn visit(&self, who: &str) {
        let before = self.reads(who);
        self.front(who);
        self.read_by(who, before);
    }

    fn reads(&self, who: &str) -> usize {
        let state = self.server.state.lock().unwrap();
        state.reads.iter().filter(|r| *r == who).count()
    }

    fn read_by(&self, who: &str, before: usize) {
        until(&format!("a read for {who}"), SOON, || {
            self.reads(who) > before
        });
        // The answer is taken over.
        std::thread::sleep(Duration::from_millis(700));
    }

    /// What the pages show, and what a row of the settings writes.
    fn now(&self, name: &str) -> Option<Value> {
        self.core.settings.get(name)
    }

    fn set(&self, name: &str, value: Value) {
        self.core.settings.set(name, value).unwrap();
    }

    fn doc(&self, who: &str, name: &str) -> Option<String> {
        let state = self.server.state.lock().unwrap();
        state
            .docs
            .get(who)?
            .get(&format!("swiftly.{name}"))
            .cloned()
    }

    fn until_doc(&self, who: &str, name: &str, value: &str) {
        until(&format!("{name}={value} for {who}"), SOON, || {
            self.doc(who, name).as_deref() == Some(value)
        });
    }

    /// Another device of `who` changed a setting just now. `with_time`: it also wrote when this one setting changed; older
    /// versions of the app do not.
    fn other_device(&self, who: &str, name: &str, value: &str, with_time: bool) {
        let mut state = self.server.state.lock().unwrap();
        let doc = state.docs.get_mut(who).unwrap();
        let now = now_ms().to_string();
        doc.insert(format!("swiftly.{name}"), value.into());
        doc.insert("swiftly.changed".into(), now.clone());
        doc.remove(&format!("swiftly.{name}.t"));
        if with_time {
            doc.insert(format!("swiftly.{name}.t"), now);
        }
    }

    fn hold(&self, who: &'static str, method: Method) {
        let mut state = self.server.state.lock().unwrap();
        state.held = false;
        state.hold = Some((who, method));
    }

    fn until_held(&self, limit: Duration) {
        until("the request that waits", limit, || {
            self.server.state.lock().unwrap().held
        });
    }

    fn let_go(&self) {
        self.server.state.lock().unwrap().hold = None;
        self.server.turned.notify_all();
    }

    fn offline(&self, on: bool) {
        self.server.state.lock().unwrap().offline = on;
    }

    /// No write carried a value of somebody else: anna's audio language is "anna" and ben's "ben", and skipping forward
    /// was only ever set to `annas` and `bens`.
    fn assert_nothing_mixed(&self, annas: &[&str], bens: &[&str]) {
        let state = self.server.state.lock().unwrap();
        for (who, doc) in &state.writes {
            let skips = match who.as_str() {
                ANNA => annas,
                BEN => bens,
                _ => &[][..],
            };
            for (name, value) in doc {
                match name.as_str() {
                    "swiftly.tonSprache" => assert_eq!(value, who, "{who}: {doc:?}"),
                    "swiftly.vorSek" => {
                        assert!(skips.contains(&value.as_str()), "{who}: {doc:?}");
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The accounts of a Swiftly Engine lie in the Jellyfin bundle: they stay what they are in the list, and their settings go to
/// the server and come from it like everywhere else.
#[test]
fn a_swiftly_engine_syncs_the_settings() {
    if ran_as_child("a_swiftly_engine_syncs_the_settings") {
        return;
    }
    let d = Device::bare_at(ServerKind::Swiftly);
    d.front(ANNA);
    let list = d.core.accounts_list();
    assert_eq!(list.len(), 2);
    for e in &list {
        assert_eq!(e.kind, ServerKind::Swiftly);
        // Settings and downloads hang on these two: the same as before the list knew the kind.
        assert_eq!(e.key, key(&e.name));
        assert_eq!(e.suffix, format!("|{MEDIA}"));
        assert!(e.kind.is_jellyfin_wire(), "the settings sync asks for it");
    }
    settings_run::start_sync(Arc::clone(&d.core));
    d.read_by(ANNA, 0);
    d.set("tonSprache", Value::Str(ANNA.into()));
    d.until_doc(ANNA, "tonSprache", ANNA);
    d.visit(BEN);
    d.set("tonSprache", Value::Str(BEN.into()));
    d.until_doc(BEN, "tonSprache", BEN);
    d.visit(ANNA);
    assert_eq!(d.now("tonSprache"), Some(Value::Str(ANNA.into())));
}

/// Nobody changed anything: nothing is written, not even the same values with a new change time.
#[test]
fn there_and_back_writes_nothing() {
    if ran_as_child("there_and_back_writes_nothing") {
        return;
    }
    let d = Device::open();
    for (who, skip) in [(BEN, 10), (ANNA, 45), (BEN, 10), (ANNA, 45)] {
        d.visit(who);
        std::thread::sleep(QUIET);
        assert_eq!(d.now("vorSek"), Some(Value::Int(skip)), "{who}");
        assert_eq!(d.now("tonSprache"), Some(Value::Str(who.into())), "{who}");
    }
    let state = d.server.state.lock().unwrap();
    assert!(state.writes.is_empty(), "{:?}", state.writes);
}

/// F-411: the core keeps the delete lock itself. It is the one of the profile in front, without a visit to the settings page,
/// after a switch as well as when it comes from another device.
#[test]
fn the_delete_lock_is_the_one_of_the_profile_in_front() {
    if ran_as_child("the_delete_lock_is_the_one_of_the_profile_in_front") {
        return;
    }
    let locked = || !swiftly_vm::delete_offered(true);
    let d = Device::open();
    assert!(!locked(), "premise");
    d.other_device(BEN, "loeschenSperren", "true", true);
    d.visit(BEN);
    until("ben's lock from his other device", SOON, locked);
    d.front(ANNA);
    until("anna has no lock", Duration::from_secs(2), || !locked());
    d.offline(true);
    d.front(BEN);
    until(
        "ben's lock without a server",
        Duration::from_secs(2),
        locked,
    );
}

/// Two different values for every setting that belongs to the profile, from the one list of the core: a setting that is added
/// there is checked here by itself.
fn every_value(who: &str) -> Doc {
    let first = who == ANNA;
    let n = if first { 11 } else { 22 };
    ENTRIES
        .iter()
        .filter(|e| e.owner == Owner::Profile)
        .map(|e| {
            let text = match e.kind {
                Kind::Bool => first.to_string(),
                Kind::Int => n.to_string(),
                Kind::Text => format!("v{n}"),
                // Numbers as text: the closed Seerr hints keep nothing else.
                Kind::List => format!("[\"{n}\"]"),
                Kind::Json => format!("{{\"title\":\"v{n}\"}}"),
            };
            (e.name.to_owned(), text)
        })
        .collect()
}

/// The switches the core keeps itself. `swiftly-vm` has a test that every one of them is loaded from the settings.
fn held_by_the_core() -> [bool; 5] {
    [
        switches::hides_empty_series(),
        switches::server_delete_locked(),
        switches::shows_missing_episodes(),
        switches::episode_images_in_lists(),
        switches::landscape_collections(),
    ]
}

/// Every setting is `want`, and what the core keeps is what it would read after a new start.
fn assert_settings(core: &Core, want: &Doc, when: &str) {
    let now: Doc = synced_values(&*core.settings, &core.seerr_suffix())
        .into_iter()
        .collect();
    assert_eq!(&now, want, "{when}");
    let used = held_by_the_core();
    load_core_switches(&Settings::new(Mem::shared(
        Arc::clone(&core.settings) as Arc<dyn KeyValueStore>
    )));
    assert_eq!(used, held_by_the_core(), "{when}: the core's own switches");
}

/// A new start of the app over the same folder, without a server: a process that knows nothing yet, so the core's switches
/// are turned round first.
fn restarted(core: &Core) -> Core {
    let [empty, lock, missing, pictures, landscape] = held_by_the_core();
    switches::set_hide_empty_series(!empty);
    switches::set_server_delete_locked(!lock);
    switches::set_show_missing_episodes(!missing);
    switches::set_episode_images_in_lists(!pictures);
    switches::set_landscape_collections(!landscape);
    let mut next = Core::open_with(Some(MockTransport::new())).expect("core");
    next.net = Arc::clone(&core.net);
    next
}

/// Every setting of the profile follows it: from another device, there and back without a server, and after a new start.
#[test]
fn every_setting_is_the_one_of_the_profile_in_front() {
    if ran_as_child("every_setting_is_the_one_of_the_profile_in_front") {
        return;
    }
    let d = Device::open();
    for who in [ANNA, BEN] {
        for (name, text) in every_value(who) {
            d.other_device(who, &name, &text, true);
        }
    }
    for who in [BEN, ANNA] {
        d.visit(who);
        until(&format!("all of {who}"), SOON, || {
            let now = synced_values(&*d.core.settings, &d.core.seerr_suffix());
            now.into_iter().collect::<Doc>() == every_value(who)
        });
        std::thread::sleep(QUIET);
        assert_settings(
            &d.core,
            &every_value(who),
            &format!("{who} from the server"),
        );
    }
    d.offline(true);
    for who in [BEN, ANNA, BEN, ANNA, BEN] {
        d.front(who);
        assert_settings(&d.core, &every_value(who), &format!("{who} in front"));
        let next = restarted(&d.core);
        assert_settings(
            &next,
            &every_value(who),
            &format!("{who} after a new start"),
        );
    }
    let state = d.server.state.lock().unwrap();
    for (who, doc) in &state.writes {
        for (name, text) in every_value(who) {
            assert_eq!(doc.get(&format!("swiftly.{name}")), Some(&text), "{who}");
        }
    }
}

/// F-395: the update from 1.1.0, where every setting applied to the whole device. Both profiles keep every one of them; only
/// the way to Seerr and DroppedNeedle stays with the profile in front.
#[test]
fn after_110_every_setting_is_there_for_both_profiles() {
    if ran_as_child("after_110_every_setting_is_there_for_both_profiles") {
        return;
    }
    let d = Device::bare();
    d.offline(true);
    let old = every_value(ANNA);
    let values = old
        .iter()
        .map(|(name, text)| {
            let entry = ENTRIES.iter().find(|e| e.name == name).unwrap();
            (name.clone(), SyncValue::decode(text, entry.kind).unwrap())
        })
        .collect();
    apply_to_store(&*d.core.settings, &format!("|{MEDIA}"), &values).unwrap();
    let mut bens = old.clone();
    bens.retain(|name, _| !NEVER_INHERITED.contains(&name.as_str()));
    let core = restarted(&d.core);
    for who in [ANNA, BEN, ANNA, BEN] {
        assert!(core.switch_account(&key(who)), "{who}");
        let core = Arc::new(restarted(&core));
        seerr_start::start(&core);
        let want = if who == ANNA { &old } else { &bens };
        assert_settings(&core, want, &format!("{who} after the update"));
    }
}

fn a_newer_value_stays(with_time: bool) {
    let d = Device::open();
    d.other_device(ANNA, "vorSek", "60", with_time);
    d.visit(BEN);
    std::thread::sleep(QUIET);
    assert_eq!(d.doc(ANNA, "vorSek").as_deref(), Some("60"));
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    d.front(ANNA);
    until("the newer value here", SOON, || {
        d.now("vorSek") == Some(Value::Int(60))
    });
    std::thread::sleep(QUIET);
    assert_eq!(d.doc(ANNA, "vorSek").as_deref(), Some("60"));
    d.assert_nothing_mixed(&["60"], &["10"]);
}

#[test]
fn a_newer_value_of_another_device_stays() {
    if ran_as_child("a_newer_value_of_another_device_stays") {
        return;
    }
    a_newer_value_stays(true);
}

#[test]
fn a_newer_value_of_an_older_version_stays() {
    if ran_as_child("a_newer_value_of_an_older_version_stays") {
        return;
    }
    a_newer_value_stays(false);
}

#[test]
fn a_change_right_before_the_switch_reaches_its_own_profile() {
    if ran_as_child("a_change_right_before_the_switch_reaches_its_own_profile") {
        return;
    }
    let d = Device::open();
    d.set("vorSek", Value::Int(50));
    d.visit(BEN);
    d.until_doc(ANNA, "vorSek", "50");
    std::thread::sleep(QUIET);
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    assert_eq!(d.doc(BEN, "vorSek").as_deref(), Some("10"));
    d.visit(ANNA);
    assert_eq!(d.now("vorSek"), Some(Value::Int(50)));
    d.assert_nothing_mixed(&["50"], &["10"]);
}

/// The last run for anna waits for the server while ben already uses the app: the pages show ben's values, and a
/// change made there is ben's.
#[test]
fn the_next_profile_has_its_values_while_the_one_before_still_syncs() {
    if ran_as_child("the_next_profile_has_its_values_while_the_one_before_still_syncs") {
        return;
    }
    let d = Device::open();
    d.set("vorSek", Value::Int(50));
    d.hold(ANNA, Method::Get);
    d.front(BEN);
    d.until_held(SOON);
    let shown = d.now("vorSek");
    d.set("zurueckSek", Value::Int(30));
    d.let_go();
    d.until_doc(ANNA, "vorSek", "50");
    std::thread::sleep(QUIET);
    assert_eq!(shown, Some(Value::Int(10)), "ben sees anna's value");
    assert_eq!(d.doc(ANNA, "zurueckSek"), None, "ben's change went to anna");
    assert_eq!(d.doc(BEN, "zurueckSek").as_deref(), Some("30"));
    assert_eq!(d.now("zurueckSek"), Some(Value::Int(30)));
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    d.assert_nothing_mixed(&["50"], &["10"]);
}

#[test]
fn a_switch_while_a_write_is_on_its_way() {
    if ran_as_child("a_switch_while_a_write_is_on_its_way") {
        return;
    }
    let d = Device::open();
    d.hold(ANNA, Method::Post);
    d.set("vorSek", Value::Int(50));
    d.until_held(SOON);
    d.front(BEN);
    d.set("zurueckSek", Value::Int(30));
    // Longer than a look of the loop.
    std::thread::sleep(Duration::from_secs(1));
    d.let_go();
    d.until_doc(ANNA, "vorSek", "50");
    std::thread::sleep(QUIET);
    assert_eq!(d.doc(ANNA, "zurueckSek"), None, "ben's change went to anna");
    assert_eq!(d.doc(BEN, "zurueckSek").as_deref(), Some("30"));
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    assert_eq!(d.now("zurueckSek"), Some(Value::Int(30)));
    d.assert_nothing_mixed(&["50"], &["10"]);
}

/// The poll for anna is answered after the switch, with a newer value of her phone: it becomes hers, not ben's.
#[test]
fn an_answer_for_the_profile_before_is_not_taken_by_the_next() {
    if ran_as_child("an_answer_for_the_profile_before_is_not_taken_by_the_next") {
        return;
    }
    let d = Device::open();
    d.other_device(ANNA, "vorSek", "60", true);
    d.hold(ANNA, Method::Get);
    d.until_held(settings_run::POLL + SOON);
    d.front(BEN);
    d.let_go();
    std::thread::sleep(QUIET);
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    assert_eq!(d.doc(BEN, "vorSek").as_deref(), Some("10"));
    assert_eq!(d.doc(ANNA, "vorSek").as_deref(), Some("60"));
    d.visit(ANNA);
    assert_eq!(d.now("vorSek"), Some(Value::Int(60)));
    d.assert_nothing_mixed(&["60"], &["10"]);
}

#[test]
fn a_server_that_was_away_at_the_switch_gets_the_change_later() {
    if ran_as_child("a_server_that_was_away_at_the_switch_gets_the_change_later") {
        return;
    }
    let d = Device::open();
    d.offline(true);
    d.set("vorSek", Value::Int(50));
    d.front(BEN);
    std::thread::sleep(QUIET);
    d.offline(false);
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    d.visit(ANNA);
    d.until_doc(ANNA, "vorSek", "50");
    assert_eq!(d.now("vorSek"), Some(Value::Int(50)));
    d.assert_nothing_mixed(&["50"], &["10"]);
}

/// Anna signs out with a change that waits; ben, who is signed in as well, takes over. When she is back it is still hers.
#[test]
fn signing_out_hands_nothing_to_the_next_profile() {
    if ran_as_child("signing_out_hands_nothing_to_the_next_profile") {
        return;
    }
    let d = Device::open();
    d.offline(true);
    d.set("vorSek", Value::Int(50));
    assert!(d.core.sign_out_account(&key(ANNA)));
    seerr_start::start(&d.core);
    std::thread::sleep(QUIET);
    d.offline(false);
    assert_eq!(d.now("vorSek"), Some(Value::Int(10)));
    d.sign_in(ANNA);
    d.visit(ANNA);
    d.until_doc(ANNA, "vorSek", "50");
    assert_eq!(d.now("vorSek"), Some(Value::Int(50)));
    assert_eq!(d.doc(BEN, "vorSek").as_deref(), Some("10"));
    d.assert_nothing_mixed(&["50"], &["10"]);
}

/// Everybody signs out, then somebody new signs in: nothing of theirs, here or on the server.
#[test]
fn somebody_new_after_a_sign_out_starts_without_the_values_before() {
    if ran_as_child("somebody_new_after_a_sign_out_starts_without_the_values_before") {
        return;
    }
    let d = Device::open();
    assert!(d.core.sign_out_account(&key(BEN)));
    d.set("vorSek", Value::Int(50));
    assert!(d.core.sign_out_account(&key(ANNA)));
    std::thread::sleep(Duration::from_secs(1));
    d.sign_in(CARLA);
    d.visit(CARLA);
    std::thread::sleep(QUIET);
    assert_eq!(d.now("vorSek"), None);
    assert_eq!(d.now("tonSprache"), None);
    assert_eq!(d.doc(CARLA, "vorSek"), None);
    d.assert_nothing_mixed(&["50"], &["10"]);
}

// ---- The tracks remembered per title -----------------------------------------------------------------------------------

const TRACKS: [&str; 2] = ["utJeTitel", "tonJeTitel"];

/// Settings as an older version left them, before the app starts.
fn left_behind(values: &[(&str, Value)]) {
    let dir = std::path::PathBuf::from(std::env::var_os("SWIFTLY_CONFIG_DIR").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let store = JsonFileStore::open(dir.join("settings.json")).unwrap();
    for (name, value) in values {
        store.set(name, value.clone()).unwrap();
    }
}

fn text(all: &[(&str, &str)]) -> String {
    serde_json::to_string(&all.iter().copied().collect::<BTreeMap<_, _>>()).unwrap()
}

impl Device {
    /// What the player reads.
    fn tracks(&self, name: &str) -> Vec<(String, String)> {
        let mut all: Vec<_> = SettingsMemory::new(Arc::clone(&self.core.settings))
            .load(name)
            .into_iter()
            .collect();
        all.sort();
        all
    }

    /// The person picks a track in the player.
    fn pick(&self, name: &str, title: &str, track: &str) {
        let memory = SettingsMemory::new(Arc::clone(&self.core.settings));
        let mut all = memory.load(name);
        all.insert(title.into(), track.into());
        memory.save(name, &all);
    }

    /// The server has these tracks for `who`, written just now by another device.
    fn remote_tracks(&self, who: &str, all: &[(&str, &str)]) {
        let mut state = self.server.state.lock().unwrap();
        state.docs.entry(who.into()).or_default();
        drop(state);
        for name in TRACKS {
            self.other_device(who, name, &text(all), true);
        }
    }
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}

/// The titles of both sides are there. Where both know a title the newer side counts, as on every device; a pick made here
/// afterwards goes to the server.
#[test]
fn old_track_picks_and_the_ones_of_the_server_are_both_there() {
    if ran_as_child("old_track_picks_and_the_ones_of_the_server_are_both_there") {
        return;
    }
    let old = Value::Str(text(&[("a", "here"), ("both", "here")]));
    left_behind(&TRACKS.map(|n| (n, old.clone())));
    let d = Device::bare();
    d.remote_tracks(ANNA, &[("b", "there"), ("both", "there")]);
    d.front(ANNA);
    settings_run::start_sync(Arc::clone(&d.core));
    let all = pairs(&[("a", "here"), ("b", "there"), ("both", "there")]);
    for name in TRACKS {
        until(name, SOON, || d.tracks(name) == all);
    }
    std::thread::sleep(QUIET);
    d.pick("utJeTitel", "both", "again");
    until("the pick at the server", SOON, || {
        d.doc(ANNA, "utJeTitel") == Some(text(&[("a", "here"), ("b", "there"), ("both", "again")]))
    });
    assert_eq!(d.tracks("tonJeTitel"), all);
}

/// Also the table the sync of an earlier beta put there, which its player did not read.
#[test]
fn a_table_of_tracks_stays_as_it_is_without_the_sync() {
    if ran_as_child("a_table_of_tracks_stays_as_it_is_without_the_sync") {
        return;
    }
    let table = Value::StrMap(BTreeMap::from([("a".into(), "there".into())]));
    left_behind(&[
        ("einstellungenSync", Value::Bool(false)),
        ("utJeTitel", table.clone()),
        ("tonJeTitel", Value::Str(text(&[("b", "here")]))),
    ]);
    let d = Device::bare();
    d.remote_tracks(ANNA, &[("c", "there")]);
    d.front(ANNA);
    settings_run::start_sync(Arc::clone(&d.core));
    std::thread::sleep(QUIET);
    assert_eq!(d.now("utJeTitel"), Some(table));
    assert_eq!(d.tracks("utJeTitel"), pairs(&[("a", "there")]));
    assert_eq!(d.tracks("tonJeTitel"), pairs(&[("b", "here")]));
    d.pick("utJeTitel", "d", "here");
    assert_eq!(
        d.tracks("utJeTitel"),
        pairs(&[("a", "there"), ("d", "here")])
    );
}

#[test]
fn a_track_text_that_cannot_be_read_is_kept_aside() {
    if ran_as_child("a_track_text_that_cannot_be_read_is_kept_aside") {
        return;
    }
    let broken = Value::Str("{\"a\":".into());
    left_behind(&[("utJeTitel", broken.clone())]);
    let d = Device::bare();
    assert!(d.tracks("utJeTitel").is_empty());
    d.remote_tracks(ANNA, &[("b", "there")]);
    d.front(ANNA);
    settings_run::start_sync(Arc::clone(&d.core));
    until("the server's tracks", SOON, || {
        d.tracks("utJeTitel") == pairs(&[("b", "there")])
    });
    d.pick("utJeTitel", "c", "here");
    let core = restarted(&d.core);
    let kept: Vec<String> = core
        .settings
        .keys()
        .into_iter()
        .filter(|k| core.settings.get(k).as_ref() == Some(&broken))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
}

/// Up to 1.1.1 the memory was the device's: both start with it, and from there on each has its own. One that waits as a text
/// while the other profile is in front is a table after the next start as well.
#[test]
fn the_tracks_of_two_people_stay_apart() {
    if ran_as_child("the_tracks_of_two_people_stay_apart") {
        return;
    }
    left_behind(&[("utJeTitel", Value::Str(text(&[("old", "1")])))]);
    let mut d = Device::bare();
    d.offline(true);
    d.front(ANNA);
    d.pick("utJeTitel", "annas", "1");
    d.front(BEN);
    assert_eq!(d.tracks("utJeTitel"), pairs(&[("old", "1")]));
    d.pick("utJeTitel", "bens", "1");
    // As an earlier beta kept it.
    let bens = [("bens", "1"), ("old", "1")];
    d.set("utJeTitel", Value::Str(text(&bens)));
    d.front(ANNA);
    let annas = [("annas", "1"), ("old", "1")];
    assert_eq!(d.tracks("utJeTitel"), pairs(&annas));
    d.core = Arc::new(restarted(&d.core));
    d.offline(false);
    d.remote_tracks(ANNA, &[("a", "there")]);
    d.remote_tracks(BEN, &[("b", "there")]);
    settings_run::start_sync(Arc::clone(&d.core));
    let with = |all: [(&str, &str); 2], one| {
        let mut all = all.to_vec();
        all.push((one, "there"));
        all.sort_unstable();
        pairs(&all)
    };
    for (who, all) in [(ANNA, with(annas, "a")), (BEN, with(bens, "b"))] {
        d.front(who);
        until(who, SOON, || d.tracks("utJeTitel") == all);
    }
}
