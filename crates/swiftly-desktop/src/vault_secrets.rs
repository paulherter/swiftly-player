//! The secrets of a system with a vault (Windows Credential Manager, macOS Keychain): the vault, and the private file for
//! what the vault would not take.
#![cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]

use crate::store::FileSecrets;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use swiftly_accounts::{SecretRead, SecretStore};

/// The vault of the system.
pub(crate) trait Vault: Send + Sync {
    /// [`SecretRead::Missing`] only when the vault says there is no such entry.
    fn read(&self, name: &str) -> SecretRead;
    /// Whether the vault took it.
    fn write(&self, name: &str, value: &str) -> bool;
    /// Whether the entry is gone (or never was).
    fn remove(&self, name: &str) -> bool;
    /// The names of the entries under Seerr's prefix; `None` when they cannot be listed. A vault without a list keeps this.
    fn seerr_names(&self) -> Option<Vec<String>> {
        None
    }
    /// A value went to the private file instead.
    fn refused(&self, _name: &str) {}
}

/// The vault with the file behind it.
///
/// **What stands in the file is newer than the vault.** Every change goes to the file first, then to the vault, and leaves
/// the file only when the vault has taken it. So a crash or a vault that fails in between costs nothing, the older entry of
/// the vault never overrules the newer one, and an entry removed meanwhile does not come back. What is left is handed over
/// at the next start, or with the next change of that entry.
///
/// A vault that cannot be read is not written to either: its answer would say nothing about what is there.
pub(crate) struct VaultSecrets<V> {
    vault: V,
    file: FileSecrets,
    /// One change at a time; a reader of the vault waits for it, because an entry is replaced in several steps.
    one: Mutex<()>,
    /// What the last run left in the file was looked through.
    settled: AtomicBool,
}

/// Next to a value in the file: it was written by this rule. An earlier version left values without it.
const NEWER: &str = "newer";
/// Instead of a value in the file: the entry of the vault is to go.
const REMOVED: &str = "removed";
/// The name of that note. No secret has a control character in its name.
const NOTE: &str = "\u{1}note";

/// What the file says about a name.
enum Kept {
    /// Nothing: the vault counts.
    Nothing,
    Newer(String),
    /// A value of an earlier version, which took a vault that failed for an empty one.
    Old(String),
    Removed,
    /// The file cannot be read.
    Unknown,
}

fn note(name: &str) -> String {
    format!("{name}{NOTE}")
}

impl<V: Vault> VaultSecrets<V> {
    pub(crate) fn new(vault: V, file: FileSecrets) -> Self {
        let store = Self {
            vault,
            file,
            one: Mutex::new(()),
            settled: AtomicBool::new(false),
        };
        drop(store.turn());
        store
    }

