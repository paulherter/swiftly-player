//! What a status from another device does when its licence is there, gone or over.

use swiftly_licence::hold::{Hold, Step, follow};
use swiftly_licence::key::Plan;
use swiftly_licence::standing::{Lapse, Standing};

const NOW: i64 = 1_798_000_000;
const DAY: i64 = 86_400;

fn active() -> Standing {
    Standing::Active {
        licence: "a".into(),
        plan: Plan::Lifetime,
        since: NOW,
        period_end: None,
        expires: None,
        answered: NOW,
        tried: NOW,
    }
}

fn lapsed() -> Standing {
    Standing::Lapsed {
        licence: "a".into(),
        plan: Plan::Lifetime,
        why: Lapse::Refunded,
        answered: NOW,
        tried: NOW,
    }
}

const GRANT: Step = Step::Grant {
    plan: Plan::Lifetime,
    since: NOW,
};

#[test]
fn a_missing_licence_ends_the_support_after_ten_days_and_not_before() {
    let (hold, step) = follow(Hold::None, &active(), NOW);
    assert_eq!((hold, step), (Hold::Held, GRANT));
    let (hold, step) = follow(hold, &Standing::None, NOW);
    assert_eq!((hold, step), (Hold::Unproven { since: NOW }, Step::Stay));
    let later = NOW + 10 * DAY;
    assert_eq!(
        follow(hold, &Standing::None, later - 1),
        (hold, Step::Stay),
        "every start until then changes nothing"
    );
    assert_eq!(
        follow(hold, &Standing::None, later),
        (Hold::Lost, Step::Withdraw)
    );
    // Once, not at every start: a purchase made meanwhile stays.
    assert_eq!(
        follow(Hold::Lost, &Standing::None, later + DAY),
        (Hold::Lost, Step::Stay)
    );
    // The licence is back, before or after: everything as it was.
    for hold in [hold, Hold::Lost] {
        assert_eq!(follow(hold, &active(), later), (Hold::Held, GRANT));
    }
}

#[test]
fn a_status_that_is_not_ours_is_never_touched() {
    for standing in [Standing::None, lapsed()] {
        assert_eq!(
            follow(Hold::None, &standing, NOW),
            (Hold::None, Step::Stay),
            "{standing:?}"
        );
    }
    assert_eq!(
        follow(Hold::Held, &lapsed(), NOW),
        (Hold::None, Step::Withdraw)
    );
}

#[test]
fn a_wrong_clock_does_not_shorten_the_days_of_grace() {
    // A TV that woke up in 1970 counts nothing.
    assert_eq!(
        follow(Hold::Held, &Standing::None, 60),
        (Hold::Held, Step::Stay)
    );
    let hold = Hold::Unproven { since: NOW };
    assert_eq!(follow(hold, &Standing::None, 60), (hold, Step::Stay));
    // Counted from a clock a year ahead: the days start now, and they do end.
    let ahead = Hold::Unproven {
        since: NOW + 365 * DAY,
    };
    assert_eq!(follow(ahead, &Standing::None, NOW), (hold, Step::Stay));
}

#[test]
fn the_setting_is_read_as_it_was_written() {
    for hold in [
        Hold::None,
        Hold::Held,
        Hold::Unproven { since: NOW },
        Hold::Lost,
    ] {
        assert_eq!(Hold::parse(&hold.text()), hold);
    }
    // The setting of the first builds.
    assert_eq!(Hold::parse("1"), Hold::Held);
    assert_eq!(Hold::parse("odd"), Hold::None);
}
