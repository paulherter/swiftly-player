//! Check u4-1: two Jellyfin users of ONE server on one device. A connects Seerr; after the switch to B the settings
//! sync must not write A's Seerr session (address + cookie) into B's display preferences on the server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_seerr::SeerrAccess;
use swiftly_settings::{KeyValueStore, MemoryStore};
use swiftly_vm::{AccountRef, SettingsSyncCore, StoreSync, store_seerr, stored_seerr};

const SERVER: &str = "https://jf.test";
/// The per-server suffix as the desktop builds it (`live_accounts.rs`: `|<server address>`).
const SUFFIX: &str = "|https://jf.test";

/// One Jellyfin server: a display-preferences document per user id, like the real one.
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

/// The sync of `user` on the device that owns `store` (what `settings_run.rs::run_now` builds).
fn sync(server: &Arc<Jellyfin>, store: &Arc<MemoryStore>, user: &str) -> StoreSync<Jellyfin> {
    let account = account(user);
    let core = SettingsSyncCore::new(server, &common::script::host(), &account).unwrap();
    let store: Arc<dyn KeyValueStore> = store.clone();
    StoreSync::new(core, store, SUFFIX, &account.key())
}

#[test]
fn a_seerr_session_never_travels_into_another_profiles_account() {
    let server = Arc::new(Jellyfin::default());
    let shared_device = Arc::new(MemoryStore::new());
    let admin = SeerrAccess::new("https://seerr.test", "connect.sid=ADMIN-A-SECRET", &[]);

    // A (the admin) connects Seerr on the shared device and syncs.
    store_seerr(&*shared_device, SUFFIX, Some(&admin), 1000.0);
    block_on(sync(&server, &shared_device, "user-a").run(1001.0));
    // Profile -> account B on the same server: B's first run on this device.
    block_on(sync(&server, &shared_device, "user-b").run(1002.0));

    // B's own phone, which never saw Seerr, syncs afterwards.
    let b_phone = Arc::new(MemoryStore::new());
    block_on(sync(&server, &b_phone, "user-b").run(1100.0));

    let b_doc = server.doc("user-b");
    let on_b_phone = stored_seerr(&*b_phone, SUFFIX);
    assert!(
        !b_doc.contains("ADMIN-A-SECRET") && on_b_phone.is_none(),
        "A's Seerr session reached B.\n  B's display preferences on the server: {b_doc}\n  B's other device now holds: {on_b_phone:?}"
    );
}

#[test]
fn the_other_profiles_own_seerr_sign_in_is_not_replaced() {
    let server = Arc::new(Jellyfin::default());
    // B signed in to Seerr on B's own phone first.
    let b_phone = Arc::new(MemoryStore::new());
    let own = SeerrAccess::new("https://seerr.test", "connect.sid=USER-B-OWN", &[]);
    store_seerr(&*b_phone, SUFFIX, Some(&own), 500.0);
    block_on(sync(&server, &b_phone, "user-b").run(501.0));
    // Changed with wave C (owner decision): the server's copy holds the address, never the session cookie.
    assert!(
        server.doc("user-b").contains("seerr.test") && !server.doc("user-b").contains("USER-B-OWN")
    );

    // Later A connects on the shared device, then B is picked there.
    let shared_device = Arc::new(MemoryStore::new());
    let admin = SeerrAccess::new("https://seerr.test", "connect.sid=ADMIN-A-SECRET", &[]);
    store_seerr(&*shared_device, SUFFIX, Some(&admin), 1000.0);
    block_on(sync(&server, &shared_device, "user-a").run(1001.0));
    block_on(sync(&server, &shared_device, "user-b").run(1002.0));
    block_on(sync(&server, &b_phone, "user-b").run(1100.0));

    assert_eq!(
        stored_seerr(&*b_phone, SUFFIX),
        Some(own),
        "B's phone lost B's own Seerr sign-in; B's display preferences: {}",
        server.doc("user-b")
    );
}
