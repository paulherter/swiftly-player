use std::collections::HashMap;
use std::sync::Mutex;

use crate::bundle::AccountBundle;
use crate::bundles::{ALL_KINDS, Held, POINTER_KEY, ServerBundles, SignInHint, bundle_storage_key};
use swiftly_jellyfin::ServerKind;

/// What a read of one secret found. "Not there" and "there, but the vault would not hand it
/// out" are different: the second must never be taken for an empty store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretRead {
    /// There is no secret under that name.
    Missing,
    /// The secret.
    Value(String),
    /// A secret may exist, but the vault failed (locked Keychain, Keystore error).
    Unreadable,
}

/// Where secrets live: Keychain on Apple, a vault elsewhere. Synchronous; may be called from
/// any thread. Same shape as `swiftly-uniffi`'s foreign `SecretStore`.
pub trait SecretStore: Send + Sync {
    /// The secret under `name`, `None` if there is none.
    fn get(&self, name: &str) -> Option<String>;
    /// Like [`get`](Self::get), but a vault that failed says so. A store that cannot tell the
    /// two apart keeps this default.
    fn read(&self, name: &str) -> SecretRead {
        self.get(name)
            .map_or(SecretRead::Missing, SecretRead::Value)
    }
    /// Stores (replaces) a secret.
    fn set(&self, name: &str, value: &str);
    /// Removes a secret; a missing one is fine.
    fn remove(&self, name: &str);
    /// Whether everything changed so far survives a restart. A store that could not write it (a full disk) tries again
    /// first. A store that cannot tell keeps this default.
    fn flush(&self) -> bool {
        true
    }
    /// The names of what is stored, more than the caller's own is fine; `None` when they cannot be listed completely (a vault
    /// that failed, or one without a list). A store that has no list keeps this default.
    fn names(&self) -> Option<Vec<String>> {
        None
    }
}

/// A [`SecretStore`] in memory, for tests and previews.
#[derive(Default)]
pub struct MemorySecretStore(Mutex<HashMap<String, String>>);

impl MemorySecretStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, name: &str) -> Option<String> {
        self.0.lock().ok()?.get(name).cloned()
    }
    fn set(&self, name: &str, value: &str) {
        if let Ok(mut m) = self.0.lock() {
            m.insert(name.into(), value.into());
        }
    }
    fn remove(&self, name: &str) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(name);
        }
    }
}

/// Reads every bundle and the pointer from the store (`ServerBundles.load`).
///
/// A bundle the vault would not hand out, or that cannot be decoded, is **not** "no accounts":
/// the kind is held back, and [`save_bundles`] never deletes its entry. A bundle that cannot be
/// decoded is also copied to `<key>.defekt` (like `liste.defekt.json` for downloads).
///
/// Accounts signed in while the vault was locked wait under `<key>.neu` ([`save_bundles`]): as soon as the bundle itself can be
/// read they join it, and until then they are what the app has. One that cannot be read itself (signed in before an earlier
/// start, the vault is still locked) stays where it is; this run then writes to the next free entry, `<key>.neu.2` and so on.
pub fn load_bundles(store: &dyn SecretStore) -> ServerBundles {
    let mut found = Vec::new();
    let mut held = Vec::new();
    let mut hints = Vec::new();
    let mut own = Vec::new();
    let mut missed = false;
    let refused = |kind| match store.read(&revoked_key(kind)) {
        SecretRead::Value(marker) => Some(serde_json::from_str::<Marker>(&marker).ok()),
        _ => None,
    };
    for kind in ALL_KINDS {
        let key = bundle_storage_key(kind);
        match store.read(key) {
            SecretRead::Missing => {
                if let Some(marker) = refused(kind) {
                    held.push((kind, Held::Revoked));
                    // "1" is the old marker without an address.
                    hints.extend(marker.map(|m| (kind, m)));
                }
            }
            SecretRead::Unreadable => held.push((kind, Held::Unreadable)),
            SecretRead::Value(text) => match serde_json::from_str::<AccountBundle>(&text) {
                Ok(bundle) => {
                    found.push((kind, bundle));
                    hints.extend(refused(kind).flatten().map(|m| (kind, m)));
                }
                Err(_) => {
                    set_aside(store, key, &text);
                    held.push((kind, Held::Damaged));
                }
            },
        }
        let (new, entries, unread) = waiting_accounts(store, kind);
        missed |= unread;
        if let Some(new) = new {
            let old = found
                .iter()
                .position(|(k, _)| *k == kind)
                .map(|i| found.swap_remove(i).1);
            let locked = held.contains(&(kind, Held::Unreadable));
            let all = joined(old, &new);
            if !locked && let Ok(text) = serde_json::to_string(&all) {
                store.set(key, &text);
                // Only a write that arrived ends the wait.
                if store.read(key) == SecretRead::Value(text) {
                    for n in &entries {
                        store.remove(&waiting_key(kind, *n));
                    }
                    if kind == ServerKind::Plex {
                        store.remove(&revoked_key(kind));
                    }
                }
                held.retain(|(k, _)| *k != kind);
                // The other refused servers keep their way back; plex.tv is one sign-in for all of its servers.
                if kind == ServerKind::Plex {
                    hints.retain(|(k, _)| *k != kind);
                }
            }
            found.push((kind, all));
        }
        if held.contains(&(kind, Held::Unreadable)) {
            own.push((kind, entries));
        }
    }
    let pointer = match store.read(POINTER_KEY) {
        SecretRead::Value(t) => ALL_KINDS.into_iter().find(|k| kind_name(*k) == t),
        _ => None,
    };
    let mut bundles = ServerBundles::new(found, pointer.unwrap_or(ServerKind::Jellyfin));
    for (kind, why) in held {
        bundles.hold(kind, why);
    }
    for (kind, entries) in own {
        bundles.set_waiting(kind, entries);
    }
    if missed {
        bundles.miss_waiting();
    }
    for (kind, marker) in hints {
        for hint in marker.earlier.into_iter().chain([marker.latest]) {
            bundles.add_hint(kind, hint);
        }
    }
    if let Some(kind) = pointer {
        bundles.wish(kind);
    }
    bundles
}

