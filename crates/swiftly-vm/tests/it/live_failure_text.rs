//! Every tune failure has a short resolved text in German, English and Russian, from the catalogue (never the key
//! as a fallback, never empty).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_l10n::{Locale, Translator};
use swiftly_livetv::{EndFailure, TuneFailure};
use swiftly_vm::live_failure_text::{tune_failure_text, tune_failure_text_after_end};

fn all() -> Vec<TuneFailure> {
    vec![
        TuneFailure::TunerBusy {
            holder: Some("Anna".into()),
            can_end: true,
        },
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false,
        },
        TuneFailure::SourceDown,
        TuneFailure::NotFound,
        TuneFailure::Denied,
        TuneFailure::SessionExpired,
        TuneFailure::Timeout,
        TuneFailure::Server(500),
        TuneFailure::Offline,
        TuneFailure::Stale,
    ]
}

#[test]
fn every_failure_has_a_text_in_every_language() {
    for lang in ["de", "en", "ru"] {
        let t = Translator::new(Locale::parse(lang));
        for f in all() {
            let text = tune_failure_text(&t, &f);
            assert!(!text.text.is_empty(), "{lang} {f:?}");
            assert!(!text.text.contains("%@"), "{lang} {f:?}: {}", text.text);
        }
    }
}

#[test]
fn the_texts_differ_per_language_and_name_the_holder() {
    let de = Translator::new(Locale::parse("de"));
    let en = Translator::new(Locale::parse("en"));
    let busy = TuneFailure::TunerBusy {
        holder: Some("Anna".into()),
        can_end: true,
    };
    assert_eq!(
        tune_failure_text(&de, &busy).text,
        "Alle Tuner sind belegt."
    );
    assert_eq!(tune_failure_text(&en, &busy).text, "All tuners are busy.");
    assert_eq!(
        tune_failure_text(&en, &busy).detail.as_deref(),
        Some("In use by Anna")
    );
    assert_eq!(
        tune_failure_text(&en, &TuneFailure::Server(503)).text,
        "The server reported an error."
    );
    assert_eq!(
        tune_failure_text(&de, &TuneFailure::NotFound).text,
        "Sender nicht gefunden"
    );
}

#[test]
fn a_refused_end_is_said_under_the_busy_tuner_and_nowhere_else() {
    let busy = TuneFailure::TunerBusy {
        holder: Some("Anna".into()),
        can_end: true,
    };
    for lang in ["de", "en", "ru"] {
        let t = Translator::new(Locale::parse(lang));
        for refused in [EndFailure::NotOnThisServer, EndFailure::Failed] {
            let before = tune_failure_text(&t, &busy);
            let after = tune_failure_text_after_end(&t, &busy, Some(refused));
            assert_eq!(after.text, before.text, "{lang}: the first line stays");
            let said = after.detail.expect("the refusal");
            assert_ne!(Some(&said), before.detail.as_ref(), "{lang}");
            assert!(!said.is_empty(), "{lang}");
            let down = TuneFailure::SourceDown;
            assert_eq!(
                tune_failure_text_after_end(&t, &down, Some(refused)),
                tune_failure_text(&t, &down)
            );
        }
        assert_eq!(
            tune_failure_text_after_end(&t, &busy, None),
            tune_failure_text(&t, &busy)
        );
    }
}
