//! Chosen genres are rows of the Home list on the Startseite page, each with a remove button
//! (`genre:<name>` ids; the shells remove them with `HomeEdit::RemoveGenre`).

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::{Locale, Translator};
use swiftly_settings::{MemoryStore, Settings, keys};
use swiftly_vm::settings_tree::*;
use swiftly_vm::{Capabilities, Platform, SettingsContext};

#[test]
fn chosen_genres_are_removable_rows_of_the_home_list() {
    let s = Settings::new(MemoryStore::new());
    s.set(
        &keys::START_GENRES,
        vec!["Krimi".to_owned(), "Horror".to_owned()],
    )
    .unwrap();
    let i = TreeInput {
        ctx: SettingsContext {
            platform: Platform::Desktop,
            capabilities: Capabilities::ALL,
            server: "|https://s.test".into(),
            ..SettingsContext::default()
        },
        kind: ServerKind::Jellyfin,
        ..TreeInput::default()
    };
    let pages = build_tree(&s, &Translator::new(Locale::parse("de")), &i);
    let row = pages
        .iter()
        .filter(|p| p.id == PageId::Home)
        .flat_map(|p| p.sections.iter().flat_map(|s| s.rows.iter()))
        .find(|r| r.key == "reihen")
        .unwrap();
    let RowControl::Reorder { items } = &row.control else {
        panic!("not a list")
    };
    let genres: Vec<_> = items
        .iter()
        .filter(|x| x.id.starts_with("genre:"))
        .map(|x| (x.id.as_str(), x.title.as_str(), x.on, x.removable))
        .collect();
    assert_eq!(
        genres,
        vec![
            ("genre:Krimi", "Krimi", true, true),
            ("genre:Horror", "Horror", true, true)
        ]
    );
}
