//! A bundle the store could not hand out, or that could not be decoded, is never deleted by a save,
//! and a damaged one is set aside as `<key>.defekt` (u7-1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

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

struct Locked<'a>(&'a MemorySecretStore);

impl SecretStore for Locked<'_> {
    fn get(&self, name: &str) -> Option<String> {
        self.0.get(name)
    }
    fn read(&self, _name: &str) -> SecretRead {
        SecretRead::Unreadable
    }
    fn set(&self, name: &str, value: &str) {
        self.0.set(name, value);
    }
    fn remove(&self, name: &str) {
        self.0.remove(name);
    }
}

fn stored() -> MemorySecretStore {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    save_bundles(&store, &all);
    store
}

#[test]
fn a_locked_store_is_left_alone_by_a_save() {
    let store = stored();
    let before = (
        store.get("konten"),
        store.get("konten.emby"),
        store.get("aktiveArt"),
    );
    let locked = Locked(&store);
    let empty = load_bundles(&locked);
    assert!(empty.is_empty());
    save_bundles(&locked, &empty);
    assert_eq!(
        before,
        (
            store.get("konten"),
            store.get("konten.emby"),
            store.get("aktiveArt")
        )
    );
}

#[test]
fn a_damaged_bundle_is_set_aside_kept_and_replaced_only_by_a_new_sign_in() {
    let store = stored();
    let emby = bundle_storage_key(ServerKind::Emby);
    store.set(emby, "{ half written");

    let mut seen = load_bundles(&store);
    assert!(seen.bundle(ServerKind::Emby).is_none());
    assert!(seen.bundle(ServerKind::Jellyfin).is_some());
    assert_eq!(
        store.get("konten.emby.defekt").as_deref(),
        Some("{ half written")
    );

    // Loading again does not pile up copies of the same text.
    let _ = load_bundles(&store);
    assert!(store.get("konten.emby.defekt.2").is_none());

    save_bundles(&store, &seen);
    assert_eq!(
        store.get(emby).as_deref(),
        Some("{ half written"),
        "a save must not delete it"
    );

    add_account(&mut seen, account(ServerKind::Emby, "carla"));
    save_bundles(&store, &seen);
    assert!(store.get(emby).unwrap().contains("token-carla"));
    assert_eq!(
        store.get("konten.emby.defekt").as_deref(),
        Some("{ half written")
    );
}
