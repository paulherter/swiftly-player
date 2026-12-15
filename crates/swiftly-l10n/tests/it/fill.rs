//! `l10n fill` with a fake translator: missing, stale, invalid and new-language cases.
#![allow(clippy::unwrap_used)] // test helpers (clippy only exempts the #[test] functions themselves)

use std::path::{Path, PathBuf};
use swiftly_l10n::files::{self, Group, Table};
use swiftly_l10n::fill::{self, Options};
use swiftly_l10n::source::RawText;

fn simple(s: &str) -> RawText {
    RawText::Simple(s.to_owned())
}

fn table(entries: &[(&str, &str)]) -> Table {
    entries
        .iter()
        .map(|(k, v)| ((*k).to_owned(), simple(v)))
        .collect()
}

/// A repository with en (3 keys incl. a placeholder and a plural) and a complete, fresh `ru`.
fn fixture(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("l10n-fill-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut en = table(&[("play", "Play"), ("of", "%1$@ of %2$@")]);
    en.insert(
        "items".to_owned(),
        RawText::Plural(
            [
                (
                    swiftly_l10n::plural::PluralCategory::One,
                    "%lld item".to_owned(),
                ),
                (
                    swiftly_l10n::plural::PluralCategory::Other,
                    "%lld items".to_owned(),
                ),
            ]
            .into(),
        ),
    );
    files::save(&root, "en", Group::App, &en).unwrap();
    let mut ru = table(&[("play", "Играть"), ("of", "%1$@ из %2$@")]);
    ru.insert("items".to_owned(), plural_ru());
    files::save(&root, "ru", Group::App, &ru).unwrap();
    let t = files::load(&root).unwrap();
    files::save_state(
        &root,
        &[("ru".to_owned(), files::fresh_state(&t, "ru"))].into(),
    )
    .unwrap();
    root
}

fn plural_ru() -> RawText {
    use swiftly_l10n::plural::PluralCategory::{Few, Many, One, Other};
    RawText::Plural(
        [
            (One, "%lld элемент".to_owned()),
            (Few, "%lld элемента".to_owned()),
            (Many, "%lld элементов".to_owned()),
            (Other, "%lld элемента".to_owned()),
        ]
        .into(),
    )
}

/// The keys the prompt asks for.
fn asked(prompt: &str) -> Vec<String> {
    let line = prompt
        .lines()
        .find_map(|l| l.strip_prefix("ENTRIES:"))
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_str(line).unwrap();
    list.iter()
        .map(|e| e["key"].as_str().unwrap().to_owned())
        .collect()
}

fn run(root: &Path, langs: &[&str], answer: &dyn Fn(&str) -> String) -> Vec<fill::LangReport> {
    let opts = Options {
        langs: langs.iter().map(|s| (*s).to_owned()).collect(),
        ..Options::default()
    };
    fill::run(root, &opts, &|p| Ok(answer(p))).unwrap()
}

fn cleanup(root: &Path) {
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_key_is_filled_and_marked_fresh() {
    let root = fixture("missing");
    let mut ru = files::load(&root).unwrap().langs["ru"][&Group::App].clone();
    ru.remove("play");
    files::save(&root, "ru", Group::App, &ru).unwrap();
    let t = files::load(&root).unwrap();
    let state = files::load_state(&root).unwrap();
    assert_eq!(fill::plan(&t, &state, "ru").len(), 1);

    let reports = run(&root, &["ru"], &|p| {
        assert_eq!(asked(p), ["play"]);
        r#"{"play": "Воспроизвести"}"#.to_owned()
    });
    assert_eq!(reports[0].written, 1);
    let t = files::load(&root).unwrap();
    assert_eq!(t.get("ru", "play"), Some(&simple("Воспроизвести")));
    assert!(fill::plan(&t, &files::load_state(&root).unwrap(), "ru").is_empty());
    cleanup(&root);
}

#[test]
fn stale_key_is_refilled() {
    let root = fixture("stale");
    let mut en = files::load(&root).unwrap().langs["en"][&Group::App].clone();
    en.insert("play".to_owned(), simple("Play now"));
    files::save(&root, "en", Group::App, &en).unwrap();
    let t = files::load(&root).unwrap();
    let jobs = fill::plan(&t, &files::load_state(&root).unwrap(), "ru");
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].reason, fill::Reason::Stale);

    run(&root, &[], &|_| {
        r#"```json
{"play": "Играть сейчас"}
```"#
            .to_owned()
    });
    let t = files::load(&root).unwrap();
    assert_eq!(t.get("ru", "play"), Some(&simple("Играть сейчас")));
    assert!(fill::plan(&t, &files::load_state(&root).unwrap(), "ru").is_empty());
    cleanup(&root);
}

#[test]
fn invalid_answers_are_rejected_after_one_retry_and_never_written() {
    let root = fixture("invalid");
    let mut ru = files::load(&root).unwrap().langs["ru"][&Group::App].clone();
    for k in ["play", "of", "items"] {
        ru.remove(k);
    }
    files::save(&root, "ru", Group::App, &ru).unwrap();
    let calls = std::cell::Cell::new(0);
    let reports = run(&root, &["ru"], &|p| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            // play: German; of: placeholder lost; items: plural missing forms.
            assert_eq!(asked(p).len(), 3);
            r#"{"play": "Abspielen für später", "of": "из", "items": {"one": "%lld шт", "other": "%lld шт"}}"#.to_owned()
        } else {
            // The retry asks only for the rejected ones and carries the reason; fix one, keep one empty.
            assert_eq!(asked(p).len(), 3);
            assert!(p.contains("previous_answer_was_rejected"));
            r#"{"play": "Играть", "of": "", "items": {"one": "%lld шт", "other": "%lld шт"}}"#
                .to_owned()
        }
    });
    assert_eq!(calls.get(), 2);
    assert_eq!(reports[0].written, 1);
    assert_eq!(reports[0].rejected.len(), 2);
    let t = files::load(&root).unwrap();
    assert_eq!(t.get("ru", "play"), Some(&simple("Играть")));
    assert!(t.get("ru", "of").is_none() && t.get("ru", "items").is_none());
    cleanup(&root);
}

#[test]
fn new_language_is_created_with_plural_forms() {
    let root = fixture("new");
    let reports = run(&root, &["fr"], &|p| {
        assert_eq!(asked(p).len(), 3);
        r#"{"play": "Lire", "of": "%1$@ sur %2$@", "items": {"one": "%lld élément", "many": "%lld d'éléments", "other": "%lld éléments"}}"#.to_owned()
    });
    assert_eq!(reports[0].written, 3);
    let t = files::load(&root).unwrap();
    assert_eq!(t.get("fr", "of"), Some(&simple("%1$@ sur %2$@")));
    assert!(matches!(t.get("fr", "items"), Some(RawText::Plural(m)) if m.len() == 3));
    assert!(fill::plan(&t, &files::load_state(&root).unwrap(), "fr").is_empty());
    assert!(files::path(&root, "fr", Group::App).exists());
    assert!(!files::path(&root, "fr", Group::Direct).exists());
    cleanup(&root);
}

#[test]
fn the_command_reads_the_prompt_on_stdin() {
    let root = fixture("cmd");
    let mut ru = files::load(&root).unwrap().langs["ru"][&Group::App].clone();
    ru.remove("play");
    files::save(&root, "ru", Group::App, &ru).unwrap();
    // Only answers when the prompt names the target language; wraps like `claude --output-format json`.
    let cmd = r#"grep -q 'Target language: ru' && printf '%s' '{"type":"result","is_error":false,"result":"{\"play\": \"Играть\"}"}'"#;
    let opts = Options {
        cmd: Some(cmd.to_owned()),
        ..Options::default()
    };
    let reports = fill::run_real(&root, &opts).unwrap();
    assert_eq!(reports[0].written, 1);
    cleanup(&root);
}

#[test]
fn mark_fresh_records_without_translating() {
    let root = fixture("mark");
    let mut en = files::load(&root).unwrap().langs["en"][&Group::App].clone();
    en.insert("play".to_owned(), simple("Play now"));
    files::save(&root, "en", Group::App, &en).unwrap();
    assert_eq!(
        fill::mark_fresh(&root, "ru", &["play".to_owned()]).unwrap(),
        1
    );
    let t = files::load(&root).unwrap();
    assert!(files::stale(&t, &files::load_state(&root).unwrap(), "ru").is_empty());
    assert_eq!(t.get("ru", "play"), Some(&simple("Играть")));
    assert!(fill::mark_fresh(&root, "ru", &["nope".to_owned()]).is_err());
    cleanup(&root);
}

#[test]
fn language_must_be_a_plain_code() {
    for ok in ["fr", "ru", "pt-BR", "zh-Hans", "fil"] {
        assert!(fill::check_lang(ok).is_ok(), "{ok}");
    }
    for bad in [
        "", "../x", "a/b", "f", "FR", "fr-", "fr/../x", "fr-..", "abcd", "fr_BR",
    ] {
        assert!(fill::check_lang(bad).is_err(), "{bad}");
    }
    let root = fixture("badlang");
    let opts = Options {
        langs: vec!["../x".to_owned()],
        ..Options::default()
    };
    assert!(fill::run_real(&root, &opts).is_err());
    assert!(fill::mark_fresh(&root, "../x", &[]).is_err());
    cleanup(&root);
}
