//! The host side of `swiftly_seerr::clear_stray_passwords`: the names in its secure store, and the accounts of the host that
//! keeps them itself. Which passwords go is the core's rule; no value ever crosses.

use std::sync::Arc;

use swiftly_accounts::{SecretRead, SecretStore, ServerBundles};
use swiftly_library::Store;
use swiftly_seerr::{PasswordOwner, PasswordVault, STRAY_PASSWORDS_CLEARED};
use swiftly_vm::{SeerrStash, ViewCache};

/// The names in the host's secure store.
#[uniffi::export(with_foreign)]
pub trait SeerrPasswordNames: Send + Sync {
    /// The names in the store, more than Seerr's is fine; `None` when they cannot be listed completely (locked, an error).
    fn names(&self) -> Option<Vec<String>>;
    /// Removes one entry; `false` when it is still there.
    fn remove(&self, name: String) -> bool;
}

/// The host's own account list (Android), as `legacy_bundle_*` takes it.
#[uniffi::export(with_foreign)]
pub trait SeerrAccountsText: Send + Sync {
    /// The whole list; `None` while a part of it cannot be read.
    fn text(&self) -> Option<String>;
}

struct Vault<'a>(Arc<dyn SeerrPasswordNames>, &'a dyn Store);

impl PasswordVault for Vault<'_> {
    fn cleared(&self) -> bool {
        self.1.read(STRAY_PASSWORDS_CLEARED).is_some()
    }
    fn set_cleared(&self) {
        self.1.write(STRAY_PASSWORDS_CLEARED, b"1");
    }
    fn names(&self) -> Option<Vec<String>> {
        self.0.names()
    }
    fn remove(&self, name: &str) -> bool {
        self.0.remove(name.to_owned())
    }
}

pub(crate) fn clear(
    names: Arc<dyn SeerrPasswordNames>,
    store: &dyn Store,
    own: impl FnOnce() -> Option<Vec<PasswordOwner>>,
) -> bool {
    swiftly_seerr::clear_stray_passwords(&Vault(names, store), own)
}

/// Keeps the Seerr answers of everybody who is here (`SeerrStash::keep_only`). `false`: something could not be read, so nobody
/// knows whose they are, and all of them stay.
pub(crate) fn keep_answers(
    cache: Option<&ViewCache>,
    names: &dyn SeerrPasswordNames,
    secrets: &dyn SecretStore,
    accounts: impl FnOnce() -> Option<ServerBundles>,
) -> bool {
    let Some(cache) = cache else { return true };
    SeerrStash::keep_only(cache, || {
        let names = names.names()?;
        let all = accounts().filter(|all| !all.any_unreadable())?;
        let mut stored = Vec::new();
        for name in names {
            if !name.starts_with("seerr|") || name.rsplit('|').next() == Some("passwort") {
                continue;
            }
            match secrets.read(&name) {
                SecretRead::Value(text) => stored.push(text),
                SecretRead::Missing => {}
                SecretRead::Unreadable => return None,
            }
        }
        Some(SeerrStash::sessions_of(&all, &stored))
    })
    .is_some()
}

/// Replicas for the tests of both ways in.
#[cfg(test)]
pub(crate) mod replica {
    use std::sync::Mutex;

    pub(crate) const HOME: &str = "https://media.example";

    /// A store with one own and one strange password.
    pub(crate) struct Names(pub(crate) Mutex<Vec<String>>);
    impl Names {
        pub(crate) fn new(own: &str) -> Self {
            Self(Mutex::new(vec![
                swiftly_seerr::password_slot(HOME, own),
                swiftly_seerr::password_slot(HOME, "somebody"),
            ]))
        }
        pub(crate) fn count(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }
    impl super::SeerrPasswordNames for Names {
        fn names(&self) -> Option<Vec<String>> {
            Some(self.0.lock().unwrap().clone())
        }
        fn remove(&self, name: String) -> bool {
            self.0.lock().unwrap().retain(|n| *n != name);
            true
        }
    }
}
