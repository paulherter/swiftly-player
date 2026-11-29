//! u7-1: accounts that could not be read at this start must still be in the store after the next
//! sign-in. Today a bundle that fails to read or decode counts as "no accounts of that kind", and
//! the next `save_bundles` removes its entry for good.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;
use swiftly_accounts::{
    Account, MemorySecretStore, SecretRead, SecretStore, ServerBundles, add_account,
    bundle_storage_key, load_bundles, save_bundles,
};
use swiftly_jellyfin::{ServerKind, Session};

fn account(kind: ServerKind, user: &str) -> Account {
    Account::new(Session {
        access_token: format!("token-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "https://s.test".into(),
        kind,
    })
}

/// Removes `key` wherever it sits below `value`.
fn drop_key(value: &mut Value, key: &str) {
    match value {
        Value::Object(map) => {
            map.remove(key);
            map.values_mut().for_each(|v| drop_key(v, key));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| drop_key(v, key)),
        _ => {}
    }
}

/// Two Emby accounts and one Plex account, written by the real save.
fn three_accounts() -> MemorySecretStore {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Emby, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    add_account(&mut all, account(ServerKind::Plex, "carla"));
    save_bundles(&store, &all);
    store
}

/// One entry of the Emby bundle is damaged (a key is missing, as after a half-written or
/// newer-format entry). Anna's entry next to it is intact, and so is the Plex bundle.
#[test]
fn one_damaged_entry_does_not_delete_the_accounts_next_to_it() {
    let store = three_accounts();
    let emby = bundle_storage_key(ServerKind::Emby);
    let mut stored: Value = serde_json::from_str(&store.get(emby).unwrap()).unwrap();
    let list = stored
        .as_object_mut()
        .unwrap()
        .values_mut()
        .find_map(Value::as_array_mut)
        .expect("the bundle holds a list of accounts");
    assert_eq!(list.len(), 2, "fixture: two Emby accounts");
    let ben = list
        .iter_mut()
        .find(|a| a.to_string().contains("token-ben"))
        .unwrap();
    drop_key(ben, "userName");
    store.set(emby, &stored.to_string());
    assert!(store.get(emby).unwrap().contains("token-anna"));

    // Next start: the app reads the store, the user signs in to a Jellyfin server.
    let mut seen = load_bundles(&store);
    add_account(&mut seen, account(ServerKind::Jellyfin, "dora"));
    save_bundles(&store, &seen);

    let left = store.get(emby).unwrap_or_default();
    assert!(
        left.contains("token-anna"),
        "anna's intact Emby account was deleted by signing in to another server (entry now: {left:?})"
    );
}

/// The store cannot hand out one entry at this start (Android: `GcmSealer.open` answers `null`
/// for any Keystore error and `AndroidSecretStore` keeps that `null` for the whole process).
struct RefusesOnce<'a> {
    inner: &'a MemorySecretStore,
    refused: &'static str,
}

impl SecretStore for RefusesOnce<'_> {
    fn get(&self, name: &str) -> Option<String> {
        (name != self.refused)
            .then(|| self.inner.get(name))
            .flatten()
    }
    /// What the Keystore-backed hosts say since the fix: "the vault failed", not "nothing there".
    fn read(&self, name: &str) -> SecretRead {
        if name == self.refused {
            return SecretRead::Unreadable;
        }
        self.inner
            .get(name)
            .map_or(SecretRead::Missing, SecretRead::Value)
    }
    fn set(&self, name: &str, value: &str) {
        self.inner.set(name, value);
    }
    fn remove(&self, name: &str) {
        self.inner.remove(name);
    }
}

#[test]
fn accounts_that_could_not_be_read_once_are_still_there_after_a_sign_in() {
    let store = three_accounts();
    let emby = bundle_storage_key(ServerKind::Emby);
    let before = store.get(emby).expect("fixture: Emby accounts stored");

    let start = RefusesOnce {
        inner: &store,
        refused: emby,
    };
    let mut seen = load_bundles(&start);
    add_account(&mut seen, account(ServerKind::Jellyfin, "dora"));
    save_bundles(&start, &seen);

    // The next, healthy start.
    let again = load_bundles(&store);
    assert_eq!(
        store.get(emby).as_deref(),
        Some(before.as_str()),
        "both Emby accounts were deleted after one start that could not read them"
    );
    assert!(again.bundle(ServerKind::Emby).is_some());
}
