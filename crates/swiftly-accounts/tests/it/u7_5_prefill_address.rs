//! u7-5 prefill: the "needs sign-in" state of a revoked server carries the address (and the user name) of the account
//! that was refused, so every shell opens the sign-in form prefilled with it. It lasts across a restart, an unreadable
//! entry has no address to give, and signing in again clears it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{
    Account, MemorySecretStore, ServerBundles, SignInHint, add_account, load_bundles, save_bundles,
    sign_out_revoked,
};
use swiftly_jellyfin::{ServerKind, Session};

fn account(kind: ServerKind, user: &str, url: &str) -> Account {
    Account::new(Session {
        access_token: format!("t-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: url.into(),
        kind,
    })
}

fn hint(url: &str, user: &str) -> SignInHint {
    SignInHint {
        server_url: url.into(),
        user_name: user.into(),
    }
}

#[test]
fn a_revoked_account_leaves_its_address_and_name_in_the_state_and_after_a_restart() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    let ben = account(ServerKind::Emby, "ben", "https://emby.example:8920");
    add_account(&mut all, ben.clone());
    save_bundles(&store, &all);

    let mut now = load_bundles(&store);
    assert!(sign_out_revoked(&mut now, &ben.account_key()).is_some());
    let expected = hint("https://emby.example:8920", "ben");
    assert_eq!(now.sign_in_hint(ServerKind::Emby), Some(&expected));
    save_bundles(&store, &now);
    assert_eq!(
        load_bundles(&store).sign_in_hint(ServerKind::Emby),
        Some(&expected),
        "after a restart"
    );
    assert_eq!(
        load_bundles(&store).sign_in_hint(ServerKind::Jellyfin),
        None
    );

    // Signing in again ends it.
    let mut again = load_bundles(&store);
    add_account(
        &mut again,
        account(ServerKind::Emby, "ben", "https://emby.example:8920"),
    );
    save_bundles(&store, &again);
    assert_eq!(load_bundles(&store).sign_in_hint(ServerKind::Emby), None);
}

#[test]
fn a_host_that_keeps_its_own_copy_hands_the_hint_in_with_the_marker() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    all.mark_revoked(
        ServerKind::Plex,
        Some(hint("https://plex.example:32400", "mia")),
    );
    save_bundles(&store, &all);
    assert_eq!(
        load_bundles(&store).sign_in_hint(ServerKind::Plex),
        Some(&hint("https://plex.example:32400", "mia"))
    );
}

#[test]
fn an_old_marker_without_a_hint_and_an_unreadable_kind_have_no_address() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    all.mark_revoked(ServerKind::Jellyfin, None);
    save_bundles(&store, &all);
    let loaded = load_bundles(&store);
    assert_eq!(loaded.needs_sign_in(), vec![ServerKind::Jellyfin]);
    assert_eq!(loaded.sign_in_hint(ServerKind::Jellyfin), None);
}

/// The real user case: every kind was refused (marked "Neu anmelden nötig", the stored pointer names one of them), then the
/// user signs in again to Jellyfin. The account must be stored, current, readable after a restart, and the other kinds
/// must stay listed.
#[test]
fn signing_in_again_after_every_kind_was_revoked_stores_the_account_and_keeps_the_others_listed() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    let jelly = account(ServerKind::Jellyfin, "tester", "http://127.0.0.1:8096");
    add_account(&mut all, jelly.clone());
    save_bundles(&store, &all);

    let mut now = load_bundles(&store);
    assert!(sign_out_revoked(&mut now, &jelly.account_key()).is_some());
    save_bundles(&store, &now);
    for (kind, url) in [
        (ServerKind::Plex, "http://plex.test:32400"),
        (ServerKind::Emby, "http://127.0.0.1:8097"),
    ] {
        let mut m = load_bundles(&store);
        m.mark_revoked(kind, Some(hint(url, "demo")));
        save_bundles(&store, &m);
    }

    let mut again = load_bundles(&store);
    assert_eq!(again.kinds(), vec![]);
    add_account(
        &mut again,
        account(ServerKind::Jellyfin, "tester", "http://127.0.0.1:8096"),
    );
    save_bundles(&store, &again);

    let back = load_bundles(&store);
    assert!(back.bundle(ServerKind::Jellyfin).is_some(), "stored");
    assert_eq!(back.active_kind(), ServerKind::Jellyfin);
    assert!(back.active().is_some());
    assert_eq!(back.start_state(), swiftly_accounts::StartState::SignedIn);
    assert_eq!(
        back.needs_sign_in(),
        vec![ServerKind::Emby, ServerKind::Plex]
    );
}
