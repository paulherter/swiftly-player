//! F-15: an account signed in while the vault was locked survives more starts with the vault still locked.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};

use swiftly_accounts::{
    Account, MemorySecretStore, SecretRead, SecretStore, ServerBundles, add_account, load_bundles,
    refresh_bundles, save_bundles, sign_out_revoked,
};
use swiftly_jellyfin::{ServerKind, Session};

fn account(user: &str) -> Account {
    Account::new(Session {
        access_token: format!("token-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "https://s.test".into(),
        kind: ServerKind::Jellyfin,
    })
}

/// A vault as the phones have it: locked it hands nothing out, but still says when there is no entry at all. A `mute` one says
/// "unreadable" to every name, also when there is nothing.
#[derive(Default)]
struct Vault {
    inner: MemorySecretStore,
    locked: AtomicBool,
    mute: AtomicBool,
}

impl SecretStore for Vault {
    fn get(&self, name: &str) -> Option<String> {
        match self.read(name) {
            SecretRead::Value(text) => Some(text),
            _ => None,
        }
    }
    fn read(&self, name: &str) -> SecretRead {
        match self.inner.get(name) {
            None if self.mute.load(Ordering::SeqCst) => SecretRead::Unreadable,
            None => SecretRead::Missing,
            Some(_) if self.locked.load(Ordering::SeqCst) => SecretRead::Unreadable,
            Some(text) => SecretRead::Value(text),
        }
    }
    fn set(&self, name: &str, value: &str) {
        self.inner.set(name, value);
    }
    fn remove(&self, name: &str) {
        self.inner.remove(name);
    }
}

/// Anna is stored, the vault locks, Carla signs in; then the app starts again with the vault still locked.
fn second_start() -> (Vault, ServerBundles) {
    let vault = Vault::default();
    let mut all = ServerBundles::default();
    add_account(&mut all, account("anna"));
    save_bundles(&vault, &all);
    vault.locked.store(true, Ordering::SeqCst);
    let mut all = load_bundles(&vault);
    add_account(&mut all, account("carla"));
    save_bundles(&vault, &all);
    let again = load_bundles(&vault);
    (vault, again)
}

fn users_once_open(vault: &Vault) -> Vec<String> {
    vault.locked.store(false, Ordering::SeqCst);
    let users = |all: &ServerBundles| -> Vec<String> {
        all.bundle(ServerKind::Jellyfin)
            .unwrap()
            .accounts()
            .iter()
            .map(|a| a.session.user_name.clone())
            .collect()
    };
    let found = users(&load_bundles(vault));
    // Stored as one bundle again: the next start finds the same.
    assert_eq!(users(&load_bundles(vault)), found);
    assert!(
        ["konten.neu", "konten.neu.2", "konten.neu.3", "konten.neu.4"]
            .iter()
            .all(|key| vault.inner.get(key).is_none()),
        "something still waits"
    );
    found
}

#[test]
fn a_save_without_a_sign_in_keeps_the_waiting_account() {
    let (vault, all) = second_start();
    save_bundles(&vault, &all);
    assert_eq!(users_once_open(&vault), ["anna", "carla"]);
}

#[test]
fn a_second_sign_in_does_not_replace_the_waiting_account() {
    let (vault, mut all) = second_start();
    add_account(&mut all, account("dora"));
    save_bundles(&vault, &all);
    refresh_bundles(&vault, &mut all);
    save_bundles(&vault, &all);
    assert_eq!(users_once_open(&vault), ["anna", "carla", "dora"]);
}

/// Only the account of this run goes, also after the store was read again in between.
#[test]
fn losing_the_second_account_leaves_the_waiting_one() {
    let (vault, mut all) = second_start();
    add_account(&mut all, account("dora"));
    save_bundles(&vault, &all);
    refresh_bundles(&vault, &mut all);
    let key = all.active().unwrap().active_id().to_owned();
    sign_out_revoked(&mut all, &key).unwrap();
    save_bundles(&vault, &all);
    assert_eq!(users_once_open(&vault), ["anna", "carla"]);
}

/// Nobody signed in during this start, so nothing of this run waits: the entry it never read stays.
#[test]
fn a_mute_vault_keeps_the_waiting_account_too() {
    let (vault, _) = second_start();
    vault.mute.store(true, Ordering::SeqCst);
    let mut all = load_bundles(&vault);
    save_bundles(&vault, &all);
    refresh_bundles(&vault, &mut all);
    all.set(None, ServerKind::Jellyfin);
    save_bundles(&vault, &all);
    vault.mute.store(false, Ordering::SeqCst);
    assert_eq!(users_once_open(&vault), ["anna", "carla"]);
}

/// Every waiting entry is taken by an earlier start: a start without a sign-in removes none of them.
#[test]
fn a_start_without_a_sign_in_keeps_four_waiting_accounts() {
    let (vault, mut all) = second_start();
    for user in ["dora", "emil", "frida"] {
        add_account(&mut all, account(user));
        save_bundles(&vault, &all);
        all = load_bundles(&vault);
    }
    save_bundles(&vault, &all);
    assert_eq!(
        users_once_open(&vault),
        ["anna", "carla", "dora", "emil", "frida"]
    );
}
