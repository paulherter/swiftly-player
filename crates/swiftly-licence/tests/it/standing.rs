//! The table of the standing: what each event does to each state.

use swiftly_licence::key::{Licence, Plan};
use swiftly_licence::standing::{Answer, Event, Lapse, Standing, honest_now, reduce};

const NOW: i64 = 1_798_000_000;
const DAY: i64 = 86_400;

fn licence(id: &str) -> Licence {
    Licence {
        id: id.into(),
        plan: Plan::Lifetime,
        since: NOW,
        period_end: None,
        expires: None,
    }
}

fn active() -> Standing {
    reduce(Standing::None, Event::Connected(licence("a")), NOW)
}

fn answered(answer: Answer, at: i64) -> Event {
    Event::Answered {
        licence: "a".into(),
        answer,
        at,
    }
}

fn lapsed(answer: Answer) -> Standing {
    reduce(active(), answered(answer, NOW), NOW)
}

fn why(s: &Standing) -> Option<Lapse> {
    match s {
        Standing::Lapsed { why, .. } => Some(*why),
        _ => None,
    }
}

#[test]
fn only_a_clear_word_ends_a_support() {
    for (answer, want) in [
        (Answer::Ended, Some(Lapse::Expired)),
        (Answer::Refunded, Some(Lapse::Refunded)),
        (Answer::Removed, Some(Lapse::Removed)),
        (Answer::Unknown, None),
        (Answer::Silent, None),
        (Answer::Active(licence("a")), None),
        // An answer about another licence changes nothing.
        (Answer::Active(licence("b")), None),
    ] {
        let s = lapsed(answer.clone());
        assert_eq!(why(&s), want, "{answer:?}");
        assert_eq!(s.is_supporter(), want.is_none(), "{answer:?}");
    }
}

#[test]
fn an_answer_about_an_older_licence_changes_nothing() {
    let new = reduce(active(), Event::Connected(licence("b")), NOW + DAY);
    for answer in [
        Answer::Removed,
        Answer::Refunded,
        Answer::Ended,
        Answer::Silent,
        Answer::Active(licence("a")),
    ] {
        // `answered` is the answer to a question about "a".
        let s = reduce(new.clone(), answered(answer.clone(), NOW), NOW + DAY);
        assert_eq!(s, new, "{answer:?}");
    }
}

#[test]
fn a_removed_device_comes_back_only_by_connecting() {
    let removed = lapsed(Answer::Removed);
    let s = reduce(
        removed.clone(),
        answered(Answer::Active(licence("a")), NOW),
        NOW,
    );
    assert_eq!(why(&s), Some(Lapse::Removed));
    let s = reduce(removed.clone(), Event::Loaded(licence("a")), NOW);
    assert_eq!(why(&s), Some(Lapse::Removed));
    assert!(reduce(removed, Event::Connected(licence("a")), NOW).is_supporter());
}

fn silent(s: Standing, at: i64) -> Standing {
    reduce(s, answered(Answer::Silent, at), at)
}

/// `due` with a clock that is right.
fn due(s: &Standing, now: i64) -> bool {
    s.due(now, now).is_some()
}

#[test]
fn an_answer_holds_30_days_and_silence_is_tried_again_the_next_day() {
    let s = active();
    assert!(!due(&s, NOW + 30 * DAY - 1));
    assert!(due(&s, NOW + 30 * DAY));
    let s = silent(s, NOW + 30 * DAY);
    assert!(s.is_supporter());
    assert!(!due(&s, NOW + 31 * DAY - 1));
    assert!(due(&s, NOW + 31 * DAY));
}

#[test]
fn a_monthly_plan_is_asked_about_daily_in_its_last_ten_days() {
    let end = NOW + 40 * DAY;
    let month = Licence {
        plan: Plan::Monthly,
        period_end: Some(end - 10 * DAY),
        expires: Some(end),
        ..licence("a")
    };
    // Answered 5 days before the window opens, so the 30 days are far away.
    let s = reduce(Standing::None, Event::Connected(month), NOW + 25 * DAY);
    assert!(!due(&s, end - 10 * DAY - 1));
    assert!(due(&s, end - 10 * DAY));
    let s = silent(s, end - 10 * DAY);
    assert!(!due(&s, end - 9 * DAY - 1));
    assert!(due(&s, end - 9 * DAY));
    // A clock turned back does not hide the window: the honest time decides.
    assert!(s.due(NOW - 90 * DAY, end - 9 * DAY).is_some());
}

#[test]
fn after_an_end_or_a_refund_it_asks_daily_and_after_a_removal_never() {
    for answer in [Answer::Ended, Answer::Refunded] {
        let s = lapsed(answer);
        assert!(!due(&s, NOW + DAY - 1));
        assert!(due(&s, NOW + DAY));
        let s = silent(s, NOW + DAY);
        assert!(!due(&s, NOW + 2 * DAY - 1));
        assert!(due(&s, NOW + 2 * DAY));
    }
    assert!(!due(&lapsed(Answer::Removed), NOW * 2));
}

#[test]
fn a_wrong_clock_causes_one_question_not_one_at_every_start() {
    // Turned back by a year, and set far ahead: asked once, then the rhythm runs from the clock as it is.
    for wall in [NOW - 365 * DAY, NOW + 365 * DAY] {
        let s = active();
        assert!(s.due(wall, NOW).is_some(), "{wall}");
        let s = reduce(s, answered(Answer::Silent, wall), NOW);
        assert!(s.due(wall + 60, NOW).is_none(), "{wall}");
        assert!(s.due(wall + DAY - 1, NOW).is_none(), "{wall}");
        assert!(s.due(wall + DAY, NOW).is_some(), "{wall}");
    }
    // A few hours back (time zone, clock change) are no reason.
    assert!(active().due(NOW - 3 * 3_600, NOW).is_none());
}

#[test]
fn the_honest_time_never_goes_back_by_more_than_a_day() {
    let mut seen = 0;
    assert_eq!(honest_now(NOW, &mut seen), NOW);
    assert_eq!(honest_now(NOW - 3_600, &mut seen), NOW - 3_600);
    assert_eq!(honest_now(NOW - 2 * 86_400, &mut seen), NOW);
    assert_eq!(seen, NOW);
}
