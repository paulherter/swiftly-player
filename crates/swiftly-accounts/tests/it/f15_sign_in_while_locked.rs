//! F-15: whoever signs in again while the stored accounts cannot be read keeps the new account, and the old ones stay.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};

use swiftly_accounts::{
    Account, MemorySecretStore, SecretRead, SecretStore, ServerBundles, add_account, load_bundles,
    refresh_bundles, save_bundles, sign_out_revoked,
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

/// A vault that hands nothing out while it is locked; `sealed` ones take nothing either (iOS before the first unlock).
#[derive(Default)]
struct Vault {
    inner: MemorySecretStore,
    locked: AtomicBool,
    sealed: AtomicBool,
}

impl Vault {
    fn lock(&self, on: bool) {
        self.locked.store(on, Ordering::SeqCst);
    }
}

impl SecretStore for Vault {
    fn get(&self, name: &str) -> Option<String> {
        (!self.locked.load(Ordering::SeqCst))
            .then(|| self.inner.get(name))
            .flatten()
    }
    fn read(&self, name: &str) -> SecretRead {
        if self.locked.load(Ordering::SeqCst) {
            return SecretRead::Unreadable;
        }
        self.inner
            .get(name)
            .map_or(SecretRead::Missing, SecretRead::Value)
    }
    fn set(&self, name: &str, value: &str) {
        if !self.sealed.load(Ordering::SeqCst) {
            self.inner.set(name, value);
        }
    }
    fn remove(&self, name: &str) {
        self.inner.remove(name);
    }
}

/// Anna and Ben are stored, Ben is in use; then the vault locks.
fn locked_vault() -> (Vault, String) {
    let vault = Vault::default();
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Jellyfin, "ben"));
    save_bundles(&vault, &all);
    let stored = vault.inner.get("konten").unwrap();
    vault.lock(true);
    (vault, stored)
}

fn users(all: &ServerBundles) -> Vec<String> {
    all.bundle(ServerKind::Jellyfin)
        .map(|b| {
            b.accounts()
                .iter()
                .map(|a| a.session.user_name.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn in_use(all: &ServerBundles) -> String {
    all.active().unwrap().active().session.user_name.clone()
}

#[test]
fn a_sign_in_while_locked_joins_the_old_accounts_at_the_next_start() {
    let (vault, stored) = locked_vault();
    let mut all = load_bundles(&vault);
    add_account(&mut all, account(ServerKind::Jellyfin, "carla"));
    save_bundles(&vault, &all);
    assert_eq!(
        vault.inner.get("konten").as_deref(),
        Some(stored.as_str()),
        "the entry nobody could read was touched"
    );

    vault.lock(false);
    let all = load_bundles(&vault);
    assert_eq!(users(&all), ["anna", "ben", "carla"]);
    assert_eq!(in_use(&all), "carla");
    // Stored as one bundle again, nothing left waiting.
    assert!(vault.inner.get("konten").unwrap().contains("token-carla"));
    assert_eq!(vault.inner.get("konten.neu"), None);
    assert_eq!(users(&load_bundles(&vault)), ["anna", "ben", "carla"]);
}

/// The host reads the store again before every call; a vault that refuses the write as well must not cost the account.
#[test]
fn a_sign_in_the_vault_would_not_write_stays_until_it_opens() {
    let (vault, stored) = locked_vault();
    vault.sealed.store(true, Ordering::SeqCst);
    let mut all = load_bundles(&vault);
    add_account(&mut all, account(ServerKind::Jellyfin, "carla"));
    save_bundles(&vault, &all);
    refresh_bundles(&vault, &mut all);
    assert_eq!(users(&all), ["carla"]);
    assert_eq!(vault.inner.get("konten"), Some(stored));

    vault.sealed.store(false, Ordering::SeqCst);
    vault.lock(false);
    refresh_bundles(&vault, &mut all);
    assert_eq!(users(&all), ["anna", "ben", "carla"]);
    assert_eq!(in_use(&all), "carla");
    assert_eq!(users(&load_bundles(&vault)), ["anna", "ben", "carla"]);
}

/// The new account is refused or signed out while the vault is still locked: only it goes.
#[test]
fn losing_the_new_account_leaves_the_locked_ones() {
    let (vault, stored) = locked_vault();
    let mut all = load_bundles(&vault);
    add_account(&mut all, account(ServerKind::Jellyfin, "carla"));
    save_bundles(&vault, &all);
    let key = all.active().unwrap().active_id().to_owned();
    sign_out_revoked(&mut all, &key).unwrap();
    save_bundles(&vault, &all);
    assert_eq!(vault.inner.get("konten"), Some(stored.clone()));
    all.mark_revoked(ServerKind::Jellyfin, None);
    save_bundles(&vault, &all);
    assert_eq!(vault.inner.get("konten"), Some(stored));

    vault.lock(false);
    assert_eq!(users(&load_bundles(&vault)), ["anna", "ben"]);
}

/// A lock that opens again without a sign-in changes nothing.
#[test]
fn a_lock_without_a_sign_in_changes_nothing() {
    let (vault, stored) = locked_vault();
    let mut all = load_bundles(&vault);
    save_bundles(&vault, &all);
    vault.lock(false);
    refresh_bundles(&vault, &mut all);
    assert_eq!(users(&all), ["anna", "ben"]);
    assert_eq!(in_use(&all), "ben");
    assert_eq!(vault.inner.get("konten"), Some(stored));
}
