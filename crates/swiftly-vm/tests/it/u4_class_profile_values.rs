//! Class guard for u4 (profile-bound settings): after ANY sequence of account switches and edits, no profile's server
//! document contains another profile's values, for every synced setting that can carry a value of its own
//! (text, list and JSON entries, per-server ones included).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use proptest::prelude::*;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::sync::{ENTRIES, Kind, SyncValue, apply_to_store};
use swiftly_settings::{KeyValueStore, MemoryStore};
use swiftly_vm::{AccountRef, SettingsSyncCore, StoreSync, stamp_change};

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

const USERS: [&str; 3] = ["user-a", "user-b", "user-c"];

/// A value of `kind` that carries the tag of the profile that wrote it.
fn tagged(kind: Kind, tag: &str) -> Option<SyncValue> {
    match kind {
        Kind::Text => Some(SyncValue::Text(tag.to_owned())),
        Kind::List => Some(SyncValue::List(vec![tag.to_owned()])),
        Kind::Json => Some(SyncValue::Json(
            format!(r#"[{{"id":"{tag}"}}]"#).into_bytes(),
        )),
        Kind::Bool | Kind::Int => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn no_profile_document_ever_holds_another_profiles_values(
        steps in proptest::collection::vec((0..USERS.len(), 0..ENTRIES.len(), any::<bool>()), 1..14)
    ) {
        let server = Arc::new(Jellyfin::default());
        let device = Arc::new(MemoryStore::new());
        let mut now = 1000.0;
        let mut counter = 0;
        for (user, entry, edit) in steps {
            // Sign in to this profile: the first run after a switch.
            now += 10.0;
            block_on(sync(&server, &device, USERS[user]).run(now));
            if edit {
                // The profile changes one setting; the tag names who wrote it.
                let e = &ENTRIES[entry];
                counter += 1;
                if let Some(v) = tagged(e.kind, &format!("t{user}x{counter}x")) {
                    let suffix = if e.per_server { SUFFIX } else { "" };
                    let values = BTreeMap::from([(e.name.to_owned(), v)]);
                    let _ = apply_to_store(&*device, suffix, &values);
                    now += 10.0;
                    stamp_change(&*device, now);
                    now += 10.0;
                    block_on(sync(&server, &device, USERS[user]).run(now));
                }
            }
            for (owner, name) in USERS.iter().enumerate() {
                let doc = server.doc(name);
                for other in (0..USERS.len()).filter(|o| *o != owner) {
                    prop_assert!(
                        !doc.contains(&format!("t{other}x")),
                        "{name}'s document holds a value written by {}: {doc}", USERS[other]
                    );
                }
            }
        }
    }
}
