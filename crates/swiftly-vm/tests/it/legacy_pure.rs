//! The pure helpers of the old Android facade (`legacy_*`): list JSON, search keys, download rules. These had no
//! coverage; the checks pin shape and the branches that matter (empty, broken input, unknown values).

#![allow(clippy::expect_used, clippy::unwrap_used)]

use serde_json::Value;
use swiftly_l10n::Locale;
use swiftly_vm::*;

fn de() -> Locale {
    Locale::parse("de")
}

fn parse(s: &str) -> Value {
    serde_json::from_str(s).expect("valid JSON")
}

#[test]
fn settings_lists_have_values_and_texts() {
    let b = parse(&bitrate_levels(de()));
    let b = b.as_array().unwrap();
    assert!(b.len() > 2);
    assert_eq!(b[0]["wert"], "0", "0 is Unlimited and comes first");
    assert!(b.iter().all(|r| !r["text"].as_str().unwrap().is_empty()));
    assert!(parse(&span()).as_array().is_some_and(|a| !a.is_empty()));
    let buf = parse(&buffer_levels(de()));
    assert_eq!(buf.as_array().unwrap().len(), 3);
    assert!(buf[0].get("netz").is_none() || buf[0]["netz"].is_number());
    let like_file = parse(&languages("", de()));
    let own = parse(&languages("Deutsch", de()));
    assert_ne!(
        like_file[0]["text"], own[0]["text"],
        "an empty label becomes the 'like the file' text"
    );
    assert_eq!(own[0]["text"], "Deutsch");
}

#[test]
fn library_labels_and_genres() {
    let l = parse(&legacy_labels_json(de()));
    assert_eq!(l["sortierung"].as_array().unwrap().len(), 4);
    assert_eq!(l["filter"].as_array().unwrap().len(), 4);
    assert_eq!(l["sortierung"][0]["wert"], "name");
    let g = parse(&legacy_saved_genres_json(de()));
    assert_eq!(g.as_array().unwrap().len(), 3);
    assert_eq!(g[0]["wert"], "", "All has no kind");
    assert!(!legacy_count_text(de(), "Movie", 3).is_empty());
}

