//! Values that do not belong in a readable file: a [`JsonFileStore`](crate::JsonFileStore) hands them to a
//! [`ProtectedPlace`] and keeps only [`MARK`] under their key, so whoever lists the keys still finds them.
//!
//! A value that stands in the file goes to the protected place first; only when it is safe there the file lets go
//! of it. Until then the file counts.

use crate::value::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What stands in the file under the key of a protected value.
pub const MARK: &str = "swiftly:protected";

/// What a protected place says about a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectedRead {
    /// There is none.
    Missing,
    /// The value's text.
    Value(String),
    /// There may be one, but the place failed.
    Unreadable,
}

/// Where protected values live: the vault of the system, or a private file.
pub trait ProtectedPlace: Send + Sync {
    /// The text under `name`. [`ProtectedRead::Missing`] only when the place is sure.
    fn read(&self, name: &str) -> ProtectedRead;
    /// Keeps `text`. Whether it is there after a restart too.
    fn set(&self, name: &str, text: &str) -> bool;
    /// Removes it; a missing one is fine.
    fn remove(&self, name: &str);
}

/// The protected place of a store, which keys go there, and what this run knows of it.
pub(crate) struct Guard {
    pub(crate) place: Arc<dyn ProtectedPlace>,
    pub(crate) covers: fn(&str) -> bool,
    /// Read or set in this run (`None`: not there). The place may be slow and is asked on every frame otherwise.
    known: Mutex<BTreeMap<String, Option<Value>>>,
    /// Set in this run, but the place did not take them.
    unsafe_keys: Mutex<BTreeSet<String>>,
    /// One change at a time.
    turn: Mutex<()>,
}

impl std::fmt::Debug for Guard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Guard")
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name of a key's value in the protected place.
fn name_of(key: &str) -> String {
    format!("settings|{key}")
}

impl Guard {
    pub(crate) fn new(place: Arc<dyn ProtectedPlace>, covers: fn(&str) -> bool) -> Self {
        Self {
            place,
            covers,
            known: Mutex::default(),
            unsafe_keys: Mutex::default(),
            turn: Mutex::default(),
        }
    }

    pub(crate) fn turn(&self) -> MutexGuard<'_, ()> {
        lock(&self.turn)
    }

    /// The value; `Err` while the place cannot say.
    pub(crate) fn read(&self, key: &str) -> Result<Option<Value>, ()> {
        if let Some(known) = lock(&self.known).get(key) {
            return Ok(known.clone());
        }
        let found = match self.place.read(&name_of(key)) {
            ProtectedRead::Unreadable => return Err(()),
            ProtectedRead::Missing => None,
            ProtectedRead::Value(text) => serde_json::from_str(&text)
                .ok()
                .and_then(|json| crate::store::value_from_json(&json)),
        };
        // A change of this run is newer than what was just read.
        Ok(lock(&self.known)
            .entry(key.to_owned())
            .or_insert(found)
            .clone())
    }

    /// Keeps `value` (its JSON is `text`); whether it is safe there. It counts for this run either way.
    pub(crate) fn set(&self, key: &str, value: Value, text: &str) -> bool {
        lock(&self.known).insert(key.to_owned(), Some(value));
        let name = name_of(key);
        let safe = self.place.set(&name, text)
            && self.place.read(&name) == ProtectedRead::Value(text.into());
        let mut unsafe_keys = lock(&self.unsafe_keys);
        if safe {
            unsafe_keys.remove(key);
        } else {
            unsafe_keys.insert(key.to_owned());
        }
        safe
    }

    /// Whether the place holds exactly `value` already.
    pub(crate) fn keeps(&self, key: &str, value: &Value) -> bool {
        !lock(&self.unsafe_keys).contains(key)
            && self.read(key).ok().flatten().as_ref() == Some(value)
    }

    pub(crate) fn remove(&self, key: &str) {
        lock(&self.known).insert(key.to_owned(), None);
        lock(&self.unsafe_keys).remove(key);
        self.place.remove(&name_of(key));
    }
}
