//! The translation gate: everything that lets a German text reach a non-German screen is a finding here.
//!
//! The root cause it closes: a key that is missing from the catalogue shows the key itself, and the key is the German
//! wording. So the gate checks (a) every language has every key of `en/`, (b) placeholders agree, (c) plural forms are
//! complete, (d) no non-German value looks German, and (e) every text the code looks up exists in `en/`. Category (e)
//! lives in [`scan`]; texts that bypass translation altogether are reported as `untranslated-literal`.

pub mod scan;

use crate::files::{self, Group, Translations};
use crate::format;
use crate::plural::{self, PluralCategory};
use crate::source::RawText;
use std::collections::BTreeSet;

/// What kind of problem a [`Finding`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// A key of `en/` is missing (or empty) in another language.
    Missing,
    /// A key that `en/` does not have.
    Extra,
    /// Placeholders differ from `en/`.
    Placeholders,
    /// Plural forms incomplete, or plural/plain shape differs from `en/`.
    Plural,
    /// A non-German value that looks German.
    GermanInForeign,
    /// The English text changed after the translation was made (what `fill` would redo).
    Stale,
    /// A generated file (catalogue, Apple files, Android tables) differs from what `l10n generate` writes.
    Generated,
    /// A text used in code that `en/` does not contain.
    CodeKey,
    /// A sentence in an error (or a text constant) of the Rust code that bypasses translation: it reaches every platform.
    ErrorText,
    /// A user-visible literal in code that bypasses translation (heuristic).
    UntranslatedLiteral,
}

impl Category {
    /// Categories that fail the gate without `--strict` (a to d).
    pub const fn is_hard(self) -> bool {
        !matches!(self, Self::CodeKey | Self::UntranslatedLiteral)
    }

    /// Stable name used in output.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Extra => "extra",
            Self::Placeholders => "placeholders",
            Self::Plural => "plural",
            Self::GermanInForeign => "german-in-foreign",
            Self::Stale => "stale",
            Self::Generated => "generated",
            Self::CodeKey => "code-key",
            Self::ErrorText => "error-text",
            Self::UntranslatedLiteral => "untranslated-literal",
        }
    }

    /// All categories in report order.
    pub const ALL: [Self; 10] = [
        Self::Missing,
        Self::Extra,
        Self::Placeholders,
        Self::Plural,
        Self::GermanInForeign,
        Self::Stale,
        Self::Generated,
        Self::CodeKey,
        Self::ErrorText,
        Self::UntranslatedLiteral,
    ];
}

/// One problem: where, which key, why.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// The kind of problem.
    pub category: Category,
    /// A language code for the translation files, `swift`, `kotlin` or `rust` for code.
    pub platform: String,
    /// The file (code: `path:line`).
    pub file: String,
    /// The key or literal.
    pub key: String,
    /// Why it is a finding.
    pub reason: String,
}

/// Translations whose English text changed since they were made, as findings (`fill` would redo them).
pub fn check_stale(t: &Translations, state: &files::State) -> Vec<Finding> {
    let mut out = Vec::new();
    for lang in t
        .languages()
        .into_iter()
        .filter(|l| *l != files::SOURCE_LANG)
    {
        for key in files::stale(t, state, lang) {
            out.push(Finding {
                category: Category::Stale,
                platform: lang.to_owned(),
                file: format!("{}/{lang}", files::DIR),
                key,
                reason: "English text changed after this translation was made (run `l10n fill`)"
                    .to_owned(),
            });
        }
    }
    out
}

/// Exceptions for the German-looking check: key -> reason.
#[derive(Clone, Debug, Default)]
pub struct Allow {
    keys: BTreeSet<String>,
}

impl Allow {
    /// Parses `lint-allow.txt`: one `key<TAB>reason` per line, `#` starts a comment line. The reason is mandatory.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut keys = BTreeSet::new();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, reason) = line
                .split_once('\t')
                .ok_or_else(|| format!("line {}: expected `key<TAB>reason`", n + 1))?;
            if reason.trim().is_empty() || key.is_empty() {
                return Err(format!("line {}: key and reason are both required", n + 1));
            }
            keys.insert(key.to_owned());
        }
        Ok(Self { keys })
    }

    /// Whether the key is an accepted exception.
    pub fn allows(&self, key: &str) -> bool {
        self.keys.contains(key)
    }
}