#[test]
fn search_keys_follow_the_language() {
    let letters = |lang: &str| -> String {
        let rows = parse(&swiftly_vm::search_key_rows_in(true, lang));
        rows.as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r.as_array().unwrap())
            .filter(|k| k["kind"] == "letter")
            .map(|k| k["character"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(letters("en"), "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890-");
    assert_eq!(
        letters("de"),
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ\u{c4}\u{d6}\u{dc}\u{df}1234567890-"
    );
    assert_eq!(letters("en"), letters_of(&search_key_rows(true)));
    assert_eq!(letters("ru").chars().count(), 44);
    assert!(letters("ru").starts_with('\u{410}'));
    for lang in ["en", "de", "ru"] {
        let rows = parse(&swiftly_vm::search_key_rows_in(false, lang));
        let spaces = rows
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r.as_array().unwrap())
            .filter(|k| k["kind"] == "space")
            .count();
        assert_eq!(spaces, 1, "{lang}");
    }
}

fn letters_of(json: &str) -> String {
    parse(json)
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r.as_array().unwrap().clone())
        .filter(|k| k["kind"] == "letter")
        .map(|k| k["character"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn search_keys_layout_and_editing() {
    for speech in [false, true] {
        let rows = parse(&search_key_rows(speech));
        let rows = rows.as_array().unwrap();
        let last = rows.last().unwrap().as_array().unwrap();
        assert_eq!(last.len(), if speech { 2 } else { 1 });
        assert_eq!(last[0]["kind"], "delete");
        assert_eq!(
            rows.iter()
                .flat_map(|r| r.as_array().unwrap())
                .filter(|k| k["kind"] == "letter")
                .count(),
            37
        );
    }
    assert_eq!(search_key_typed("a", ""), "A");
    assert_eq!(
        search_key_typed("b", "a"),
        "ab",
        "inside a word the letter stays lower case"
    );
    assert!(
        search_key_typed("b", "a ").ends_with('B'),
        "a capital at the start of a word"
    );
    assert!(!search_key_space_fits(""));
    assert!(search_key_space_fits("ab"));
    assert_eq!(search_key_space("ab"), "ab ");
    assert_eq!(search_key_delete("ab"), "a");
    assert_eq!(search_key_delete(""), "");
    assert!(search_key_hardware("x", "").starts_with(['x', 'X']));
}

#[test]
fn search_screen_states() {
    assert!(!search_titles_shown(1, 0, 0));
    assert!(search_titles_shown(1, 1, 0));
    assert!(search_titles_shown(0, 1, 1));
    assert_eq!(
        search_screen_state("", 0, false, false, false, false),
        "start"
    );
    assert_eq!(
        search_screen_state("", 2, false, false, false, false),
        "history"
    );
    assert_eq!(
        search_screen_state("abc", 0, true, true, false, false),
        "hits"
    );
    assert_eq!(
        search_screen_state("abc", 0, false, true, false, false),
        "nothing"
    );
    assert_eq!(
        search_screen_state("abc", 0, false, true, true, false),
        "disrupted"
    );
}

const LIST: &str = "[]";

#[test]
fn downloads_with_empty_or_broken_lists() {
    for list in [LIST, "", "not json"] {
        assert_eq!(download_next(list, true, false), "");
        assert_eq!(parse(&download_groups(list)), Value::Array(vec![]));
        assert_eq!(download_shared(list, de()), "");
        assert_eq!(download_next_episode(list, de()), "{}");
        assert!(!download_in_quality(list, "original").is_empty());
        let s = parse(&download_space(100, 10_000_000_000, list));
        assert_eq!(s["reicht"], true);
        assert_eq!(s["entbehrlich"], Value::Array(vec![]));
    }
    assert_eq!(download_resume_from("garbage"), 0.0);
}

#[test]
fn download_numbers_and_rules() {
    assert!(download_may_load(true, true));
    assert!(download_may_load(false, false));
    assert!(!download_may_load(false, true));
    let tight = parse(&download_space(5_000, 1_000, LIST));
    assert_eq!(tight["reicht"], false);
    assert_eq!(
        parse(&download_footer_space(100, 10_000_000_000))["reicht"],
        true
    );
    let few = parse(&download_footer_space(10_000_000_000, 100));
    assert_eq!(few["reicht"], false);
    assert!(
        few["bytes"].as_i64().unwrap() >= 9_999_999_900,
        "the shortfall includes the reserve"
    );
    let p = parse(&download_progress(512, 1024, de()));
    assert_eq!(p.as_array().unwrap().len(), 2);
    assert!(!download_size(1_500_000, de()).is_empty());
    assert!(download_progress_show(10, 100, -1, -1.0) || !download_progress_show(10, 100, 10, 0.0));
    assert!(!download_error_text(404, de()).is_empty());
    assert!(
        !download_error_text(-5, de()).is_empty(),
        "a status outside u16 is still readable"
    );
    // Unknown quality ids fall back to Original: no name, a direct-play badge.
    assert_eq!(download_quality_name("nonsense", de()), "");
    assert!(download_badge("nonsense", de()).contains("Direct Play"));
    assert_eq!(
        download_estimated("nonsense", 1234, 0),
        download_estimated("original", 1234, 0)
    );
    assert!(download_estimated("original", 1234, 0) > 0);
}

/// The unit is text: Russian and English users must not read the German writing.
#[test]
fn rates_are_written_in_the_language_of_the_app() {
    for (language, badge, mega, kilo) in [
        ("de", "480p · 1,5 Mbit/s", "6,2 Mbit/s", "640 kbit/s"),
        ("en", "480p · 1.5 Mbps", "6.2 Mbps", "640 kbit/s"),
        ("ru", "480p · 1,5 Мбит/с", "6,2 Мбит/с", "640 кбит/с"),
    ] {
        let q = swiftly_rules::download_quality::DownloadQuality::Sd480.raw_value();
        assert_eq!(download_badge(q, Locale::parse(language)), badge);
        let t = swiftly_l10n::Translator::new(Locale::parse(language));
        assert_eq!(rate_text(6_222_222.0, &t).as_deref(), Some(mega));
        assert_eq!(rate_text(640_000.0, &t).as_deref(), Some(kilo));
        assert_eq!(rate_text(0.0, &t), None);
    }
}

#[test]
fn download_qualities_follow_the_picker_rules() {
    let off = parse(&download_qualities(false, "[]", de()));
    let on = parse(&download_qualities(
        true,
        "[[1000000000, 36000000000]]",
        de(),
    ));
    assert!(on.as_array().unwrap().len() >= off.as_array().unwrap().len());
    for r in on.as_array().unwrap() {
        assert!(r["id"].is_string() && r["zeile"].as_str().unwrap().contains(" · "));
    }
    // Broken `files` input is ignored, not a panic.
    assert!(parse(&download_qualities(true, "oops", de())).is_array());
    assert!(parse(&download_qualities(true, "[[1],[2,3,4]]", de())).is_array());
}

#[test]
fn download_rights_buttons() {
    assert!(
        download_button_show("", true),
        "no server answer: the function decides"
    );
    assert!(!download_button_show("", false));
    assert!(download_button_show("1", true));
    assert!(!download_button_show("0", true));
}

#[test]
fn estimator_lifecycle() {
    let id = "legacy-pure-test";
    assert_eq!(
        download_estimator_value(id, 42),
        42,
        "unknown id passes the loaded bytes through"
    );
    download_estimator_report(id, 100, 1000);
    let v = download_estimator_value(id, 100);
    assert!((0..=1000).contains(&v));
    download_estimator_halt(id);
    download_estimator_halt("never-reported");
    download_estimator_forget(id);
    assert_eq!(download_estimator_value(id, 7), 7);
}

/// Row shapes as `(kind, span)` lists per row, so a layout change shows up as one readable diff.
fn shape(speech: bool, lang: &str) -> Vec<Vec<(String, u64)>> {
    parse(&swiftly_vm::search_key_rows_in(speech, lang))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r.as_array()
                .unwrap()
                .iter()
                .map(|k| {
                    (
                        k["kind"].as_str().unwrap().to_owned(),
                        k["span"].as_u64().unwrap(),
                    )
                })
                .collect()
        })
        .collect()
}

#[test]
fn search_key_rows_per_language_layout() {
    // (language, letter-key count, keys in the row that holds the last letter, plus the space key)
    for (lang, letters, last_with_space) in [("en", 37usize, 2usize), ("de", 41, 6), ("ru", 44, 3)]
    {
        for speech in [false, true] {
            let rows = shape(speech, lang);
            let (footer, body) = rows.split_last().unwrap();
            assert_eq!(
                body.len(),
                letters.div_ceil(6),
                "{lang} speech={speech}: row count"
            );
            assert!(
                body[..body.len() - 1]
                    .iter()
                    .all(|r| r.len() == 6 && r.iter().all(|k| k.0 == "letter"))
            );
            let last = body.last().unwrap();
            assert_eq!(
                last.len(),
                last_with_space,
                "{lang}: space joins the last letter row"
            );
            assert_eq!(last.last().unwrap(), &("space".to_owned(), 1));
            assert_eq!(
                body.iter().flatten().filter(|k| k.0 == "letter").count(),
                letters,
                "{lang}"
            );
            let expected: Vec<(String, u64)> = if speech {
                vec![("delete".into(), 3), ("speak".into(), 3)]
            } else {
                vec![("delete".into(), 6)]
            };
            assert_eq!(footer, &expected, "{lang} speech={speech}: footer");
        }
    }
}

#[test]
fn search_key_rows_unknown_language_falls_back_to_english() {
    for lang in ["fr", "xx", "", "EN-us", "zz-ZZ"] {
        for speech in [false, true] {
            assert_eq!(
                swiftly_vm::search_key_rows_in(speech, lang),
                search_key_rows(speech),
                "{lang:?} speech={speech}"
            );
        }
    }
}

#[test]
fn search_key_rows_accept_region_tags_and_carry_characters() {
    assert_eq!(
        swiftly_vm::search_key_rows_in(true, "de-AT"),
        swiftly_vm::search_key_rows_in(true, "de")
    );
    assert_eq!(
        swiftly_vm::search_key_rows_in(false, "ru_RU"),
        swiftly_vm::search_key_rows_in(false, "ru")
    );
    let rows = parse(&swiftly_vm::search_key_rows_in(true, "de"));
    for key in rows
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r.as_array().unwrap())
    {
        let c = key["character"].as_str().unwrap();
        match key["kind"].as_str().unwrap() {
            "letter" => assert_eq!(c.chars().count(), 1),
            _ => assert!(c.is_empty(), "non-letter keys have no character"),
        }
    }
}
