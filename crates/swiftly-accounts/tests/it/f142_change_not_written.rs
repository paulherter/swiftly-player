//! F-142: a sign-out or a change of the account that could not be written leaves the store as it was, whatever part of it
//! had arrived. This is the one rule behind every shell.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use swiftly_accounts::{
    Account, MemorySecretStore, SecretStore, ServerBundles, SignInHint, SignInRow, add_account,
    load_bundles, save_bundles, save_or_put_back,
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

/// Takes `room` changes, refuses the next one and takes again what comes after that. A refused change leaves the old value.
#[derive(Default)]
struct Full {
    store: MemorySecretStore,
    room: AtomicUsize,
    refused: AtomicBool,
}

impl Full {
    fn takes(&self) -> bool {
        let ok = self.room.fetch_sub(1, SeqCst) != 0;
        if !ok {
            self.refused.store(true, SeqCst);
        }
        ok
    }
}

impl SecretStore for Full {
    fn get(&self, name: &str) -> Option<String> {
        self.store.get(name)
    }
    fn set(&self, name: &str, value: &str) {
        if self.takes() {
            self.store.set(name, value);
        }
    }
    fn remove(&self, name: &str) {
        if self.takes() {
            self.store.remove(name);
        }
    }
    fn flush(&self) -> bool {
        !self.refused.swap(false, SeqCst)
    }
}

fn two_kinds() -> ServerBundles {
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    let store = MemorySecretStore::new();
    save_bundles(&store, &all);
    load_bundles(&store)
}

#[test]
fn a_sign_out_that_fails_at_any_write_leaves_every_account() {
    let before = two_kinds();
    let mut after = before.clone();
    after.set(None, ServerKind::Emby);
    let mut failed = 0;
    for room in 0..20 {
        let store = Full::default();
        save_bundles(&store.store, &before);
        store.room.store(room, SeqCst);
        if save_or_put_back(&store, &before, &after) {
            assert_eq!(load_bundles(&store).kinds(), [ServerKind::Jellyfin]);
            break;
        }
        failed += 1;
        assert_eq!(load_bundles(&store), before, "after {room} writes");
    }
    assert!((1..20).contains(&failed), "{failed}");
}

#[test]
fn an_older_failure_does_not_stop_the_next_sign_out() {
    let before = two_kinds();
    let store = Full::default();
    save_bundles(&store.store, &before);
    store.set("other", "x");
    store.room.store(usize::MAX, SeqCst);
    let mut after = before.clone();
    after.set(None, ServerKind::Emby);
    assert!(save_or_put_back(&store, &before, &after));
    assert_eq!(load_bundles(&store).kinds(), [ServerKind::Jellyfin]);
}

#[test]
fn every_server_that_needs_a_sign_in_has_a_key_of_its_own() {
    let row = |kind, url: Option<&str>| SignInRow {
        kind,
        hint: url.map(|u| SignInHint {
            server_url: u.into(),
            user_name: "anna".into(),
        }),
    };
    let keys: std::collections::BTreeSet<_> = [
        row(ServerKind::Jellyfin, Some("https://a.test")),
        row(ServerKind::Jellyfin, Some("https://b.test")),
        row(ServerKind::Jellyfin, None),
        row(ServerKind::Emby, None),
    ]
    .iter()
    .map(SignInRow::row_key)
    .collect();
    assert_eq!(keys.len(), 4);
}