/// Words that exist in German and not in English or Russian (lower case). Curated: add only unambiguous ones.
const GERMAN_WORDS: &[&str] = &[
    "nicht",
    "und",
    "oder",
    "wird",
    "werden",
    "wurde",
    "kein",
    "keine",
    "keinen",
    "keiner",
    "dein",
    "deine",
    "deinen",
    "deinem",
    "deiner",
    "bitte",
    "noch",
    "jetzt",
    "wieder",
    "aber",
    "wenn",
    "dann",
    "ist",
    "sind",
    "ein",
    "eine",
    "einen",
    "einem",
    "einer",
    "auf",
    "von",
    "zum",
    "zur",
    "bei",
    "nach",
    "gibt",
    "wir",
    "ich",
    "du",
    "dich",
    "dir",
    "mehr",
    "alle",
    "alles",
    "etwas",
    "schon",
    "nur",
    "kann",
    "können",
    "hast",
    "einstellungen",
    "abbrechen",
    "speichern",
    "fehler",
    "konto",
    "passwort",
    "staffel",
    "folge",
    "filme",
    "serien",
    "suche",
    "verbinden",
    "anmelden",
    "abmelden",
    "schließen",
    "hinzufügen",
    "zurück",
    "löschen",
    "fertig",
    "weiter",
    "wiedergabe",
    "herunterladen",
    "öffnen",
    "teilen",
    "gerät",
    "geräte",
    "sprache",
    "untertitel",
];

/// Languages in which ä ö ü ß are ordinary letters.
const UMLAUT_LANGS: &[&str] = &[
    "de", "sv", "fi", "tr", "hu", "et", "az", "is", "da", "nb", "no", "lb", "fo",
];

/// Why `text` looks German, if it does.
pub fn german_reason(text: &str, lang: &str) -> Option<String> {
    let base = lang.split('-').next().unwrap_or(lang);
    if !UMLAUT_LANGS.contains(&base)
        && let Some(c) = text.chars().find(|c| "äöüÄÖÜß".contains(*c))
    {
        return Some(format!("contains {c:?}"));
    }
    let lower = text.to_lowercase();
    for word in lower.split(|c: char| !c.is_alphabetic()) {
        if GERMAN_WORDS.contains(&word) {
            return Some(format!("contains the German word {word:?}"));
        }
    }
    None
}

fn display(group: Group, lang: &str) -> String {
    format!("{}/{lang}/{}", files::DIR, group.file())
}

/// Checks a to d over the loaded translations.
pub fn check_translations(tr: &Translations, allow: &Allow) -> Vec<Finding> {
    let mut out = Vec::new();
    let empty = files::Table::new();
    for lang in tr.languages() {
        if lang == files::SOURCE_LANG {
            for group in Group::ALL {
                check_values(tr, lang, group, &empty, allow, &mut out);
            }
            continue;
        }
        for group in Group::ALL {
            let en = tr.table(files::SOURCE_LANG, group).unwrap_or(&empty);
            let own = tr.table(lang, group).unwrap_or(&empty);
            let file = display(group, lang);
            let mut push = |category, key: &str, reason: String| {
                out.push(Finding {
                    category,
                    platform: lang.to_owned(),
                    file: file.clone(),
                    key: key.to_owned(),
                    reason,
                });
            };
            for (key, en_text) in en {
                match own.get(key) {
                    None => push(
                        Category::Missing,
                        key,
                        format!("not translated into {lang}"),
                    ),
                    Some(t)
                        if t.other().trim().is_empty() && !en_text.other().trim().is_empty() =>
                    {
                        push(Category::Missing, key, "empty value".to_owned());
                    }
                    Some(t) => {
                        if format::signature(t.other()) != format::signature(en_text.other()) {
                            push(
                                Category::Placeholders,
                                key,
                                format!(
                                    "en {:?} vs {lang} {:?}",
                                    format::signature(en_text.other()),
                                    format::signature(t.other())
                                ),
                            );
                        }
                        if matches!(en_text, RawText::Plural(_)) != matches!(t, RawText::Plural(_))
                        {
                            push(
                                Category::Plural,
                                key,
                                format!("en is {}, {lang} is {}", shape(en_text), shape(t)),
                            );
                        }
                    }
                }
            }
            for key in own.keys().filter(|k| !en.contains_key(*k)) {
                push(Category::Extra, key, "key does not exist in en/".to_owned());
            }
            check_values(tr, lang, group, en, allow, &mut out);
        }
    }
    out.sort();
    out
}

const fn shape(t: &RawText) -> &'static str {
    match t {
        RawText::Simple(_) => "plain",
        RawText::Plural(_) => "plural",
    }
}

/// Checks c (plural categories) and d (German-looking values) for one table of one language.
fn check_values(
    tr: &Translations,
    lang: &str,
    group: Group,
    en: &files::Table,
    allow: &Allow,
    out: &mut Vec<Finding>,
) {
    let Some(own) = tr.table(lang, group) else {
        return;
    };
    let file = display(group, lang);
    for (key, text) in own {
        if let RawText::Plural(forms) = text {
            let missing: Vec<&str> = plural::categories(lang)
                .iter()
                .filter(|c| !forms.contains_key(*c))
                .map(|c| category_name(*c))
                .collect();
            if !missing.is_empty() {
                out.push(Finding {
                    category: Category::Plural,
                    platform: lang.to_owned(),
                    file: file.clone(),
                    key: key.clone(),
                    reason: format!("missing plural forms: {}", missing.join(", ")),
                });
            }
        }
        if lang == "de" || allow.allows(key) {
            continue;
        }
        let values: Vec<&str> = match text {
            RawText::Simple(s) => vec![s.as_str()],
            RawText::Plural(m) => m.values().map(String::as_str).collect(),
        };
        let reason = values
            .iter()
            .find_map(|v| german_reason(v, lang))
            .or_else(|| {
                let en_text = en.get(key)?.other();
                (lang != files::SOURCE_LANG && text.other() == key && en_text != key.as_str())
                    .then(|| "equals the German key while the English text differs".to_owned())
            });
        if let Some(reason) = reason {
            out.push(Finding {
                category: Category::GermanInForeign,
                platform: lang.to_owned(),
                file: file.clone(),
                key: key.clone(),
                reason,
            });
        }
    }
}

