//! u7-1b: the active account's bundle cannot be read at this start. The app falls back to another
//! kind for this run, but it must not make that switch permanent: a save the user did not mean as
//! a switch (adding an account to the fallback kind, signing one out) keeps the pointer on the kind
//! the user was using, so the account is current again once it can be read.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use swiftly_accounts::{
    Account, MemorySecretStore, POINTER_KEY, SecretStore, ServerBundles, add_account,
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

/// Jellyfin and Emby saved, Emby is the kind in use, then the Emby entry is damaged.
fn emby_active_and_broken() -> MemorySecretStore {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    assert_eq!(
        all.active_kind(),
        ServerKind::Emby,
        "fixture: Emby is current"
    );
    save_bundles(&store, &all);
    store.set(bundle_storage_key(ServerKind::Emby), "{ half a bundle");
    store
}

#[test]
fn a_save_after_an_unreadable_active_kind_keeps_the_pointer_on_it() {
    let store = emby_active_and_broken();
    let seen = load_bundles(&store);
    assert_eq!(
        seen.active_kind(),
        ServerKind::Jellyfin,
        "fixture: this run falls back to Jellyfin"
    );
    save_bundles(&store, &seen);
    assert_eq!(
        store.get(POINTER_KEY).as_deref(),
        Some("emby"),
        "the pointer was moved to Jellyfin without the user asking for it"
    );
}

#[test]
fn the_unreadable_kind_is_named_so_the_shells_can_tell_the_user() {
    let store = emby_active_and_broken();
    let seen = load_bundles(&store);
    assert_eq!(seen.needs_sign_in(), vec![ServerKind::Emby]);
    assert!(
        seen.active_was_unreadable(),
        "the fallback to Jellyfin must be reported"
    );
    // A healthy store reports nothing.
    let healthy = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    save_bundles(&healthy, &all);
    let ok = load_bundles(&healthy);
    assert!(ok.needs_sign_in().is_empty() && !ok.active_was_unreadable());
}

#[test]
fn the_user_choosing_the_fallback_kind_ends_the_wish() {
    let store = emby_active_and_broken();
    let mut seen = load_bundles(&store);
    seen.switch_to(ServerKind::Jellyfin);
    save_bundles(&store, &seen);
    assert_eq!(store.get(POINTER_KEY).as_deref(), Some("jellyfin"));
    // The broken entry itself is still kept, with its copy.
    assert!(store.get(bundle_storage_key(ServerKind::Emby)).is_some());
    assert!(store.get("konten.emby.defekt").is_some());
}

#[test]
fn signing_in_to_the_unreadable_kind_again_makes_it_current() {
    let store = emby_active_and_broken();
    let mut seen = load_bundles(&store);
    add_account(&mut seen, account(ServerKind::Emby, "ben"));
    save_bundles(&store, &seen);
    let again = load_bundles(&store);
    assert_eq!(again.active_kind(), ServerKind::Emby);
    assert!(again.needs_sign_in().is_empty());
}
