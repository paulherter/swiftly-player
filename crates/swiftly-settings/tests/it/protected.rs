//! Values a [`JsonFileStore`] keeps in a protected place instead of its file.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use swiftly_settings::{JsonFileStore, KeyValueStore, MARK, ProtectedPlace, ProtectedRead, Value};

/// A vault that can fail.
#[derive(Default)]
struct Vault {
    all: Mutex<BTreeMap<String, String>>,
    fails: AtomicBool,
}

impl ProtectedPlace for Vault {
    fn read(&self, name: &str) -> ProtectedRead {
        if self.fails.load(Ordering::SeqCst) {
            return ProtectedRead::Unreadable;
        }
        match self.all.lock().unwrap().get(name) {
            Some(text) => ProtectedRead::Value(text.clone()),
            None => ProtectedRead::Missing,
        }
    }
    fn set(&self, name: &str, text: &str) -> bool {
        if self.fails.load(Ordering::SeqCst) {
            return false;
        }
        self.all.lock().unwrap().insert(name.into(), text.into());
        true
    }
    fn remove(&self, name: &str) {
        self.all.lock().unwrap().remove(name);
    }
}

struct Place {
    file: PathBuf,
    vault: Arc<Vault>,
}

impl Place {
    fn new(name: &str) -> Self {
        let file = std::env::temp_dir().join(format!("swiftly-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        Self {
            file,
            vault: Arc::default(),
        }
    }
    /// A start of the app; how many values stayed in the file.
    fn start(&self) -> (JsonFileStore, usize) {
        let store = JsonFileStore::open(&self.file).unwrap();
        let vault: Arc<dyn ProtectedPlace> = Arc::<Vault>::clone(&self.vault);
        let stayed = store.protect(vault, |key| key.starts_with("secret"));
        (store, stayed)
    }
    fn fail(&self, on: bool) {
        self.vault.fails.store(on, Ordering::SeqCst);
    }
    fn text(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn text(s: &str) -> Value {
    Value::Str(s.into())
}

#[test]
fn a_value_of_the_file_moves_once_it_is_safe() {
    let place = Place::new("protected-move");
    let old = JsonFileStore::open(&place.file).unwrap();
    old.set("secret", text("made-up")).unwrap();
    old.set("secretData", Value::Data(vec![1, 2, 3])).unwrap();
    old.set("open", text("deu")).unwrap();
    drop(old);

    place.fail(true);
    let (store, stayed) = place.start();
    assert_eq!(stayed, 2);
    assert_eq!(store.get("secret"), Some(text("made-up")));
    assert!(!store.is_unreadable("secret"));
    // A change meanwhile stays where the old value is.
    store.set("secret", text("made-up-2")).unwrap();
    assert!(place.text().contains("made-up-2"));
    drop(store);

    place.fail(false);
    for _ in 0..2 {
        let (store, stayed) = place.start();
        assert_eq!(stayed, 0);
        assert_eq!(store.get("secret"), Some(text("made-up-2")));
        assert_eq!(store.get("secretData"), Some(Value::Data(vec![1, 2, 3])));
        assert_eq!(store.get("open"), Some(text("deu")));
        assert_eq!(store.keys(), ["open", "secret", "secretData"]);
        assert!(!place.text().contains("made-up") && !place.text().contains("$data"));
        assert_eq!(place.text().matches(MARK).count(), 2);
    }
}

#[test]
fn a_failing_place_is_not_an_empty_one() {
    let place = Place::new("protected-unreadable");
    let (store, _) = place.start();
    store.set("secret", text("made-up")).unwrap();
    drop(store);
    place.fail(true);
    let (store, stayed) = place.start();
    assert_eq!(stayed, 0, "nothing in the file waits for a move");
    assert_eq!(store.get("secret"), None);
    assert!(store.is_unreadable("secret") && !store.is_unreadable("open"));
    assert_eq!(store.keys(), ["secret"]);
    // The place works again in the same run.
    place.fail(false);
    assert_eq!(store.get("secret"), Some(text("made-up")));
    assert!(!store.is_unreadable("secret"));
}

#[test]
fn a_new_value_the_place_refuses_is_an_error_and_not_in_the_file() {
    let place = Place::new("protected-refused");
    let (store, _) = place.start();
    place.fail(true);
    assert!(store.set("secret", text("made-up")).is_err());
    assert_eq!(store.get("secret"), Some(text("made-up")), "for this run");
    assert!(!place.text().contains("made-up"));
    // Setting it again once the place works keeps it.
    place.fail(false);
    store.set("secret", text("made-up")).unwrap();
    drop(store);
    assert_eq!(place.start().0.get("secret"), Some(text("made-up")));
}

#[test]
fn a_removed_value_is_gone_in_both() {
    let place = Place::new("protected-remove");
    let (store, _) = place.start();
    store.set("secret", text("made-up")).unwrap();
    store.remove("secret").unwrap();
    assert_eq!(store.get("secret"), None);
    assert!(!store.is_unreadable("secret") && store.keys().is_empty());
    assert!(place.vault.all.lock().unwrap().is_empty());
    drop(store);
    assert!(place.start().0.keys().is_empty());
}
