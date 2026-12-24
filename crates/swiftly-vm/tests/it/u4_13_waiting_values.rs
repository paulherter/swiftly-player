//! Check u4-13: a value that waits to sync belongs to the account it was set on.
//! * A value set on account A whose first sync never reached the server must not be written into account B after a switch,
//!   and must still reach A's server when A syncs again.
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
    offline: Mutex<bool>,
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
        if *self.offline.lock().unwrap() {
            return Err(ErrorKind::Network { code: -1009 });
        }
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

fn sync(server: &Arc<Jellyfin>, store: &Arc<MemoryStore>, user: &str) -> StoreSync<Jellyfin> {
    let account = account(user);
    let core = SettingsSyncCore::new(server, &common::script::host(), &account).unwrap();
    let store: Arc<dyn KeyValueStore> = store.clone();
    StoreSync::new(core, store, SUFFIX, &account.key())
}

#[test]
fn a_value_waiting_to_sync_stays_with_the_account_it_was_set_on() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // A sets a value; A's first sync does not get through.
    device.set("utSprache", Value::Str("fr".into())).unwrap();
    stamp_change(&*device, 1000.0);
    *server.offline.lock().unwrap() = true;
    assert_eq!(
        block_on(sync(&server, &device, "user-a").run(1001.0)),
        SyncRan::Unreachable
    );
    *server.offline.lock().unwrap() = false;

    // The user switches to B before A ever reached the server: nothing of A's goes into B.
    for now in [2000.0, 2001.0] {
        let ran = block_on(sync(&server, &device, "user-b").run(now));
        let b_doc = server.doc("user-b");
        assert!(
            ran != SyncRan::Pushed && !b_doc.contains("swiftly.utSprache"),
            "A's waiting value was written into B's account at {now} ({ran:?}): {b_doc}"
        );
    }

    // Back on A: the value is still waiting and now reaches A's server.
    let ran = block_on(sync(&server, &device, "user-a").run(3000.0));
    let a_doc = server.doc("user-a");
    assert!(
        ran == SyncRan::Pushed && a_doc.contains("swiftly.utSprache"),
        "A's waiting value was lost on the way ({ran:?}): {a_doc}"
    );
}

#[test]
fn a_value_set_on_a_before_any_run_is_not_written_into_b() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // A sets a value (the shell notes who set it) and the user switches to B before A's first run.
    device.set("utSprache", Value::Str("fr".into())).unwrap();
    stamp_change(&*device, 1000.0);
    device
        .set(
            "einstellungenSyncVorKonto",
            Value::Str(account("user-a").key()),
        )
        .unwrap();

    for now in [2000.0, 2001.0] {
        let ran = block_on(sync(&server, &device, "user-b").run(now));
        let b_doc = server.doc("user-b");
        assert!(
            ran != SyncRan::Pushed && !b_doc.contains("swiftly.utSprache"),
            "A's waiting value was written into B's account at {now} ({ran:?}): {b_doc}"
        );
    }
    let ran = block_on(sync(&server, &device, "user-a").run(3000.0));
    let a_doc = server.doc("user-a");
    assert!(
        ran == SyncRan::Pushed && a_doc.contains("swiftly.utSprache"),
        "A's waiting value was lost ({ran:?}): {a_doc}"
    );
}
