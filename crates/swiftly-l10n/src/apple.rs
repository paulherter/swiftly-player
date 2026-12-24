//! The Apple text files, generated from `translations/`: `Localizable.xcstrings` (group App), the direct-only
//! catalogue (group Direct), `Share.xcstrings` (group Share, a table that builds without the switch leave out),
//! `InfoPlist.xcstrings` (group System) and the JellyfinKit `.lproj` files (package keys).
//!
//! The render functions are pure (text in, text out). [`plan`] reads the repository and calls them; the
//! `l10n` tool writes ([`write`]) or compares ([`differences`]) the result.
//!
//! Which key lives in which file is not stored in `translations/`; it is read from the files on disk (so Xcode's
//! workflow keeps working): a key stays where it is, a new key goes to the App file, or to the Direct file when it
//! is in `direct.json` only. Package-only keys (`package-keys.txt`, not in the on-disk app catalogue) go to the
//! `.lproj` files only. The Share group is only in its own table, and the ShareReceive group in no Apple file at all: a key of
//! either leaves the app catalogue by itself. The same goes for the `extractionState` and `comment` fields of a key.

use crate::files::{self, Group, Translations};
use crate::plural::PluralCategory;
use crate::source::{
    self, APP_XCSTRINGS, DIRECT_XCSTRINGS, INFO_XCSTRINGS, PACKAGE_RESOURCES, RawText,
    SHARE_XCSTRINGS,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The list of the keys the JellyfinKit package ships, below the repository root.
pub const PACKAGE_KEYS: &str = "crates/swiftly-l10n/package-keys.txt";

/// What the catalogue says about a key besides its texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    /// `extractionState` (`manual`, `stale`, or absent for keys Xcode extracted itself).
    pub extraction_state: Option<String>,
    /// The translator comment.
    pub comment: Option<String>,
}

impl Default for Meta {
    /// A new key: `manual`, no comment.
    fn default() -> Self {
        Self {
            extraction_state: Some("manual".to_owned()),
            comment: None,
        }
    }
}

/// Key to metadata, for the keys a catalogue file holds.
pub type MetaMap = BTreeMap<String, Meta>;

/// A generated file: path below the repository root and its text.
pub type Output = (PathBuf, String);

/// Reads the keys and their metadata out of an `.xcstrings` file.
pub fn read_meta(json: &str) -> Result<MetaMap, String> {
    let root: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("xcstrings: {e}"))?;
    let strings = root
        .get("strings")
        .and_then(|s| s.as_object())
        .ok_or("xcstrings: no `strings`")?;
    let text =
        |v: &serde_json::Value, name: &str| v.get(name).and_then(|s| s.as_str()).map(str::to_owned);
    Ok(strings
        .iter()
        .map(|(key, entry)| {
            let meta = Meta {
                extraction_state: text(entry, "extractionState"),
                comment: text(entry, "comment"),
            };
            (key.clone(), meta)
        })
        .collect())
}

/// A JSON tree, written the way Xcode writes `.xcstrings`.
enum Json {
    Str(String),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn write(&self, out: &mut String, depth: usize) {
        match self {
            Self::Str(s) => out.push_str(&quote(s)),
            Self::Obj(items) => {
                out.push_str("{\n");
                for (i, (key, value)) in items.iter().enumerate() {
                    out.push_str(&"  ".repeat(depth + 1));
                    out.push_str(&quote(key));
                    out.push_str(" : ");
                    value.write(out, depth + 1);
                    if i + 1 != items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&"  ".repeat(depth));
                out.push('}');
            }
        }
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("{s:?}"))
}

fn unit(value: &str) -> Json {
    Json::Obj(vec![(
        "stringUnit".to_owned(),
        Json::Obj(vec![
            ("state".to_owned(), Json::Str("translated".to_owned())),
            ("value".to_owned(), Json::Str(value.to_owned())),
        ]),
    )])
}

fn localization(text: &RawText) -> Json {
    match text {
        RawText::Simple(s) => unit(s),
        RawText::Plural(forms) => {
            let forms = forms
                .iter()
                .map(|(c, s)| (c.as_str().to_owned(), unit(s)))
                .collect();
            Json::Obj(vec![(
                "variations".to_owned(),
                Json::Obj(vec![("plural".to_owned(), Json::Obj(forms))]),
            )])
        }
    }
}