const fn category_name(c: PluralCategory) -> &'static str {
    match c {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::parse;
    use std::collections::BTreeMap;

    fn tr(langs: &[(&str, &str)]) -> Translations {
        let mut out = Translations::default();
        for (lang, json) in langs {
            let table = parse(json).unwrap_or_default();
            out.langs
                .insert((*lang).to_owned(), BTreeMap::from([(Group::App, table)]));
        }
        out
    }

    fn cats(f: &[Finding]) -> Vec<Category> {
        f.iter().map(|f| f.category).collect()
    }

    #[test]
    fn missing_and_extra_keys() {
        let t = tr(&[
            ("en", r#"{"Hallo": "Hello", "Tschüss": "Bye"}"#),
            ("ru", r#"{"Hallo": "Привет", "Nope": "Нет"}"#),
        ]);
        let f = check_translations(&t, &Allow::default());
        assert!(
            f.iter()
                .any(|f| f.category == Category::Missing && f.key == "Tschüss")
        );
        assert!(
            f.iter()
                .any(|f| f.category == Category::Extra && f.key == "Nope")
        );
    }

    #[test]
    fn placeholders_must_match_en() {
        let t = tr(&[
            ("en", r#"{"%lld Folgen": "%lld episodes"}"#),
            ("ru", r#"{"%lld Folgen": "%@ серий"}"#),
        ]);
        assert_eq!(
            cats(&check_translations(&t, &Allow::default())),
            [Category::Placeholders]
        );
    }

    #[test]
    fn empty_value_is_missing_unless_en_is_blank_too() {
        let t = tr(&[
            ("en", r#"{" ": " ", "Hallo": "Hello"}"#),
            ("ru", r#"{" ": " ", "Hallo": ""}"#),
        ]);
        let f = check_translations(&t, &Allow::default());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].key, "Hallo");
    }

    #[test]
    fn plural_needs_every_category() {
        let t = tr(&[
            (
                "en",
                r#"{"k": {"one": "%lld item", "other": "%lld items"}}"#,
            ),
            ("ru", r#"{"k": {"one": "%lld шт", "other": "%lld шт"}}"#),
        ]);
        let f = check_translations(&t, &Allow::default());
        let reason = f
            .iter()
            .find(|f| f.category == Category::Plural)
            .map(|f| f.reason.clone());
        assert_eq!(reason.as_deref(), Some("missing plural forms: few, many"));
    }

    #[test]
    fn plural_shape_must_match_en() {
        let t = tr(&[
            ("en", r#"{"k": {"one": "a", "other": "b"}}"#),
            ("ru", r#"{"k": "x"}"#),
        ]);
        assert!(cats(&check_translations(&t, &Allow::default())).contains(&Category::Plural));
    }

    #[test]
    fn german_in_english_is_found() {
        let t = tr(&[(
            "en",
            r#"{"Fertig": "Fertig", "Nicht verbunden": "Not connected", "Mit Wi-Fi": "Läuft über Wi-Fi", "Speichern": "Please save and exit"}"#,
        )]);
        let f = check_translations(&t, &Allow::default());
        let keys: Vec<&str> = f.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["Fertig", "Mit Wi-Fi"]);
    }

    #[test]
    fn copy_of_german_key_in_other_language_is_found() {
        let t = tr(&[
            ("en", r#"{"Filme": "Movies", "Swiftly": "Swiftly"}"#),
            ("ru", r#"{"Filme": "Filme", "Swiftly": "Swiftly"}"#),
        ]);
        let f = check_translations(&t, &Allow::default());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].key, "Filme");
        assert_eq!(f[0].category, Category::GermanInForeign);
    }

    #[test]
    fn allow_list_suppresses_and_needs_a_reason() {
        let t = tr(&[("en", r#"{"Zürich": "Zürich"}"#)]);
        let allow = Allow::parse("# comment\nZürich\ta city name\n").unwrap_or_default();
        assert!(check_translations(&t, &allow).is_empty());
        assert!(Allow::parse("Zürich\t \n").is_err());
        assert!(Allow::parse("no tab\n").is_err());
    }

    #[test]
    fn umlauts_are_fine_in_swedish() {
        assert!(german_reason("Hej på dig, älskling", "sv").is_none());
        assert!(german_reason("Löschen", "ru").is_some());
    }
}
