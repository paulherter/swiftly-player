//! Check u4-7: the one-time subtitle migration must still happen at the next start when the app died (or the write
//! failed) between its two writes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use swiftly_settings::{KeyValueStore, MemoryStore, Settings, StoreError, Value, keys};

/// A store whose writes stop landing after `left` more (the process was killed, the disk was full).
struct Dying {
    data: Arc<MemoryStore>,
    left: AtomicUsize,
}

impl KeyValueStore for Dying {
    fn get(&self, key: &str) -> Option<Value> {
        self.data.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        if self.left.load(Ordering::SeqCst) == 0 {
            return Err(StoreError::Io(std::io::Error::other("write did not land")));
        }
        self.left.fetch_sub(1, Ordering::SeqCst);
        self.data.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.data.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.data.keys()
    }
}

#[test]
fn the_subtitle_migration_runs_again_after_a_write_that_did_not_land() {
    // The old build: a subtitle language chosen, "automatic" stored off.
    let data = Arc::new(MemoryStore::new());
    data.set("utSprache", Value::Str("de".into())).unwrap();
    data.set("utAuto", Value::Bool(false)).unwrap();

    // First start after the update: only the first write lands.
    let first = Settings::new(Dying {
        data: data.clone(),
        left: AtomicUsize::new(1),
    });
    assert!(first.migrate_subtitle_auto().is_err());

    // Next start, the store works again.
    let second = Settings::new(Dying {
        data: data.clone(),
        left: AtomicUsize::new(usize::MAX),
    });
    assert!(
        second.migrate_subtitle_auto().unwrap() && second.get(&keys::UT_AUTO),
        "the done flag was written before utAuto: subtitles stay off for good"
    );
}
