//! An update of a device with two profiles of one server that both use Seerr: both stay signed in, over a restart, and also
//! when the other one leaves. Also when both hold the same session. That is no mistake: up to 1.1.0 one session served
//! every profile of the server, the settings sync wrote it into each profile's copy on the media server, and later versions
//! took it from there. Names and values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_seerr::SeerrAccess;
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{
    AccountRef, SettingsSyncCore, StoreSync, forget_seerr, scope_seerr, stored_seerr,
};

const SERVER: &str = "https://jf.test";
const SUFFIX: &str = "|https://jf.test";

/// The media server: one settings document for each user.
#[derive(Default)]
struct Jellyfin(Mutex<BTreeMap<String, Vec<u8>>>);

impl HttpTransport for Jellyfin {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let user = r
            .url
            .query_pairs()
            .find(|(k, _)| k == "userId")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        let mut docs = self.0.lock().unwrap();
        if let Some(body) = r.body {
            docs.insert(user, body);
            return Ok(HttpResponse::new(204, Vec::new()));
        }
        let doc = docs
            .get(&user)
            .cloned()
            .unwrap_or_else(|| br#"{"CustomPrefs":{}}"#.to_vec());
        Ok(HttpResponse::new(200, doc))
    }
}

fn account(user: &str) -> AccountRef {
    AccountRef {
        base_url: SERVER.into(),
        user_id: user.into(),
        token: format!("token-{user}"),
        server_kind: ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

/// `user` comes to the front, as after a start or a change of profile, and syncs. The session afterwards.
fn front(server: &Arc<Jellyfin>, store: &Arc<MemoryStore>, user: &str, now: f64) -> Option<String> {
    let account = account(user);
    let core = SettingsSyncCore::new(server, &common::script::host(), &account).unwrap();
    let shared: Arc<dyn KeyValueStore> = Arc::<MemoryStore>::clone(store);
    scope_seerr(&*shared, SUFFIX, &account.key());
    block_on(StoreSync::new(core, shared, SUFFIX, &account.key()).run(now));
    stored_seerr(&**store, SUFFIX).map(|a| a.cookie)
}

fn session(cookie: &str) -> Vec<u8> {
    serde_json::to_vec(&SeerrAccess::new("https://seerr.test", cookie, &[])).unwrap()
}

/// The device as 1.1.1.1 left it: `anna` in front, the session of `ben` put aside.
fn device(anna: &str, ben: &str) -> Arc<MemoryStore> {
    let store = MemoryStore::new();
    let (first, second) = (account("anna").key(), account("ben").key());
    for (key, value) in [
        (format!("seerrOwner{SUFFIX}"), Value::Str(first)),
        (format!("seerr{SUFFIX}"), Value::Data(session(anna))),
        (
            format!("seerrParked{SUFFIX}|{second}"),
            Value::Data(session(ben)),
        ),
    ] {
        store.set(&key, value).unwrap();
    }
    Arc::new(store)
}

#[test]
fn both_profiles_stay_signed_in() {
    for (anna, ben) in [
        ("connect.sid=made-up-1", "connect.sid=made-up-2"),
        ("connect.sid=made-up-1", "connect.sid=made-up-1"),
    ] {
        let server = Arc::new(Jellyfin::default());
        let store = device(anna, ben);
        // Two starts, each with both people in turn.
        for start in [1000.0, 2000.0] {
            for (at, user, own) in [(0.0, "anna", anna), (1.0, "ben", ben), (2.0, "anna", anna)] {
                assert_eq!(
                    front(&server, &store, user, start + at).as_deref(),
                    Some(own),
                    "{user} {start}"
                );
            }
        }
        // One leaves this device: the other keeps the session, the same or not.
        forget_seerr(&*store, SUFFIX, &account("anna").key(), false);
        assert_eq!(front(&server, &store, "ben", 3000.0).as_deref(), Some(ben));
    }
}

/// One session for the whole server on the device (1.1.0), and the copy of it that the sync wrote for the second profile.
#[test]
fn the_session_that_served_the_whole_server_stays_with_both() {
    let one = "connect.sid=made-up-1";
    let server = Arc::new(Jellyfin::default());
    let copy = String::from_utf8(session(one)).unwrap();
    let doc = serde_json::json!({ "CustomPrefs": {
        "swiftly.seerr": copy,
        "swiftly.seerrChanged": "900000",
    }});
    for user in ["anna", "ben"] {
        server
            .0
            .lock()
            .unwrap()
            .insert(user.to_owned(), serde_json::to_vec(&doc).unwrap());
    }
    let store = Arc::new(MemoryStore::new());
    for (key, value) in [
        (format!("seerr{SUFFIX}"), Value::Data(session(one))),
        (format!("seerrSyncTime{SUFFIX}"), Value::Double(900_000.0)),
    ] {
        store.set(&key, value).unwrap();
    }
    for start in [1000.0, 2000.0] {
        for (at, user) in [(0.0, "anna"), (1.0, "ben"), (2.0, "anna")] {
            assert_eq!(
                front(&server, &store, user, start + at).as_deref(),
                Some(one),
                "{user} {start}"
            );
        }
    }
}
