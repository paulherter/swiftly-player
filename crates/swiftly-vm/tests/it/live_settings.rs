//! The Live TV settings keys (CORE-PLAN section 8): defaults, scopes, the sync tables of both
//! crates, and `liveAktiv` as the source of `live_enabled` in the tab layout.

#![allow(clippy::unwrap_used)]

use swiftly_settings::sync::{ENTRIES, Kind};
use swiftly_settings::{MemoryStore, Scope, Settings, keys};
use swiftly_sync::settings::SettingsSync;
use swiftly_vm::app_tabs::{
    AppTab, AppTabsState, TabInputs, TabLayout, TabsIntent, live_enabled_from, reduce,
    with_live_setting,
};

fn settings() -> Settings<MemoryStore> {
    Settings::new(MemoryStore::new())
}

#[test]
fn live_keys_have_the_planned_names_defaults_and_scopes() {
    let s = settings();
    assert_eq!(keys::LIVE_AKTIV.name, "liveAktiv");
    assert!(s.get(&keys::LIVE_AKTIV));
    assert!(s.get(&keys::LIVE_FAVORITEN_ZUERST));
    assert_eq!(s.get(&keys::LIVE_START), "guide");
    assert_eq!(s.get(&keys::LIVE_GRUPPE), "");
    assert_eq!(s.get(&keys::LIVE_MIN_ZELLEN_MINUTEN), 0);
    assert_eq!(s.get(&keys::LIVE_SORTIERUNG), "nummer");
    assert_eq!(s.get(&keys::LIVE_LETZTER_SENDER), None);
    assert_eq!(s.get(&keys::LIVE_OFFENER_STREAM), None);
    assert!(s.get(&keys::LIVE_FAVORITEN_LOKAL).is_empty());
    assert!(s.get(&keys::LIVE_VERSTECKT).is_empty());
    let scope = |n: &str| keys::ALL.iter().find(|k| k.name == n).unwrap().scope;
    assert_eq!(scope("liveLetzterSender"), Scope::DevicePerServer);
    assert_eq!(scope("liveFavoritenLokal"), Scope::DevicePerServer);
    assert_eq!(scope("liveOffenerStream"), Scope::DevicePerServer);
    assert_eq!(scope("liveVersteckt"), Scope::SyncedPerServer);
    assert_eq!(scope("liveFavoritenZuerst"), Scope::Synced);
    assert_eq!(scope("liveStart"), Scope::Synced);
    assert_eq!(scope("liveAktiv"), Scope::Synced);
    assert_eq!(scope("liveGruppe"), Scope::DevicePerServer);
    assert_eq!(scope("liveMinZellenMinuten"), Scope::Device);
    assert_eq!(scope("liveSortierung"), Scope::SyncedPerServer);
}

#[test]
fn live_synced_keys_are_in_both_sync_tables() {
    let want = [
        ("liveVersteckt", Kind::List, true),
        ("liveFavoritenZuerst", Kind::Bool, false),
        ("liveStart", Kind::Text, false),
        ("liveAktiv", Kind::Bool, false),
        ("liveSortierung", Kind::Text, true),
    ];
    for (name, kind, per_server) in want {
        let e = ENTRIES.iter().find(|e| e.name == name).unwrap();
        assert_eq!((e.kind, e.per_server), (kind, per_server), "{name}");
        assert!(
            SettingsSync::ENTRIES.iter().any(|e| e.name == name),
            "{name} missing in swiftly-sync"
        );
    }
    // The two tables stay the same list in the same order.
    let a: Vec<_> = ENTRIES.iter().map(|e| e.name).collect();
    let b: Vec<_> = SettingsSync::ENTRIES.iter().map(|e| e.name).collect();
    assert_eq!(a, b);
}

fn inputs(s: &Settings<MemoryStore>) -> TabInputs {
    with_live_setting(
        TabInputs {
            live_available: true,
            ..TabInputs::default()
        },
        s,
    )
}

#[test]
fn live_aktiv_default_reads_as_on() {
    let s = settings();
    assert!(live_enabled_from(&s));
    let state = AppTabsState::new(inputs(&s));
    assert!(matches!(state.layout(), TabLayout::WithLiveTv { .. }));
    assert!(state.tabs().contains(&AppTab::LiveTv));
}

#[test]
fn toggling_live_aktiv_flips_the_layout_both_ways() {
    let s = settings();
    let mut state = AppTabsState::new(inputs(&s));
    assert!(matches!(state.layout(), TabLayout::WithLiveTv { .. }));

    s.set(&keys::LIVE_AKTIV, false).unwrap();
    state = reduce(state, TabsIntent::LiveEnabled(live_enabled_from(&s)));
    assert!(matches!(state.layout(), TabLayout::Standard { .. }));
    assert!(!state.tabs().contains(&AppTab::LiveTv));

    s.set(&keys::LIVE_AKTIV, true).unwrap();
    state = reduce(state, TabsIntent::LiveEnabled(live_enabled_from(&s)));
    assert!(matches!(state.layout(), TabLayout::WithLiveTv { .. }));
    assert!(state.tabs().contains(&AppTab::LiveTv));
}

#[test]
fn live_aktiv_off_keeps_standard_even_when_the_server_offers_live_tv() {
    let s = settings();
    s.set(&keys::LIVE_AKTIV, false).unwrap();
    let state = AppTabsState::new(inputs(&s));
    assert!(matches!(state.layout(), TabLayout::Standard { .. }));
}
