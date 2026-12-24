//! The translation gate (`l10n check`) as tests: the same checks the command runs, so `cargo test` catches a gap too.
//! One test per category, so a failure names the kind of problem and every offending key and language.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use swiftly_l10n::catalog::{Catalog, Text};
use swiftly_l10n::files::{self, Translations};
use swiftly_l10n::lint::{self, Allow, Category, Finding, scan};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn translations() -> Option<Translations> {
    match files::load(&root()) {
        Ok(t) => Some(t),
        Err(e) => {
            swiftly_test_support::skip!(None; format!("translations/ is not readable here: {e}"))
        }
    }
}

fn allow() -> Allow {
    let text = std::fs::read_to_string(root().join("crates/swiftly-l10n/lint-allow.txt"))
        .unwrap_or_default();
    Allow::parse(&text).expect("lint-allow.txt parses (every line has a reason)")
}

fn of(findings: &[Finding], category: Category) -> Vec<String> {
    findings
        .iter()
        .filter(|f| f.category == category)
        .map(|f| format!("[{}] {} {:?}: {}", f.platform, f.file, f.key, f.reason))
        .collect()
}

fn per_language(items: &[String]) -> String {
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for i in items {
        let lang = i.trim_start_matches('[').split(']').next().unwrap_or("?");
        *counts.entry(lang).or_default() += 1;
    }
    format!("{counts:?}")
}

fn assert_none(category: Category) {
    let Some(tr) = translations() else { return };
    let found = of(&lint::check_translations(&tr, &allow()), category);
    assert!(
        found.is_empty(),
        "{} {}: {} per language {}\n{}",
        category.name(),
        found.len(),
        category.name(),
        per_language(&found),
        found.join("\n")
    );
}

#[test]
fn every_language_has_every_english_key_with_a_non_empty_value() {
    assert_none(Category::Missing);
}

#[test]
fn no_language_has_a_key_english_lacks() {
    assert_none(Category::Extra);
}

#[test]
fn placeholders_of_every_translation_match_english() {
    assert_none(Category::Placeholders);
}

#[test]
fn plural_shape_and_categories_of_every_translation_are_complete() {
    assert_none(Category::Plural);
}

#[test]
fn no_foreign_text_is_german_unless_allow_listed() {
    assert_none(Category::GermanInForeign);
}

#[test]
fn every_text_the_code_looks_up_is_an_english_key_or_allow_listed() {
    let Some(tr) = translations() else { return };
    let allow = allow();
    let known = scan::Known::from_translations(&tr);
    let found: Vec<String> = scan::scan_repo(&root(), &known)
        .into_iter()
        .filter(|f| f.category == Category::CodeKey && !allow.allows(&f.key))
        .map(|f| format!("[{}] {} {:?}: {}", f.platform, f.file, f.key, f.reason))
        .collect();
    assert!(
        found.is_empty(),
        "code-key {} per platform {}\n{}",
        found.len(),
        per_language(&found),
        found.join("\n")
    );
}

#[test]
fn no_error_of_the_core_carries_a_sentence_past_the_catalogue() {
    let Some(tr) = translations() else { return };
    let allow = allow();
    let known = scan::Known::from_translations(&tr);
    let found: Vec<Finding> = scan::scan_repo(&root(), &known)
        .into_iter()
        .filter(|f| !allow.allows(&f.key))
        .collect();
    let found = of(&found, Category::ErrorText);
    assert!(found.is_empty(), "{}\n{}", found.len(), found.join("\n"));
}

#[test]
fn no_shipped_catalogue_text_is_empty() {
    let mut empty = Vec::new();
    for e in Catalog::builtin().entries() {
        for (lang, t) in e.langs {
            let blank = match t {
                Text::Simple(s) => s.trim().is_empty(),
                Text::Plural(_) => t.other().trim().is_empty(),
            };
            if blank && !e.key.trim().is_empty() {
                empty.push(format!("[{lang}] {:?}", e.key));
            }
        }
    }
    assert!(
        empty.is_empty(),
        "{} empty texts per language {}\n{}",
        empty.len(),
        per_language(&empty),
        empty.join("\n")
    );
}
