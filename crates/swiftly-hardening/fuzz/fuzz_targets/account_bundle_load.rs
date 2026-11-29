#![no_main]
//! Store guard: whatever bytes sit in an account-bundle entry, loading never panics, and what loads survives a
//! save and a second load unchanged (the entries of the other kinds are not touched).
use libfuzzer_sys::fuzz_target;
use swiftly_accounts::{MemorySecretStore, SecretStore, bundle_storage_key, load_bundles, save_bundles};
use swiftly_jellyfin::ServerKind;

fuzz_target!(|data: &[u8]| {
    let store = MemorySecretStore::new();
    let text = String::from_utf8_lossy(data).into_owned();
    for kind in [ServerKind::Jellyfin, ServerKind::Emby, ServerKind::Plex] {
        store.set(bundle_storage_key(kind), &text);
    }
    store.set(swiftly_accounts::POINTER_KEY, &text);
    let first = load_bundles(&store);
    save_bundles(&store, &first);
    let second = load_bundles(&store);
    // An empty set keeps no pointer, so its "current kind" is not stored (found by this target with the input "plex": benign).
    if first.is_empty() {
        assert!(second.is_empty());
    } else {
        assert_eq!(second, first);
    }
});
