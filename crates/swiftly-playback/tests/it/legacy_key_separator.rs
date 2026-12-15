//! A remembered track under the bare key (before the account went in front) is still found when the account or
//! the new key contains the separator `|`.

use std::collections::HashMap;
use swiftly_playback::track_rule::{Choice, read_choice, title_key, write_choice};

fn with(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn an_account_name_with_the_separator_still_finds_the_bare_key() {
    let all = with(&[("s1", "Deutsch")]);
    let key = title_key(Some("s1"), "ep1", Some("me|a|b"));
    assert_eq!(key, "me|a|b|s1");
    assert_eq!(
        read_choice(&all, &key),
        Some(Choice::Name("Deutsch".into()))
    );
}

#[test]
fn the_new_key_wins_over_the_bare_one() {
    let all = with(&[("s1", "Deutsch"), ("acc|u|s1", "English")]);
    assert_eq!(
        read_choice(&all, "acc|u|s1"),
        Some(Choice::Name("English".into()))
    );
}

#[test]
fn plex_titles_never_fall_back_to_a_bare_key() {
    let all = with(&[("abc", "Deutsch")]);
    assert_eq!(read_choice(&all, "plex-acc|abc"), None);
    assert_eq!(read_choice(&all, "plex-abc"), None);
}

#[test]
fn an_empty_bare_part_finds_nothing() {
    let all = with(&[("", "Deutsch")]);
    assert_eq!(read_choice(&all, "acc|"), None);
}

#[test]
fn a_key_without_separator_has_no_fallback() {
    let all = with(&[("other", "Deutsch")]);
    assert_eq!(read_choice(&all, "s1"), None);
}

#[test]
fn off_under_the_bare_key_reads_as_off() {
    let all = with(&[("s1", "")]);
    assert_eq!(read_choice(&all, "acc|u|s1"), Some(Choice::Off));
}

#[test]
fn writing_uses_the_new_key_and_leaves_the_bare_one() {
    let mut all = with(&[("s1", "Deutsch")]);
    write_choice(&mut all, "acc|u|s1", &Choice::Name("English".into()));
    assert_eq!(all["s1"], "Deutsch");
    assert_eq!(all["acc|u|s1"], "English");
}
