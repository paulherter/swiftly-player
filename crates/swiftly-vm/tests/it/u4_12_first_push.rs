//! Check u4-12: what the first sync writes into an account that has no server copy yet.
//! * Values the user set on this device before it ever synced (no change stamp) must reach the server, otherwise the
//!   user's other devices never get them.
//! * A fresh install holds no stored value (defaults are never stored): it writes nothing.
//! * A device that already synced another account keeps writing nothing into the new account, also on later runs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{AccountRef, SettingsSyncCore, StoreSync, SyncRan, stamp_change};

const SERVER: &str = "https://jf.test";
const SUFFIX: &str = "|https://jf.test";

#[derive(Default)]
struct Jellyfin {
    docs: Mutex<BTreeMap<String, Vec<u8>>>,
    writes: Mutex<u32>,
}

impl Jellyfin {
    fn doc(&self, user: &str) -> String {
        self.docs
            .lock()
            .unwrap()
            .get(user)
            .map(|d| String::from_utf8_lossy(d).into_owned())
            .unwrap_or_default()
    }
}

impl HttpTransport for Jellyfin {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let user = r
            .url
            .query_pairs()
            .find(|(k, _)| k == "userId")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        let mut docs = self.docs.lock().unwrap();
        if let Some(body) = r.body {
            docs.insert(user, body);
            *self.writes.lock().unwrap() += 1;
            return Ok(HttpResponse::new(204, Vec::new()));
        }
        let doc = docs
            .get(&user)
            .cloned()
            .unwrap_or_else(|| br#"{"CustomPrefs":{}}"#.to_vec());
        Ok(HttpResponse::new(200, doc))
    }
}

fn sync(server: &Arc<Jellyfin>, store: &Arc<MemoryStore>, user: &str) -> StoreSync<Jellyfin> {
    let account = AccountRef {
        base_url: SERVER.into(),
        user_id: user.into(),
        token: format!("token-{user}"),
        server_kind: ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    };
    let core = SettingsSyncCore::new(server, &common::script::host(), &account).unwrap();
    let store: Arc<dyn KeyValueStore> = store.clone();
    StoreSync::new(core, store, SUFFIX, &account.key())
}

#[test]
fn values_set_before_the_first_sync_reach_the_empty_server() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // Set before the device ever synced: stored, but without a change stamp.
    device.set("tonSprache", Value::Str("de".into())).unwrap();
    device.set("vorSek", Value::Int(30)).unwrap();

    let ran = block_on(sync(&server, &device, "user-a").run(1000.0));
    let doc = server.doc("user-a");
    assert!(
        ran == SyncRan::Pushed
            && doc.contains("swiftly.tonSprache")
            && doc.contains("swiftly.vorSek"),
        "the user's own values never reached the server ({ran:?}): {doc:?}"
    );

    // The user's second device (fresh install) now gets them.
    let second = Arc::new(MemoryStore::new());
    assert_eq!(
        block_on(sync(&server, &second, "user-a").run(1001.0)),
        SyncRan::Applied
    );
    assert_eq!(second.get_string("tonSprache").as_deref(), Some("de"));
    assert_eq!(second.get_int("vorSek"), Some(30));
}

#[test]
fn a_fresh_install_writes_nothing_into_the_empty_server() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // Only defaults: nothing is stored.
    for now in [1000.0, 1001.0] {
        let ran = block_on(sync(&server, &device, "user-a").run(now));
        assert!(
            ran != SyncRan::Pushed && *server.writes.lock().unwrap() == 0,
            "a fresh install wrote into the empty server ({ran:?}): {:?}",
            server.doc("user-a")
        );
    }
}

#[test]
fn a_device_that_synced_another_account_never_writes_its_values_into_the_new_one() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    device.set("utSprache", Value::Str("fr".into())).unwrap();
    stamp_change(&*device, 1000.0);
    assert_eq!(
        block_on(sync(&server, &device, "user-a").run(1001.0)),
        SyncRan::Pushed
    );

    // Account B, nothing synced yet, B changes nothing: neither the first run nor the ones after it write.
    for now in [2000.0, 2001.0, 2002.0] {
        let ran = block_on(sync(&server, &device, "user-b").run(now));
        let b_doc = server.doc("user-b");
        assert!(
            ran != SyncRan::Pushed && !b_doc.contains("swiftly.utSprache"),
            "A's settings were written into B's account at {now} ({ran:?}): {b_doc}"
        );
    }
}

#[test]
fn stamp_never_runs_behind_the_seen_server_copy() {
    let server = Arc::new(Jellyfin::default());

    // Another device wrote the server copy at 5000 s with its own value.
    let other = Arc::new(MemoryStore::new());
    other.set("vorSek", Value::Int(10)).unwrap();
    stamp_change(&*other, 5000.0);
    assert_eq!(
        block_on(sync(&server, &other, "user-a").run(5000.0)),
        SyncRan::Pushed
    );

    // This device saw that copy (stored in ms) but its clock is 4000 s behind.
    let device = Arc::new(MemoryStore::new());
    device
        .set(swiftly_vm::sync_keys::REMOTE, Value::Double(5_000_000.0))
        .unwrap();
    // The device already synced this account (otherwise the run treats it as an account switch).
    let account = AccountRef {
        base_url: SERVER.into(),
        user_id: "user-a".into(),
        token: "token-user-a".into(),
        server_kind: ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    };
    device
        .set(swiftly_vm::sync_keys::ACCOUNT, Value::Str(account.key()))
        .unwrap();
    device.set("vorSek", Value::Int(45)).unwrap();
    stamp_change(&*device, 1000.0);

    let stamp = match device.get(swiftly_vm::sync_keys::TIME) {
        Some(Value::Double(ms)) => ms,
        other => panic!("no change stamp stored: {other:?}"),
    };
    assert!(
        stamp > 5_000_000.0 && stamp <= 5_001_000.0,
        "stamp ran behind the seen server copy: {stamp} ms"
    );

    // The newer own change must win against the server copy, not be overwritten or dropped.
    let ran = block_on(sync(&server, &device, "user-a").run(1001.0));
    let doc = server.doc("user-a");
    assert!(
        ran == SyncRan::Pushed && doc.contains("45"),
        "a change made with a slow clock did not reach the server ({ran:?}): {doc}"
    );
}
