//! Translation of SupportStatusTests, SupportPromptTests and the copy tests (JellyfinKit).

use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_support::support::{PromptContext, storage_key};
use swiftly_support::{
    Calendar, Decision, Source, SupportCopy, SupportPlan, SupportPlatform, SupportProductId,
    SupportPrompt, SupportPromptHistory, SupportStatus, SupportStore, SupportTip, SupportUsage,
    WatchTimeCounter, WatchTimeFeed,
};

const SINCE: f64 = 1_792_281_600.0;

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

#[test]
fn stored_json_shape_is_fixed() {
    assert_eq!(json(&SupportStatus::None), r#"{"kind":"none"}"#);
    assert_eq!(
        json(&SupportStatus::Supporter {
            source: Source::Store,
            since: Some(SINCE)
        }),
        r#"{"kind":"supporter","since":1792281600,"source":"store"}"#
    );
    assert_eq!(
        json(&SupportStatus::Supporter {
            source: Source::Key,
            since: None
        }),
        r#"{"kind":"supporter","source":"key"}"#
    );
    assert_eq!(
        json(&SupportUsage {
            first_launch: Some(SINCE),
            watched_seconds: 7_200.0
        }),
        r#"{"firstLaunch":1792281600,"watchedSeconds":7200}"#
    );
    let history = SupportPromptHistory {
        card_snoozed_until: Some(SINCE),
        card_dismissed: true,
        card_snoozes: 0,
        notice_shown_at: vec![SINCE],
    };
    assert_eq!(
        json(&history),
        r#"{"cardDismissed":true,"cardSnoozedUntil":1792281600,"cardSnoozes":0,"sheetShownAt":[1792281600]}"#
    );
}

#[test]
fn stored_json_reads_back() {
    for status in [
        SupportStatus::None,
        SupportStatus::Supporter {
            source: Source::Store,
            since: Some(SINCE),
        },
        SupportStatus::Supporter {
            source: Source::Key,
            since: None,
        },
    ] {
        let back: SupportStatus = serde_json::from_str(&json(&status)).unwrap();
        assert_eq!(back, status);
    }
    assert!(serde_json::from_str::<SupportStatus>(r#"{"kind":"gold"}"#).is_err());
    // Fractions survive.
    let usage = SupportUsage {
        first_launch: None,
        watched_seconds: 7_200.5,
    };
    assert_eq!(
        serde_json::from_str::<SupportUsage>(&json(&usage)).unwrap(),
        usage
    );
}

#[test]
fn store_reads_empty_and_writes_fixed_keys() {
    let store = SupportStore::new(MemoryStore::new());
    assert_eq!(store.status(), SupportStatus::None);
    assert_eq!(store.usage(), SupportUsage::default());
    assert_eq!(store.prompt_history(), SupportPromptHistory::default());
    store
        .set_status(SupportStatus::Supporter {
            source: Source::Key,
            since: Some(SINCE),
        })
        .unwrap();
    store.record_launch(SINCE).unwrap();
    store.record_launch(SINCE + 1_000.0).unwrap();
    let mut history = store.prompt_history();
    history.card_dismissed = true;
    store.set_prompt_history(&history).unwrap();
    let mut keys = store.store().keys();
    keys.sort();
    // The three records plus the launch counter, which was added later and is not in `ALL` (like the plan key).
    let mut expected: Vec<String> = storage_key::ALL.iter().map(|s| (*s).to_owned()).collect();
    expected.push(storage_key::LAUNCHES.to_owned());
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(
        store.status(),
        SupportStatus::Supporter {
            source: Source::Key,
            since: Some(SINCE)
        }
    );
    assert_eq!(store.usage().first_launch, Some(SINCE));
    assert!(store.prompt_history().card_dismissed);
    assert_eq!(
        storage_key::ALL,
        ["support.status", "support.usage", "support.promptHistory"]
    );
}

#[test]
fn damaged_record_reads_as_empty_and_strings_read_as_bytes() {
    let mem = MemoryStore::new();
    mem.set(storage_key::STATUS, Value::Data(b"{".to_vec()))
        .unwrap();
    assert_eq!(SupportStore::new(mem).status(), SupportStatus::None);
    let mem = MemoryStore::new();
    mem.set(
        storage_key::STATUS,
        Value::Str(r#"{"kind":"supporter","source":"store"}"#.into()),
    )
    .unwrap();
    assert!(SupportStore::new(mem).status().is_supporter());
}

#[test]
fn plan_is_stored_under_its_own_key() {
    let store = SupportStore::new(MemoryStore::new());
    assert_eq!(store.plan(), None);
    store.set_plan(Some(SupportPlan::Lifetime)).unwrap();
    assert_eq!(store.plan(), Some(SupportPlan::Lifetime));
    assert_eq!(store.store().get_data("support.plan").unwrap(), b"lifetime");
    store.set_plan(None).unwrap();
    assert_eq!(store.plan(), None);
    assert!(!storage_key::ALL.contains(&storage_key::PLAN));
    assert_eq!(
        SupportPlan::ALL.map(SupportPlan::raw),
        ["monthly", "yearly", "lifetime", "tip"]
    );
}

// ---- Prompt ----

const DAYS: f64 = 86_400.0;
const HOUR: f64 = 3_600.0;
const START: f64 = 1_799_582_400.0;

struct C {
    days: f64,
    watched_hours: f64,
    status: SupportStatus,
    history: SupportPromptHistory,
    playing: bool,
    since_launch: f64,
    platform: SupportPlatform,
    first_launch: Option<f64>,
    now: Option<f64>,
}

fn c(days: f64) -> C {
    C {
        days,
        watched_hours: 2.0,
        status: SupportStatus::None,
        history: SupportPromptHistory::default(),
        playing: false,
        since_launch: 120.0,
        platform: SupportPlatform::IPhone,
        first_launch: Some(START),
        now: None,
    }
}

fn decide(c: &C) -> Decision {
    let ctx = PromptContext {
        now: c.now.unwrap_or(START + c.days * DAYS),
        status: c.status,
        usage: SupportUsage {
            first_launch: c.first_launch,
            watched_seconds: c.watched_hours * HOUR,
        },
        history: &c.history,
        is_playing: c.playing,
        seconds_since_launch: c.since_launch,
        platform: c.platform,
    };
    SupportPrompt::decide(&ctx, Calendar::UTC)
}

#[test]
fn heart_is_always_there() {
    assert!(
        decide(&C {
            watched_hours: 0.0,
            ..c(0.0)
        })
        .shows_heart
    );
    assert!(
        decide(&C {
            status: SupportStatus::Supporter {
                source: Source::Store,
                since: None
            },
            playing: true,
            ..c(100.0)
        })
        .shows_heart
    );
}

#[test]
fn the_notice_comes_after_fourteen_days_with_no_watch_time_needed() {
    assert!(!decide(&c(13.99)).shows_card);
    assert!(decide(&c(14.0)).shows_card);
    // Nothing watched yet: the notice is for everyone, not for heavy users.
    assert!(
        decide(&C {
            watched_hours: 0.0,
            ..c(14.0)
        })
        .shows_card
    );
    // No first launch on record: nothing to count from.
    assert!(
        !decide(&C {
            first_launch: None,
            ..c(100.0)
        })
        .shows_card
    );
    // Every platform gets it, Apple TV and the desktop included.
    for platform in SupportPlatform::ALL {
        assert!(
            decide(&C {
                platform,
                ..c(14.0)
            })
            .shows_card
        );
    }
}

#[test]
fn the_notice_comes_at_most_once_every_sixty_days() {
    let mut history = SupportPromptHistory::default();
    history.record_notice_shown(START + 14.0 * DAYS);
    for days in [14.0, 30.0, 73.99] {
        assert!(
            !decide(&C {
                history: history.clone(),
                ..c(days)
            })
            .shows_card,
            "day {days}"
        );
    }
    assert!(
        decide(&C {
            history: history.clone(),
            ..c(74.0)
        })
        .shows_card
    );
    // After the second time the clock starts again from that date.
    history.record_notice_shown(START + 74.0 * DAYS);
    assert!(
        !decide(&C {
            history: history.clone(),
            ..c(133.99)
        })
        .shows_card
    );
    assert!(
        decide(&C {
            history,
            ..c(134.0)
        })
        .shows_card
    );
}

#[test]
fn old_histories_still_count() {
    // A sheet shown by an older version is an earlier notice.
    let old: SupportPromptHistory = serde_json::from_str(&format!(
        r#"{{"cardDismissed":false,"sheetShownAt":[{}]}}"#,
        START + 20.0 * DAYS
    ))
    .unwrap();
    assert_eq!(old.card_snoozes, 0);
    assert!(
        !decide(&C {
            history: old.clone(),
            ..c(70.0)
        })
        .shows_card
    );
    assert!(
        decide(&C {
            history: old,
            ..c(80.0)
        })
        .shows_card
    );
    // "Don't show again" and a running snooze of older versions are kept.
    let dismissed = SupportPromptHistory {
        card_dismissed: true,
        ..Default::default()
    };
    assert!(
        !decide(&C {
            history: dismissed,
            ..c(1_000.0)
        })
        .shows_card
    );
    let snoozed = SupportPromptHistory {
        card_snoozed_until: Some(START + 100.0 * DAYS),
        ..Default::default()
    };
    assert!(
        !decide(&C {
            history: snoozed.clone(),
            ..c(99.0)
        })
        .shows_card
    );
    assert!(
        decide(&C {
            history: snoozed,
            ..c(100.0)
        })
        .shows_card
    );
}

#[test]
fn never_for_supporters_or_during_playback_or_right_after_launch() {
    for source in Source::ALL {
        let d = decide(&C {
            status: SupportStatus::Supporter {
                source,
                since: None,
            },
            ..c(100.0)
        });
        assert!(!d.shows_card);
    }
    assert!(
        !decide(&C {
            playing: true,
            ..c(100.0)
        })
        .shows_card
    );
    assert!(
        !decide(&C {
            since_launch: 59.9,
            ..c(100.0)
        })
        .shows_card
    );
    assert!(
        decide(&C {
            since_launch: 60.0,
            ..c(100.0)
        })
        .shows_card
    );
}

#[test]
fn history_keeps_the_last_twelve_notice_dates() {
    let mut history = SupportPromptHistory::default();
    for i in 0..20 {
        history.record_notice_shown(START + f64::from(i));
    }
    assert_eq!(
        history.notice_shown_at.len(),
        SupportPromptHistory::KEPT_NOTICE_DATES
    );
    assert_eq!(SupportPromptHistory::KEPT_NOTICE_DATES, 12);
    assert_eq!(history.notice_shown_at.last().copied(), Some(START + 19.0));
}

// ---- Watch time ----

const T0: f64 = 1_800_000_000.0;

#[test]
fn counter_counts_playing_time_only() {
    let mut counter = WatchTimeCounter::default();
    for s in (0..=100).step_by(10) {
        counter.playback_progress(true, T0 + f64::from(s));
    }
    assert_eq!(counter.total_seconds(), 100.0);
    counter.playback_stopped(T0 + 105.0);
    assert_eq!(counter.total_seconds(), 105.0);

    let mut counter = WatchTimeCounter::default();
    counter.playback_progress(true, T0);
    counter.playback_progress(false, T0 + 10.0);
    counter.playback_progress(false, T0 + 20.0);
    counter.playback_progress(true, T0 + 25.0);
    counter.playback_progress(true, T0 + 30.0);
    assert_eq!(counter.total_seconds(), 15.0);
}

#[test]
fn counter_ignores_gaps_and_backwards_clocks() {
    let mut counter = WatchTimeCounter::default();
    counter.playback_progress(true, T0);
    counter.playback_progress(true, T0 + 31.0);
    counter.playback_progress(true, T0 + 41.0);
    counter.playback_progress(true, T0 + 35.0);
    counter.playback_progress(true, T0 + 65.0);
    assert_eq!(counter.total_seconds(), 40.0);

    let mut counter = WatchTimeCounter::new(100.0);
    counter.playback_progress(true, T0);
    counter.playback_stopped(T0 + 5.0);
    counter.playback_stopped(T0 + 10.0);
    counter.playback_progress(true, T0 + 12.0);
    assert_eq!(counter.total_seconds(), 105.0);
}

#[test]
fn counter_hours_and_saving() {
    let mut counter = WatchTimeCounter::new(2.0 * 3_600.0 - 1.0);
    assert_eq!(counter.watched_hours(), 1);
    assert!(!counter.needs_save());
    for s in (0..=60).step_by(10) {
        counter.playback_progress(true, T0 + f64::from(s));
    }
    assert_eq!(counter.watched_hours(), 2);
    assert!(counter.needs_save());
    let store = SupportStore::new(MemoryStore::new());
    store.save(&mut counter).unwrap();
    assert!(!counter.needs_save());
    assert_eq!(store.usage().watched_seconds, counter.total_seconds());
    assert_eq!(WatchTimeCounter::new(-5.0).total_seconds(), 0.0);

    fn feed(sink: &mut impl WatchTimeFeed) {
        sink.playback_progress(true, T0);
        sink.playback_stopped(T0 + 20.0);
    }
    let mut counter = WatchTimeCounter::default();
    feed(&mut counter);
    assert_eq!(counter.total_seconds(), 20.0);
}

// ---- Copy ----

#[test]
fn copy_keys_unique_and_complete() {
    let keys: std::collections::BTreeSet<_> = SupportCopy::ALL.iter().map(|t| t.key()).collect();
    assert_eq!(keys.len(), SupportCopy::ALL.len());
    for t in SupportCopy::ALL {
        assert!(!t.de.is_empty() && !t.en.is_empty());
        assert!(t.de != t.en || t.de == "Swiftly");
    }
}

#[test]
fn copy_placeholders_and_wording() {
    fn tokens(s: &str) -> (usize, usize) {
        (s.matches("%lld").count(), s.matches("%@").count())
    }
    for t in SupportCopy::ALL {
        assert_eq!(tokens(t.de), tokens(t.en), "{}", t.key());
        assert!(!t.de.contains('!') && !t.en.contains('!'), "{}", t.key());
        // The extra app icons never existed; no text promises them.
        assert!(!t.de.contains("App-Icons"), "{}", t.key());
        for word in [
            "seamless",
            "nahtlos",
            "effortless",
            "mühelos",
            "powerful",
            "beautiful",
            "intuitive",
            "ultimate",
            "ultimativ",
            "genieße",
            "experience",
            "unleash",
            "journey",
            "Sie ",
        ] {
            assert!(
                !t.de.contains(word) && !t.en.to_lowercase().contains(&word.to_lowercase()),
                "{}: {word}",
                t.key()
            );
        }
    }
    // The notice says in plain words that the app is free.
    assert!(SupportCopy::CARD_ASK.de.contains("kostenlos"));
    assert!(SupportCopy::CARD_ASK.en.contains("free"));
}

#[test]
fn copy_language_choice() {
    assert_eq!(SupportCopy::CLOSE.text_for_language("de-AT"), "Ausblenden");
    assert_eq!(SupportCopy::CLOSE.text_for_language("DE"), "Ausblenden");
    assert_eq!(SupportCopy::CLOSE.text_for_language("fr"), "Hide");
}

#[test]
fn tips_and_product_ids() {
    let ids: Vec<_> = SupportTip::ORDERED.iter().map(|t| t.product_id()).collect();
    assert_eq!(
        ids,
        [
            "de.paulherter.swiftly.tip.coffee",
            "de.paulherter.swiftly.tip.cake",
            "de.paulherter.swiftly.tip.movie"
        ]
    );
    assert_eq!(
        SupportTip::from_product_id("de.paulherter.swiftly.tip.cake"),
        Some(SupportTip::Cake)
    );
    assert_eq!(
        SupportTip::from_product_id("de.paulherter.swiftly.tip.1"),
        None
    );
    assert_eq!(SupportTip::Coffee.title(), SupportCopy::TIP_COFFEE);
    assert_eq!(
        SupportTip::ORDERED.map(SupportTip::emoji),
        ["☕", "🍰", "🎬"]
    );
    assert_eq!(SupportProductId::all().len(), 5);
    assert_eq!(
        SupportProductId::plan(SupportProductId::MONTHLY),
        Some(SupportPlan::Monthly)
    );
    assert_eq!(
        SupportProductId::plan(SupportProductId::LIFETIME),
        Some(SupportPlan::Lifetime)
    );
    assert_eq!(
        SupportProductId::plan("de.paulherter.swiftly.tip.movie"),
        Some(SupportPlan::Tip)
    );
    assert_eq!(SupportProductId::plan("other"), None);
}

#[test]
fn every_start_is_counted_and_the_first_one_is_kept() {
    let store = SupportStore::new(MemoryStore::new());
    assert_eq!(store.launch_count(), 0);
    store.record_launch(100.0).unwrap();
    store.record_launch(200.0).unwrap();
    store.record_launch(300.0).unwrap();
    assert_eq!(store.launch_count(), 3);
    assert_eq!(store.usage().first_launch, Some(100.0));
}
