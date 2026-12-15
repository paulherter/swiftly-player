//! The Live TV remaining-time text and the stale-guide text live in the core, so every shell shows the same words.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_l10n::{Locale, Translator};
use swiftly_vm::live_texts::{remaining_text, updated_text};

const MIN: i64 = 60_000;

fn tr(code: &str) -> Translator {
    Translator::new(Locale::parse(code))
}

#[test]
fn remaining_rounds_up_to_whole_minutes() {
    let de = tr("de");
    assert_eq!(
        remaining_text(&de, 0, 55 * MIN - 1).as_deref(),
        Some("Noch 55 Min.")
    );
    assert_eq!(remaining_text(&de, 0, 1).as_deref(), Some("Noch 1 Min."));
    assert_eq!(remaining_text(&de, 0, MIN).as_deref(), Some("Noch 1 Min."));
    assert_eq!(
        remaining_text(&de, 0, MIN + 1).as_deref(),
        Some("Noch 2 Min.")
    );
}

#[test]
fn remaining_over_an_hour_shows_hours_and_minutes() {
    assert_eq!(
        remaining_text(&tr("de"), 0, 150 * MIN).as_deref(),
        Some("Noch 2 Std. 30 Min.")
    );
    assert_eq!(
        remaining_text(&tr("de"), 0, 120 * MIN).as_deref(),
        Some("Noch 2 Std.")
    );
}

#[test]
fn remaining_is_none_once_the_program_is_over() {
    let de = tr("de");
    assert_eq!(remaining_text(&de, 10, 10), None);
    assert_eq!(remaining_text(&de, 20, 10), None);
}

#[test]
fn remaining_is_translated() {
    let (de, en) = (tr("de"), tr("en"));
    assert_ne!(remaining_text(&en, 0, MIN), remaining_text(&de, 0, MIN));
    assert_eq!(
        remaining_text(&en, 0, 5 * MIN)
            .as_deref()
            .map(|s| s.contains('5')),
        Some(true)
    );
}

#[test]
fn updated_text_names_the_age() {
    let de = tr("de");
    let now = 10_000 * MIN;
    assert_eq!(
        updated_text(&de, now, now - 30_000),
        "Aktualisiert gerade eben"
    );
    assert_eq!(
        updated_text(&de, now, now - 2 * MIN),
        "Aktualisiert vor 2 Min."
    );
    assert_eq!(
        updated_text(&de, now, now - 3 * 60 * MIN),
        "Aktualisiert vor 3 Std."
    );
    assert_eq!(
        updated_text(&de, now, now - 2 * 24 * 60 * MIN),
        "Aktualisiert vor 2 Tagen"
    );
}

#[test]
fn updated_text_in_the_future_reads_as_just_now() {
    assert_eq!(
        updated_text(&tr("de"), 0, 5 * MIN),
        "Aktualisiert gerade eben"
    );
}

#[test]
fn updated_text_is_translated() {
    let now = 10_000 * MIN;
    let en = updated_text(&tr("en"), now, now - 2 * MIN);
    assert_ne!(en, updated_text(&tr("de"), now, now - 2 * MIN));
    assert!(en.starts_with("Updated"), "{en}");
}
