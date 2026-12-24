//! F-52: two servers of one kind are two accounts in one bundle. When the server refuses both, each keeps its own way
//! back (address and user name), across a restart and beside a server that is still signed in.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{
    Account, MemorySecretStore, SecretStore, ServerBundles, SignInHint, StartState, add_account,
    load_bundles, save_bundles, sign_out_revoked,
};
use swiftly_jellyfin::{ServerKind, Session};

const HOME: &str = "https://home.example";
const PARENTS: &str = "https://parents.example:8096";
const OFFICE: &str = "https://office.example";

fn account(kind: ServerKind, user: &str, url: &str) -> Account {
    Account::new(Session {
        access_token: format!("t-{user}-{url}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: url.into(),
        kind,
    })
}

/// A store with one Jellyfin account on each of `urls`; the last one is in use.
fn signed_in(urls: &[&str]) -> MemorySecretStore {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    for url in urls {
        add_account(&mut all, account(ServerKind::Jellyfin, "paul", url));
    }
    save_bundles(&store, &all);
    store
}

/// The server in use refuses its token; read and written like a new start each time.
fn refuse_active(store: &MemorySecretStore) -> String {
    let mut all = load_bundles(store);
    let active = all.active().expect("an account").active().clone();
    assert!(sign_out_revoked(&mut all, &active.account_key()).is_some());
    save_bundles(store, &all);
    active.session.server_url
}

fn rows(store: &MemorySecretStore) -> Vec<String> {
    load_bundles(store)
        .sign_in_rows()
        .into_iter()
        .map(|r| r.hint.map(|h| h.server_url).unwrap_or_default())
        .collect()
}

#[test]
fn two_refused_servers_of_one_kind_are_two_rows_after_a_restart() {
    let store = signed_in(&[HOME, PARENTS]);
    assert_eq!(refuse_active(&store), PARENTS);
    assert_eq!(refuse_active(&store), HOME);
    assert_eq!(rows(&store), [PARENTS, HOME]);
    let all = load_bundles(&store);
    assert_eq!(all.needs_sign_in(), [ServerKind::Jellyfin]);
    assert_eq!(
        all.start_state(),
        StartState::NeedsSignIn(vec![ServerKind::Jellyfin])
    );
    // The hosts that ask per kind get the latest one, as before.
    let latest = all.sign_in_hint(ServerKind::Jellyfin).expect("a hint");
    assert_eq!(latest.server_url, HOME);
}

#[test]
fn a_refused_server_stays_listed_beside_one_that_is_signed_in() {
    let store = signed_in(&[HOME, PARENTS]);
    refuse_active(&store);
    assert_eq!(rows(&store), [PARENTS]);
    let all = load_bundles(&store);
    assert_eq!(all.start_state(), StartState::SignedIn);
    assert!(all.needs_sign_in().is_empty(), "the kind itself works");
    // Switching between accounts and signing in to a third server leave the row alone.
    let mut all = load_bundles(&store);
    add_account(&mut all, account(ServerKind::Jellyfin, "paul", OFFICE));
    let mut bundle = all.bundle(ServerKind::Jellyfin).unwrap().clone();
    bundle.switch_to(&account(ServerKind::Jellyfin, "paul", HOME).account_key());
    all.set(Some(bundle), ServerKind::Jellyfin);
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [PARENTS]);
}

#[test]
fn signing_in_again_ends_only_the_row_of_that_server() {
    let store = signed_in(&[HOME, PARENTS]);
    refuse_active(&store);
    refuse_active(&store);
    let mut all = load_bundles(&store);
    // The same server, typed with a slash and in capitals.
    add_account(
        &mut all,
        account(
            ServerKind::Jellyfin,
            "paul",
            "https://PARENTS.example:8096/",
        ),
    );
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [HOME]);
    // Signed out by hand: the server that still waits keeps the app off the first-start page.
    let mut all = load_bundles(&store);
    all.set(None, ServerKind::Jellyfin);
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [HOME]);
    assert_ne!(load_bundles(&store).start_state(), StartState::FirstRun);
}

