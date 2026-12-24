//! Android text tables generated from `translations/`.
//!
//! One JSON file per language (`<lang>.json`, the App group) plus one per language for the direct flavor
//! (`<lang>.direct.json`, the Direct group, never shipped in the Play build) and one for connecting devices
//! (`<lang>.share.json`, both Share groups, only in builds with that switch). Keys and values are rewritten for
//! `String.format` (`%@` -> `%s`, `%lld` -> `%d`, `%1$@` -> `%1$s`). A plural entry stores its `other` form
//! under the key and every other form that differs under `key#eins` (one), `key#two`, `key#few`, `key#many`.
//! The file layout is the one `json.dumps(indent=1, sort_keys=True, ensure_ascii=False)` wrote before.

use crate::files::{Group, Table, Translations};
use crate::plural::PluralCategory;
use crate::source::RawText;
use std::collections::BTreeMap;

/// Texts of the Direct group that speak of buying or of the way to a key on the website. Android sells nothing outside
/// Google Play and shows none of them, so the APK does not carry them. They go from `translations/` (and this list with
/// them) once no other app looks them up.
const NOT_ON_ANDROID: [&str; 7] = [
    "Auf der Website unterstützen",
    "Den Schlüssel bekommst du, nachdem du uns auf der Website unterstützt hast: auf der Danke-Seite und per E-Mail.",
    "Dieser Schlüssel ist abgelaufen. Mit dem Monatsabo auf der Website bekommst du einen neuen.",
    "Einfügen: In Swiftly für Windows, Linux oder Android unter Swiftly unterstützen › Ich habe einen Unterstützer-Schlüssel.",
    "Ich habe einen Unterstützer-Schlüssel",
    "Mit deinem Unterstützer-Schlüssel bekommst du ein Herz in „Über“ und zusätzliche App-Icons.",
    "Öffnet swiftlyplayer.com/supporter im Browser.",
];

/// Generated file contents: language -> JSON text.
pub type Files = BTreeMap<String, String>;

/// Everything the generator writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// `<lang>.json` for the shared assets.
    pub main: Files,
    /// `<lang>.direct.json` for the direct flavor's assets.
    pub direct: Files,
    /// `<lang>.share.json` for builds with the switch for connecting devices.
    pub share: Files,
}

/// Plural forms stored besides `other`, with the key suffix Kotlin looks up.
const SUFFIXES: [(PluralCategory, &str); 5] = [
    (PluralCategory::Zero, "zero"),
    (PluralCategory::One, "eins"),
    (PluralCategory::Two, "two"),
    (PluralCategory::Few, "few"),
    (PluralCategory::Many, "many"),
];

/// Rewrites Apple placeholders for Java's `String.format`, in three passes like the old script.
pub fn kotlin_format(text: &str) -> String {
    let at = rewrite(text, |rest| rest.starts_with('@').then_some((1, 's')));
    let int = rewrite(&at, |rest| {
        let l = rest.bytes().take(2).take_while(|b| *b == b'l').count();
        matches!(rest.as_bytes().get(l), Some(b'd' | b'u')).then_some((l + 1, 'd'))
    });
    rewrite(&int, |rest| {
        let l = usize::from(rest.starts_with('l'));
        (rest.as_bytes().get(l) == Some(&b'f')).then_some((l + 1, 'f'))
    })
}

