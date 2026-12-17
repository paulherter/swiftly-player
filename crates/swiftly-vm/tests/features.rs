//! The features page: Live TV and Downloads are switched in ONE place; the Home page only arranges the rows of the
//! features that are on. Existing users keep the states they have today (same keys, same defaults).

#![allow(clippy::unwrap_used)]

use swiftly_library::HomeForm;
use swiftly_settings::{MemoryStore, Settings, keys};
use swiftly_vm::app_tabs::{TabInputs, live_enabled_from, tabs_for, with_live_setting};
use swiftly_vm::features::{Feature, Features};
use swiftly_vm::home_rows::{self, HomeRowKind};

fn settings() -> Settings<MemoryStore> {
    Settings::new(MemoryStore::default())
}

fn ids(s: &Settings<MemoryStore>) -> Vec<String> {
    home_rows::view(s, "srv", false, HomeForm::Handheld)
        .rows
        .into_iter()
        .map(|r| r.id)
        .collect()
}

#[test]
fn a_fresh_install_has_live_tv_on_and_downloads_off() {
    let f = Features::read(&settings());
    assert!(f.is_on(Feature::LiveTv));
    assert!(!f.is_on(Feature::Downloads));
}

#[test]
fn migration_existing_states_are_kept() {
    // Every combination a user can have today, written under the keys the old pages wrote.
    for live in [true, false] {
        for downloads in [true, false] {
            let s = settings();
            s.set(&keys::LIVE_AKTIV, live).unwrap();
            s.set(&keys::DOWNLOADS_AN, downloads).unwrap();
            let f = Features::read(&s);
            assert_eq!(f.is_on(Feature::LiveTv), live);
            assert_eq!(f.is_on(Feature::Downloads), downloads);
            // The tab bar reads the same keys as before.
            assert_eq!(live_enabled_from(&s), live);
            let inputs = TabInputs {
                live_available: true,
                downloads_on: downloads,
                ..TabInputs::default()
            };
            let tabs = tabs_for(&with_live_setting(inputs, &s));
            assert_eq!(tabs.contains(&swiftly_vm::app_tabs::AppTab::LiveTv), live);
        }
    }
}

#[test]
fn the_live_row_follows_the_feature_and_keeps_its_switch() {
    let s = settings();
    // Existing user with Live TV on: the shelf they always had is a row, on.
    let row = home_rows::view(&s, "srv", false, HomeForm::Handheld)
        .rows
        .into_iter()
        .find(|r| r.id == "live:now")
        .unwrap();
    assert_eq!(row.kind, HomeRowKind::Live { on: true });
    // Switched off for the Start page only: still a row, off; the tab is not touched.
    s.set(&keys::START_LIVE, false).unwrap();
    let row = home_rows::view(&s, "srv", false, HomeForm::Handheld)
        .rows
        .into_iter()
        .find(|r| r.id == "live:now")
        .unwrap();
    assert_eq!(row.kind, HomeRowKind::Live { on: false });
    assert!(live_enabled_from(&s));
    // Live TV off as a feature: the row is gone from the Start page settings.
    s.set(&keys::LIVE_AKTIV, false).unwrap();
    assert!(!ids(&s).iter().any(|i| i == "live:now"));
}

#[test]
fn the_live_row_can_be_dragged() {
    let s = settings();
    let before = ids(&s);
    let last = before.last().unwrap().clone();
    assert!(home_rows::drop_row(&s, "srv", false, HomeForm::Handheld, "live:now", &last).unwrap());
    assert_eq!(ids(&s).last().unwrap(), "live:now");
}