#[test]
fn a_row_answered_at_a_new_address_goes_and_the_last_one_leaves_nothing() {
    let store = signed_in(&[HOME]);
    refuse_active(&store);
    let mut all = load_bundles(&store);
    add_account(&mut all, account(ServerKind::Jellyfin, "paul", OFFICE));
    all.forget_sign_in(ServerKind::Jellyfin, HOME);
    save_bundles(&store, &all);
    assert!(rows(&store).is_empty());
    let mut all = load_bundles(&store);
    all.set(None, ServerKind::Jellyfin);
    save_bundles(&store, &all);
    assert_eq!(load_bundles(&store).start_state(), StartState::FirstRun);
    assert!(store.get("konten.widerrufen").is_none());
}

#[test]
fn another_account_on_the_refused_server_needs_no_row() {
    let store = signed_in(&[HOME]);
    let mut all = load_bundles(&store);
    add_account(&mut all, account(ServerKind::Jellyfin, "mia", HOME));
    save_bundles(&store, &all);
    refuse_active(&store);
    assert!(rows(&store).is_empty());
}

#[test]
fn plex_has_one_row_and_any_plex_sign_in_ends_it() {
    let store = MemorySecretStore::new();
    let mut all = ServerBundles::default();
    for url in [HOME, PARENTS] {
        let hint = SignInHint {
            server_url: url.into(),
            user_name: "paul".into(),
        };
        all.mark_revoked(ServerKind::Plex, Some(hint));
    }
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [PARENTS]);
    let mut all = load_bundles(&store);
    add_account(&mut all, account(ServerKind::Plex, "paul", OFFICE));
    save_bundles(&store, &all);
    assert!(rows(&store).is_empty());
}

/// A shell that signed the account out itself only names the refused server: the others of the kind stay.
#[test]
fn a_noted_server_is_listed_and_nobody_else_is_signed_out() {
    let store = signed_in(&[HOME]);
    let mut all = load_bundles(&store);
    let hint = |url: &str| {
        Some(SignInHint {
            server_url: url.into(),
            user_name: "paul".into(),
        })
    };
    all.note_refused(ServerKind::Jellyfin, hint(PARENTS));
    all.note_refused(ServerKind::Jellyfin, hint(HOME));
    all.note_refused(ServerKind::Plex, hint(OFFICE));
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [PARENTS, OFFICE]);
    let mut all = load_bundles(&store);
    assert_eq!(all.start_state(), StartState::SignedIn);
    let under: Vec<String> = all
        .sign_in_lines("again", &[])
        .into_iter()
        .map(|(_, under)| under)
        .collect();
    // F-263: each row says who was signed in and where, also when it is the only one of its kind.
    assert_eq!(
        under,
        [PARENTS, OFFICE].map(|url| format!("again \u{b7} paul \u{b7} {url}"))
    );
    // plex.tv signs in without an address: whatever server was picked, the one Plex row is done.
    all.forget_sign_in(ServerKind::Plex, "https://elsewhere.example");
    save_bundles(&store, &all);
    assert_eq!(rows(&store), [PARENTS]);
}

/// The marker of an earlier version is one server; an earlier version reads the latest one of the new marker.
#[test]
fn the_marker_reads_in_both_directions() {
    let store = MemorySecretStore::new();
    let old = format!(r#"{{"server_url":"{HOME}","user_name":"paul"}}"#);
    store.set("konten.widerrufen", &old);
    assert_eq!(rows(&store), [HOME]);
    save_bundles(&store, &load_bundles(&store));
    assert_eq!(store.get("konten.widerrufen").as_deref(), Some(&*old));

    let two = signed_in(&[HOME, PARENTS]);
    refuse_active(&two);
    refuse_active(&two);
    let marker = two.get("konten.widerrufen").expect("a marker");
    let read: SignInHint = serde_json::from_str(&marker).expect("the old format");
    assert_eq!(read.server_url, HOME);
}

/// With F-15: an account that waited beside the locked vault joins; the refused servers it does not belong to keep their row.
#[test]
fn an_account_that_waited_for_the_vault_leaves_the_other_refused_servers_their_way_back() {
    let store = signed_in(&[HOME, PARENTS]);
    refuse_active(&store);
    refuse_active(&store);
    let mut new = ServerBundles::default();
    add_account(&mut new, account(ServerKind::Jellyfin, "paul", HOME));
    let waiting = serde_json::to_string(new.active().expect("the new account")).unwrap();
    store.set("konten.neu", &waiting);
    assert_eq!(rows(&store), [PARENTS]);
    assert_eq!(rows(&store), [PARENTS], "also at the start after that");
    assert!(store.get("konten.neu").is_none());
}
