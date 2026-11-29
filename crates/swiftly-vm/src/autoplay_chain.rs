//! How many episodes may start by themselves in a row without anyone touching anything, as ONE enum.
//!
//! Playback that advances on its own never ends: with a TV that went to sleep (or a person who fell asleep) the
//! next episode kept starting all night. After [`LIMIT`] automatic switches the chain stops: the player pauses on
//! the episode that was just opened and waits for a press. This machine is the only place that decides what an
//! event does; every shell reads the player's decision instead of counting by itself.

/// Automatic switches allowed without input (the episode the user started does not count).
pub const LIMIT: u8 = 3;

/// [`AutoplayChain::run`] of a held chain.
pub const HELD_RUN: u8 = u8::MAX;

/// Where the chain of automatic switches stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoplayChain {
    /// Someone was there; `automatic` episodes started by themselves since.
    Counting {
        /// Automatic switches since the last input.
        automatic: u8,
    },
    /// The app lost the screen (sleep, background): no automatic switch until someone is there again.
    Held,
}

/// What happens to the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoplayEvent {
    /// An episode started by itself.
    Automatic,
    /// A press, a touch, a choice: someone is there.
    Input,
    /// The app lost the screen.
    ScreenLost,
    /// The shell re-applies a setting it carried over from the previous episode (a delay): not a person, and
    /// not a reset of the chain either.
    Carried,
}

impl Default for AutoplayChain {
    fn default() -> Self {
        Self::Counting { automatic: 0 }
    }
}

impl AutoplayChain {
    /// The only place that decides what an event does.
    #[must_use]
    pub fn reduce(self, event: AutoplayEvent) -> Self {
        match (self, event) {
            (Self::Counting { automatic }, AutoplayEvent::Automatic) => Self::Counting {
                automatic: automatic.saturating_add(1),
            },
            (Self::Held, AutoplayEvent::Automatic) => self,
            (_, AutoplayEvent::Carried) => self,
            (_, AutoplayEvent::Input) => Self::default(),
            (_, AutoplayEvent::ScreenLost) => Self::Held,
        }
    }

    /// The chain as one number for a host that builds a new player per episode and hands it on:
    /// the automatic switches so far, [`HELD_RUN`] while held.
    #[must_use]
    pub fn run(self) -> u8 {
        match self {
            Self::Counting { automatic } => automatic.min(LIMIT),
            Self::Held => HELD_RUN,
        }
    }

    /// The chain a [`Self::run`] number stands for.
    #[must_use]
    pub fn from_run(run: u8) -> Self {
        if run == HELD_RUN {
            Self::Held
        } else {
            Self::Counting {
                automatic: run.min(LIMIT),
            }
        }
    }

    /// Whether the next switch may happen by itself.
    #[must_use]
    pub fn allows_automatic(self) -> bool {
        matches!(self, Self::Counting { automatic } if automatic < LIMIT)
    }
}

/// The run number after one more automatic episode, or `None` when the chain says "ask first": the one decision for
/// every start the player itself does not see (AirPlay end of episode).
#[must_use]
pub fn run_after_automatic(run: u8) -> Option<u8> {
    let chain = AutoplayChain::from_run(run);
    chain
        .allows_automatic()
        .then(|| chain.reduce(AutoplayEvent::Automatic).run())
}

#[cfg(test)]
mod tests {
    use super::AutoplayEvent as E;
    use super::*;

    #[test]
    fn transition_table() {
        let c = |automatic| AutoplayChain::Counting { automatic };
        let table = [
            (c(0), E::Automatic, c(1)),
            (c(2), E::Automatic, c(3)),
            (c(3), E::Input, c(0)),
            (c(1), E::ScreenLost, AutoplayChain::Held),
            (AutoplayChain::Held, E::Automatic, AutoplayChain::Held),
            (AutoplayChain::Held, E::Input, c(0)),
            (c(2), E::Carried, c(2)),
            (AutoplayChain::Held, E::Carried, AutoplayChain::Held),
        ];
        for (from, event, to) in table {
            assert_eq!(from.reduce(event), to, "{from:?} + {event:?}");
        }
    }

    #[test]
    fn the_run_number_round_trips() {
        for chain in [
            AutoplayChain::default(),
            AutoplayChain::Counting { automatic: 2 },
            AutoplayChain::Counting { automatic: LIMIT },
            AutoplayChain::Held,
        ] {
            assert_eq!(AutoplayChain::from_run(chain.run()), chain);
        }
    }

    #[test]
    fn an_outside_start_follows_the_same_limit() {
        assert_eq!(run_after_automatic(0), Some(1));
        assert_eq!(run_after_automatic(LIMIT - 1), Some(LIMIT));
        assert_eq!(run_after_automatic(LIMIT), None);
        assert_eq!(run_after_automatic(HELD_RUN), None);
    }

    #[test]
    fn three_automatic_then_it_waits() {
        let mut chain = AutoplayChain::default();
        for _ in 0..LIMIT {
            assert!(chain.allows_automatic());
            chain = chain.reduce(E::Automatic);
        }
        assert!(!chain.allows_automatic());
        assert!(!AutoplayChain::Held.allows_automatic());
    }
}
