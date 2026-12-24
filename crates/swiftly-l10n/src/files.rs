//! The public translation files in `translations/` at the repository root: the single source of every text.
//!
//! ```text
//! translations/
//!   en/app.json      the source: every key with its English text
//!   en/direct.json   texts of the direct distribution only (never in the store builds)
//!   en/share.json    texts of connecting devices, only in builds with that switch
//!   en/share-receive.json   the same on the device that is connected (never in an Apple app)
//!   en/system.json   Info.plist texts (permission prompts, app name)
//!   de/…  ru/…       the same files, translated
//!   notes.json       optional context for translators: key -> note
//! ```
//!
//! Each file is a flat JSON object, keys sorted, two-space indent, one entry per line, so a pull request shows
//! exactly the lines it changes. A value is a string, or an object of CLDR plural forms
//! (`{"one": "…", "other": "…"}`). The key is a stable ID (today the German wording the code looks up); the
//! English text in `en/` is what translators translate from.

use crate::plural::PluralCategory;
use crate::source::RawText;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Directory of the translation files below the repository root.
pub const DIR: &str = "translations";
/// The source language: complete by definition, the fallback for every other language.
pub const SOURCE_LANG: &str = "en";
/// Translator notes below [`DIR`].
pub const NOTES: &str = "notes.json";

/// One file per group; a group decides which builds contain its texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Every app (Apple, Android, desktop) and the Rust core.
    App,
    /// The direct distribution only (supporter key, website link); kept out of store builds.
    Direct,
    /// Connecting devices (the switch "share"): in no build without it.
    Share,
    /// The side of a device that is connected. Apple devices only give, so no Apple file has these texts.
    ShareReceive,
    /// The Apple `Info.plist` texts.
    System,
}

impl Group {
    /// All groups in file order.
    pub const ALL: [Self; 5] = [
        Self::App,
        Self::Direct,
        Self::Share,
        Self::ShareReceive,
        Self::System,
    ];

    /// The file name inside a language folder.
    pub const fn file(self) -> &'static str {
        match self {
            Self::App => "app.json",
            Self::Direct => "direct.json",
            Self::Share => "share.json",
            Self::ShareReceive => "share-receive.json",
            Self::System => "system.json",
        }
    }

    /// The feature of this crate a build needs to contain the group's texts; `None`: every build has them.
    pub const fn feature(self) -> Option<&'static str> {
        match self {
            Self::App | Self::System => None,
            Self::Direct => Some("supporter-key"),
            Self::Share => Some("share"),
            Self::ShareReceive => Some("share-receive"),
        }
    }
}

/// Key to text for one group of one language.
pub type Table = BTreeMap<String, RawText>;

/// Every language and group read from [`DIR`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translations {
    /// Language code (folder name) -> group -> table.
    pub langs: BTreeMap<String, BTreeMap<Group, Table>>,
    /// Translator notes: key -> note.
    pub notes: BTreeMap<String, String>,
}

impl Translations {
    /// The table of a language and group (empty when the file does not exist).
    pub fn table(&self, lang: &str, group: Group) -> Option<&Table> {
        self.langs.get(lang).and_then(|g| g.get(&group))
    }

    /// The text of a key in a language, searching every group.
    pub fn get(&self, lang: &str, key: &str) -> Option<&RawText> {
        let groups = self.langs.get(lang)?;
        Group::ALL
            .iter()
            .find_map(|g| groups.get(g).and_then(|t| t.get(key)))
    }

    /// The language codes, sorted.
    pub fn languages(&self) -> Vec<&str> {
        self.langs.keys().map(String::as_str).collect()
    }
}

/// Path of one file below the repository root.
pub fn path(root: &Path, lang: &str, group: Group) -> PathBuf {
    root.join(DIR).join(lang).join(group.file())
}

/// Reads every language folder below `root/translations`. A missing group file is an empty table.
pub fn load(root: &Path) -> Result<Translations, String> {
    let dir = root.join(DIR);
    let mut out = Translations::default();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if !entry.path().is_dir() {
            continue;
        }
        let lang = entry.file_name().to_string_lossy().into_owned();
        if lang.starts_with('.') {
            continue;
        }
        let mut groups = BTreeMap::new();
        for group in Group::ALL {
            let file = path(root, &lang, group);
            if !file.exists() {
                continue;
            }
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let table = parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            groups.insert(group, table);
        }
        out.langs.insert(lang, groups);
    }
    let notes = dir.join(NOTES);
    if notes.exists() {
        let text =
            std::fs::read_to_string(&notes).map_err(|e| format!("{}: {e}", notes.display()))?;
        out.notes = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", notes.display()))?;
    }
    Ok(out)
}

