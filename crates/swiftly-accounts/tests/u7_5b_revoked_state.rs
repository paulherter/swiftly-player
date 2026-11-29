//! u7-5b: a revoked token puts the account's server into the same "Neu anmelden nötig" state as an unreadable
//! bundle (u7-1b): it is listed by `needs_sign_in()`, survives a restart (a fresh load), the other account stays,
//! and signing in again clears it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{
    Account, MemorySecretStore, ServerBundles, add_account, load_bundles, save_bundles,
    sign_out_revoked,
};
use swiftly_jellyfin::{ServerKind, Session};

fn account(kind: ServerKind, user: &str) -> Account {
    Account::new(Session {
        access_token: format!("t-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "http://127.0.0.1:1".into(),
        kind,
    })
}

#[test]
fn a_revoked_last_account_of_a_server_needs_sign_in_after_a_restart() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    let ben = account(ServerKind::Emby, "ben");
    add_account(&mut all, ben.clone());
    save_bundles(&store, &all);

    let mut now = load_bundles(&store);
    assert!(sign_out_revoked(&mut now, &ben.account_key()).is_some());
    save_bundles(&store, &now);

    let restarted = load_bundles(&store);
    assert_eq!(restarted.needs_sign_in(), vec![ServerKind::Emby]);
    assert!(restarted.revoked(ServerKind::Emby));
    assert_eq!(restarted.kinds(), vec![ServerKind::Jellyfin], "anna stays");

    // Signing in to Emby again clears the state.
    let mut again = restarted;
    add_account(&mut again, account(ServerKind::Emby, "ben"));
    save_bundles(&store, &again);
    assert!(load_bundles(&store).needs_sign_in().is_empty());
}

#[test]
fn a_refusal_for_another_account_signs_nobody_out() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    let ben = account(ServerKind::Emby, "ben");
    add_account(&mut all, ben);
    save_bundles(&store, &all);
    let mut now = load_bundles(&store);
    let anna_key = account(ServerKind::Jellyfin, "anna").account_key();
    assert!(sign_out_revoked(&mut now, &anna_key).is_none());
    save_bundles(&store, &now);
    assert!(load_bundles(&store).needs_sign_in().is_empty());
}
