//! The intros before a film: which one runs, when it is over, and the film that waits behind them. The suite opens the
//! screens; this only decides.

use std::collections::VecDeque;

use crate::live_play::Prepared;
use swiftly_vm::{IntroPatience, Phase, PlayerSpec, TransportPart};

/// How far from its end a closed intro counts as played out (the skip pill lands there too).
const END_SECONDS: f64 = 1.5;

/// What the running intro came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// It plays, loads or is paused.
    Runs,
    /// Played out, skipped, failed or given up: the next one, or the film.
    Over,
    /// The viewer closed the player: no film either.
    Left,
}

pub struct IntroRun {
    clips: VecDeque<PlayerSpec>,
    film: Prepared,
    /// Counts from the first look at the open screen: opening the engine can take seconds itself.
    patience: Option<IntroPatience>,
}

impl IntroRun {
    pub fn new(clips: Vec<PlayerSpec>, film: Prepared) -> Self {
        Self {
            clips: clips.into(),
            film,
            patience: None,
        }
    }

    pub fn next(&mut self) -> Option<PlayerSpec> {
        self.patience = None;
        self.clips.pop_front()
    }

    pub fn into_film(self) -> Prepared {
        self.film
    }

    pub fn step(&mut self, t: &TransportPart, closed: bool, now: f64) -> Step {
        let patience = self.patience.get_or_insert_with(|| IntroPatience::new(now));
        step(patience, t, closed, now)
    }
}

fn step(patience: &mut IntroPatience, t: &TransportPart, closed: bool, now: f64) -> Step {
    let played_out =
        t.phase == Phase::Ended || (t.duration > 0.0 && t.position >= t.duration - END_SECONDS);
    if closed && !played_out {
        return Step::Left;
    }
    let given_up = patience.is_over(t.position, now, t.phase == Phase::Paused);
    if closed || t.phase == Phase::Ended || t.phase == Phase::Failed || given_up {
        return Step::Over;
    }
    Step::Runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(phase: Phase, position: f64) -> TransportPart {
        TransportPart {
            phase,
            position,
            duration: 16.0,
            running: phase == Phase::Playing,
            leap: None,
            buffering: false,
            tempo: 1.0,
            holding: false,
            picture_shown: true,
            chapter: None,
            hint: None,
            error: None,
            failure: None,
            subtitle: None,
            pip: (false, false),
            small_window: None,
            live: None,
        }
    }

    fn after(t: &TransportPart, closed: bool, now: f64) -> Step {
        step(&mut IntroPatience::new(0.0), t, closed, now)
    }

    #[test]
    fn the_end_and_a_failure_lead_on() {
        assert_eq!(after(&at(Phase::Playing, 5.0), false, 1.0), Step::Runs);
        assert_eq!(after(&at(Phase::Ended, 16.0), true, 1.0), Step::Over);
        assert_eq!(after(&at(Phase::Failed, 0.0), false, 1.0), Step::Over);
    }

    #[test]
    fn closing_an_intro_leaves_the_film_too() {
        assert_eq!(after(&at(Phase::Playing, 5.0), true, 1.0), Step::Left);
    }

    #[test]
    fn a_stalled_intro_is_given_up_but_a_paused_one_waits() {
        assert_eq!(after(&at(Phase::Loading, 0.0), false, 11.0), Step::Over);
        assert_eq!(after(&at(Phase::Paused, 0.0), false, 11.0), Step::Runs);
    }
}
