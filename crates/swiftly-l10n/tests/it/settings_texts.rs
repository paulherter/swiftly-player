//! The settings and sign-in cores resolve these German keys through `Translator::t`; each one must exist in German,
//! English and Russian. A key that is missing falls back to the German wording on every device, silently.

use swiftly_l10n::catalog::Resolution;
use swiftly_l10n::{Locale, Translator};

/// Keys the settings tree and the sign-in flow look up. `true` marks a text that is the same in every language by design.
const KEYS: &[(&str, bool)] = &[
    ("Startseite", false),
    ("Wiedergabe", false),
    ("Kacheln und Listen", false),
    ("Downloads", true),
    ("Server und Abgleich", false),
    ("Qualität", false),
    ("Original", true),
    ("Automatisch", false),
    ("%lld Mbit/s", true),
    ("Bild und Ton", false),
    ("Untertitel-Aussehen", false),
    ("Ablauf", false),
    ("Sprungweite", false),
    ("Im Player", false),
    ("Intro und Abspann überspringen", false),
    ("Nächste-Folge-Knopf ausblenden", false),
    ("Reihe hinzufügen", false),
    ("Nichts mehr zum Hinzufügen", false),
    ("Genres zeigen als", false),
    ("Reihen", false),
    ("Chips", true),
    ("Wiederholungen", false),
    ("Ausblenden nach", false),
    ("Nie", false),
    ("%lld Reihen", false),
    ("Bei Plex kommt die Gestaltung immer aus der Datei.", false),
    ("Zurücksetzen", false),
    ("Leere Serien ausblenden", false),
    ("Kacheln", false),
    ("Listen", false),
    ("Anzeige", false),
    ("Abgleich", false),
    ("Ziehen zum Sortieren. Alt und Pfeil verschiebt.", false),
    ("Netzwerk", false),
    ("Schlecht", false),
    ("Auf allen Geräten gleich", false),
    ("Diese Einstellungen bleiben auf diesem Gerät.", false),
    ("Zuletzt abgeglichen: %@", false),
    ("In iCloud gespeichert.", false),
    ("In deinem Google-Konto gespeichert.", false),
    (
        "iCloud ist aus. Schalte es in den Systemeinstellungen ein.",
        false,
    ),
    ("Server kann nicht abgleichen", false),
    ("Dein Konto darf auf dem Server nichts speichern.", false),
    (
        "Konnte nicht abgleichen. Es gilt, was auf diesem Gerät steht.",
        false,
    ),
    ("Einstellungen von deinem Server geholt", false),
    ("Kein Netz", false),
    ("%lld Titel auf diesem Gerät", false),
    ("Nur über WLAN", false),
    ("Nächste Folge vorab laden", false),
    ("Verbindung trennen", false),
    ("Ankunft-Hinweise", false),
    ("Nicht erreichbar", false),
    (
        "Mit Quick Connect angemeldet: Seerr braucht einmal dein Passwort.",
        false,
    ),
    ("Welchen Server hast du?", false),
    ("Server ist nicht erreichbar", false),
    ("Dein Server nutzt Jellyfin", false),
    ("Dein Server nutzt Emby", false),
    ("Dein Server nutzt Plex", false),
    ("Mit Jellyfin weiter", false),
    ("Verbinden", true),
    ("Verbinden…", false),
    ("Abbrechen", false),
    ("Gib noch dein Passwort ein.", false),
    (
        "Gib den Code in Jellyfin ein: Profil, Quick Connect.",
        false,
    ),
    ("Neuen Code holen", false),
    ("Hallo, %@", false),
    ("Zertifikat ist selbst erstellt", false),
    ("Zertifikat ist abgelaufen", false),
    ("Zertifikat gilt noch nicht", false),
    ("Zertifikat ist für eine andere Adresse", false),
    ("Kein Server auf diesem Konto", false),
    ("Noch mal suchen", false),
    ("Von %@ freigeben", false),
    ("im WLAN", false),
    ("über das Internet", false),
    ("laut Plex offline", false),
    ("Bitte neu anmelden", false),
    ("Dieses Gerät verbinden?", false),
    ("Anmelden als %@", false),
    ("Falsche PIN", false),
    ("Gib noch deinen Benutzernamen ein.", false),
];

/// The placeholders of a text in order of appearance (`%@`, `%lld`).
fn placeholders(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        let tail = &rest[at..];
        let len = if tail.starts_with("%lld") { 4 } else { 2 };
        found.push(&tail[..len.min(tail.len())]);
        rest = &tail[len.min(tail.len())..];
    }
    found
}

#[test]
fn every_settings_key_resolves_in_german_english_and_russian() {
    let mut problems = Vec::new();
    for &(key, same_in_english) in KEYS {
        let de = Translator::new(Locale::parse("de")).lookup(key);
        if !matches!(de.resolution, Resolution::Exact) {
            problems.push(format!("{key:?}: not in the catalogue (de)"));
            continue;
        }
        for lang in ["en", "ru"] {
            let tr = Translator::new(Locale::parse(lang));
            let found = tr.lookup(key);
            if !matches!(found.resolution, Resolution::Exact) {
                problems.push(format!(
                    "{key:?}: {lang} falls back ({:?})",
                    found.resolution
                ));
                continue;
            }
            let text = tr.t(key);
            if text.is_empty() || (text == key && !same_in_english) {
                problems.push(format!("{key:?}: {lang} is empty or untranslated"));
            }
            if placeholders(&text) != placeholders(key) {
                problems.push(format!("{key:?}: {lang} placeholders differ: {text:?}"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "Settings and sign-in texts:\n{}",
        problems.join("\n")
    );
}

#[test]
fn settings_keys_are_unique() {
    let mut keys: Vec<&str> = KEYS.iter().map(|k| k.0).collect();
    keys.sort_unstable();
    let before = keys.len();
    keys.dedup();
    assert_eq!(before, keys.len());
}

/// F-256: the settings name a Home row and a player button by the words these carry themselves ("Next Up" and "Next
/// episode" stood on one page for the same row).
#[test]
fn a_setting_calls_a_row_by_the_name_the_row_has() {
    for language in ["de", "en", "ru"] {
        let t = Translator::new(Locale::parse(language));
        let one_row = t
            .t("Weiterschauen und Nächste Folge in einer Reihe")
            .to_lowercase();
        for name in ["Weiterschauen", "Nächste Folge"] {
            let name = t.t(name).to_lowercase();
            assert!(one_row.contains(&name), "{language}: {name} in {one_row}");
        }
        if language != "de" {
            let button = t.t("Nächste-Folge-Knopf ausblenden").to_lowercase();
            let name = t.t("Nächste Folge").to_lowercase();
            assert!(button.contains(&name), "{language}: {name} in {button}");
        }
    }
}