/// What the marker of a kind holds: the latest refused server in the fields an earlier version reads, the ones before it
/// beside them.
#[derive(serde::Serialize, serde::Deserialize)]
struct Marker {
    #[serde(flatten)]
    latest: SignInHint,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    earlier: Vec<SignInHint>,
}

fn marker_text(hints: &[SignInHint]) -> Option<String> {
    let (latest, earlier) = hints.split_last()?;
    serde_json::to_string(&Marker {
        latest: latest.clone(),
        earlier: earlier.to_vec(),
    })
    .ok()
}

/// Reads the store again without losing what only the memory has: an account signed in while the vault was locked joins the
/// stored ones once they can be read, and stays in memory as long as they cannot (a locked vault may refuse the write too).
pub fn refresh_bundles(store: &dyn SecretStore, all: &mut ServerBundles) {
    let mut fresh = load_bundles(store);
    let mut joins = false;
    for kind in ALL_KINDS {
        if all.held(kind) != Some(Held::Unreadable) {
            continue;
        }
        if fresh.held(kind) == Some(Held::Unreadable) {
            // What this run wrote itself cannot be read either: it stays this run's.
            let mut own = all.waiting(kind).to_vec();
            own.extend_from_slice(fresh.waiting(kind));
            fresh.set_waiting(kind, own);
        }
        let Some(new) = all.bundle(kind) else {
            continue;
        };
        joins |= fresh.held(kind) != Some(Held::Unreadable);
        let bundle = joined(fresh.bundle(kind).cloned(), new);
        fresh.set(Some(bundle), kind);
        if all.active_kind() == kind {
            fresh.switch_to(kind);
        }
    }
    if joins {
        save_bundles(store, &fresh);
    }
    *all = fresh;
}

/// The accounts of `old` and then those of `new`; the one in use is the one of `new`.
fn joined(old: Option<AccountBundle>, new: &AccountBundle) -> AccountBundle {
    let Some(mut all) = old else {
        return new.clone();
    };
    for account in new.accounts() {
        all.record(account.clone());
    }
    all.switch_to(new.active_id());
    all
}

/// How many waiting entries a kind has at most: one for each start with a sign-in while the vault stays locked.
const WAITING_ENTRIES: u8 = 4;

/// Where accounts wait that were signed in while the bundle of their kind could not be read: `<key>.neu`, `<key>.neu.2`, ...
fn waiting_key(kind: ServerKind, n: u8) -> String {
    let key = bundle_storage_key(kind);
    if n == 1 {
        format!("{key}.neu")
    } else {
        format!("{key}.neu.{n}")
    }
}

