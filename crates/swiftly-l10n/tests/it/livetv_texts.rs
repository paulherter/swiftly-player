//! The Live TV core resolves these German keys through `Translator::t`; each one must exist in German, English and
//! Russian. A key that is missing falls back to the German wording on every device, silently.

use swiftly_l10n::catalog::Resolution;
use swiftly_l10n::{Locale, Translator};

/// Keys the Live TV core looks up. `true` marks a text that is the same in English by design.
const KEYS: &[(&str, bool)] = &[
    // States
    ("Live TV wird geladen", false),
    ("Aktualisiere", false),
    ("Programm aktualisiert vor %@", false),
    ("Keine Programmdaten", false),
    ("Keine Sender gefunden", false),
    ("Auf diesem Server gibts kein Live TV.", false),
    ("Live TV braucht Emby Premiere", false),
    ("Kein Netz", false),
    (
        "Das Programm ist von %@. Umschalten geht erst wieder mit Netz.",
        false,
    ),
    ("Wieder online.", false),
    ("In „%@“ läuft gerade kein Sender.", false),
    ("Alle Sender zeigen", false),
    ("Noch keine Favoriten.", false),
    ("Aktualisieren", false),
    // Session and causes
    ("Öffnet %@ …", false),
    ("Alle Tuner sind belegt.", false),
    ("Tuner belegt oder Quelle gestört", false),
    ("Belegt von %@", false),
    ("Der Server kommt an die Quelle nicht ran.", false),
    ("%@ schickt gerade kein Bild.", false),
    ("Sender nicht gefunden", false),
    ("Keine Berechtigung für diesen Sender", false),
    ("Zeitüberschreitung.", false),
    ("Der Server hat einen Fehler gemeldet.", false),
    ("Verbindung unterbrochen", false),
    ("Sendung beendet", false),
    ("Nochmal versuchen", false),
    ("Anderen Stream beenden", false),
    ("Voriger Sender", false),
    ("Nächster Sender", false),
    // Player and guide
    ("Live", true),
    ("Zu live", false),
    ("Jetzt", false),
    ("%@ einschalten", false),
    ("%lld Std.", false),
    ("in %lld Min.", false),
    ("in %lld Std.", false),
    ("in %lld Std. %lld Min.", false),
    ("morgen", false),
    ("Heute", false),
    ("Morgen", false),
    ("Läuft gerade", false),
    ("Danach", false),
    ("Später", false),
    (
        "Für diesen Sender schickt der Server gerade kein Programm. Schauen geht trotzdem.",
        false,
    ),
    ("Sender %@ gibt es nicht", false),
    ("Favoriten", false),
    ("Alle Sender", false),
    ("Filme", false),
    ("Sport", false),
    ("Nachrichten", false),
    ("Kinder", false),
    ("Ausgeblendet", false),
    ("Sender %@, Nummer %@, läuft: %@, %@", false),
    ("Sender %@, Nummer %@", false),
    ("%@ bis %@", false),
    ("Zuletzt gesehen", false),
    ("Weiter auf %@", false),
    // Stream method and program flags (A6, A7)
    ("Direkt abgespielt", false),
    ("Video wird umgewandelt", false),
    ("Ton wird umgewandelt", false),
    ("Video und Ton werden umgewandelt", false),
    ("Container wird umgewandelt", false),
    ("Bitrate zu hoch, wird umgewandelt", false),
    ("Wird umgewandelt", false),
    ("Neu", false),
    ("Wiederholung", false),
    ("HD", true),
    ("S%lld · F%lld", false),
    (
        "Auf diesem Server kannst du den anderen Stream nicht beenden.",
        false,
    ),
    ("Der andere Stream ließ sich nicht beenden.", false),
];

/// Counted keys, resolved with `Translator::plural` (the number is argument 1).
const PLURAL_KEYS: &[&str] = &[
    "%lld Sekunden hinter Live",
    "%lld Prozent",
    "Verbinde neu (%lld/3)",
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
fn every_live_tv_key_resolves_in_german_english_and_russian() {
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
            if text.is_empty() || (text == key && !(lang == "en" && same_in_english)) {
                problems.push(format!("{key:?}: {lang} is empty or untranslated"));
            }
            if placeholders(&text) != placeholders(key) {
                problems.push(format!("{key:?}: {lang} placeholders differ: {text:?}"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "Live TV texts:\n{}",
        problems.join("\n")
    );
}

#[test]
fn live_tv_keys_are_unique() {
    let mut keys: Vec<&str> = KEYS.iter().map(|k| k.0).collect();
    keys.sort_unstable();
    let before = keys.len();
    keys.dedup();
    assert_eq!(before, keys.len());
}

#[test]
fn live_tv_counted_keys_have_plural_forms_in_every_language() {
    let mut problems = Vec::new();
    for lang in ["de", "en", "ru"] {
        let tr = Translator::new(Locale::parse(lang));
        for key in PLURAL_KEYS {
            for n in [1, 2, 5, 21] {
                let text = tr.plural(key, n, &[]);
                if !text.contains(&n.to_string()) || text.contains("%lld") {
                    problems.push(format!("{key:?} {lang} n={n}: {text:?}"));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "plural texts:\n{}",
        problems.join("\n")
    );
    // Russian counts: 1 -> one, 2 -> few, 5 -> many.
    let ru = Translator::new(Locale::parse("ru"));
    assert_eq!(ru.plural("%lld Prozent", 1, &[]), "1 процент");
    assert_eq!(ru.plural("%lld Prozent", 2, &[]), "2 процента");
    assert_eq!(ru.plural("%lld Prozent", 5, &[]), "5 процентов");
}
