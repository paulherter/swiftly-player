//! u7-5 round 2: the start decision is one core state. After the server refused the token of the last account the
//! next start is "an account needs sign-in" (not first run), whatever shell reads it, and it lasts across restarts
//! until the user signs in again.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{
    Account, MemorySecretStore, ServerBundles, StartState, add_account, load_bundles, save_bundles,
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
fn the_start_state_is_first_run_signed_in_or_needs_sign_in() {
    let store = MemorySecretStore::new();
    assert_eq!(load_bundles(&store).start_state(), StartState::FirstRun);

    let mut all = ServerBundles::default();
    let ben = account(ServerKind::Emby, "ben");
    add_account(&mut all, ben.clone());
    save_bundles(&store, &all);
    assert_eq!(load_bundles(&store).start_state(), StartState::SignedIn);

    // The server refuses the only account: nothing signed in, but not a first run either, and it stays so.
    let mut now = load_bundles(&store);
    assert!(sign_out_revoked(&mut now, &ben.account_key()).is_some());
    save_bundles(&store, &now);
    let expected = StartState::NeedsSignIn(vec![ServerKind::Emby]);
    assert_eq!(now.start_state(), expected);
    assert_eq!(
        load_bundles(&store).start_state(),
        expected,
        "after a restart"
    );

    // Signing in again ends it.
    let mut again = load_bundles(&store);
    add_account(&mut again, account(ServerKind::Emby, "ben"));
    save_bundles(&store, &again);
    assert_eq!(load_bundles(&store).start_state(), StartState::SignedIn);
}

#[test]
fn another_readable_account_keeps_the_start_signed_in() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    let ben = account(ServerKind::Emby, "ben");
    add_account(&mut all, ben.clone());
    save_bundles(&store, &all);
    let mut now = load_bundles(&store);
    sign_out_revoked(&mut now, &ben.account_key()).unwrap();
    save_bundles(&store, &now);
    assert_eq!(load_bundles(&store).start_state(), StartState::SignedIn);
}
