//! Settings > Startseite never lists a row without a name: the store keeps only the ids of the chosen libraries and
//! collections, so a name is resolved at runtime, and what has none is left out while the choice stays stored.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use swiftly_l10n::Locale;
use swiftly_library::start_libraries::StartLibrary;
use swiftly_settings::{KeyValueStore, MemoryStore, StoreError, Value};
use swiftly_vm::settings_tree::{PageId, ReorderItem, RowControl, TreeInput};
use swiftly_vm::{HomeEdit, Platform, SettingsContext, SettingsIntent, SettingsVm};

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

const FORMS: [Platform; 4] = [
    Platform::Phone,
    Platform::Tablet,
    Platform::Desktop,
    Platform::Tv,
];

/// A device after a restart: "Filme" is a library of the server, "blank" has only spaces for a name, "set" is a
/// collection and "gone" no longer exists.
fn after_restart(platform: Platform) -> (SettingsVm<Mem>, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::new());
    let lib = |id: &str, name: &str| swiftly_model::Item {
        id: id.into(),
        name: name.into(),
        collection_type: Some("movies".into()),
        ..swiftly_model::Item::default()
    };
    let vm = SettingsVm::new(
        Mem(Arc::clone(&store)),
        Locale::parse("de"),
        SettingsContext {
            platform,
            server: "srv".into(),
            seerr_connected: true,
            libraries: vec![lib("films", "Filme"), lib("blank", " \u{a0} ")],
            ..SettingsContext::default()
        },
        |_| {},
    );
    for (id, collection) in [
        ("films", false),
        ("blank", false),
        ("set", true),
        ("gone", false),
    ] {
        vm.send(SettingsIntent::Home(HomeEdit::AddLibrary(
            StartLibrary::new(id, "", collection),
        )))
        .unwrap();
    }
    vm.set_start_libraries(Vec::new());
    (vm, store)
}

/// What the device keeps about the chosen libraries, whatever slot it lies in.
fn stored(store: &MemoryStore) -> Vec<Option<Value>> {
    let mut keys = store.keys();
    keys.retain(|k| k.starts_with("startBibliotheken"));
    keys.sort();
    assert!(!keys.is_empty(), "the choice is stored");
    keys.iter().map(|k| store.get(k)).collect()
}

fn items(vm: &SettingsVm<Mem>) -> Vec<ReorderItem> {
    items_with(vm, false)
}

/// The same list on a server that has Live TV (`live_tv`) or not.
fn items_with(vm: &SettingsVm<Mem>, live_tv: bool) -> Vec<ReorderItem> {
    let input = TreeInput {
        live_tv,
        ..TreeInput::default()
    };
    let page = vm.tree_page(PageId::Home, input).unwrap();
    page.sections
        .into_iter()
        .flat_map(|s| s.rows)
        .find_map(|r| match r.control {
            RowControl::Reorder { items } => Some(items),
            _ => None,
        })
        .expect("the Home page has its rows")
}

fn title(vm: &SettingsVm<Mem>, id: &str) -> Option<String> {
    items(vm).into_iter().find(|i| i.id == id).map(|i| i.title)
}

#[test]
fn no_row_of_the_home_page_is_nameless_on_any_device() {
    for form in FORMS {
        let (vm, _) = after_restart(form);
        for item in items(&vm) {
            assert!(
                !item.title.trim().is_empty(),
                "{form:?}: {} has no name",
                item.id
            );
        }
        assert_eq!(
            title(&vm, "library:films").as_deref(),
            Some("Filme"),
            "{form:?}"
        );
    }
}

#[test]
fn a_nameless_choice_stays_stored_and_comes_back_with_its_name() {
    for form in FORMS {
        let (vm, store) = after_restart(form);
        let chosen = stored(&store);
        // Moving a visible row must not lose the hidden ones either.
        let before = items(&vm);
        let last = before.last().unwrap().id.clone();
        vm.send(SettingsIntent::Home(HomeEdit::Shift {
            id: last.clone(),
            delta: -1,
        }))
        .unwrap();
        let after = items(&vm);
        assert_eq!(
            after[after.len() - 2].id,
            last,
            "{form:?}: one press is one visible step"
        );
        assert_eq!(stored(&store), chosen);

        let version = vm.version();
        vm.set_start_libraries(vec![StartLibrary::new("SET", "Marvel", true)]);
        assert!(vm.version() > version, "an open page reads the names again");
        assert_eq!(
            title(&vm, "library:set").as_deref(),
            Some("Marvel"),
            "{form:?}"
        );
        assert_eq!(title(&vm, "library:gone"), None);
    }
}

/// The value beside "Startseite" on the profile page.
fn home_value(vm: &SettingsVm<Mem>) -> String {
    home_value_with(vm, false)
}

