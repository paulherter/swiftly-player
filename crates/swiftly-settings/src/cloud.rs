//! The cloud copy of the settings for servers that cannot hold them (Plex): iCloud key-value store on Apple, a Google Drive
//! app folder on Android (later), nothing on the desktop. The host implements [`CloudStore`]; the blob is the same set of
//! `swiftly.*` fields the Jellyfin display preferences carry, so one test suite covers every kind of server.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::sync::CHANGED_KEY;

/// What the cloud of this device can do right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudState {
    /// Usable.
    On,
    /// The user switched it off in the system settings.
    Off,
    /// This device has none (Plex on Windows/Linux, Android without a Google sign-in).
    NoCloud,
}

/// The settings as the cloud holds them: the `swiftly.*` fields (including `swiftly.changed`, milliseconds).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CloudBlob {
    /// Field name to text, exactly the `CustomPrefs` of the display preferences.
    pub fields: BTreeMap<String, String>,
}

impl CloudBlob {
    /// When the blob was last changed (milliseconds since 1970); `0` when unknown.
    #[must_use]
    pub fn changed(&self) -> i64 {
        self.fields
            .get(CHANGED_KEY)
            .and_then(|t| t.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .map_or(0, |v| v.round() as i64)
    }
}

/// The cloud of a host (`with_foreign` over uniffi). Every call may be made from any thread.
pub trait CloudStore: Send + Sync {
    /// The blob in the cloud, `None` when nothing was written yet.
    fn read(&self) -> Option<CloudBlob>;
    /// Writes the blob; `false` when it did not arrive.
    fn write(&self, blob: &CloudBlob) -> bool;
    /// Whether the cloud can be used.
    fn available(&self) -> CloudState;
    /// The id of the cloud's account (Plex account id), the part of the key that tells accounts apart.
    fn account_id(&self) -> Option<String>;
}

/// The newer blob wins as a whole; equal times fall to the larger field set, so both sides pick the same one whatever the
/// order they meet in (idempotent, commutative, associative).
#[must_use]
pub fn merge_newest(a: &CloudBlob, b: &CloudBlob) -> CloudBlob {
    match a.changed().cmp(&b.changed()) {
        std::cmp::Ordering::Greater => a.clone(),
        std::cmp::Ordering::Less => b.clone(),
        std::cmp::Ordering::Equal => std::cmp::max(a, b).clone(),
    }
}

/// A cloud in memory: the fake for tests, and the stand-in on hosts without one. Clones share one document, like two
/// devices on one cloud account.
#[derive(Debug, Clone)]
pub struct MemoryCloud {
    doc: Arc<Mutex<Option<CloudBlob>>>,
    state: Arc<Mutex<CloudState>>,
    own_state: Option<CloudState>,
}

impl MemoryCloud {
    /// An empty cloud that is on.
    #[must_use]
    pub fn new() -> Self {
        Self {
            doc: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(CloudState::On)),
            own_state: None,
        }
    }

    /// Another device on the same cloud account (shares the document and the state).
    #[must_use]
    pub fn another_device(&self) -> Self {
        self.clone()
    }

    /// Switches the cloud (for every device on it).
    pub fn set_state(&self, state: CloudState) {
        if let Ok(mut s) = self.state.lock() {
            *s = state;
        }
    }
}

impl Default for MemoryCloud {
    fn default() -> Self {
        Self::new()
    }
}

impl CloudStore for MemoryCloud {
    fn read(&self) -> Option<CloudBlob> {
        if self.available() != CloudState::On {
            return None;
        }
        self.doc.lock().ok().and_then(|d| d.clone())
    }

    fn write(&self, blob: &CloudBlob) -> bool {
        if self.available() != CloudState::On {
            return false;
        }
        match self.doc.lock() {
            Ok(mut d) => {
                *d = Some(blob.clone());
                true
            }
            Err(_) => false,
        }
    }

    fn available(&self) -> CloudState {
        self.own_state
            .or_else(|| self.state.lock().ok().map(|s| *s))
            .unwrap_or(CloudState::NoCloud)
    }

    fn account_id(&self) -> Option<String> {
        Some("memory".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn blob(changed: i64, extra: &[(&str, &str)]) -> CloudBlob {
        let mut fields: BTreeMap<String, String> = extra
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        fields.insert(CHANGED_KEY.into(), changed.to_string());
        CloudBlob { fields }
    }

    fn any_blob() -> impl Strategy<Value = CloudBlob> {
        (
            0i64..4,
            proptest::collection::btree_map("[a-c]", "[x-z]{0,2}", 0..4),
        )
            .prop_map(|(changed, mut fields)| {
                fields.insert(CHANGED_KEY.into(), changed.to_string());
                CloudBlob { fields }
            })
    }

    proptest! {
        #[test]
        fn cloud_merge_is_idempotent_and_order_independent(a in any_blob(), b in any_blob(), c in any_blob()) {
            prop_assert_eq!(merge_newest(&a, &a), a.clone());
            prop_assert_eq!(merge_newest(&a, &b), merge_newest(&b, &a));
            prop_assert_eq!(
                merge_newest(&merge_newest(&a, &b), &c),
                merge_newest(&a, &merge_newest(&b, &c))
            );
            // The result is never older than either input.
            prop_assert!(merge_newest(&a, &b).changed() >= a.changed().max(b.changed()));
        }
    }

    #[test]
    fn cloud_the_newer_blob_wins_whole() {
        let old = blob(10, &[("swiftly.zurueckSek", "10")]);
        let new = blob(20, &[("swiftly.vorSek", "30")]);
        assert_eq!(merge_newest(&old, &new), new);
        assert_eq!(merge_newest(&new, &old), new);
    }

    #[test]
    fn cloud_memory_devices_share_one_document_and_off_blocks_both() {
        let a = MemoryCloud::new();
        let b = a.another_device();
        assert!(a.read().is_none());
        assert!(a.write(&blob(1, &[])));
        assert_eq!(b.read(), Some(blob(1, &[])));
        a.set_state(CloudState::Off);
        assert_eq!(b.available(), CloudState::Off);
        assert!(b.read().is_none() && !b.write(&blob(2, &[])));
    }
}