    /// The lock of a change, with the file looked through.
    fn turn(&self) -> MutexGuard<'_, ()> {
        let turn = self.one.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.settled.load(Ordering::SeqCst)
            && let Some(names) = self.file.names()
        {
            self.settle(&names);
            self.settled.store(true, Ordering::SeqCst);
        }
        turn
    }

    fn kept(&self, name: &str) -> Kept {
        let note = match self.file.read(&note(name)) {
            SecretRead::Unreadable => return Kept::Unknown,
            SecretRead::Missing => None,
            SecretRead::Value(note) => Some(note),
        };
        match (self.file.read(name), note.as_deref()) {
            (SecretRead::Unreadable, _) => Kept::Unknown,
            (_, Some(REMOVED)) => Kept::Removed,
            (SecretRead::Missing, _) => Kept::Nothing,
            (SecretRead::Value(v), Some(_)) => Kept::Newer(v),
            (SecretRead::Value(v), None) => Kept::Old(v),
        }
    }

    fn keep(&self, name: &str, value: &str) {
        self.file
            .change(&[(name, Some(value)), (note(name).as_str(), Some(NEWER))]);
    }

    fn forget(&self, name: &str) {
        self.file
            .change(&[(name, None), (note(name).as_str(), None)]);
    }

    /// Hands a value that stands in the file to the vault. Whether it is there now.
    fn hand_over(&self, name: &str, value: &str) -> bool {
        let taken = match self.vault.read(name) {
            SecretRead::Unreadable => false,
            SecretRead::Value(v) if v == value => true,
            _ => self.vault.write(name, value),
        };
        if taken {
            self.forget(name);
        }
        taken
    }

    fn settle(&self, names: &[String]) {
        let mut names: Vec<&str> = names
            .iter()
            .map(|n| n.strip_suffix(NOTE).unwrap_or(n))
            .collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            match self.kept(name) {
                Kept::Removed => {
                    if self.vault.remove(name) {
                        self.forget(name);
                    }
                }
                Kept::Newer(value) => {
                    self.hand_over(name, &value);
                }
                Kept::Old(value) => self.settle_old(name, &value),
                Kept::Nothing | Kept::Unknown => {}
            }
        }
    }

    /// A value an earlier version left. It is the newer one, but a bundle of accounts was begun anew without a look at the
    /// one in the vault: it waits beside it and joins it (`load_bundles`), so neither loses an account.
    fn settle_old(&self, name: &str, value: &str) {
        let other = match self.vault.read(name) {
            SecretRead::Missing => false,
            SecretRead::Value(v) => v != value,
            SecretRead::Unreadable => true,
        };
        let places = swiftly_accounts::waiting_names(name);
        if !other || places.is_empty() {
            self.keep(name, value);
            self.hand_over(name, value);
            return;
        }
        let mut unsure = None;
        for place in &places {
            if !matches!(self.kept(place), Kept::Nothing) {
                continue;
            }
            match self.vault.read(place) {
                SecretRead::Missing => {
                    unsure = Some(place);
                    break;
                }
                // The last one: nothing was ever put there but after three others.
                SecretRead::Unreadable => unsure = Some(place),
                SecretRead::Value(_) => {}
            }
        }
        if let Some(place) = unsure {
            self.file.change(&[
                (name, None),
                (place.as_str(), Some(value)),
                (note(place).as_str(), Some(NEWER)),
            ]);
            self.hand_over(place, value);
        }
    }
}

