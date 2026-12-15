//! The questions of the settings tree do their work in the core: the Home reset and the subtitle-look reset change
//! the store (and nothing else), sign-out, account removal and Seerr disconnect become effects for the host and never
//! touch a setting.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use swiftly_l10n::Locale;
use swiftly_settings::{KeyValueStore, MemoryStore, Settings, StoreError, Value, keys};
use swiftly_vm::settings_tree::{ConfirmKind, PageId, RowControl, TreeInput};
use swiftly_vm::{HomeEdit, SettingsContext, SettingsEffect, SettingsIntent, SettingsVm};

#[derive(Clone)]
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

const SERVER: &str = "https://jf.test";
type Seen = Arc<Mutex<Vec<SettingsEffect>>>;

fn vm() -> (SettingsVm<Mem>, Seen, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::new());
    let seen: Seen = Arc::default();
    let sink = Arc::clone(&seen);
    let context = SettingsContext {
        server: SERVER.into(),
        seerr_connected: true,
        ..SettingsContext::default()
    };
    let vm = SettingsVm::new(
        Mem(Arc::clone(&store)),
        Locale::parse("de"),
        context,
        move |e| sink.lock().unwrap().push(e),
    );
    (vm, seen, store)
}

fn settings(store: &Arc<MemoryStore>) -> Settings<Mem> {
    Settings::new(Mem(Arc::clone(store)))
}

/// Settings that are not the Home layout, set so a reset that reaches too far shows.
fn bystanders(s: &Settings<Mem>) {
    s.set(&keys::NEU_GETRENNT, false).unwrap();
    s.set(&keys::GENRE_CHIPS, true).unwrap();
    s.set(&keys::VOR_SEK, 60).unwrap();
    s.set(&keys::UT_SPRACHE, "fr".to_owned()).unwrap();
    s.set(&keys::NAECHSTE_MAX_TAGE, 90).unwrap();
}

fn bystanders_stay(s: &Settings<Mem>) {
    assert!(!s.get(&keys::NEU_GETRENNT));
    assert!(s.get(&keys::GENRE_CHIPS));
    assert_eq!(s.get(&keys::VOR_SEK), 60);
    assert_eq!(s.get(&keys::UT_SPRACHE), "fr");
    assert_eq!(s.get(&keys::NAECHSTE_MAX_TAGE), 90);
}

fn yes(vm: &SettingsVm<Mem>, kind: ConfirmKind) {
    vm.send(SettingsIntent::Confirm { kind, yes: true })
        .unwrap();
}

#[test]
fn reset_home_puts_the_layout_back_and_touches_nothing_else() {
    let (vm, seen, store) = vm();
    let s = settings(&store);
    bystanders(&s);
    s.set(&keys::START_REIHEN, vec!["neueFilme".to_owned()])
        .unwrap();
    s.set(&keys::START_AUS, vec!["weiterschauen".to_owned()])
        .unwrap();
    s.set(&keys::START_GENRES, vec!["Drama".to_owned()])
        .unwrap();
    s.set(&keys::SEERR_REQUESTS_RAIL, true).unwrap();
    s.set(&keys::SEERR_ARRIVAL_HINT, false).unwrap();
    s.set_for_server(
        &keys::START_REIHENFOLGE,
        SERVER,
        vec!["neueSerien".to_owned()],
    )
    .unwrap();
    vm.send(SettingsIntent::Home(HomeEdit::AddLibrary(
        swiftly_library::start_libraries::StartLibrary::new("lib1", "Filme", false),
    )))
    .unwrap();
    s.set(&keys::UT_AUSSEHEN, Some(vec![1, 2])).unwrap();
    seen.lock().unwrap().clear();

    yes(&vm, ConfirmKind::ResetHome);

    assert!(s.get(&keys::START_REIHEN).is_empty());
    assert!(s.get(&keys::START_AUS).is_empty());
    assert!(s.get(&keys::START_GENRES).is_empty());
    assert!(!s.get(&keys::SEERR_REQUESTS_RAIL));
    assert!(s.get(&keys::SEERR_ARRIVAL_HINT));
    assert!(
        s.get_for_server_only(&keys::START_REIHENFOLGE, SERVER)
            .is_empty()
    );
    assert!(
        s.get_for_server_only(&keys::START_BIBLIOTHEKEN, SERVER)
            .is_none()
    );
    bystanders_stay(&s);
    assert!(
        s.get(&keys::UT_AUSSEHEN).is_some(),
        "the subtitle look is its own reset"
    );
    let seen = seen.lock().unwrap();
    for name in [
        "startReihen",
        "startAus",
        "startGenres",
        "startBibliotheken",
        "startReihenfolge",
    ] {
        assert!(
            seen.iter()
                .any(|e| matches!(e, SettingsEffect::Changed { key, .. } if key == name)),
            "{name} not reported"
        );
    }
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, SettingsEffect::Changed { key, .. } if key == "utAussehen"))
    );
}