/// The entries where accounts of the bundle entry `name` may wait until they join it ([`load_bundles`]), first one first.
/// Empty for any other name. For a store that finds a second, newer text of a bundle.
pub fn waiting_names(name: &str) -> Vec<String> {
    ALL_KINDS
        .into_iter()
        .find(|kind| bundle_storage_key(*kind) == name)
        .map(|kind| {
            (1..=WAITING_ENTRIES)
                .map(|n| waiting_key(kind, n))
                .collect()
        })
        .unwrap_or_default()
}

/// The waiting accounts of a kind that can be read, and the entries this run may replace: the ones just read, or else the first
/// free one. None when all of them are there or may be there (a vault that says "unreadable" to every name): such an entry is never
/// removed, only a sign-in of this run writes to the first ([`ServerBundles::set`]). Last, whether an entry was passed over because it
/// could not be read or decoded.
fn waiting_accounts(
    store: &dyn SecretStore,
    kind: ServerKind,
) -> (Option<AccountBundle>, Vec<u8>, bool) {
    let mut all = None;
    let mut read = Vec::new();
    let mut free = None;
    let mut unread = false;
    for n in 1..=WAITING_ENTRIES {
        match store.read(&waiting_key(kind, n)) {
            SecretRead::Value(text) => {
                if let Ok(new) = serde_json::from_str::<AccountBundle>(&text) {
                    all = Some(joined(all, &new));
                    read.push(n);
                } else {
                    unread = true;
                }
            }
            SecretRead::Missing => free = free.or(Some(n)),
            SecretRead::Unreadable => unread = true,
        }
    }
    if read.is_empty() {
        read.extend(free);
    }
    (all, read, unread)
}

/// The marker that a kind lost an account to a refused token (u7-5b); it holds no secret.
fn revoked_key(kind: swiftly_jellyfin::ServerKind) -> String {
    format!("{}.widerrufen", bundle_storage_key(kind))
}

/// Keeps a copy of an entry that cannot be decoded: `<key>.defekt`, or the next free
/// `<key>.defekt.2`, ... (the same text is only copied once).
fn set_aside(store: &dyn SecretStore, key: &str, text: &str) {
    for n in 1..=9 {
        let name = if n == 1 {
            format!("{key}.defekt")
        } else {
            format!("{key}.defekt.{n}")
        };
        match store.read(&name) {
            SecretRead::Value(old) if old == text => return,
            SecretRead::Missing => {
                store.set(&name, text);
                return;
            }
            _ => {}
        }
    }
}

/// Writes every kind (removing the empty ones) and the pointer (`ServerBundles.save`).
///
/// A kind that was held back at load is never removed: an unreadable one is not touched at all
/// (an account signed in meanwhile is written next to it, see [`load_bundles`]), a
/// damaged one is only replaced when the user signed in to that kind again (its old text is kept
/// in the `.defekt` copy).
pub fn save_bundles(store: &dyn SecretStore, bundles: &ServerBundles) {
    for kind in ALL_KINDS {
        let key = bundle_storage_key(kind);
        let held = bundles.held(kind);
        let text = bundles
            .bundle(kind)
            .and_then(|b| serde_json::to_string(b).ok());
        match (text, held) {
            (text, Some(Held::Unreadable)) => {
                let mut own = bundles.waiting(kind).iter();
                if let Some(text) = text
                    && let Some(n) = own.next()
                {
                    store.set(&waiting_key(kind, *n), &text);
                }
                for n in own {
                    store.remove(&waiting_key(kind, *n));
                }
            }
            (Some(text), _) => {
                store.set(key, &text);
                match marker_text(bundles.hints(kind)) {
                    Some(marker) => store.set(&revoked_key(kind), &marker),
                    None => store.remove(&revoked_key(kind)),
                }
            }
            (None, Some(Held::Damaged)) => {}
            (None, Some(Held::Revoked)) => {
                store.remove(key);
                let marker = marker_text(bundles.hints(kind)).unwrap_or_else(|| "1".into());
                store.set(&revoked_key(kind), &marker);
            }
            (None, None) => {
                store.remove(key);
                store.remove(&revoked_key(kind));
            }
        }
    }
    if bundles.is_empty() {
        if !bundles.any_held() {
            store.remove(POINTER_KEY);
        }
    } else {
        store.set(
            POINTER_KEY,
            kind_name(bundles.wished().unwrap_or_else(|| bundles.active_kind())),
        );
    }
}

