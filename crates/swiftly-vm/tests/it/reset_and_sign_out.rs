//! S-2 (settings plan section 5): "Alle Einstellungen zurücksetzen" puts every setting back to its default and keeps
//! every account signed in. The two stores are separate: the reset only ever sees the settings store.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use swiftly_accounts::{MemorySecretStore, SecretStore};
use swiftly_l10n::Locale;
use swiftly_settings::{KeyValueStore, MemoryStore, Settings, StoreError, Value, keys};
use swiftly_vm::settings_tree::ConfirmKind;
use swiftly_vm::{Rejected, SettingsContext, SettingsEffect, SettingsIntent, SettingsVm};

#[derive(Clone)]
struct Mem(Arc<MemoryStore>);

impl KeyValueStore for Mem {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        self.0.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.0.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.0.keys()
    }
}

const SERVER: &str = "https://jf.test";

/// A store with a lived-in device: taste, per-server values, library families, and connection facts.
fn lived_in() -> Arc<MemoryStore> {
    let store = Arc::new(MemoryStore::new());
    let s = Settings::new(Mem(Arc::clone(&store)));
    s.set(&keys::TECHNIKSCHILD, true).unwrap();
    s.set(&keys::VOR_SEK, 60).unwrap();
    s.set(&keys::UT_SPRACHE, "fr".to_owned()).unwrap();
    s.set(&keys::LEERE_SERIEN_AUSBLENDEN, false).unwrap();
    s.set_for_server(&keys::IMMER_DIRECT_PLAY, SERVER, false)
        .unwrap();
    s.set_for_server(&keys::BIBLIOTHEKEN_AUS, SERVER, vec!["lib1".to_owned()])
        .unwrap();
    store
        .set("sortierung.lib1", Value::Str("name".into()))
        .unwrap();
    // Connection facts, history and purchases are not settings: they stay.
    s.set(&keys::LETZTER_SERVER, Some(b"{\"url\":\"x\"}".to_vec()))
        .unwrap();
    s.set(&keys::UNSICHERE_SERVER, "{\"h\":\"allow\"}".to_owned())
        .unwrap();
    s.set(&keys::LETZTE_SUCHEN, "matrix".to_owned()).unwrap();
    s.set(&keys::SUPPORT_PLAN, Some("pro".to_owned())).unwrap();
    store
        .set("letzteSuchen.acct-1", Value::Str("dune".into()))
        .unwrap();
    store
}

fn accounts() -> MemorySecretStore {
    let secrets = MemorySecretStore::new();
    secrets.set("konten", "{\"bundle\":\"A\"}");
    secrets.set("konten.plex", "{\"bundle\":\"P\"}");
    secrets
}

#[test]
fn reset_all_settings_keeps_every_account() {
    let store = lived_in();
    let secrets = accounts();
    let s = Settings::new(Mem(Arc::clone(&store)));

    let removed = s.reset_all().unwrap();
    assert!(removed >= 7, "removed {removed}");

    // Every setting is at its default again, per-server slots and families included.
    assert!(!s.get(&keys::TECHNIKSCHILD));
    assert_eq!(s.get(&keys::VOR_SEK), 10);
    assert_eq!(s.get(&keys::UT_SPRACHE), "");
    assert!(s.get(&keys::LEERE_SERIEN_AUSBLENDEN));
    assert!(s.get_for_server(&keys::IMMER_DIRECT_PLAY, SERVER));
    assert!(s.get_for_server(&keys::BIBLIOTHEKEN_AUS, SERVER).is_empty());
    assert_eq!(store.get("sortierung.lib1"), None);
    assert!(!store.keys().iter().any(|k| k.contains('|')));

    // Connection facts, search history and purchases stay.
    assert!(s.get(&keys::LETZTER_SERVER).is_some());
    assert!(!s.get(&keys::UNSICHERE_SERVER).is_empty());
    assert_eq!(s.get(&keys::LETZTE_SUCHEN), "matrix");
    assert_eq!(s.get(&keys::SUPPORT_PLAN).as_deref(), Some("pro"));
    assert!(store.get("letzteSuchen.acct-1").is_some());

    // The reset never reaches the secret store: every account is still there, byte for byte.
    assert_eq!(secrets.get("konten").as_deref(), Some("{\"bundle\":\"A\"}"));
    assert_eq!(
        secrets.get("konten.plex").as_deref(),
        Some("{\"bundle\":\"P\"}")
    );

    // A second reset finds nothing to do.
    assert_eq!(s.reset_all().unwrap(), 0);
}

#[test]
fn the_reset_runs_only_after_a_yes_and_tells_the_sync() {
    // It moves a process-wide switch, and the pages of the tests beside it would load again.
    if swiftly_test_support::alone(
        module_path!(),
        "the_reset_runs_only_after_a_yes_and_tells_the_sync",
    ) {
        return;
    }
    let store = lived_in();
    let seen: Arc<Mutex<Vec<SettingsEffect>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let vm = SettingsVm::new(
        Mem(Arc::clone(&store)),
        Locale::parse("de"),
        SettingsContext::default(),
        move |e| sink.lock().unwrap().push(e),
    );
    let before = store.keys();

    // The bare intent never resets: the question has to be answered first.
    assert_eq!(vm.send(SettingsIntent::ResetAll), Err(Rejected::NotAllowed));
    // A "no" changes nothing.
    vm.send(SettingsIntent::Confirm {
        kind: ConfirmKind::ResetAll,
        yes: false,
    })
    .unwrap();
    assert_eq!(store.keys(), before);

    vm.send(SettingsIntent::Confirm {
        kind: ConfirmKind::ResetAll,
        yes: true,
    })
    .unwrap();
    let s = Settings::new(Mem(Arc::clone(&store)));
    assert!(!s.get(&keys::TECHNIKSCHILD));
    assert!(s.get(&keys::LETZTER_SERVER).is_some());
    // The synced keys that moved are reported so the sync pushes the defaults.
    let seen = seen.lock().unwrap();
    for name in ["technikschild", "vorSek", "leereSerienAusblenden"] {
        assert!(
            seen.iter()
                .any(|e| matches!(e, SettingsEffect::Changed { key, synced: true } if key == name)),
            "{name} not reported"
        );
    }
}

#[test]
fn every_kept_name_is_a_real_key() {
    for name in keys::KEPT_ON_RESET {
        assert!(
            keys::ALL.iter().any(|k| k.name == *name),
            "{name} is kept on reset but not in the registry (renamed?)"
        );
    }
}