#[test]
fn reset_home_asks_first_and_a_no_changes_nothing() {
    let (vm, seen, store) = vm();
    let s = settings(&store);
    s.set(&keys::START_REIHEN, vec!["neueFilme".to_owned()])
        .unwrap();
    let before = store.keys();
    vm.send(SettingsIntent::Confirm {
        kind: ConfirmKind::ResetHome,
        yes: false,
    })
    .unwrap();
    vm.send(SettingsIntent::ResetHome).unwrap();
    assert_eq!(store.keys(), before);
    assert!(seen.lock().unwrap().is_empty());
    // Twice is the same as once.
    yes(&vm, ConfirmKind::ResetHome);
    seen.lock().unwrap().clear();
    yes(&vm, ConfirmKind::ResetHome);
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn reset_subtitle_look_clears_only_the_look() {
    let (vm, seen, store) = vm();
    let s = settings(&store);
    bystanders(&s);
    s.set(&keys::UT_AUSSEHEN, Some(vec![1, 2])).unwrap();
    s.set(&keys::START_REIHEN, vec!["neueFilme".to_owned()])
        .unwrap();
    seen.lock().unwrap().clear();

    yes(&vm, ConfirmKind::ResetSubtitleLook);

    assert_eq!(s.get(&keys::UT_AUSSEHEN), None);
    assert!(!s.get(&keys::START_REIHEN).is_empty());
    bystanders_stay(&s);
    let seen = seen.lock().unwrap();
    assert_eq!(
        *seen,
        vec![SettingsEffect::Changed {
            key: "utAussehen".into(),
            synced: true
        }]
    );
}

#[test]
fn the_subtitle_reset_row_asks_before_it_runs() {
    let (vm, _seen, _store) = vm();
    let page = vm
        .tree_page(PageId::SubtitleLook, TreeInput::default())
        .unwrap();
    let row = page
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.key == "utZuruecksetzen")
        .unwrap();
    assert!(matches!(
        row.control,
        RowControl::Action {
            confirm: Some(ConfirmKind::ResetSubtitleLook),
            ..
        }
    ));
}

#[test]
fn sign_out_remove_account_and_disconnect_are_effects_and_keep_every_setting() {
    for (kind, effect) in [
        (ConfirmKind::SignOut, SettingsEffect::SignOut),
        (ConfirmKind::RemoveAccount, SettingsEffect::RemoveAccount),
        (
            ConfirmKind::DisconnectSeerr,
            SettingsEffect::DisconnectSeerr,
        ),
    ] {
        let (vm, seen, store) = vm();
        bystanders(&settings(&store));
        let before = store.keys();

        // A "no" does nothing at all.
        vm.send(SettingsIntent::Confirm { kind, yes: false })
            .unwrap();
        assert!(seen.lock().unwrap().is_empty(), "{kind:?}");

        yes(&vm, kind);
        assert_eq!(*seen.lock().unwrap(), vec![effect], "{kind:?}");
        assert_eq!(store.keys(), before, "{kind:?} changed a setting");
        bystanders_stay(&settings(&store));
    }
}

#[test]
fn disconnecting_seerr_shows_it_as_not_connected_at_once() {
    let (vm, _seen, _store) = vm();
    let verbunden = |vm: &SettingsVm<Mem>| {
        let page = vm
            .tree_page(PageId::ServerSync, TreeInput::default())
            .unwrap();
        page.sections
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.key == "seerr")
            .map(|r| matches!(&r.control, RowControl::Link { value: Some(_), .. }))
    };
    assert_eq!(verbunden(&vm), Some(true));
    yes(&vm, ConfirmKind::DisconnectSeerr);
    assert_eq!(verbunden(&vm), Some(false));
}

// MARK: Subtitle-look rows

fn look_of(s: &Settings<Mem>) -> swiftly_support::subtitle::SubtitleLook {
    swiftly_support::subtitle::SubtitleLook::read(s.get(&keys::UT_AUSSEHEN).as_deref())
}

#[test]
fn subtitle_look_rows_write_the_look() {
    use swiftly_support::subtitle::{Colour, Outline, Position, Size};
    let (vm, _seen, store) = vm();
    let s = settings(&store);
    let choose = |key: &str, value: &str| {
        vm.send(SettingsIntent::SetChoice {
            key: key.into(),
            value: value.into(),
        })
        .unwrap();
    };
    choose("utGroesse", "large");
    choose("utFarbe", "yellow");
    choose("utRand", "thin");
    choose("utPosition", "raised");
    choose("utHintergrundStaerke", "strong");
    vm.send(SettingsIntent::SetSwitch {
        key: "utSchatten".into(),
        on: true,
    })
    .unwrap();
    vm.send(SettingsIntent::SetSwitch {
        key: "utHintergrund".into(),
        on: true,
    })
    .unwrap();
    vm.send(SettingsIntent::SetSwitch {
        key: "utDateiStil".into(),
        on: false,
    })
    .unwrap();
    let look = look_of(&s);
    assert_eq!(look.size, Size::Large);
    assert_eq!(look.colour, Colour::Yellow);
    assert_eq!(look.outline, Outline::Thin);
    assert_eq!(look.position, Position::Raised);
    assert_eq!(
        look.box_opacity,
        swiftly_support::subtitle::BoxOpacity::Strong
    );
    assert!(look.shadow && look.background && !look.keep_file_style);
    // A wrong value is refused and leaves the look as it is.
    assert!(
        vm.send(SettingsIntent::SetChoice {
            key: "utGroesse".into(),
            value: "gigantic".into()
        })
        .is_err()
    );
    assert_eq!(look_of(&s), look);
}

#[test]
fn a_write_that_only_changes_a_tree_page_still_rings_the_bell() {
    // The look page is drawn from the tree, not from `sections`: without a new version the shell never asked again.
    let (vm, _seen, _store) = vm();
    let size_of = |vm: &SettingsVm<Mem>| {
        let page = vm
            .tree_page(PageId::SubtitleLook, TreeInput::default())
            .unwrap();
        page.sections
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.key == "utGroesse")
            .map(|r| match &r.control {
                RowControl::Choice { selected, .. } => selected.clone(),
                _ => String::new(),
            })
    };
    let before = vm.version();
    vm.send(SettingsIntent::SetChoice {
        key: "utGroesse".into(),
        value: "large".into(),
    })
    .unwrap();
    assert_eq!(size_of(&vm).as_deref(), Some("large"));
    assert_ne!(vm.version(), before, "the page would not be drawn again");
}
