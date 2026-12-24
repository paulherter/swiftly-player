//! Whether the licence of this device counts, and why not: one enum, every change in one [`reduce`].
//!
//! Only a clear word of the service takes a support away before its time; silence never does.

use serde::{Deserialize, Serialize};

use crate::key::{GRACE_DAYS, Licence, Plan};

const DAY: i64 = 86_400;
/// How long an answer of the service holds. Only then does a connected device ask again.
pub const CHECK_EVERY: i64 = 30 * DAY;
/// The gap between two questions when it asks more often: without an answer, in the last days of a monthly plan
/// ([`GRACE_DAYS`] before its end) and after the support ended.
pub const RETRY_EVERY: i64 = DAY;
/// The steps in which the latest seen time is stored.
const SEEN_STEP: i64 = 3_600;
/// A clock further behind than this was turned back.
const TURNED_BACK: i64 = DAY;

/// Why a licence stopped counting. The first two can end again (a renewal, a refund taken back), so the device keeps
/// asking; a removed device has to be connected anew.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lapse {
    /// The monthly plan ran out.
    Expired,
    Refunded,
    /// Taken off the list on another device.
    Removed,
}

/// The state. One look per case.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Standing {
    #[default]
    None,
    Active {
        licence: String,
        plan: Plan,
        since: i64,
        period_end: Option<i64>,
        expires: Option<i64>,
        /// The last answer of the service, by the clock of this device.
        answered: i64,
        /// The last time it was asked, by the clock of this device.
        tried: i64,
    },
    Lapsed {
        licence: String,
        plan: Plan,
        why: Lapse,
        answered: i64,
        tried: i64,
    },
}

/// What the service said about the licence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It counts; carries the licence as it is now.
    Active(Licence),
    Ended,
    Refunded,
    Removed,
    /// The service does not know it, or did not answer: nothing changes.
    Unknown,
    Silent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The stored licence was read, is genuine and for this device.
    Loaded(Licence),
    /// A new licence arrived by connecting.
    Connected(Licence),
    /// The answer to a question about `licence`; when this device has another one by now, it changes nothing.
    /// `at`: the clock of the device, right or wrong. The next question is counted from it, the end of a plan is not.
    Answered {
        licence: String,
        answer: Answer,
        at: i64,
    },
    Tick,
    /// The device left the support by itself.
    Left,
}

fn active(l: Licence, answered: i64, tried: i64) -> Standing {
    Standing::Active {
        licence: l.id,
        plan: l.plan,
        since: l.since,
        period_end: l.period_end,
        expires: l.expires,
        answered,
        tried,
    }
}

/// The only place the state changes. `now`: the time to judge an end by ([`honest_now`]).
pub fn reduce(state: Standing, event: Event, now: i64) -> Standing {
    use Standing as S;
    let next = match (state, event) {
        (_, Event::Left) => S::None,
        (_, Event::Connected(l)) => active(l, now, now),
        // What the signed licence says beats the plain copy in the stored state.
        (
            S::Active {
                licence,
                answered,
                tried,
                ..
            },
            Event::Loaded(l),
        ) if licence == l.id => active(l, answered, tried),
        (S::Lapsed { licence, .. }, Event::Loaded(l)) if licence != l.id => active(l, 0, 0),
        (S::None | S::Active { .. }, Event::Loaded(l)) => active(l, 0, 0),
        // An answer that was under way while the device was connected anew is about the licence before.
        (state, Event::Answered { licence, .. }) if state.licence() != Some(licence.as_str()) => {
            state
        }
        (
            S::Active { licence, plan, .. } | S::Lapsed { licence, plan, .. },
            Event::Answered {
                answer: answer @ (Answer::Ended | Answer::Refunded | Answer::Removed),
                at,
                ..
            },
        ) => S::Lapsed {
            licence,
            plan,
            why: match answer {
                Answer::Refunded => Lapse::Refunded,
                Answer::Removed => Lapse::Removed,
                _ => Lapse::Expired,
            },
            answered: at,
            tried: at,
        },
        (
            S::Active { licence, .. }
            | S::Lapsed {
                licence,
                why: Lapse::Expired | Lapse::Refunded,
                ..
            },
            Event::Answered {
                answer: Answer::Active(l),
                at,
                ..
            },
        ) if licence == l.id => active(l, at, at),
        (
            S::Active {
                licence,
                plan,
                since,
                period_end,
                expires,
                answered,
                ..
            },
            Event::Answered { answer, at, .. },
        ) => S::Active {
            licence,
            plan,
            since,
            period_end,
            expires,
            answered: if answer == Answer::Unknown {
                at
            } else {
                answered
            },
            tried: at,
        },
        (
            S::Lapsed {
                licence,
                plan,
                why,
                answered,
                ..
            },
            Event::Answered { answer, at, .. },
        ) => S::Lapsed {
            licence,
            plan,
            why,
            answered: if answer == Answer::Unknown {
                at
            } else {
                answered
            },
            tried: at,
        },
        (state, _) => state,
    };
    match next {
        S::Active {
            licence,
            plan,
            expires: Some(end),
            answered,
            tried,
            ..
        } if now >= end => S::Lapsed {
            licence,
            plan,
            why: Lapse::Expired,
            answered,
            tried,
        },
        other => other,
    }
}

impl Standing {
    /// The number of the licence it is about.
    pub fn licence(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Active { licence, .. } | Self::Lapsed { licence, .. } => Some(licence),
        }
    }

    /// Colours and app icons are open.
    pub fn is_supporter(&self) -> bool {
        matches!(self, Self::Active { .. })
    }

    /// The licence the service should be asked about now, if it is time. `wall`: the clock of the device; `now`: the
    /// time to judge an end by.
    pub fn due(&self, wall: i64, now: i64) -> Option<&str> {
        let (licence, gap, answered, tried) = match self {
            Self::Active {
                licence,
                expires,
                answered,
                tried,
                ..
            } => {
                let ends_soon = expires.is_some_and(|end| now >= end - GRACE_DAYS * DAY);
                let gap = if ends_soon { RETRY_EVERY } else { CHECK_EVERY };
                (licence, gap, *answered, *tried)
            }
            Self::Lapsed {
                licence,
                why: Lapse::Expired | Lapse::Refunded,
                answered,
                tried,
                ..
            } => (licence, RETRY_EVERY, *answered, *tried),
            _ => return None,
        };
        // A time far in the future comes from a clock that was wrong then: ask, which also sets the time right.
        let over = |last: i64, gap: i64| {
            last.saturating_sub(wall) >= DAY || wall >= last.saturating_add(gap)
        };
        (over(answered, gap) && over(tried, RETRY_EVERY)).then_some(licence.as_str())
    }
}

/// The time to judge an end by: a clock turned back does not bring a licence back.
pub fn honest_now(wall: i64, seen: &mut i64) -> i64 {
    let turned_back = wall < seen.saturating_sub(TURNED_BACK);
    let now = if turned_back { *seen } else { wall };
    // In steps, so that looking at the state does not write to the secure store every time.
    if wall >= seen.saturating_add(SEEN_STEP) {
        *seen = wall;
    }
    now
}