impl<V: Vault> SecretStore for VaultSecrets<V> {
    fn get(&self, name: &str) -> Option<String> {
        match self.read(name) {
            SecretRead::Value(v) => Some(v),
            SecretRead::Missing | SecretRead::Unreadable => None,
        }
    }
    fn read(&self, name: &str) -> SecretRead {
        let _turn = self.turn();
        match self.kept(name) {
            Kept::Newer(v) | Kept::Old(v) => SecretRead::Value(v),
            Kept::Removed => SecretRead::Missing,
            // The file may hold something newer than the vault.
            Kept::Unknown => SecretRead::Unreadable,
            Kept::Nothing => self.vault.read(name),
        }
    }
    fn set(&self, name: &str, value: &str) {
        let _turn = self.turn();
        if matches!(self.kept(name), Kept::Nothing)
            && self.vault.read(name) == SecretRead::Value(value.into())
        {
            return;
        }
        self.keep(name, value);
        if !self.hand_over(name, value) {
            self.vault.refused(name);
        }
    }
    fn remove(&self, name: &str) {
        let _turn = self.turn();
        // A value in the file must not outlive a crash between the two.
        if !matches!(self.kept(name), Kept::Nothing) {
            self.file
                .change(&[(name, None), (note(name).as_str(), Some(REMOVED))]);
        }
        if self.vault.remove(name) {
            self.forget(name);
        } else {
            self.file
                .change(&[(name, None), (note(name).as_str(), Some(REMOVED))]);
        }
    }
    /// What stands in the file and the Seerr entries of the vault; the vault's other entries are not listed.
    fn names(&self) -> Option<Vec<String>> {
        let _turn = self.turn();
        let mut names = self.file.names()?;
        names.retain(|n| !n.ends_with(NOTE));
        names.extend(self.vault.seerr_names()?);
        names.sort_unstable();
        names.dedup();
        Some(names)
    }
    /// What the file could not take is safe as well once the vault has it.
    fn flush(&self) -> bool {
        let _turn = self.turn();
        if self.file.flush() {
            return true;
        }
        if let Some(names) = self.file.names() {
            self.settle(&names);
        }
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use swiftly_accounts::{Account, ServerBundles, add_account, load_bundles, save_bundles};
    use swiftly_jellyfin::{ServerKind, Session};

    /// A system vault that outlives the app and can fail in each of its three ways.
    #[derive(Default)]
    struct Fake {
        entries: Mutex<BTreeMap<String, String>>,
        no_read: AtomicBool,
        no_write: AtomicBool,
        no_remove: AtomicBool,
        /// Looked into while an entry is written, as a crash at that moment would leave it.
        file: Mutex<Option<PathBuf>>,
        safe: Mutex<Vec<bool>>,
    }

    impl Fake {
        fn fails(&self, on: bool) {
            for f in [&self.no_read, &self.no_write, &self.no_remove] {
                f.store(on, Ordering::SeqCst);
            }
        }
        fn entries(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
            self.entries.lock().unwrap_or_else(PoisonError::into_inner)
        }
        fn has(&self, name: &str) -> Option<String> {
            self.entries().get(name).cloned()
        }
        fn put(&self, name: &str, value: &str) {
            self.entries().insert(name.into(), value.into());
        }
    }

    impl Vault for Arc<Fake> {
        fn read(&self, name: &str) -> SecretRead {
            if self.no_read.load(Ordering::SeqCst) {
                return SecretRead::Unreadable;
            }
            self.has(name)
                .map_or(SecretRead::Missing, SecretRead::Value)
        }
        fn write(&self, name: &str, value: &str) -> bool {
            if self.no_write.load(Ordering::SeqCst) {
                return false;
            }
            if let Some(path) = &*self.file.lock().unwrap() {
                let kept = FileSecrets::open(path.clone()).get(name);
                self.safe
                    .lock()
                    .unwrap()
                    .push(kept.as_deref() == Some(value));
            }
            self.put(name, value);
            true
        }
        fn remove(&self, name: &str) -> bool {
            if self.no_remove.load(Ordering::SeqCst) {
                return false;
            }
            self.entries().remove(name);
            true
        }
        fn seerr_names(&self) -> Option<Vec<String>> {
            if self.no_read.load(Ordering::SeqCst) {
                return None;
            }
            let entries = self.entries();
            Some(
                entries
                    .keys()
                    .filter(|n| n.starts_with("seerr|"))
                    .cloned()
                    .collect(),
            )
        }
    }

    fn dir() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "swiftly-vault-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A start of the app: the vault and the file are what the last run left.
    fn start(vault: &Arc<Fake>, dir: &Path) -> VaultSecrets<Arc<Fake>> {
        VaultSecrets::new(
            Arc::clone(vault),
            FileSecrets::open(dir.join("secrets.json")),
        )
    }

    fn value(text: &str) -> SecretRead {
        SecretRead::Value(text.into())
    }

    fn account(user: &str) -> Account {
        Account::new(Session {
            access_token: format!("token-{user}"),
            user_id: user.into(),
            user_name: user.into(),
            server_url: "https://s.test".into(),
            kind: ServerKind::Jellyfin,
        })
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

    #[test]
    fn only_no_entry_is_missing() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        let s = start(&vault, &dir);
        assert_eq!(s.read("a"), SecretRead::Missing);
        s.set("a", "1");
        assert_eq!(s.read("a"), value("1"));
        vault.fails(true);
        assert_eq!(s.read("a"), SecretRead::Unreadable);
        assert_eq!(s.read("never set"), SecretRead::Unreadable);
        assert_eq!(s.get("a"), None);
        vault.fails(false);
        assert_eq!(s.read("a"), value("1"));
    }

    #[test]
    fn what_was_kept_in_the_file_wins_after_the_restart_and_goes_home() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        start(&vault, &dir).set("a", "old");
        vault.no_write.store(true, Ordering::SeqCst);
        let s = start(&vault, &dir);
        s.set("a", "new");
        assert_eq!(s.read("a"), value("new"), "in the same run");
        // Still refused at the next start, then well again.
        assert_eq!(start(&vault, &dir).read("a"), value("new"));
        vault.fails(true);
        assert_eq!(start(&vault, &dir).read("a"), value("new"));
        vault.fails(false);
        assert_eq!(start(&vault, &dir).read("a"), value("new"));
        assert_eq!(vault.has("a").as_deref(), Some("new"));
        assert_eq!(
            FileSecrets::open(dir.join("secrets.json")).get("a"),
            None,
            "nothing stays in the file"
        );
        // A later value is not overruled by anything the outage left.
        start(&vault, &dir).set("a", "newest");
        assert_eq!(start(&vault, &dir).read("a"), value("newest"));
    }

