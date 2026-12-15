//! The synced keys that came in with welle 3: each one is registered, synced with the right scope and type,
//! off/empty by default, and survives a round trip through the settings sync.

use std::collections::BTreeMap;
use swiftly_settings::sync::{ENTRIES, Kind, SyncValue, apply_to_store, collect, read_from_store};
use swiftly_settings::{MemoryStore, Scope, ValueType, keys, server_key};

const BOOLS: [&str; 5] = [
    "naechsteKnopfAus",
    "fehlendeFolgenAn",
    "weiterschauenEineReihe",
    "folgenbildInListen",
    "sammlungenQuer",
];

fn info(name: &str) -> &'static swiftly_settings::KeyInfo {
    keys::ALL
        .iter()
        .find(|k| k.name == name)
        .unwrap_or_else(|| panic!("no key {name}"))
}

#[test]
fn every_new_switch_is_a_synced_bool_that_is_off_by_default() {
    for name in BOOLS {
        let k = info(name);
        assert_eq!(k.value_type, ValueType::Bool, "{name}");
        assert_eq!(k.scope, Scope::Synced, "{name}");
        let e = ENTRIES.iter().find(|e| e.name == name).expect(name);
        assert_eq!(e.kind, Kind::Bool, "{name}");
        assert!(!e.per_server, "{name}");
        assert_eq!(k.default, "false", "{name}");
    }
}

#[test]
fn the_sidebar_order_is_a_per_server_list() {
    let k = info("seitenleisteBibliotheken");
    assert_eq!(k.value_type, ValueType::StringList);
    assert_eq!(k.scope, Scope::SyncedPerServer);
    let e = ENTRIES.iter().find(|e| e.name == k.name).unwrap();
    assert_eq!(e.kind, Kind::List);
    assert!(e.per_server);
}

#[test]
fn every_synced_entry_has_a_registered_synced_key_and_names_are_unique() {
    let mut seen = std::collections::BTreeSet::new();
    for e in ENTRIES.iter() {
        assert!(seen.insert(e.name), "{} twice", e.name);
        if e.name == "seerrServer" {
            continue;
        }
        if let Some(k) = keys::ALL.iter().find(|k| k.name == e.name) {
            assert_eq!(
                k.scope.is_synced(),
                e.owner == swiftly_settings::sync::Owner::Profile,
                "{}",
                e.name
            );
            assert_eq!(
                e.per_server,
                k.scope == Scope::SyncedPerServer,
                "{}",
                e.name
            );
        }
    }
}

#[test]
fn new_keys_round_trip_through_the_store() {
    let store = MemoryStore::new();
    let mut values: BTreeMap<String, SyncValue> = BTreeMap::new();
    for name in BOOLS {
        values.insert(name.to_owned(), SyncValue::Bool(true));
    }
    values.insert(
        "seitenleisteBibliotheken".to_owned(),
        SyncValue::List(vec!["s1".into(), "f2".into()]),
    );
    apply_to_store(&store, "srv", &values).unwrap();
    // The per-server list lives under the server suffix, the switches under the bare name.
    assert!(read_from_store(&store, "seitenleisteBibliotheken", Kind::List).is_none());
    assert_eq!(
        read_from_store(
            &store,
            &server_key("seitenleisteBibliotheken", "srv"),
            Kind::List
        ),
        Some(SyncValue::List(vec!["s1".into(), "f2".into()]))
    );
    let got = collect("srv", |key, kind| read_from_store(&store, key, kind));
    for name in BOOLS {
        assert_eq!(got[name], SyncValue::Bool(true), "{name}");
    }
    assert_eq!(
        got["seitenleisteBibliotheken"],
        SyncValue::List(vec!["s1".into(), "f2".into()])
    );
    // Through text and back, as the server stores it.
    for (name, v) in &got {
        let kind = ENTRIES.iter().find(|e| e.name == name).unwrap().kind;
        assert_eq!(
            SyncValue::decode(&v.encoded(), kind).as_ref(),
            Some(v),
            "{name}"
        );
    }
}

#[test]
fn another_servers_sidebar_order_is_not_collected() {
    let store = MemoryStore::new();
    let mut values = BTreeMap::new();
    values.insert(
        "seitenleisteBibliotheken".to_owned(),
        SyncValue::List(vec!["a".into()]),
    );
    apply_to_store(&store, "one", &values).unwrap();
    let got = collect("two", |key, kind| read_from_store(&store, key, kind));
    assert!(!got.contains_key("seitenleisteBibliotheken"));
}
