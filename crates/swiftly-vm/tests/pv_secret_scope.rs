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
const SERVER_WIDE: [&str; 3] = ["immerDirectPlay", "bitratenGrenze", "seerrServer"];
/// Per server, but a profile's own choice (u4-8 tracks this; not a secret).
const PROFILE_DATA: [&str; 3] = ["startBibliotheken", "bibliothekenAus", "startReihenfolge"];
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
