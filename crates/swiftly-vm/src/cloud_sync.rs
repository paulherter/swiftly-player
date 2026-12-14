//! One run of the settings sync through a host cloud ([`CloudStore`]) for servers that cannot hold the settings (Plex):
//! the same blob, the same newest-wins rule and the same bookkeeping keys as the display-preferences run, no Seerr part.

use std::collections::BTreeMap;
use std::sync::Arc;

use swiftly_settings::KeyValueStore;
use swiftly_settings::cloud::{CloudBlob, CloudState, CloudStore};
use swiftly_sync::{Decision, SettingsSync, Value};

use crate::settings_sync_run::{
    Settle, Settled, account_switched, keys, millis, scope_profile_slots, scope_waiting_change,
    settle, synced_values,
};

/// What a cloud run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudRan {
    /// The switch is off.
    Off,
    /// The cloud cannot be used (switched off, or none on this device).
    Unavailable(CloudState),
    /// The cloud did not take the write.
    Unreachable,
    /// The cloud's values went into the store.
    Applied,
    /// The device's values went to the cloud.
    Pushed,
    /// Both sides agree.
    Nothing,
}

/// The settings sync of one account over a cloud.
pub struct CloudSync {
    cloud: Arc<dyn CloudStore>,
    store: Arc<dyn KeyValueStore>,
    suffix: String,
    account_key: String,
}

impl CloudSync {
    /// The sync of `account_key` (per-server keys carry `suffix`) through `cloud`.
    pub fn new(
        cloud: Arc<dyn CloudStore>,
        store: Arc<dyn KeyValueStore>,
        suffix: &str,
        account_key: &str,
    ) -> Self {
        Self {
            cloud,
            store,
            suffix: suffix.to_owned(),
            account_key: account_key.to_owned(),
        }
    }

    /// One run; `now` is seconds since 1970.
    pub fn run(&self, now: f64) -> CloudRan {
        let store = &*self.store;
        if store.get_bool(keys::ON) == Some(false) {
            return CloudRan::Off;
        }
        match self.cloud.available() {
            CloudState::On => {}
            other => return CloudRan::Unavailable(other),
        }
        let stored_account = store.get_string(keys::ACCOUNT);
        let other = stored_account.as_deref() != Some(self.account_key.as_str());
        if account_switched(stored_account.as_deref(), &self.account_key) {
            let _ = store.remove(keys::TIME);
            let _ = store.remove(keys::SYNCED);
        }
        scope_waiting_change(store, &self.suffix, &self.account_key);
        scope_profile_slots(store, &self.suffix, &self.account_key);
        let started = millis(store, keys::TIME);
        let prefs = self.cloud.read().map(|b| b.fields).unwrap_or_default();
        let remote = SettingsSync::remote(&prefs);
        let remote_changed = remote.changed.unwrap_or(0.0);
        let decision = SettingsSync::decide_with_history(
            &remote,
            started.map(|ms| ms / 1000.0),
            millis(store, keys::REMOTE).map(|ms| ms / 1000.0),
            other,
        );
        if remote_changed > 0.0 {
            let _ = store.set(
                keys::REMOTE,
                swiftly_settings::Value::Double(remote_changed * 1000.0),
            );
        }
        match decision {
            Decision::Apply => {
                let step = settle(
                    Settled::Applied {
                        changed: remote_changed,
                    },
                    started,
                    millis(store, keys::TIME),
                );
                if !step.apply_values {
                    return CloudRan::Nothing;
                }
                let typed: BTreeMap<String, swiftly_settings::sync::SyncValue> = remote
                    .values
                    .iter()
                    .filter_map(|(name, v)| {
                        let entry = swiftly_settings::sync::ENTRIES
                            .iter()
                            .find(|e| e.name == name)?;
                        Some((
                            name.clone(),
                            swiftly_settings::sync::SyncValue::decode(&v.encoded(), entry.kind)?,
                        ))
                    })
                    .collect();
                let _ = swiftly_settings::sync::apply_to_store(store, &self.suffix, &typed);
                self.remember(&step, now);
                CloudRan::Applied
            }
            Decision::Nothing => {
                let step = settle(Settled::Nothing, started, millis(store, keys::TIME));
                self.remember(&step, now);
                CloudRan::Nothing
            }
            Decision::Push => {
                let values: BTreeMap<String, Value> = synced_values(store, &self.suffix)
                    .into_iter()
                    .filter_map(|(name, text)| {
                        let entry = SettingsSync::ENTRIES.iter().find(|e| e.name == name)?;
                        Some((name, Value::decode(&text, entry.kind)?))
                    })
                    .collect();
                if values.is_empty() {
                    return CloudRan::Nothing;
                }
                let stamp = started.map_or_else(
                    || {
                        SettingsSync::change_time(
                            now,
                            millis(store, keys::REMOTE).map(|ms| ms / 1000.0),
                        )
                    },
                    |ms| ms / 1000.0,
                );
                // The cloud keeps what other devices wrote that this one does not know.
                let mut fields = prefs;
                fields.extend(SettingsSync::fields(&values, stamp));
                if !self.cloud.write(&CloudBlob { fields }) {
                    return CloudRan::Unreachable;
                }
                let step = settle(
                    Settled::Pushed { changed: stamp },
                    started,
                    millis(store, keys::TIME),
                );
                self.remember(&step, now);
                let _ = store.set(
                    keys::REMOTE,
                    swiftly_settings::Value::Double(stamp * 1000.0),
                );
                CloudRan::Pushed
            }
        }
    }

