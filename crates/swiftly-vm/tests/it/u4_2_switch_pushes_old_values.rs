//! Check u4-2: after a switch to another account of the same server, the first sync must not write the previous
//! account's settings into the new account's (still empty) server copy.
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
struct Jellyfin(Mutex<BTreeMap<String, Vec<u8>>>);

impl Jellyfin {
    fn doc(&self, user: &str) -> String {
        self.0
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
fn the_first_sync_after_a_switch_does_not_write_the_old_accounts_values() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // Account A sets its subtitle language and hides the watchlist row, and syncs.
    device.set("utSprache", Value::Str("fr".into())).unwrap();
    device.set("merklisteAn", Value::Bool(false)).unwrap();
    stamp_change(&*device, 1000.0);
    assert_eq!(
        block_on(sync(&server, &device, "user-a").run(1001.0)),
        SyncRan::Pushed
    );

    // Profile -> account B (same server, nothing synced yet). B changes nothing.
    let ran = block_on(sync(&server, &device, "user-b").run(2000.0));
    let b_doc = server.doc("user-b");
    assert!(
        ran != SyncRan::Pushed && !b_doc.contains("swiftly.utSprache"),
        "A's settings were written into B's account ({ran:?}): {b_doc}"
    );
}