/// Replaces every `%[N$]<spec>` where `spec` matches: it returns the spec's length and the new conversion char.
fn rewrite(text: &str, spec: impl Fn(&str) -> Option<(usize, char)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if let Some(after) = rest.strip_prefix('%') {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            let with_arg = (digits > 0 && after.as_bytes().get(digits) == Some(&b'$'))
                .then(|| (&after[..=digits], &after[digits + 1..]));
            let hit = with_arg
                .and_then(|(arg, tail)| spec(tail).map(|(n, c)| (arg, 1 + arg.len() + n, c)))
                .or_else(|| spec(after).map(|(n, c)| ("", 1 + n, c)));
            if let Some((arg, len, conv)) = hit {
                out.push('%');
                out.push_str(arg);
                out.push(conv);
                i += len;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap_or('%');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Adds the entries of one table to a language table.
fn add(into: &mut BTreeMap<String, String>, table: &Table) {
    for (key, text) in table {
        if key.trim().is_empty() {
            continue;
        }
        let k = kotlin_format(key);
        let other = text.other();
        into.insert(k.clone(), kotlin_format(other));
        if let RawText::Plural(forms) = text {
            for (category, suffix) in SUFFIXES {
                if let Some(form) = forms.get(&category).filter(|f| f.as_str() != other) {
                    into.insert(format!("{k}#{suffix}"), kotlin_format(form));
                }
            }
        }
    }
}

/// Renders a table like Python's `json.dumps(indent=1, sort_keys=True, ensure_ascii=False)` (no trailing newline).
pub fn render(table: &BTreeMap<String, String>) -> String {
    if table.is_empty() {
        return "{}".to_owned();
    }
    let body: Vec<String> = table
        .iter()
        .map(|(k, v)| format!(" {}: {}", quote(k), quote(v)))
        .collect();
    format!("{{\n{}\n}}", body.join(",\n"))
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Builds the shared and direct tables of every language.
pub fn generate(translations: &Translations) -> Output {
    let mut output = Output::default();
    for (lang, groups) in &translations.langs {
        for (of, files) in [
            (&[Group::App][..], &mut output.main),
            (&[Group::Direct], &mut output.direct),
            (&[Group::Share, Group::ShareReceive], &mut output.share),
        ] {
            let mut table = BTreeMap::new();
            for source in of.iter().filter_map(|group| groups.get(group)) {
                add(&mut table, source);
            }
            table.retain(|key, _| !NOT_ON_ANDROID.contains(&key.as_str()));
            files.insert(lang.clone(), render(&table));
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_follow_the_old_script() {
        assert_eq!(
            kotlin_format("%@ und %1$@ %lld %ld %d %u %2$lld %f %lf %%d"),
            "%s und %1$s %d %d %d %d %2$d %f %f %%d"
        );
        assert_eq!(kotlin_format("100% sicher, 5$ @ ä"), "100% sicher, 5$ @ ä");
    }

    #[test]
    fn render_matches_python_json() {
        let mut t = BTreeMap::new();
        t.insert("a\"b".to_owned(), "x\n\u{1}ü".to_owned());
        assert_eq!(render(&t), "{\n \"a\\\"b\": \"x\\n\\u0001ü\"\n}");
        assert_eq!(render(&BTreeMap::new()), "{}");
    }

    #[test]
    fn texts_of_connecting_devices_are_in_a_file_of_their_own() {
        let one = |key: &str| Table::from([(key.to_owned(), RawText::Simple(key.to_owned()))]);
        let mut t = Translations::default();
        t.langs.insert(
            "de".to_owned(),
            BTreeMap::from([
                (Group::App, one("App")),
                (Group::Share, one("Geben")),
                (Group::ShareReceive, one("Nehmen")),
            ]),
        );
        let out = generate(&t);
        assert_eq!(out.main["de"], "{\n \"App\": \"App\"\n}");
        assert_eq!(out.direct["de"], "{}");
        assert_eq!(
            out.share["de"],
            "{\n \"Geben\": \"Geben\",\n \"Nehmen\": \"Nehmen\"\n}"
        );
    }

    #[test]
    fn plural_forms_are_stored_when_they_differ() {
        let forms = BTreeMap::from([
            (PluralCategory::One, "1 Treffer".to_owned()),
            (PluralCategory::Other, "%lld Treffer".to_owned()),
        ]);
        let mut table = Table::new();
        table.insert("%lld Treffer".to_owned(), RawText::Plural(forms));
        let mut out = BTreeMap::new();
        add(&mut out, &table);
        assert_eq!(out["%d Treffer"], "%d Treffer");
        assert_eq!(out["%d Treffer#eins"], "1 Treffer");
    }

    #[test]
    fn zero_form_is_stored_for_languages_that_have_one() {
        let forms = BTreeMap::from([
            (PluralCategory::Zero, "nothing".to_owned()),
            (PluralCategory::Other, "%lld items".to_owned()),
        ]);
        let mut table = Table::new();
        table.insert("%lld Dinge".to_owned(), RawText::Plural(forms));
        let mut out = BTreeMap::new();
        add(&mut out, &table);
        assert_eq!(out["%d Dinge#zero"], "nothing");
    }
}
