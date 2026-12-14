//! The live rule of the lifecycle gate (plan 4.2 rule 13): a channel is paused when the app leaves, and
//! after more than `RESUME_LIMIT` away it is stopped so the tuner is free; a short absence jumps back to
//! the live edge. Films decide exactly as before (the other test files).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use swiftly_vm::lifecycle_gate::{AppState, Decision, Event, Gate, Phase, RESUME_LIMIT};

fn left(playing: bool, kept_alive: bool, now: f64) -> Event {
    Event::Left {
        state: AppState::Background,
        playing,
        kept_alive,
        now,
    }
}

#[test]
fn a_short_absence_pauses_and_the_return_jumps_to_live() {
    let mut g = Gate::live();
    assert_eq!(g.reduce(left(true, false, 100.0)), Decision::Pause);
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + RESUME_LIMIT - 1.0
        }),
        Decision::Nothing
    );
    assert_eq!(
        g.reduce(Event::Returned {
            now: 100.0 + RESUME_LIMIT - 1.0
        }),
        Decision::JumpToLive
    );
    assert_eq!(g.phase, Phase::Idle);
}

#[test]
fn away_longer_than_the_limit_stops_once_and_frees_the_tuner() {
    let mut g = Gate::live();
    assert_eq!(g.reduce(left(true, false, 100.0)), Decision::Pause);
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + RESUME_LIMIT + 1.0
        }),
        Decision::Stop
    );
    // Said once: a later tick and the return add nothing.
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + RESUME_LIMIT + 60.0
        }),
        Decision::Nothing
    );
    assert_eq!(
        g.reduce(Event::Returned {
            now: 100.0 + RESUME_LIMIT + 90.0
        }),
        Decision::Nothing
    );
}

#[test]
fn a_long_absence_without_a_tick_stops_on_the_return() {
    // The device slept: no timer ran, the wall clock tells.
    let mut g = Gate::live();
    g.reduce(left(true, false, 100.0));
    assert_eq!(
        g.reduce(Event::Returned {
            now: 100.0 + RESUME_LIMIT + 1.0
        }),
        Decision::Stop
    );
}

#[test]
fn picture_in_picture_or_an_audio_route_keeps_the_channel_for_any_time() {
    let mut g = Gate::live();
    assert_eq!(g.reduce(left(true, true, 100.0)), Decision::Nothing);
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + 5.0 * RESUME_LIMIT
        }),
        Decision::Nothing
    );
    assert_eq!(
        g.reduce(Event::Returned {
            now: 100.0 + 5.0 * RESUME_LIMIT
        }),
        Decision::Nothing
    );
}

#[test]
fn a_press_cancels_the_stop() {
    let mut g = Gate::live();
    g.reduce(left(true, false, 100.0));
    g.reduce(Event::UserChose);
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + RESUME_LIMIT + 1.0
        }),
        Decision::Nothing
    );
}

#[test]
fn a_film_never_gets_a_stop_or_a_jump_to_live() {
    let mut g = Gate::new();
    assert_eq!(g.reduce(left(true, false, 100.0)), Decision::Pause);
    assert_eq!(
        g.reduce(Event::Tick {
            now: 100.0 + 10.0 * RESUME_LIMIT
        }),
        Decision::Nothing
    );
    assert_eq!(
        g.reduce(Event::Returned {
            now: 100.0 + 10.0 * RESUME_LIMIT
        }),
        Decision::Nothing
    );
    let mut g = Gate::new();
    g.reduce(left(true, false, 100.0));
    assert!(matches!(
        g.reduce(Event::Returned { now: 160.0 }),
        Decision::Play { .. }
    ));
}