/// Renders one `.xcstrings` file with `keys` (sorted, deduplicated here), texts from `tr`, fields from `meta`
/// (a key without an entry is `manual`). A language without a text for a key is left out of that key.
pub fn render_xcstrings(tr: &Translations, keys: &BTreeSet<String>, meta: &MetaMap) -> String {
    let langs = tr.languages();
    let mut strings = Vec::new();
    for key in keys {
        let m = meta.get(key).cloned().unwrap_or_default();
        let mut fields = Vec::new();
        if let Some(c) = m.comment {
            fields.push(("comment".to_owned(), Json::Str(c)));
        }
        if let Some(e) = m.extraction_state {
            fields.push(("extractionState".to_owned(), Json::Str(e)));
        }
        let locs = langs
            .iter()
            .filter_map(|l| tr.get(l, key).map(|t| ((*l).to_owned(), localization(t))))
            .collect();
        fields.push(("localizations".to_owned(), Json::Obj(locs)));
        strings.push((key.clone(), Json::Obj(fields)));
    }
    let root = Json::Obj(vec![
        ("sourceLanguage".to_owned(), Json::Str("de".to_owned())),
        ("strings".to_owned(), Json::Obj(strings)),
        ("version".to_owned(), Json::Str("1.0".to_owned())),
    ]);
    let mut out = String::new();
    root.write(&mut out, 0);
    out.push('\n');
    out
}

/// A `.strings` string literal body: backslash, quote and line breaks escaped.
pub fn escape_strings(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Renders a `Localizable.strings` file: the plain texts, sorted by key.
pub fn render_strings(entries: &BTreeMap<String, String>) -> String {
    let mut out = String::from(
        "/* Generated by `l10n generate` from translations/. Do not edit: change the text in translations/.\n   The German wording is the key. */\n\n",
    );
    for (key, value) in entries {
        out.push_str(&format!(
            "\"{}\" = \"{}\";\n",
            escape_strings(key),
            escape_strings(value)
        ));
    }
    out
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Renders a `Localizable.stringsdict` file: one `%#@n@` plural entry per key, sorted by key.
pub fn render_stringsdict(entries: &BTreeMap<String, BTreeMap<PluralCategory, String>>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
    );
    for (key, forms) in entries {
        out.push_str(&format!("\t<key>{}</key>\n\t<dict>\n", escape_xml(key)));
        out.push_str("\t\t<key>NSStringLocalizedFormatKey</key>\n\t\t<string>%#@n@</string>\n");
        out.push_str("\t\t<key>n</key>\n\t\t<dict>\n");
        out.push_str("\t\t\t<key>NSStringFormatSpecTypeKey</key>\n\t\t\t<string>NSStringPluralRuleType</string>\n");
        out.push_str("\t\t\t<key>NSStringFormatValueTypeKey</key>\n\t\t\t<string>lld</string>\n");
        for (category, text) in forms {
            out.push_str(&format!(
                "\t\t\t<key>{}</key>\n\t\t\t<string>{}</string>\n",
                category.as_str(),
                escape_xml(text)
            ));
        }
        out.push_str("\t\t</dict>\n\t</dict>\n");
    }
    out.push_str("</dict>\n</plist>\n");
    out
}

/// The keys listed in `package-keys.txt` (format: [`crate::codegen::parse_package_keys`]).
pub fn parse_package_keys(text: &str) -> Result<BTreeSet<String>, String> {
    Ok(crate::codegen::parse_package_keys(text)?
        .into_keys()
        .collect())
}

/// The text a key has in the package `.lproj` files: the package wording where it differs from the app's.
fn package_text<'a>(
    tr: &'a Translations,
    lang: &str,
    key: &str,
) -> Option<std::borrow::Cow<'a, RawText>> {
    if let Some((_, _, wording)) = crate::PACKAGE_WORDING
        .iter()
        .find(|(k, l, _)| *k == key && *l == lang)
    {
        return Some(std::borrow::Cow::Owned(RawText::Simple(
            (*wording).to_owned(),
        )));
    }
    tr.get(lang, key).map(std::borrow::Cow::Borrowed)
}

