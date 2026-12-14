//! Class guard p5-plur1: a catalog string with a number placeholder must carry plural forms in every language,
//! otherwise it shows "1 Dateien". Strings that are fine without (abbreviations, "Season 3", two numbers) are
//! listed in `plural_baseline.txt` with the reason; the list may only shrink: a new offender fails, and so does
//! a baseline line that no longer offends (remove it in the same change).

use std::collections::BTreeSet;
use swiftly_l10n::catalog::{Catalog, Text};

const LANGS: [&str; 3] = ["de", "en", "ru"];

/// Does `key` hold an integer placeholder (`%lld`, `%d`, `%1$lld`, `%u`)?
fn has_count_placeholder(key: &str) -> bool {
    let b = key.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j < b.len() && b[j] == b'$' && j > i + 1 {
                j += 1;
            }
            while j < b.len() && b[j] == b'l' {
                j += 1;
            }
            if j < b.len() && matches!(b[j], b'd' | b'u') {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Keys with a count placeholder where some language has no plural forms.
fn offenders<'a>(entries: impl Iterator<Item = (&'a str, Vec<bool>)>) -> BTreeSet<String> {
    entries
        .filter(|(k, langs)| has_count_placeholder(k) && langs.iter().any(|plural| !plural))
        .map(|(k, _)| k.to_owned())
        .collect()
}

fn catalog_offenders() -> BTreeSet<String> {
    let cat = Catalog::builtin();
    offenders(cat.entries().iter().map(|e| {
        let langs = LANGS
            .iter()
            .map(|l| e.text(l).is_some_and(Text::is_plural))
            .collect();
        (e.key, langs)
    }))
}

fn baseline() -> BTreeSet<String> {
    include_str!("../plural_baseline.txt")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_lint_sees_a_count_string_without_plural_forms() {
    let probe = vec![
        ("%lld Dateien löschen?", vec![false, false, true]),
        ("%1$lld von %2$lld", vec![true, true, false]),
        ("%lld Filme", vec![true, true, true]),
        ("Hello %@", vec![false, false, false]),
        ("100 %% sicher", vec![false, false, false]),
    ];
    let got = offenders(probe.into_iter());
    assert_eq!(
        got.into_iter().collect::<Vec<_>>(),
        vec![
            "%1$lld von %2$lld".to_owned(),
            "%lld Dateien löschen?".to_owned()
        ]
    );
}

#[test]
fn every_count_string_has_plural_forms_or_is_baselined() {
    let base = baseline();
    let now = catalog_offenders();
    let new: Vec<_> = now.difference(&base).collect();
    assert!(
        new.is_empty(),
        "count strings without plural forms in de/en/ru (add plural variations in Localizable.xcstrings, \
         regenerate with `l10n generate`; do not extend the baseline): {new:#?}"
    );
}

#[test]
fn the_baseline_only_shrinks() {
    let now = catalog_offenders();
    let cat = Catalog::builtin();
    let stale: Vec<_> = baseline()
        .into_iter()
        .filter(|k| cat.get(k).is_some() && !now.contains(k))
        .collect();
    assert!(
        stale.is_empty(),
        "these baseline lines are fine now, remove them from plural_baseline.txt: {stale:#?}"
    );
}
