//! Class guard for u8-4, u8-5, u8-7, u8-8: whatever order lock, route, background and press events come in,
//! (1) the machine never answers "play" while the device is locked or the app is in the background (the only exception is
//! the Picture in Picture window, which is on screen, and never while locked), (2) a route lost while away never plays,
//! and (3) a pause the app made itself never resumes after `RESUME_LIMIT` of wall-clock time, whatever happened in between.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use proptest::prelude::*;
use swiftly_vm::lifecycle_gate::{AppState, Decision, Event, Gate, RESUME_LIMIT, Route};

fn event() -> impl Strategy<Value = (u8, bool, bool, bool, f64)> {
    // kind, playing, kept_alive, locked, seconds that pass before the event (0 to 3 days)
    (
        0u8..8,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        0.0f64..259_200.0,
    )
}

fn build(kind: u8, playing: bool, kept_alive: bool, locked: bool, now: f64) -> Event {
    match kind {
        0 => Event::Inactive,
        1 | 2 => Event::Left {
            state: if locked {
                AppState::Locked
            } else {
                AppState::Background
            },
            playing,
            kept_alive,
            now,
        },
        3 | 4 => Event::Returned { now },
        5 => Event::PictureStarted,
        6 => Event::RouteLost { now },
        _ => {
            if playing {
                Event::RouteSet(Route::AirPlay)
            } else {
                Event::UserChose
            }
        }
    }
}

proptest! {
    #[test]
    fn no_sequence_plays_sound_while_locked_and_an_app_pause_never_outlives_the_limit(
        steps in proptest::collection::vec(event(), 1..60)
    ) {
        let mut gate = Gate::new();
        let mut clock = 1_000_000.0;
        // When the app made its pause that is still pending (None once a press, a return or a lost route ended it).
        let mut pending: Option<f64> = None;
        for (kind, playing, kept_alive, locked, step) in steps {
            clock += step;
            let event = build(kind, playing, kept_alive, locked, clock);
            let before = gate;
            let decision = gate.reduce(event);
            if let Decision::Play { .. } = decision {
                prop_assert!(
                    gate.app != AppState::Locked,
                    "played while locked after {event:?} from {before:?}"
                );
                match event {
                    Event::RouteLost { .. } => prop_assert_eq!(gate.app, AppState::Active, "route lost played away from the screen"),
                    Event::Returned { now } => {
                        let since = pending.expect("a return only plays an app-made pause");
                        prop_assert!(now - since <= RESUME_LIMIT, "an app pause resumed after {} s", now - since);
                    }
                    Event::PictureStarted => prop_assert!(before.app_paused()),
                    other => prop_assert!(false, "{other:?} must never play"),
                }
            }
            match event {
                Event::Left { .. } if decision == Decision::Pause => pending = Some(clock),
                Event::Left { .. } | Event::Inactive | Event::RouteSet(_) => {}
                _ => pending = None,
            }
        }
    }
}
