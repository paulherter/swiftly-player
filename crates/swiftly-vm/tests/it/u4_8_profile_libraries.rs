//! Check u4-8: the chosen home libraries (`startBibliotheken`) and the libraries switched off (`bibliothekenAus`) are
//! stored per server, but belong to the profile: after a switch to another profile of the same server the store must
//! not show the previous profile's values, and the previous profile gets them back when it returns.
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
    #[allow(dead_code)]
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

const CHOSEN: &str = "startBibliotheken|https://jf.test";
const OFF: &str = "bibliothekenAus|https://jf.test";

fn sync_for(server: &Arc<Jellyfin>, store: &Arc<MemoryStore>, user: &str) -> StoreSync<Jellyfin> {
    sync(server, store, user)
}

#[test]
fn a_profile_does_not_see_the_other_profiles_libraries() {
    let server = Arc::new(Jellyfin::default());
    let device = Arc::new(MemoryStore::new());

    // Profile A chooses a home library and switches one off, and syncs.
    device
        .set(CHOSEN, Value::Data(br#"[{"id":"lib-a"}]"#.to_vec()))
        .unwrap();
    device
        .set(OFF, Value::StrList(vec!["view-a".into()]))
        .unwrap();
    stamp_change(&*device, 1000.0);
    assert_eq!(
        block_on(sync_for(&server, &device, "user-a").run(1001.0)),
        SyncRan::Pushed
    );

    // Profile B of the same server signs in: it has chosen nothing.
    block_on(sync_for(&server, &device, "user-b").run(2000.0));
    assert_eq!(device.get(CHOSEN), None, "B sees A's chosen libraries");
    assert_eq!(device.get(OFF), None, "B sees A's switched-off libraries");

    // Back to A: its values are there again.
    block_on(sync_for(&server, &device, "user-a").run(3000.0));
    assert_eq!(
        device.get(CHOSEN),
        Some(Value::Data(br#"[{"id":"lib-a"}]"#.to_vec()))
    );
    assert_eq!(device.get(OFF), Some(Value::StrList(vec!["view-a".into()])));
}