/// Saves `after`, or leaves the store at `before` when `after` could not be written (a full disk, a vault that fails).
/// `false` then: the caller keeps `before` as well and says so. A sign-out that is only forgotten in memory would be
/// signed in again after the next start, without anyone knowing.
#[must_use]
pub fn save_or_put_back(
    store: &dyn SecretStore,
    before: &ServerBundles,
    after: &ServerBundles,
) -> bool {
    // An older failure is not this change's.
    let _ = store.flush();
    save_bundles(store, after);
    if store.flush() {
        return true;
    }
    save_bundles(store, before);
    let _ = store.flush();
    false
}

pub(crate) fn kind_name(kind: ServerKind) -> &'static str {
    match kind {
        ServerKind::Jellyfin | ServerKind::Swiftly => "jellyfin",
        ServerKind::Emby => "emby",
        ServerKind::Plex => "plex",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Account, AccountBundle};
    use swiftly_jellyfin::{ServerKind, Session};

    fn acc(kind: ServerKind, id: &str) -> Account {
        Account::new(Session {
            access_token: "t".into(),
            user_id: id.into(),
            user_name: "n".into(),
            server_url: "https://s.test".into(),
            kind,
        })
    }

    // ServerBundles: Jellyfin keeps the key `konten`, others get their own.
    #[test]
    fn save_and_load_roundtrip_with_pointer() {
        let store = MemorySecretStore::new();
        let mut b = ServerBundles::default();
        b.set(
            Some(AccountBundle::new(acc(ServerKind::Jellyfin, "1"))),
            ServerKind::Jellyfin,
        );
        b.set(
            Some(AccountBundle::new(acc(ServerKind::Emby, "2"))),
            ServerKind::Emby,
        );
        b.switch_to(ServerKind::Emby);
        save_bundles(&store, &b);
        assert!(store.get("konten").is_some());
        assert!(store.get("konten.emby").is_some());
        assert!(store.get("konten.plex").is_none());
        assert_eq!(store.get("aktiveArt").as_deref(), Some("emby"));
        let back = load_bundles(&store);
        assert_eq!(back, b);
        assert_eq!(back.kinds(), vec![ServerKind::Jellyfin, ServerKind::Emby]);
    }

    #[test]
    fn current_kind_losing_its_bundle_hands_over() {
        let mut b = ServerBundles::default();
        b.set(
            Some(AccountBundle::new(acc(ServerKind::Jellyfin, "1"))),
            ServerKind::Jellyfin,
        );
        b.set(
            Some(AccountBundle::new(acc(ServerKind::Plex, "2"))),
            ServerKind::Plex,
        );
        b.switch_to(ServerKind::Plex);
        b.set(None, ServerKind::Plex);
        assert_eq!(b.active_kind(), ServerKind::Jellyfin);
        b.switch_to(ServerKind::Emby);
        assert_eq!(b.active_kind(), ServerKind::Jellyfin);
    }

    #[test]
    fn broken_entry_counts_as_missing_and_empty_save_clears() {
        let store = MemorySecretStore::new();
        store.set("konten", "kein JSON");
        store.set("aktiveArt", "plex");
        let b = load_bundles(&store);
        assert!(b.is_empty());
        save_bundles(&store, &b);
        // The damaged entry stays where it is and is also set aside (u7-1).
        assert_eq!(store.get("konten").as_deref(), Some("kein JSON"));
        assert_eq!(store.get("konten.defekt").as_deref(), Some("kein JSON"));
        assert_eq!(store.get("aktiveArt").as_deref(), Some("plex"));
        let empty = MemorySecretStore::new();
        save_bundles(&empty, &ServerBundles::default());
        assert!(empty.get("konten").is_none() && empty.get("aktiveArt").is_none());
    }

    #[test]
    fn plex_account_key_uses_the_machine() {
        let mut a = acc(ServerKind::Plex, "u");
        a.plex = Some(swiftly_plex::PlexSessionDetails::new("m1", "Box", "tok"));
        assert_eq!(a.account_key(), "plex:m1|u");
        assert_eq!(a.server_identity(), "plex:m1");
        let json = serde_json::to_string(&a).expect("enc");
        assert_eq!(serde_json::from_str::<Account>(&json).expect("dec"), a);
        assert_eq!(
            acc(ServerKind::Emby, "u").account_key(),
            "emby:https://s.test|u"
        );
    }
}
