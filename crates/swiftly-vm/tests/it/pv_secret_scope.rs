//! Store guard (class "per-user value in a per-server slot", u4-1): a secret of one user must never sit in a store
//! slot that every profile of the server reads.
//!
//! 1. Every key of `keys.rs` that is stored per server must be named below as server-wide or as profile data; a new one
//!    fails here until someone decides which it is. No per-server key may look like a secret.
//! 2. The Seerr session is not in `keys.rs` (it is `seerr<suffix>`, built in the core); the slot must follow the profile.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_seerr::SeerrAccess;
use swiftly_settings::{KeyValueStore, MemoryStore, keys};
use swiftly_vm::{scope_seerr, store_seerr, stored_seerr};

/// Per server and the same for every profile of it.
const SERVER_WIDE: [&str; 5] = [
    "immerDirectPlay",
    "bitratenGrenze",
    "bitratenGrenzeMobil",
    "seerrServer",
    "droppedneedleServer",
];
/// Per server, but a profile's own choice (u4-8 tracks this; not a secret).
const PROFILE_DATA: [&str; 11] = [
    "startBibliotheken",
    "bibliothekenAus",
    "seitenleisteBibliotheken",
    "startReihenfolge",
    "liveVersteckt",
    "liveLetzterSender",
    "liveOffenerStream",
    "liveFavoritenLokal",
    "liveGruppe",
    "liveSortierung",
    "seerrModus",
];
const SECRET_WORDS: [&str; 7] = [
    "token", "cookie", "secret", "passwort", "password", "session", "sid",
];

#[test]
fn every_per_server_key_is_classified_and_none_is_a_secret() {
    for info in keys::ALL.iter().filter(|k| k.scope.is_per_server()) {
        let lower = info.name.to_lowercase();
        assert!(
            !SECRET_WORDS.iter().any(|w| lower.contains(w)),
            "{} is stored per server but looks like a per-user secret: give it a profile-owned slot (see scope_seerr)",
            info.name
        );
        assert!(
            SERVER_WIDE.contains(&info.name) || PROFILE_DATA.contains(&info.name),
            "{} is stored per server and not classified: list it in SERVER_WIDE (the same for every profile) or PROFILE_DATA",
            info.name
        );
    }
}

#[test]
fn a_seerr_session_slot_follows_the_profile() {
    let store = MemoryStore::new();
    let suffix = "|https://jf.test";
    let session = SeerrAccess::new("https://seerr.test", "connect.sid=A-SECRET", &[]);

    scope_seerr(&store, suffix, "user-a");
    store_seerr(&store, suffix, Some(&session), 10.0);
    assert_eq!(stored_seerr(&store, suffix), Some(session.clone()));

    // Profile B of the same server must not read, or be able to push, A's cookie.
    scope_seerr(&store, suffix, "user-b");
    assert_eq!(
        stored_seerr(&store, suffix),
        None,
        "B reads A's Seerr session"
    );

    // Back to A: the session is still there.
    scope_seerr(&store, suffix, "user-a");
    assert_eq!(stored_seerr(&store, suffix), Some(session));
    let _ = store.keys();
}

/// Wave B (settings plan 1.3): these six used to be device-only and now follow the account.
const NOW_SYNCED: [&str; 6] = [
    "technikschild",
    "leereSerienAusblenden",
    "gesehenVonAn",
    "utJeTitel",
    "tonJeTitel",
    "loeschenSperren",
];

#[test]
fn every_key_is_classified_synced_or_device_and_no_secret_is_in_either() {
    use swiftly_settings::Scope;
    use swiftly_settings::sync::ENTRIES;
    for info in keys::ALL.iter() {
        let lower = info.name.to_lowercase();
        assert!(
            !SECRET_WORDS.iter().any(|w| lower.contains(w)),
            "{} looks like a secret and sits in the settings registry: secrets live in the SecretStore",
            info.name
        );
        let synced = info.scope.is_synced();
        let listed = ENTRIES.iter().any(|e| e.name == info.name);
        assert_eq!(
            synced, listed,
            "{}: scope {:?} and the sync table disagree",
            info.name, info.scope
        );
        assert!(
            synced || matches!(info.scope, Scope::Device | Scope::DevicePerServer),
            "{} is neither synced nor device-owned",
            info.name
        );
    }
    for n in NOW_SYNCED {
        let k = keys::ALL.iter().find(|k| k.name == n).unwrap();
        assert!(k.scope.is_synced(), "{n} must be synced");
        assert!(ENTRIES.iter().any(|e| e.name == n), "{n} not in ENTRIES");
    }
    assert_eq!(ENTRIES.len(), 52);
    assert_eq!(swiftly_sync::SettingsSync::ENTRIES.len(), 52);
}