/// Renders the `.strings` and `.stringsdict` of one language for the package keys.
pub fn render_lproj(tr: &Translations, lang: &str, keys: &BTreeSet<String>) -> (String, String) {
    let mut plain = BTreeMap::new();
    let mut plural = BTreeMap::new();
    for key in keys {
        match package_text(tr, lang, key).as_deref() {
            Some(RawText::Simple(s)) => {
                plain.insert(key.clone(), s.clone());
            }
            Some(RawText::Plural(forms)) => {
                plural.insert(key.clone(), forms.clone());
            }
            None => {}
        }
    }
    (render_strings(&plain), render_stringsdict(&plural))
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Everything `generate` produces for the repository at `root` (reads files, writes none).
pub fn plan(root: &Path) -> Result<Vec<Output>, String> {
    let tr = files::load(root)?;
    let app_disk = read_meta(&read(root, APP_XCSTRINGS)?)?;
    let direct_disk = read_meta(&read(root, DIRECT_XCSTRINGS)?)?;
    let share_disk = read_meta(&read(root, SHARE_XCSTRINGS)?)?;
    let info_disk = read_meta(&read(root, INFO_XCSTRINGS)?)?;
    let package = parse_package_keys(&read(root, PACKAGE_KEYS)?)?;
    let table = |group: Group| -> BTreeSet<String> {
        tr.langs
            .values()
            .filter_map(|g| g.get(&group))
            .flat_map(|t| t.keys().cloned())
            .collect()
    };
    let (app_keys, direct_keys, system_keys) = (
        table(Group::App),
        table(Group::Direct),
        table(Group::System),
    );
    let known = |key: &String| tr.langs.keys().any(|l| tr.get(l, key).is_some());

    let mut app: BTreeSet<String> = app_disk.keys().filter(|k| known(k)).cloned().collect();
    let mut direct: BTreeSet<String> = direct_disk.keys().filter(|k| known(k)).cloned().collect();
    for key in &app_keys {
        let belongs = !package.contains(key) || app_disk.contains_key(key);
        if belongs && !direct_disk.contains_key(key) {
            app.insert(key.clone());
        }
    }
    for key in &direct_keys {
        if !app_disk.contains_key(key) {
            direct.insert(key.clone());
        }
    }
    let share = table(Group::Share);
    let receive = table(Group::ShareReceive);
    for keys in [&mut app, &mut direct] {
        keys.retain(|key| !share.contains(key) && !receive.contains(key));
    }
    let system: BTreeSet<String> = system_keys
        .into_iter()
        .chain(info_disk.keys().filter(|k| known(k)).cloned())
        .collect();

    let mut out = vec![
        (
            PathBuf::from(APP_XCSTRINGS),
            render_xcstrings(&tr, &app, &app_disk),
        ),
        (
            PathBuf::from(DIRECT_XCSTRINGS),
            render_xcstrings(&tr, &direct, &direct_disk),
        ),
        (
            PathBuf::from(SHARE_XCSTRINGS),
            render_xcstrings(&tr, &share, &share_disk),
        ),
        (
            PathBuf::from(INFO_XCSTRINGS),
            render_xcstrings(&tr, &system, &info_disk),
        ),
    ];
    for lang in tr.languages() {
        let (strings, dict) = render_lproj(&tr, lang, &package);
        let dir = format!("{PACKAGE_RESOURCES}/{lang}.lproj");
        out.push((PathBuf::from(format!("{dir}/Localizable.strings")), strings));
        out.push((
            PathBuf::from(format!("{dir}/Localizable.stringsdict")),
            dict,
        ));
    }
    Ok(out)
}

/// Writes the planned files.
pub fn write(root: &Path, outputs: &[Output]) -> Result<(), String> {
    for (rel, text) in outputs {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The planned files that are missing or differ on disk.
pub fn differences(root: &Path, outputs: &[Output]) -> Vec<PathBuf> {
    outputs
        .iter()
        .filter(|(rel, text)| {
            std::fs::read_to_string(root.join(rel)).map_or(true, |disk| disk != *text)
        })
        .map(|(rel, _)| rel.clone())
        .collect()
}

/// Imports the keys of `Localizable.xcstrings` that `translations/` does not know yet (Xcode adds them when
/// someone writes `Text("…")`) into `translations/<lang>/app.json`. The German text defaults to the key itself.
/// Returns what was imported, one line per key, and writes the files unless `dry_run`.
pub fn sync(root: &Path, dry_run: bool) -> Result<Vec<String>, String> {
    let mut tr = files::load(root)?;
    let catalogue = source::parse_xcstrings(&read(root, APP_XCSTRINGS)?)?;
    let mut report = Vec::new();
    let mut touched = BTreeSet::new();
    for (key, mut langs) in catalogue {
        if tr.langs.keys().any(|l| tr.get(l, &key).is_some()) {
            continue;
        }
        langs
            .entry("de".to_owned())
            .or_insert_with(|| RawText::Simple(key.clone()));
        let mut names: Vec<String> = langs.keys().cloned().collect();
        if !langs.contains_key(files::SOURCE_LANG) {
            report.push(format!(
                "warning: {key:?} has no English text; translate it"
            ));
        }
        names.sort();
        report.push(format!("imported {key:?} ({})", names.join(", ")));
        for (lang, text) in langs {
            tr.langs
                .entry(lang.clone())
                .or_default()
                .entry(Group::App)
                .or_default()
                .insert(key.clone(), text);
            touched.insert(lang);
        }
    }
    if !dry_run {
        for lang in touched {
            if let Some(table) = tr.table(&lang, Group::App) {
                files::save(root, &lang, Group::App, table)?;
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr() -> Translations {
        let mut t = Translations::default();
        let mut put = |lang: &str, key: &str, text: RawText| {
            t.langs
                .entry(lang.to_owned())
                .or_default()
                .entry(Group::App)
                .or_default()
                .insert(key.to_owned(), text);
        };
        put("de", "Hallo", RawText::Simple("Hallo".into()));
        put("en", "Hallo", RawText::Simple("Hello".into()));
        let plural = |a: &str, b: &str| {
            RawText::Plural(BTreeMap::from([
                (PluralCategory::One, a.to_owned()),
                (PluralCategory::Other, b.to_owned()),
            ]))
        };
        put("de", "%lld Filme", plural("%lld Film", "%lld Filme"));
        put("en", "%lld Filme", plural("%lld movie", "%lld movies"));
        t
    }

    fn keys(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn xcstrings_uses_xcode_layout_and_plural_variations() {
        let meta = MetaMap::from([(
            "Hallo".to_owned(),
            Meta {
                extraction_state: Some("stale".into()),
                comment: Some("Greeting".into()),
            },
        )]);
        let text = render_xcstrings(&tr(), &keys(&["Hallo", "%lld Filme"]), &meta);
        assert!(text.starts_with(
            "{\n  \"sourceLanguage\" : \"de\",\n  \"strings\" : {\n    \"%lld Filme\" : {\n"
        ));
        assert!(text.contains(
            "      \"comment\" : \"Greeting\",\n      \"extractionState\" : \"stale\",\n"
        ));
        assert!(text.contains(
            "\"variations\" : {\n            \"plural\" : {\n              \"one\" : {\n"
        ));
        // a key without metadata is manual
        assert!(text.contains("\"%lld Filme\" : {\n      \"extractionState\" : \"manual\","));
        assert!(text.ends_with("  },\n  \"version\" : \"1.0\"\n}\n"));
        let parsed = source::parse_xcstrings(&text).expect("parses");
        assert_eq!(parsed["Hallo"]["en"], RawText::Simple("Hello".into()));
        assert!(matches!(parsed["%lld Filme"]["de"], RawText::Plural(_)));
        assert_eq!(
            read_meta(&text).expect("meta")["Hallo"].comment.as_deref(),
            Some("Greeting")
        );
    }

    #[test]
    fn strings_escape_quotes_backslashes_and_newlines() {
        let entries = BTreeMap::from([("a \"b\"".to_owned(), "x\\y\nz".to_owned())]);
        let text = render_strings(&entries);
        assert!(text.contains("\"a \\\"b\\\"\" = \"x\\\\y\\nz\";\n"));
        assert_eq!(source::parse_strings(&text).expect("parses"), entries);
    }

    #[test]
    fn stringsdict_is_xml_escaped_and_round_trips() {
        let forms = BTreeMap::from([
            (PluralCategory::One, "%lld <b> & co".to_owned()),
            (PluralCategory::Other, "%lld \"x\"".to_owned()),
        ]);
        let entries = BTreeMap::from([("A & B".to_owned(), forms.clone())]);
        let text = render_stringsdict(&entries);
        assert!(text.contains("<key>A &amp; B</key>"));
        assert!(text.contains("<string>%lld &lt;b&gt; &amp; co</string>"));
        assert!(text.contains("<key>NSStringFormatValueTypeKey</key>\n\t\t\t<string>lld</string>"));
        let parsed = source::parse_stringsdict(&text).expect("parses");
        assert_eq!(parsed["A & B"], RawText::Plural(forms));
    }

    #[test]
    fn lproj_splits_plain_and_plural_and_keeps_package_wording() {
        let mut t = tr();
        let ru = t
            .langs
            .entry("ru".into())
            .or_default()
            .entry(Group::App)
            .or_default();
        ru.insert("Normal".into(), RawText::Simple("Обычный".into()));
        let (strings, dict) = render_lproj(&t, "ru", &keys(&["Normal"]));
        assert!(strings.contains("\"Normal\" = \"Обычная\";"));
        assert!(!dict.contains("<key>"));
        let (strings, dict) = render_lproj(&t, "en", &keys(&["Hallo", "%lld Filme"]));
        assert!(strings.contains("\"Hallo\" = \"Hello\";") && !strings.contains("Filme"));
        assert!(dict.contains("<key>%lld Filme</key>") && dict.contains("%lld movies"));
    }

    #[test]
    fn package_keys_skip_comments() {
        let list =
            parse_package_keys("# c\n\"a\"\tboth\n\n\"b \\\"q\\\"\"\tpackage\n").expect("parses");
        assert_eq!(list, keys(&["a", "b \"q\""]));
    }
}