/// Parses one file.
pub fn parse(text: &str) -> Result<Table, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let object = value.as_object().ok_or("the file is not a JSON object")?;
    let mut table = Table::new();
    for (key, value) in object {
        let text = match value {
            serde_json::Value::String(s) => RawText::Simple(s.clone()),
            serde_json::Value::Object(forms) => {
                let mut map = BTreeMap::new();
                for (name, form) in forms {
                    let category = PluralCategory::parse(name)
                        .ok_or_else(|| format!("{key:?}: unknown plural form {name:?}"))?;
                    let form = form
                        .as_str()
                        .ok_or_else(|| format!("{key:?}: plural form {name:?} is not a string"))?;
                    map.insert(category, form.to_owned());
                }
                if !map.contains_key(&PluralCategory::Other) {
                    return Err(format!("{key:?}: plural without an \"other\" form"));
                }
                RawText::Plural(map)
            }
            _ => {
                return Err(format!(
                    "{key:?}: value is neither a string nor plural forms"
                ));
            }
        };
        table.insert(key.clone(), text);
    }
    Ok(table)
}

/// Writes one table in the canonical layout (sorted keys, plural forms in CLDR order, trailing newline).
pub fn render(table: &Table) -> String {
    let mut out = String::from("{\n");
    let last = table.len().saturating_sub(1);
    for (i, (key, text)) in table.iter().enumerate() {
        out.push_str("  ");
        out.push_str(&json_string(key));
        out.push_str(": ");
        match text {
            RawText::Simple(s) => out.push_str(&json_string(s)),
            RawText::Plural(forms) => {
                out.push('{');
                let parts: Vec<String> = forms
                    .iter()
                    .map(|(c, s)| format!("{}: {}", json_string(c.as_str()), json_string(s)))
                    .collect();
                out.push_str(&parts.join(", "));
                out.push('}');
            }
        }
        if i != last {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

/// Writes one table to its file, creating the language folder.
pub fn save(root: &Path, lang: &str, group: Group, table: &Table) -> Result<(), String> {
    let file = path(root, lang, group);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&file, render(table)).map_err(|e| format!("{}: {e}", file.display()))
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("{s:?}"))
}

/// Folder below [`DIR`] that holds the stale-detection state (one file per language).
pub const STATE_DIR: &str = ".state";

/// Language -> key -> fingerprint of the English text the translation was made from.
pub type State = BTreeMap<String, BTreeMap<String, String>>;

/// A stable short fingerprint of an English text: FNV-1a 64 over its canonical form, as 16 hex digits.
/// A plural hashes its forms in CLDR order with their category names, so a changed form changes it.
pub fn fingerprint(text: &RawText) -> String {
    let mut canonical = String::new();
    match text {
        RawText::Simple(s) => canonical.push_str(s),
        RawText::Plural(forms) => {
            for (category, form) in forms {
                canonical.push_str(category.as_str());
                canonical.push('\u{1}');
                canonical.push_str(form);
                canonical.push('\u{2}');
            }
        }
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in canonical.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Path of one language's state file below the repository root.
pub fn state_path(root: &Path, lang: &str) -> PathBuf {
    root.join(DIR).join(STATE_DIR).join(format!("{lang}.json"))
}

/// Reads the state of every language below `root/translations/.state` (none yet is an empty state).
pub fn load_state(root: &Path) -> Result<State, String> {
    let dir = root.join(DIR).join(STATE_DIR);
    let mut state = State::new();
    if !dir.is_dir() {
        return Ok(state);
    }
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let Some(lang) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let map: BTreeMap<String, String> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        state.insert(lang.to_owned(), map);
    }
    Ok(state)
}

/// Writes the state of every language in the canonical layout of [`render`].
pub fn save_state(root: &Path, state: &State) -> Result<(), String> {
    for (lang, map) in state {
        let file = state_path(root, lang);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&file, render_state(map)).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

/// One state file in the layout of [`render`]: sorted keys, one entry per line.
pub fn render_state(map: &BTreeMap<String, String>) -> String {
    let table: Table = map
        .iter()
        .map(|(k, v)| (k.clone(), RawText::Simple(v.clone())))
        .collect();
    render(&table)
}

/// The state that counts every current translation of `lang` as fresh: the fingerprint of today's English text for
/// each key the language has.
pub fn fresh_state(t: &Translations, lang: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for group in Group::ALL {
        for key in t
            .table(lang, group)
            .into_iter()
            .flat_map(|table| table.keys())
        {
            if let Some(en) = t.get(SOURCE_LANG, key) {
                out.insert(key.clone(), fingerprint(en));
            }
        }
    }
    out
}

/// Keys of `lang` whose English text changed since the translation was made, sorted. A translated key without a
/// stored fingerprint cannot be proven fresh and counts as stale. The source language is never stale.
pub fn stale(t: &Translations, state: &State, lang: &str) -> Vec<String> {
    if lang == SOURCE_LANG {
        return Vec::new();
    }
    let stored = state.get(lang);
    let mut out = Vec::new();
    for group in Group::ALL {
        for key in t
            .table(lang, group)
            .into_iter()
            .flat_map(|table| table.keys())
        {
            let Some(en) = t.get(SOURCE_LANG, key) else {
                continue;
            };
            if stored.and_then(|m| m.get(key)) != Some(&fingerprint(en)) {
                out.push(key.clone());
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple(s: &str) -> RawText {
        RawText::Simple(s.to_owned())
    }

    fn one(lang: &str, key: &str, text: RawText) -> Translations {
        let mut t = Translations::default();
        for l in [SOURCE_LANG, lang] {
            let mut table = Table::new();
            table.insert(key.to_owned(), text.clone());
            t.langs
                .entry(l.to_owned())
                .or_default()
                .insert(Group::App, table);
        }
        t
    }

    #[test]
    fn fingerprint_is_stable_and_text_sensitive() {
        assert_eq!(fingerprint(&simple("Play")), fingerprint(&simple("Play")));
        assert_ne!(fingerprint(&simple("Play")), fingerprint(&simple("Play ")));
        assert_eq!(fingerprint(&simple("")).len(), 16);
        // FNV-1a 64 of "a" is af63dc4c8601ec8c.
        assert_eq!(fingerprint(&simple("a")), "af63dc4c8601ec8c");
        let plural = |o: &str| {
            RawText::Plural(
                [
                    (PluralCategory::One, "1 x".to_owned()),
                    (PluralCategory::Other, o.to_owned()),
                ]
                .into(),
            )
        };
        assert_ne!(
            fingerprint(&plural("%lld x")),
            fingerprint(&plural("%lld y"))
        );
    }

    #[test]
    fn stale_finds_changed_english_only() {
        let mut t = one("de", "k", simple("Play"));
        let state: State = [("de".to_owned(), fresh_state(&t, "de"))].into();
        assert!(stale(&t, &state, "de").is_empty());
        t.langs
            .get_mut("en")
            .unwrap()
            .get_mut(&Group::App)
            .unwrap()
            .insert("k".into(), simple("Play now"));
        assert_eq!(stale(&t, &state, "de"), vec!["k".to_owned()]);
        // No stored fingerprint: cannot be proven fresh. The source language is never stale.
        assert_eq!(stale(&t, &State::new(), "de"), vec!["k".to_owned()]);
        assert!(stale(&t, &state, "en").is_empty());
    }

    #[test]
    fn state_files_round_trip() {
        let dir = std::env::temp_dir().join(format!("l10n-state-{}", std::process::id()));
        let t = one("de", "k \"q\"", simple("Play"));
        let state: State = [("de".to_owned(), fresh_state(&t, "de"))].into();
        save_state(&dir, &state).unwrap();
        assert_eq!(load_state(&dir).unwrap(), state);
        let text = std::fs::read_to_string(state_path(&dir, "de")).unwrap();
        assert_eq!(render_state(&parse_state(&text)), text);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn parse_state(text: &str) -> BTreeMap<String, String> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn every_translation_file_round_trips() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut seen = 0;
        for entry in std::fs::read_dir(root.join(DIR)).unwrap().flatten() {
            if !entry.path().is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let lang = entry.file_name().to_string_lossy().into_owned();
            for group in Group::ALL {
                let file = path(&root, &lang, group);
                let Ok(text) = std::fs::read_to_string(&file) else {
                    continue;
                };
                assert!(
                    render(&parse(&text).unwrap()) == text,
                    "{} is not canonical",
                    file.display()
                );
                seen += 1;
            }
        }
        assert!(seen >= 3, "no translation files found");
    }

    #[test]
    fn committed_state_is_fresh() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let t = load(&root).unwrap();
        let state = load_state(&root).unwrap();
        for lang in ["de", "ru"] {
            assert!(
                stale(&t, &state, lang).is_empty(),
                "{lang} has stale translations"
            );
        }
    }
}
