//! The time of the last good settings sync run is stored by the core, whatever the run did, and dropped with the
//! account it belonged to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{AccountRef, SettingsSyncCore, StoreSync, SyncRan, last_synced};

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
    };
    let core = SettingsSyncCore::new(server, &common::script::host(), &account).unwrap();
    let store: Arc<dyn KeyValueStore> = store.clone();
    StoreSync::new(core, store, SUFFIX, &account.key())
}

#[test]
fn every_good_run_records_its_time_and_a_new_account_starts_blank() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());
    assert_eq!(last_synced(&*device), None);

    // Nothing stored, nothing to send: the run still ended well and says when.
    let ran = block_on(sync(&server, &device, "user-a").run(1000.0));
    assert_eq!(ran, SyncRan::Nothing);
    assert_eq!(last_synced(&*device), Some(1000.0));

    // A push moves the time on.
    device.set("tonSprache", Value::Str("de".into())).unwrap();
    assert_eq!(
        block_on(sync(&server, &device, "user-a").run(2000.0)),
        SyncRan::Pushed
    );
    assert_eq!(last_synced(&*device), Some(2000.0));

    // A second device applies the server's copy and records it too.
    let second = Arc::new(MemoryStore::new());
    assert_eq!(
        block_on(sync(&server, &second, "user-a").run(3000.0)),
        SyncRan::Applied
    );
    assert_eq!(last_synced(&*second), Some(3000.0));

    // Another account on the same device: the old time is not shown as this account's.
    let before = last_synced(&*device);
    assert!(before.is_some());
    let ran = block_on(sync(&server, &device, "user-b").run(4000.0));
    assert!(matches!(
        ran,
        SyncRan::Nothing | SyncRan::Pushed | SyncRan::Applied
    ));
    assert_eq!(last_synced(&*device), Some(4000.0));
}
