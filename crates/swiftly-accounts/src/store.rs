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
pub fn load_bundles(store: &dyn SecretStore) -> ServerBundles {
    let mut found = Vec::new();
    let mut held = Vec::new();
    let mut hints = Vec::new();
    for kind in ALL_KINDS {
        let key = bundle_storage_key(kind);
        match store.read(key) {
            SecretRead::Missing => {
                if let SecretRead::Value(marker) = store.read(&revoked_key(kind)) {
                    held.push((kind, Held::Revoked));
                    // "1" is the old marker without an address.
                    if let Ok(hint) = serde_json::from_str::<SignInHint>(&marker) {
                        hints.push((kind, hint));
                    }
                }
            }
            SecretRead::Unreadable => held.push((kind, Held::Unreadable)),
            SecretRead::Value(text) => match serde_json::from_str::<AccountBundle>(&text) {
                Ok(bundle) => found.push((kind, bundle)),
                Err(_) => {
                    set_aside(store, key, &text);
                    held.push((kind, Held::Damaged));
                }
            },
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
    for (kind, hint) in hints {
        bundles.set_hint(kind, Some(hint));
    }
    if let Some(kind) = pointer {
        bundles.wish(kind);
    }
    bundles
}

/// The marker that a kind lost its last account to a refused token (u7-5b); it holds no secret.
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
/// A kind that was held back at load is never removed: an unreadable one is not touched at all, a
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
            (_, Some(Held::Unreadable)) => {}
            (Some(text), _) => {
                store.set(key, &text);
                store.remove(&revoked_key(kind));
            }
            (None, Some(Held::Damaged)) => {}
            (None, Some(Held::Revoked)) => {
                store.remove(key);
                let marker = bundles
                    .sign_in_hint(kind)
                    .and_then(|h| serde_json::to_string(h).ok())
                    .unwrap_or_else(|| "1".into());
                store.set(&revoked_key(kind), &marker);
            }
            (None, None) => store.remove(key),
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
