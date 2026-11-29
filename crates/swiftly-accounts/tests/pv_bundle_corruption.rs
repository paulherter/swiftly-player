//! Store guard (class "partial load causes data loss", u7-1): if any byte of one stored account bundle is corrupted,
//! the other bundles are still loaded and still stored after the next save, and the raw bytes of the damaged one are
//! set aside (key `<bundle key>.defekt`) instead of being deleted by that save.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use swiftly_accounts::{
    Account, MemorySecretStore, SecretStore, ServerBundles, add_account, bundle_storage_key,
    load_bundles, save_bundles,
};
use swiftly_jellyfin::{ServerKind, Session};

const KINDS: [ServerKind; 3] = [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex];

fn account(kind: ServerKind, user: &str) -> Account {
    Account::new(Session {
        access_token: format!("token-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "https://s.test".into(),
        kind,
    })
}

fn full_store() -> MemorySecretStore {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "jon"));
    add_account(&mut all, account(ServerKind::Emby, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    add_account(&mut all, account(ServerKind::Plex, "carla"));
    save_bundles(&store, &all);
    store
}

/// The store after one byte of the bundle of `victim` became `byte` (ASCII, so the entry stays text).
fn damaged(victim: ServerKind, offset: usize, byte: u8) -> (MemorySecretStore, String) {
    let store = full_store();
    let key = bundle_storage_key(victim);
    let mut raw = store.get(key).unwrap().into_bytes();
    let at = offset % raw.len();
    raw[at] = byte;
    let raw = String::from_utf8(raw).unwrap();
    store.set(key, &raw);
    (store, raw)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn the_other_bundles_survive_a_damaged_one(victim in 0usize..3, offset in 0usize..4000, byte in 0u8..128) {
        let victim = KINDS[victim];
        let (store, _) = damaged(victim, offset, byte);
        let intact = full_store();
        let loaded = load_bundles(&store);
        save_bundles(&store, &loaded);
        for kind in KINDS.into_iter().filter(|k| *k != victim) {
            let key = bundle_storage_key(kind);
            prop_assert_eq!(store.get(key), intact.get(key), "the {:?} bundle changed or went away", kind);
        }
    }

    // u7-1: a damaged bundle is set aside, never deleted by the next save.
    #[test]
    fn the_raw_bytes_of_a_damaged_bundle_are_set_aside(victim in 0usize..3, offset in 0usize..4000, byte in 0u8..128) {
        let victim = KINDS[victim];
        let (store, raw) = damaged(victim, offset, byte);
        let loaded = load_bundles(&store);
        let readable = loaded.bundle(victim).is_some();
        save_bundles(&store, &loaded);
        if !readable {
            let key = bundle_storage_key(victim);
            let kept = store.get(key).as_deref() == Some(raw.as_str())
                || store.get(&format!("{key}.defekt")).as_deref() == Some(raw.as_str());
            prop_assert!(kept, "u7-1: the damaged {:?} bundle was deleted by the next save instead of being set aside", victim);
        }
    }
}