fn home_value_with(vm: &SettingsVm<Mem>, live_tv: bool) -> String {
    let input = TreeInput {
        live_tv,
        ..TreeInput::default()
    };
    let page = vm.tree_page(PageId::Profile, input).unwrap();
    page.sections
        .into_iter()
        .flat_map(|s| s.rows)
        .find(|r| r.key == "startseite")
        .and_then(|r| match r.control {
            RowControl::Link { value, .. } => value,
            _ => None,
        })
        .expect("the profile page counts the Home rows")
}

/// F-287: the profile page counted "Meine Anfragen" although its switch was off.
#[test]
fn the_profile_page_counts_only_the_rows_that_are_on() {
    for form in FORMS {
        let (vm, store) = after_restart(form);
        let counts = |vm: &SettingsVm<Mem>| {
            let on = items(vm).iter().filter(|i| i.on).count();
            assert_eq!(home_value(vm), format!("{on} Reihen"), "{form:?}");
            on
        };
        let first = counts(&vm);
        let has_requests = items(&vm).iter().any(|i| i.id == "seerr:requests");
        assert_eq!(has_requests, form != Platform::Tv);
        store.set("seerrRequestsRail", Value::Bool(true)).unwrap();
        assert_eq!(
            counts(&vm),
            first + usize::from(has_requests),
            "{form:?}: \"Meine Anfragen\" counts once it is on"
        );
        store
            .set("startAus", Value::StrList(vec!["weiterschauen".into()]))
            .unwrap();
        assert_eq!(counts(&vm), first + usize::from(has_requests) - 1);
    }
}

/// F-287: an account without Live TV counted "Läuft gerade", a row its Start page does not have.
#[test]
fn the_live_row_is_listed_and_counted_only_with_live_tv() {
    for form in FORMS {
        let (vm, store) = after_restart(form);
        let listed = |live_tv: bool| items_with(&vm, live_tv).iter().any(|i| i.id == "live:now");
        let on = |live_tv: bool| {
            let on = items_with(&vm, live_tv).iter().filter(|i| i.on).count();
            assert_eq!(
                home_value_with(&vm, live_tv),
                format!("{on} Reihen"),
                "{form:?}"
            );
            on
        };
        // A TV's Start page has its own live rail outside this list.
        let has_live = form != Platform::Tv;
        assert!(!listed(false), "{form:?}: no Live TV, no row");
        assert_eq!(listed(true), has_live, "{form:?}");
        let without = on(false);
        assert_eq!(on(true), without + usize::from(has_live), "{form:?}");
        // Its own switch: still a row, but not counted.
        store.set("startLive", Value::Bool(false)).unwrap();
        assert_eq!(listed(true), has_live, "{form:?}");
        assert_eq!(on(true), without, "{form:?}");
        store.set("startLive", Value::Bool(true)).unwrap();
        // Live TV switched off in the settings.
        store.set("liveAktiv", Value::Bool(false)).unwrap();
        assert!(!listed(true), "{form:?}: switched off, no row");
        assert_eq!(on(true), without, "{form:?}");
    }
}

/// F-287: rows are moved and switched without the hidden "Läuft gerade", which keeps its place for later: with no Live TV
/// on the server and with Live TV switched off.
#[test]
fn the_hidden_live_row_keeps_its_stored_place() {
    for form in [Platform::Phone, Platform::Tablet, Platform::Desktop] {
        for switched_off in [false, true] {
            let (vm, store) = after_restart(form);
            let ids = |live_tv: bool| -> Vec<String> {
                items_with(&vm, live_tv).into_iter().map(|i| i.id).collect()
            };
            let drop = |source: &str, onto: &str| {
                vm.send(SettingsIntent::Home(HomeEdit::Drop {
                    source: source.into(),
                    onto: onto.into(),
                }))
                .unwrap();
            };
            // Placed at the end by hand, where it would not stand on its own.
            let end = ids(true).last().unwrap().clone();
            drop("live:now", &end);
            assert_eq!(ids(true).last().unwrap(), "live:now", "{form:?}");
            store.set("liveAktiv", Value::Bool(!switched_off)).unwrap();

            let before = ids(false);
            assert!(!before.iter().any(|i| i == "live:now"));
            drop(&before[1], &before[0]);
            store
                .set("startAus", Value::StrList(vec!["weiterschauen".into()]))
                .unwrap();
            let mut want = before.clone();
            want.swap(0, 1);
            assert_eq!(ids(false), want, "{form:?}: the rows move without it");

            store.set("liveAktiv", Value::Bool(true)).unwrap();
            want.push("live:now".into());
            assert_eq!(ids(true), want, "{form:?}: back at its place");
        }
    }
}