    #[test]
    fn what_was_removed_while_the_vault_failed_does_not_come_back() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        start(&vault, &dir).set("a", "1");
        vault.fails(true);
        let s = start(&vault, &dir);
        s.remove("a");
        assert_eq!(s.read("a"), SecretRead::Missing);
        vault.fails(false);
        assert_eq!(start(&vault, &dir).read("a"), SecretRead::Missing);
        assert_eq!(vault.has("a"), None);
        // The name is free again.
        start(&vault, &dir).set("a", "2");
        assert_eq!(start(&vault, &dir).read("a"), value("2"));
    }

    /// Writing an entry of the vault replaces the old one in several steps: a crash in between must not cost the value.
    #[test]
    fn a_value_is_in_the_file_while_the_vault_takes_it() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        *vault.file.lock().unwrap() = Some(dir.join("secrets.json"));
        let s = start(&vault, &dir);
        s.set("a", "1");
        assert_eq!(*vault.safe.lock().unwrap(), [true]);
        s.set("a", "1");
        assert_eq!(vault.safe.lock().unwrap().len(), 1, "no change, no write");
    }

    /// F-15 on the desktop: a start with a failing vault, a sign-in meanwhile, and the next start has everybody.
    #[test]
    fn a_failing_vault_costs_no_account() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        let s = start(&vault, &dir);
        let mut all = load_bundles(&s);
        add_account(&mut all, account("anna"));
        add_account(&mut all, account("ben"));
        save_bundles(&s, &all);
        for writes in [false, true] {
            vault.fails(true);
            vault.no_write.store(!writes, Ordering::SeqCst);
            let s = start(&vault, &dir);
            let mut all = load_bundles(&s);
            assert!(all.any_unreadable(), "not simply signed out");
            add_account(&mut all, account(if writes { "dora" } else { "carla" }));
            save_bundles(&s, &all);
        }
        vault.fails(false);
        let all = load_bundles(&start(&vault, &dir));
        let mut names = users(&all);
        names.sort();
        assert_eq!(names, ["anna", "ben", "carla", "dora"]);
        assert_eq!(all.active().unwrap().active().session.user_name, "dora");
    }

    /// What an earlier version left: it took a failing vault for an empty one and kept the new sign-in in the file, without
    /// a note that it is newer. Both the accounts of the vault and the one of the file belong to the person.
    #[test]
    fn a_sign_in_an_earlier_version_kept_in_the_file_joins_the_vault() {
        for still_failing in [false, true] {
            let (vault, dir) = (Arc::new(Fake::default()), dir());
            let bundle = |user: &str| {
                let store = swiftly_accounts::MemorySecretStore::new();
                let mut all = ServerBundles::default();
                add_account(&mut all, account(user));
                save_bundles(&store, &all);
                store.get("konten").unwrap()
            };
            vault.put("konten", &bundle("anna"));
            FileSecrets::open(dir.join("secrets.json")).set("konten", &bundle("ben"));
            if still_failing {
                vault.fails(true);
                assert_eq!(users(&load_bundles(&start(&vault, &dir))), ["ben"]);
                vault.fails(false);
            }
            let all = load_bundles(&start(&vault, &dir));
            assert_eq!(users(&all), ["anna", "ben"]);
            assert_eq!(all.active().unwrap().active().session.user_name, "ben");
            assert_eq!(users(&load_bundles(&start(&vault, &dir))), ["anna", "ben"]);
        }
    }

    /// The file may hold something newer than the vault: while it cannot be read, nobody knows.
    #[test]
    fn a_file_that_cannot_be_read_makes_nothing_missing() {
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        std::fs::create_dir(dir.join("secrets.json")).unwrap();
        let s = start(&vault, &dir);
        assert_eq!(s.read("a"), SecretRead::Unreadable);
        s.set("a", "1");
        assert_eq!(s.read("a"), value("1"));
        std::fs::remove_dir(dir.join("secrets.json")).unwrap();
        assert_eq!(s.read("a"), value("1"));
        assert_eq!(s.read("b"), SecretRead::Missing);
        assert_eq!(start(&vault, &dir).read("a"), value("1"));
    }

    /// Linux keeps its secrets in the file alone: the same rules without a vault.
    #[test]
    fn the_file_alone_loses_nothing_while_it_cannot_be_read() {
        let dir = dir();
        let (path, away) = (dir.join("secrets.json"), dir.join("away"));
        let s = FileSecrets::open(path.clone());
        assert_eq!(s.read("a"), SecretRead::Missing);
        s.set("a", "1");
        s.set("b", "1");
        s.set("c", "1");
        // Something else stands in its place; the file itself is whole.
        std::fs::rename(&path, &away).unwrap();
        std::fs::create_dir(&path).unwrap();
        let s = FileSecrets::open(path.clone());
        assert_eq!(s.read("a"), SecretRead::Unreadable);
        assert_eq!(s.read("d"), SecretRead::Unreadable);
        s.set("b", "2");
        s.remove("c");
        assert_eq!(
            (s.read("b"), s.read("c")),
            (value("2"), SecretRead::Missing)
        );
        // Another start, still the same: what was changed is not forgotten.
        let s = FileSecrets::open(path.clone());
        assert_eq!(s.read("b"), value("2"));
        s.set("d", "2");
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(&away, &path).unwrap();
        for s in [s, FileSecrets::open(path.clone())] {
            assert_eq!(s.read("a"), value("1"));
            assert_eq!(s.read("b"), value("2"));
            assert_eq!(s.read("c"), SecretRead::Missing);
            assert_eq!(s.read("d"), value("2"));
        }
        // Later changes are not overruled by the ones that waited.
        FileSecrets::open(path.clone()).set("b", "3");
        assert_eq!(FileSecrets::open(path).read("b"), value("3"));
    }

    /// The start clears a stranger's Seerr password from the vault and from the file, and nothing while either cannot be read.
    #[test]
    fn stray_seerr_passwords_go_from_the_vault_and_the_file() {
        use swiftly_seerr::password_slot;
        let (vault, dir) = (Arc::new(Fake::default()), dir());
        let (own, stray) = (
            password_slot("https://s.test", "anna"),
            password_slot("https://s.test", "somebody"),
        );
        let in_file = password_slot("https://s.test", "nobody");
        let s = start(&vault, &dir);
        let mut all = load_bundles(&s);
        add_account(&mut all, account("anna"));
        save_bundles(&s, &all);
        s.set(&own, "1");
        s.set(&stray, "2");
        vault.no_write.store(true, Ordering::SeqCst);
        s.set(&in_file, "3");
        let settings = Arc::new(swiftly_settings::MemoryStore::default());
        let secrets: Arc<dyn SecretStore> = Arc::new(s);
        let clear = || crate::seerr_start::clear_stray_passwords(&secrets, &*settings);

        vault.no_read.store(true, Ordering::SeqCst);
        assert_eq!(secrets.names(), None);
        assert!(!clear(), "the vault cannot be read");
        vault.no_read.store(false, Ordering::SeqCst);
        assert_eq!(vault.has(&stray).as_deref(), Some("2"));

        assert!(clear());
        assert_eq!(secrets.read(&stray), SecretRead::Missing);
        assert_eq!(secrets.read(&in_file), SecretRead::Missing);
        assert_eq!(secrets.read(&own), value("1"));
        assert_eq!(users(&load_bundles(&*secrets)), ["anna"]);
        assert_eq!(vault.has(&stray), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A full disk alone costs nothing while the vault works; with a failing vault the app must not say "saved".
    #[test]
    fn what_neither_the_vault_nor_the_file_took_is_told() {
        let dir = dir();
        let vault = Arc::new(Fake::default());
        let s = start(&vault, &dir);
        std::fs::create_dir(dir.join("secrets.json")).unwrap();
        vault.fails(true);
        s.set("a", "1");
        assert!(!s.flush());
        assert_eq!(s.read("a"), value("1"), "for this run");
        vault.fails(false);
        std::fs::remove_dir(dir.join("secrets.json")).unwrap();
        assert!(s.flush());
        assert_eq!(start(&vault, &dir).read("a"), value("1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
