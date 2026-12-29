//! Typed access over a store.

use crate::key::{Key, SettingValue, server_key};
use crate::keys;
use crate::options::BufferLevel;
use crate::store::{KeyValueStore, StoreError};
use crate::value::Value;

/// Whether subtitles come by themselves for the profile in front: what it chose (`utAuto`), else off where it came along from
/// 1.0.9 ([`keys::UT_AUTO_AUS_FUER`]), else the app's default. Before a profile is noted, the settings are those of the accounts
/// that came along.
pub fn automatic_subtitles<S: KeyValueStore + ?Sized>(store: &S) -> bool {
    if let Some(Value::Bool(on)) = store.get(keys::UT_AUTO.name) {
        return on;
    }
    let Some(Value::StrList(off_for)) = store.get(keys::UT_AUTO_AUS_FUER.name) else {
        return keys::UT_AUTO.default_value();
    };
    let off = match store.get_string(keys::PROFILE_IN_FRONT) {
        Some(who) if !who.is_empty() => off_for.contains(&who),
        _ => !off_for.is_empty(),
    };
    !off && keys::UT_AUTO.default_value()
}

/// Typed settings over any [`KeyValueStore`].
#[derive(Debug)]
pub struct Settings<S: KeyValueStore> {
    store: S,
}

impl<S: KeyValueStore> Settings<S> {
    /// Wraps a store.
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// The underlying store.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// Reads a setting: the stored value if it has the right type, else the default
    /// (`object(forKey:) as? T ?? default`). `utAuto` has a default per account, [`automatic_subtitles`].
    pub fn get<T: SettingValue>(&self, key: &Key<T>) -> T {
        let of_account = || {
            (key.name == keys::UT_AUTO.name)
                .then(|| T::from_value(&Value::Bool(automatic_subtitles(&self.store))))
                .flatten()
        };
        self.read(key.name)
            .or_else(of_account)
            .unwrap_or_else(|| key.default_value())
    }

    /// Writes a setting; an unset `Option` removes the key.
    pub fn set<T: SettingValue>(&self, key: &Key<T>, value: T) -> Result<(), StoreError> {
        self.write(key.name, &value)
    }

    /// Removes a setting, so the default applies again.
    pub fn reset<T: SettingValue>(&self, key: &Key<T>) -> Result<(), StoreError> {
        self.store.remove(key.name)
    }

    /// Puts every setting back to its default: removes each registry key (also its `name|server` slots) and the
    /// sort and filter families, except [`keys::KEPT_ON_RESET`] and the search-history family. Keys that are not
    /// ours stay. Returns how many stored values went. Accounts are not in this store, so none is touched.
    ///
    /// # Errors
    /// The store's error; keys removed before it stay removed.
    pub fn reset_all(&self) -> Result<usize, StoreError> {
        let mut removed = 0;
        for stored in self.store.keys() {
            let base = stored.split('|').next().unwrap_or(&stored);
            let family =
                base.starts_with(keys::SORT_PREFIX) || base.starts_with(keys::FILTER_PREFIX);
            let registered = keys::ALL.iter().any(|k| k.name == base);
            let kept = keys::KEPT_ON_RESET.contains(&base) || base.starts_with("letzteSuchen.");
            if (registered || family) && !kept {
                self.store.remove(&stored)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Whether the user ever set the key.
    pub fn is_set<T: SettingValue>(&self, key: &Key<T>) -> bool {
        self.store.contains(key.name)
    }

    /// Reads the per-server value `<key>|<server>`; if it was never set, the device-wide
    /// `<key>`; then the default (`AppModel.playbackLoad`, `AppModel.swift:236-243`).
    pub fn get_for_server<T: SettingValue>(&self, key: &Key<T>, server: &str) -> T {
        self.read(&server_key(key.name, server))
            .or_else(|| self.read(key.name))
            .unwrap_or_else(|| key.default_value())
    }

    /// Reads only the per-server value, with no device-wide fallback (`startBibliotheken`).
    pub fn get_for_server_only<T: SettingValue>(&self, key: &Key<T>, server: &str) -> T {
        self.read(&server_key(key.name, server))
            .unwrap_or_else(|| key.default_value())
    }

    /// Writes the per-server value `<key>|<server>`.
    pub fn set_for_server<T: SettingValue>(
        &self,
        key: &Key<T>,
        server: &str,
        value: T,
    ) -> Result<(), StoreError> {
        self.write(&server_key(key.name, server), &value)
    }

    fn read<T: SettingValue>(&self, name: &str) -> Option<T> {
        self.store.get(name).and_then(|v| T::from_value(&v))
    }

    fn write<T: SettingValue>(&self, name: &str, value: &T) -> Result<(), StoreError> {
        match value.to_value() {
            Some(v) => self.store.set(name, v),
            None => self.store.remove(name),
        }
    }

    /// The buffer level; an unknown stored text means `normal` (`AppModel.swift:717-718`).
    pub fn buffer_level(&self) -> BufferLevel {
        BufferLevel::from_raw(&self.get(&keys::PUFFERSTUFE)).unwrap_or(BufferLevel::Normal)
    }

    /// Sets the buffer level.
    pub fn set_buffer_level(&self, level: BufferLevel) -> Result<(), StoreError> {
        self.set(&keys::PUFFERSTUFE, level.raw().to_owned())
    }

    /// Moves per-server values stored as `name||server` to `name|server`. Apple hosts once handed the whole
    /// `Session.serverSuffix` (with its `|`) to the settings page, and the key builder added a second bar; the app's own
    /// readers use one. A value moves only where `name|server` is still unset; the double-bar copy is removed either way.
    /// Idempotent. Returns how many values moved.
    pub fn migrate_double_bar_keys(&self) -> Result<usize, StoreError> {
        let mut moved = 0;
        for old in self.store.keys() {
            let Some((name, server)) = old.split_once("||") else {
                continue;
            };
            let known = keys::ALL
                .iter()
                .any(|k| k.name == name && k.scope.is_per_server());
            if !known || server.is_empty() {
                continue;
            }
            let target = server_key(name, server);
            if !self.store.contains(&target)
                && let Some(v) = self.store.get(&old)
            {
                self.store.set(&target, v)?;
                moved += 1;
            }
            self.store.remove(&old)?;
        }
        Ok(moved)
    }

    /// The one-time `utAuto` migration (`AppModel.swift:683-688`): a subtitle language chosen
    /// before the "automatic" switch existed never took effect, so switch it on once. Returns
    /// the resulting `utAuto`.
    pub fn migrate_subtitle_auto(&self) -> Result<bool, StoreError> {
        let language: String = self.get(&keys::UT_SPRACHE);
        let mut auto = self.get(&keys::UT_AUTO);
        if !self.get(&keys::UT_AUTO_NACHGEZOGEN) {
            // The value first, the done flag last: a write that does not land leaves the flag unset, so the
            // next start migrates again instead of keeping subtitles off for good.
            if !language.is_empty() && !auto {
                auto = true;
                self.set(&keys::UT_AUTO, true)?;
            }
            self.set(&keys::UT_AUTO_NACHGEZOGEN, true)?;
        }
        Ok(auto)
    }
}
