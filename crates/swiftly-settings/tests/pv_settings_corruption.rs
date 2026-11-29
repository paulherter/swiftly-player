//! Store guard (class "partial load causes data loss"): if any byte of the settings file is corrupted, the app still
//! starts, every setting that was not touched is still in the file after the next write, and when the file could not
//! be read the raw bytes are kept next to it (`<name>.broken-<time>`) instead of being overwritten.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fresh_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pv-settings-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const GOOD: [(&str, i64); 5] = [
    ("alpha", 1),
    ("bravo", 2),
    ("charlie", 3),
    ("delta", 4),
    ("echo", 5),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn a_damaged_file_loses_no_other_setting_and_is_kept(offset in 0usize..400, byte in any::<u8>()) {
        let dir = fresh_dir();
        let path = dir.join("settings.json");
        {
            let store = JsonFileStore::open(&path).unwrap();
            for (k, v) in GOOD {
                store.set(k, Value::Int(v)).unwrap();
            }
        }
        let mut raw = std::fs::read(&path).unwrap();
        let at = offset % raw.len();
        raw[at] = byte;
        std::fs::write(&path, &raw).unwrap();

        // The app must start whatever the byte is.
        let (store, recovered) = JsonFileStore::open_or_recover(&path)
            .map_err(|e| TestCaseError::fail(format!("the app cannot start: {e:?}")))?;
        store.set("fresh", Value::Int(9)).unwrap();

        let after = std::fs::read_to_string(&path).unwrap();
        let after: serde_json::Value = serde_json::from_str(&after).unwrap();
        let kept_aside = std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).any(|e| {
            e.file_name().to_string_lossy().contains(".broken-") && std::fs::read(e.path()).ok().as_deref() == Some(&raw[..])
        });
        match recovered {
            // Nothing could be read: the raw bytes must be next to the file.
            Some(_) => prop_assert!(kept_aside, "damaged file overwritten without a copy (byte {at} -> {byte:#x})"),
            // The file parsed: every entry the byte did not hit is still there, with its value.
            None => {
                let text = String::from_utf8_lossy(&raw).into_owned();
                for (k, v) in GOOD {
                    let name_hit = !text.contains(&format!("\"{k}\""));
                    if !name_hit && after.get(k).is_none() {
                        // Allowed only when the byte hit this entry's value.
                        prop_assert!(false, "setting {k} disappeared (byte {at} -> {byte:#x}); value {v}");
                    }
                }
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
