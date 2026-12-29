//! Per-setting change times: a device that changed another setting later must not overwrite a setting a different
//! device changed in between with its old value (cause: the audio language came back as the old value, because the
//! whole document went by one stamp). Old documents without per-setting times keep the old rule.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::common;

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use swiftly_l10n::Locale;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{AccountRef, Host, SettingsSyncCore, StoreSync, SyncRan, stamp_change};

const SUFFIX: &str = "https://tv.example.test";

/// A server that keeps one display-preferences document per user, like Jellyfin does.
#[derive(Default)]
struct Server(Mutex<HashMap<String, Vec<u8>>>);

impl HttpTransport for Server {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let url = request.url.as_str().to_owned();
        let user = if url.contains("userId=user-a") {
            "a"
        } else {
            "b"
        };
        let mut docs = self.0.lock().unwrap();
        let reply = if let Some(body) = request.body {
            docs.insert(user.to_owned(), body);
            HttpResponse::new(204, Vec::new())
        } else {
            HttpResponse::new(
                200,
                docs.get(user)
                    .cloned()
                    .unwrap_or_else(|| br#"{"CustomPrefs":{}}"#.to_vec()),
            )
        };
        std::future::ready(Ok(reply))
    }
}

fn host() -> Host {
    Host {
        spawner: Arc::new(common::Pool(common::pool())),
        clock: common::Manual::at(1000.0),
        store: Arc::new(swiftly_library::MemoryStore::new()),
        locale: Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::utc_zone(),
        cache: None,
    }
}

/// One run of the sync for `who` on the device whose settings are `store` (`settings_run.rs`, `run_now`).
fn run(server: &Arc<Server>, store: &Arc<MemoryStore>, who: &AccountRef, now: f64) -> SyncRan {
    let core = SettingsSyncCore::new(server, &host(), who).expect("the account's client");
    let settings: Arc<dyn KeyValueStore> = store.clone();
    futures_executor::block_on(StoreSync::new(core, settings, SUFFIX, &who.key()).run(now))
}

fn desktop_phone_setup(
    server: &Arc<Server>,
    a: &AccountRef,
) -> (Arc<MemoryStore>, Arc<MemoryStore>) {
    // Both devices start in sync with the same document: audio "Deutsch", back 15 s.
    let phone = Arc::new(MemoryStore::new());
    phone
        .set("tonSprache", Value::Str("Deutsch".into()))
        .unwrap();
    phone.set("zurueckSek", Value::Int(15)).unwrap();
    stamp_change(&*phone, 100.0);
    assert_eq!(run(server, &phone, a, 101.0), SyncRan::Pushed);
    let other = Arc::new(MemoryStore::new());
    assert_eq!(run(server, &other, a, 102.0), SyncRan::Applied);
    assert_eq!(other.get_string("tonSprache").as_deref(), Some("Deutsch"));
    (phone, other)
}

#[test]
fn an_old_value_does_not_overwrite_a_setting_another_device_changed_later() {
    let server = Arc::new(Server::default());
    let a = common::account("A");
    let (phone, other) = desktop_phone_setup(&server, &a);

    // Device A (other) sets the audio language to English at t = 200 and syncs.
    other
        .set("tonSprache", Value::Str("Englisch".into()))
        .unwrap();
    stamp_change(&*other, 200.0);
    assert_eq!(run(&server, &other, &a, 201.0), SyncRan::Pushed);

    // Device B (phone) never saw that. It changes something else at t = 300 and syncs, still with "Deutsch".
    phone.set("zurueckSek", Value::Int(30)).unwrap();
    stamp_change(&*phone, 300.0);
    run(&server, &phone, &a, 301.0);

    // B took over the newer audio language and wrote its own change.
    assert_eq!(phone.get_string("tonSprache").as_deref(), Some("Englisch"));
    assert_eq!(phone.get_int("zurueckSek"), Some(30));
    // And the server holds both: a third look from A changes nothing.
    run(&server, &other, &a, 400.0);
    assert_eq!(other.get_string("tonSprache").as_deref(), Some("Englisch"));
    assert_eq!(other.get_int("zurueckSek"), Some(30));
}

/// The phone follows its default for automatic subtitles and has no value; the other device chooses one.
#[test]
fn a_setting_without_a_value_here_takes_the_later_choice_of_another_device() {
    let server = Arc::new(Server::default());
    let a = common::account("A");
    let (phone, other) = desktop_phone_setup(&server, &a);
    other.set("utAuto", Value::Bool(true)).unwrap();
    stamp_change(&*other, 200.0);
    assert_eq!(run(&server, &other, &a, 201.0), SyncRan::Pushed);

    // The phone changes something else before it saw that.
    phone.set("zurueckSek", Value::Int(30)).unwrap();
    stamp_change(&*phone, 300.0);
    run(&server, &phone, &a, 301.0);
    assert_eq!(phone.get("utAuto"), Some(Value::Bool(true)));
    assert_eq!(phone.get_int("zurueckSek"), Some(30));
    // What the phone wrote then is its own: its next change stays.
    phone.set("zurueckSek", Value::Int(45)).unwrap();
    stamp_change(&*phone, 310.0);
    run(&server, &phone, &a, 311.0);
    assert_eq!(phone.get_int("zurueckSek"), Some(45));
    run(&server, &other, &a, 400.0);
    assert_eq!(other.get("utAuto"), Some(Value::Bool(true)));
    assert_eq!(other.get_int("zurueckSek"), Some(45));
}

#[test]
fn the_reverse_order_keeps_the_audio_language_the_phone_set() {
    // The audio language is set on the device that pushes: its own change wins as always.
    let server = Arc::new(Server::default());
    let a = common::account("A");
    let (phone, other) = desktop_phone_setup(&server, &a);
    other.set("zurueckSek", Value::Int(45)).unwrap();
    stamp_change(&*other, 200.0);
    assert_eq!(run(&server, &other, &a, 201.0), SyncRan::Pushed);
    phone
        .set("tonSprache", Value::Str("Franzoesisch".into()))
        .unwrap();
    stamp_change(&*phone, 300.0);
    run(&server, &phone, &a, 301.0);
    run(&server, &other, &a, 400.0);
    assert_eq!(
        other.get_string("tonSprache").as_deref(),
        Some("Franzoesisch")
    );
    assert_eq!(other.get_int("zurueckSek"), Some(45));
}
