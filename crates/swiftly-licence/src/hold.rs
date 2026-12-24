//! What the app remembers next to its status about a support received from another device, and what follows for the
//! status. The status lives in the settings, the licence in the secure store; either can be lost without the other (a
//! new key ring, settings copied to another device). A status without its licence does not end at once and does not
//! last forever: it gets the same days of grace as a plan, then the device has to be connected anew.

use crate::key::{GRACE_DAYS, Plan};
use crate::standing::Standing;

const DAY: i64 = 86_400;
/// The setting it is stored in; never change.
pub const HOLD_NAME: &str = "support.received";
/// A clock before this (June 2026) was never set; no days are counted by it.
const CLOCK_SET: i64 = 1_780_000_000;

/// What the setting says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hold {
    /// The status, if there is one, is none of ours.
    #[default]
    None,
    /// The status comes from another device.
    Held,
    /// It does, but the licence cannot be proven since then.
    Unproven { since: i64 },
    /// The licence did not come back in time; the device has to be connected anew.
    Lost,
}

/// What to do with the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Leave it as it is.
    Stay,
    Grant {
        plan: Plan,
        since: i64,
    },
    /// Take away the status that came from another device; what else this device has (a purchase, a key) then counts.
    Withdraw,
}

impl Hold {
    /// Reads the setting; what it does not know counts as nothing held.
    pub fn parse(text: &str) -> Self {
        match text {
            "1" => Self::Held,
            "lost" => Self::Lost,
            _ => text
                .strip_prefix("1:")
                .and_then(|t| t.parse().ok())
                .map_or(Self::None, |since| Self::Unproven { since }),
        }
    }

    /// The text of the setting.
    pub fn text(self) -> String {
        match self {
            Self::None => String::new(),
            Self::Held => "1".to_owned(),
            Self::Unproven { since } => format!("1:{since}"),
            Self::Lost => "lost".to_owned(),
        }
    }

    /// The status of this device comes from another one.
    pub fn holds(self) -> bool {
        matches!(self, Self::Held | Self::Unproven { .. })
    }
}

/// The only place the hold changes. `standing`: as read from the secure store (a store that could not be read is no
/// standing: then nothing is asked here). `now`: the clock of the device.
pub fn follow(hold: Hold, standing: &Standing, now: i64) -> (Hold, Step) {
    match (standing, hold) {
        (Standing::Active { plan, since, .. }, _) => (
            Hold::Held,
            Step::Grant {
                plan: *plan,
                since: *since,
            },
        ),
        (Standing::Lapsed { .. }, hold) if hold.holds() => (Hold::None, Step::Withdraw),
        (Standing::Lapsed { .. }, _) => (Hold::None, Step::Stay),
        (Standing::None, Hold::Held | Hold::Unproven { .. }) if now < CLOCK_SET => {
            (hold, Step::Stay)
        }
        (Standing::None, Hold::Held) => (Hold::Unproven { since: now }, Step::Stay),
        // Counted from a clock that was ahead: from now on.
        (Standing::None, Hold::Unproven { since }) if since > now.saturating_add(DAY) => {
            (Hold::Unproven { since: now }, Step::Stay)
        }
        (Standing::None, Hold::Unproven { since })
            if now >= since.saturating_add(GRACE_DAYS * DAY) =>
        {
            (Hold::Lost, Step::Withdraw)
        }
        (Standing::None, hold) => (hold, Step::Stay),
    }
}
