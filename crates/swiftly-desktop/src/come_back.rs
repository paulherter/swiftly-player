//! A film whose stream broke off goes on by itself once its server answers again (F-651).
//!
//! The core gives a stream up that brings no picture for half a minute and leaves the rest to the viewer. A network that was
//! away for a minute and a half, or a server that started again, then needed a press on "Erneut versuchen". This says when the
//! app presses it itself: only while the server answers, with a growing gap between the tries, and not once the break is
//! [`LIMIT`] old, so that nothing starts to play in a room somebody left long ago.

/// Seconds after the break in which the film may go on by itself.
pub(crate) const LIMIT: f64 = 300.0;
/// Seconds to the second try; every further gap is twice as long, up to [`GAP_MOST`].
const GAP: f64 = 5.0;
const GAP_MOST: f64 = 60.0;
/// A break is over once the picture ran this many seconds: the next one counts anew.
const OVER: f64 = 30.0;
/// Seconds without a look that mean the computer slept: a break found then is as old as the last look before.
const SLEPT: f64 = 60.0;

/// What the player shows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The picture runs.
    Plays,
    /// The stream broke off and the viewer had not paused.
    Broken,
    /// Anything else (a pause, a load, the end).
    Other,
}

/// The break the film is in.
#[derive(Debug, Default)]
pub(crate) struct ComeBack {
    /// When it began (clock seconds).
    since: Option<f64>,
    tries: u32,
    /// No try before this.
    next: f64,
    /// Since when the picture runs again.
    runs: Option<f64>,
    looked: Option<f64>,
}

impl ComeBack {
    /// Whether to try again now. `answers`: the server of the film is not silent. `now`: seconds of the clock on the wall,
    /// which goes on while the computer sleeps.
    pub(crate) fn due(&mut self, shown: Shown, answers: bool, now: f64) -> bool {
        let last = self.looked.replace(now).unwrap_or(now);
        if now < last {
            // The clock was set back: the times kept say nothing any more.
            self.since = self.since.map(|_| now);
            self.next = now;
            self.runs = self.runs.map(|_| now);
        } else if now - last > SLEPT {
            self.since.get_or_insert(last);
            self.runs = None;
        }
        match shown {
            Shown::Plays => {
                if self.since.is_some() && now - *self.runs.get_or_insert(now) >= OVER {
                    *self = Self {
                        looked: self.looked,
                        ..Self::default()
                    };
                }
                false
            }
            Shown::Other => {
                self.runs = None;
                false
            }
            Shown::Broken => {
                self.runs = None;
                let since = *self.since.get_or_insert(now);
                if !answers || now < self.next || now - since > LIMIT {
                    return false;
                }
                self.next = now + (GAP * f64::from(1u32 << self.tries.min(8))).min(GAP_MOST);
                self.tries += 1;
                true
            }
        }
    }

    /// Whether a later look may still bring a try: the screen keeps looking meanwhile.
    pub(crate) fn waits(&self, now: f64) -> bool {
        self.since.is_some_and(|since| now - since <= LIMIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seconds of the tries in `length` seconds of a break that began at 0, `answers` telling when the server does.
    fn tries(c: &mut ComeBack, length: u32, answers: impl Fn(f64) -> bool) -> Vec<f64> {
        (0..=length)
            .map(f64::from)
            .filter(|t| c.due(Shown::Broken, answers(*t), *t))
            .collect()
    }

    #[test]
    fn it_waits_for_the_server_and_tries_at_once_when_it_answers() {
        assert_eq!(
            tries(&mut ComeBack::default(), 60, |t| t >= 25.0)[..2],
            [25.0, 30.0]
        );
        assert!(tries(&mut ComeBack::default(), 200, |_| false).is_empty());
    }

    #[test]
    fn the_gaps_grow_and_the_tries_end() {
        let mut c = ComeBack::default();
        let all = tries(&mut c, 900, |_| true);
        assert_eq!(all, [0.0, 5.0, 15.0, 35.0, 75.0, 135.0, 195.0, 255.0]);
        assert!(!c.waits(900.0));
        // A server that comes back after the limit starts nothing.
        assert!(tries(&mut ComeBack::default(), 900, |t| t > LIMIT).is_empty());
    }

    #[test]
    fn a_pause_starts_nothing_and_a_picture_that_runs_ends_the_break() {
        let mut c = ComeBack::default();
        assert!(!c.due(Shown::Other, true, 0.0));
        assert!(c.due(Shown::Broken, true, 1.0));
        // Two seconds of picture are no way out of the growing gaps.
        assert!(!c.due(Shown::Plays, true, 2.0));
        assert!(!c.due(Shown::Plays, true, 4.0));
        assert!(!c.due(Shown::Broken, true, 5.0));
        assert!(c.due(Shown::Broken, true, 6.0));
        for t in 7..=37 {
            assert!(!c.due(Shown::Plays, true, f64::from(t)));
        }
        assert!(!c.waits(38.0));
        assert!(c.due(Shown::Broken, true, 38.0), "a new break");
    }

    #[test]
    fn after_an_hour_of_sleep_only_the_button_plays() {
        let mut c = ComeBack::default();
        assert!(!c.due(Shown::Plays, true, 0.0));
        assert!(!c.due(Shown::Broken, true, 3600.0));
        // Set back, the clock keeps nobody waiting.
        let mut c = ComeBack::default();
        assert!(c.due(Shown::Broken, true, 5000.0));
        assert!(c.due(Shown::Broken, true, 100.0));
    }
}
