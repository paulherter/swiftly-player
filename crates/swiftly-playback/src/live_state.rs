//! `LivePlayback`: where a live channel stands, as ONE state (Live TV core plan 4.4). Fed by the engine's `Live`,
//! `LiveLost` and `LiveEnded` events and by every new load; all transitions are in [`LivePlayback::reduce`].
//! `Lost` and `Ended` are forwarded to the live session as a lost channel (`Command::LiveLost`), which retunes.

/// Seconds behind the live edge up to which a channel counts as "at the edge" (a segment of jitter).
pub const EDGE_SLACK: f64 = 2.0;

/// Where a live channel stands.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LivePlayback {
    /// Opened, no live window reported yet.
    #[default]
    Tuning,
    /// Playing at the live edge.
    AtEdge,
    /// Playing behind the live edge by this many seconds.
    Behind {
        /// Seconds behind live.
        secs: f64,
    },
    /// The source stopped delivering; waits for a retune.
    Lost,
    /// The playlist ended; waits for a retune.
    Ended,
}

/// What can happen to a live channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiveEvent {
    /// A new load starts (first tune or retune).
    Load,
    /// The engine reported the live window; `behind` is the distance to the live edge in seconds.
    Window {
        /// Seconds behind live.
        behind: f64,
    },
    /// The source stopped delivering.
    Lost,
    /// The playlist ended.
    Ended,
}

impl LivePlayback {
    /// The next state. `Lost` and `Ended` ignore window reports (stale events of the old stream) until a new load.
    pub fn reduce(self, event: LiveEvent) -> Self {
        match (self, event) {
            (_, LiveEvent::Load) => Self::Tuning,
            (_, LiveEvent::Lost) => Self::Lost,
            (_, LiveEvent::Ended) => Self::Ended,
            (Self::Lost | Self::Ended, LiveEvent::Window { .. }) => self,
            (_, LiveEvent::Window { behind }) if !behind.is_finite() || behind < 0.0 => self,
            (_, LiveEvent::Window { behind }) if behind <= EDGE_SLACK => Self::AtEdge,
            (_, LiveEvent::Window { behind }) => Self::Behind { secs: behind },
        }
    }

    /// The word the shells show state by.
    pub fn is_lost(self) -> bool {
        matches!(self, Self::Lost | Self::Ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LiveEvent::{Load, Window};
    use LivePlayback::{AtEdge, Behind, Tuning};

    #[test]
    fn live_playback_transition_table() {
        let rows: [(LivePlayback, LiveEvent, LivePlayback); 14] = [
            (Tuning, Window { behind: 0.5 }, AtEdge),
            (Tuning, Window { behind: 30.0 }, Behind { secs: 30.0 }),
            (Tuning, LiveEvent::Lost, LivePlayback::Lost),
            (Tuning, LiveEvent::Ended, LivePlayback::Ended),
            (AtEdge, Window { behind: 10.0 }, Behind { secs: 10.0 }),
            (Behind { secs: 10.0 }, Window { behind: 1.0 }, AtEdge),
            (
                Behind { secs: 10.0 },
                Window { behind: 12.0 },
                Behind { secs: 12.0 },
            ),
            (AtEdge, Window { behind: f64::NAN }, AtEdge),
            (AtEdge, Window { behind: -3.0 }, AtEdge),
            (
                LivePlayback::Lost,
                Window { behind: 0.0 },
                LivePlayback::Lost,
            ),
            (
                LivePlayback::Ended,
                Window { behind: 0.0 },
                LivePlayback::Ended,
            ),
            (LivePlayback::Lost, Load, Tuning),
            (LivePlayback::Ended, Load, Tuning),
            (Behind { secs: 9.0 }, Load, Tuning),
        ];
        for (from, event, to) in rows {
            assert_eq!(from.reduce(event), to, "{from:?} + {event:?}");
        }
    }
}
