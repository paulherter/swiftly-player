//! The footer of "Server und Abgleich": what the device stored about its last good sync run, worded by the core.

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::{Locale, Translator};
use swiftly_settings::{KeyValueStore, MemoryStore, Settings, Value};
use swiftly_vm::settings_tree::{PageId, TreeInput, build_page};
use swiftly_vm::settings_tree_facts::stored_sync_footer;
use swiftly_vm::sync_keys as keys;
use swiftly_vm::{Capabilities, SettingsContext, last_synced};

const NOW: f64 = 1_800_000_000.0;

fn footer_text(store: MemoryStore, lang: &str, kind: ServerKind) -> Option<String> {
    let t = Translator::new(Locale::parse(lang));
    let input = TreeInput {
        ctx: SettingsContext {
            capabilities: Capabilities::ALL,
            ..SettingsContext::default()
        },
        kind,
        sync: stored_sync_footer(&t, &store, NOW),
        ..TreeInput::default()
    };
    let page = build_page(PageId::ServerSync, &Settings::new(store), &t, &input)
        .unwrap_or_else(|| panic!("page"));
    page.sections
        .into_iter()
        .find(|s| s.title_key == "Abgleich")
        .and_then(|s| s.footer)
}

fn synced(seconds_ago: f64) -> MemoryStore {
    let store = MemoryStore::new();
    let _ = store.set(
        keys::SYNCED,
        Value::Double(((NOW - seconds_ago) * 1000.0).round()),
    );
    store
}

#[test]
fn never_synced_says_so_instead_of_a_blank_line() {
    let store = MemoryStore::new();
    assert_eq!(last_synced(&store), None);
    assert_eq!(
        footer_text(store, "de", ServerKind::Jellyfin).as_deref(),
        Some("Noch nicht abgeglichen.")
    );
}

#[test]
fn just_synced() {
    assert_eq!(last_synced(&synced(5.0)), Some(NOW - 5.0));
    assert_eq!(
        footer_text(synced(5.0), "de", ServerKind::Jellyfin).as_deref(),
        Some("Auf deinem Server gespeichert. Zuletzt abgeglichen: gerade eben")
    );
}

#[test]
fn minutes_and_hours_ago_in_every_language() {
    assert_eq!(
        footer_text(synced(120.0), "de", ServerKind::Jellyfin).as_deref(),
        Some("Auf deinem Server gespeichert. Zuletzt abgeglichen: vor 2 Min.")
    );
    assert_eq!(
        footer_text(synced(120.0), "en", ServerKind::Emby).as_deref(),
        Some("Stored on your server. Last synced: 2 min ago")
    );
    assert_eq!(
        footer_text(synced(3.0 * 3600.0), "de", ServerKind::Jellyfin).as_deref(),
        Some("Auf deinem Server gespeichert. Zuletzt abgeglichen: vor 3 Std.")
    );
    let ru = footer_text(synced(120.0), "ru", ServerKind::Jellyfin).expect("ru text");
    assert!(ru.starts_with("Хранится на твоём сервере."), "{ru}");
}

#[test]
fn sync_off_keeps_the_settings_on_the_device() {
    let store = synced(120.0);
    let _ = store.set(keys::ON, Value::Bool(false));
    assert_eq!(
        footer_text(store, "de", ServerKind::Jellyfin).as_deref(),
        Some("Diese Einstellungen bleiben auf diesem Gerät.")
    );
}