    fn remember(&self, step: &Settle, now: f64) {
        let store = &*self.store;
        crate::settings_sync_run::note_synced(store, now);
        if let Some(ms) = step.write_time {
            let _ = store.set(keys::TIME, swiftly_settings::Value::Double(ms));
        }
        if step.write_account {
            let _ = store.set(
                keys::ACCOUNT,
                swiftly_settings::Value::Str(self.account_key.clone()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_sync_run::stamp_change;
    use swiftly_settings::cloud::MemoryCloud;
    use swiftly_settings::{MemoryStore, Value as Stored};

    fn device(cloud: &MemoryCloud) -> (Arc<MemoryStore>, CloudSync) {
        let store = Arc::new(MemoryStore::new());
        let run = CloudSync::new(
            Arc::new(cloud.another_device()),
            Arc::<MemoryStore>::clone(&store),
            "plex-server",
            "plex-acct",
        );
        (store, run)
    }

    #[test]
    fn cloud_a_writes_b_pulls_and_the_newest_wins() {
        let cloud = MemoryCloud::new();
        let (a, run_a) = device(&cloud);
        let (b, run_b) = device(&cloud);
        a.set("utSprache", Stored::Str("fr".into())).unwrap();
        stamp_change(&*a, 1000.0);
        assert_eq!(run_a.run(1001.0), CloudRan::Pushed);
        assert_eq!(run_b.run(1100.0), CloudRan::Applied);
        assert_eq!(b.get_string("utSprache").as_deref(), Some("fr"));
        // B changes later: A takes it.
        b.set("utSprache", Stored::Str("de".into())).unwrap();
        stamp_change(&*b, 2000.0);
        assert_eq!(run_b.run(2001.0), CloudRan::Pushed);
        assert_eq!(run_a.run(2100.0), CloudRan::Applied);
        assert_eq!(a.get_string("utSprache").as_deref(), Some("de"));
        assert_eq!(run_a.run(2200.0), CloudRan::Nothing);
        // No token, cookie or password ever lands in the blob.
        let blob = format!("{:?}", cloud.read().unwrap()).to_lowercase();
        for secret in ["token", "cookie", "password", "seerr"] {
            assert!(!blob.contains(secret), "{blob}");
        }
    }

    #[test]
    fn cloud_off_is_unavailable_and_writes_nothing() {
        let cloud = MemoryCloud::new();
        let (a, run_a) = device(&cloud);
        a.set("utSprache", Stored::Str("fr".into())).unwrap();
        stamp_change(&*a, 1000.0);
        cloud.set_state(CloudState::Off);
        assert_eq!(run_a.run(1001.0), CloudRan::Unavailable(CloudState::Off));
        cloud.set_state(CloudState::NoCloud);
        assert_eq!(
            run_a.run(1002.0),
            CloudRan::Unavailable(CloudState::NoCloud)
        );
        cloud.set_state(CloudState::On);
        assert!(cloud.read().is_none());
        // The edit was kept: the run after the cloud is back sends it.
        assert_eq!(run_a.run(1003.0), CloudRan::Pushed);
    }

    #[test]
    fn cloud_the_switch_off_stops_the_run() {
        let cloud = MemoryCloud::new();
        let (a, run_a) = device(&cloud);
        a.set(keys::ON, Stored::Bool(false)).unwrap();
        assert_eq!(run_a.run(1.0), CloudRan::Off);
        assert!(cloud.read().is_none());
    }
}
