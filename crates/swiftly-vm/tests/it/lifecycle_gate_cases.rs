//! The cases of the deleted Swift `LifecyclePauseTests`, now against the core machine.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use swiftly_vm::lifecycle_gate::{AppState, Decision, Event, Gate, Phase};

fn left(state: AppState, playing: bool, kept_alive: bool, now: f64) -> Event {
    Event::Left {
        state,
        playing,
        kept_alive,
        now,
    }
}

/// Swift: inactiveOnlyDoesNothing.
#[test]
fn inactive_only_does_nothing_and_the_return_has_nothing_to_resume() {
    let mut g = Gate::new();
    assert_eq!(g.reduce(Event::Inactive), Decision::Nothing);
    assert_eq!(g.phase, Phase::Idle);
    assert_eq!(g.reduce(Event::Returned { now: 10.0 }), Decision::Nothing);
    assert_eq!(g.app, AppState::Active);
}

/// Swift: backgroundPausesAPlayingTitleAndTheReturnPlaysIt (Background, not Locked).
#[test]
fn background_pauses_a_playing_title_and_the_return_plays_it() {
    let mut g = Gate::new();
    assert_eq!(
        g.reduce(left(AppState::Background, true, false, 100.0)),
        Decision::Pause
    );
    assert!(g.app_paused());
    assert_eq!(
        g.reduce(Event::Returned { now: 130.0 }),
        Decision::Play { jump_back: 0.0 }
    );
    assert_eq!(g.phase, Phase::Idle);
}

/// Swift: pictureInPictureAndAirPlayKeepPlaying.
#[test]
fn picture_in_picture_or_airplay_keeps_playing_and_the_return_adds_nothing() {
    for state in [AppState::Background, AppState::Locked] {
        let mut g = Gate::new();
        assert_eq!(g.reduce(left(state, true, true, 100.0)), Decision::Nothing);
        assert!(!g.app_paused());
        assert_eq!(g.reduce(Event::Returned { now: 120.0 }), Decision::Nothing);
    }
}

/// Swift: pictureStartingAfterTheBackgroundResumes, second half.
#[test]
fn the_return_after_a_picture_in_picture_resume_adds_nothing() {
    let mut g = Gate::new();
    assert_eq!(
        g.reduce(left(AppState::Background, true, false, 100.0)),
        Decision::Pause
    );
    assert_eq!(
        g.reduce(Event::PictureStarted),
        Decision::Play { jump_back: 0.0 }
    );
    assert!(!g.app_paused());
    assert_eq!(g.reduce(Event::Returned { now: 110.0 }), Decision::Nothing);
}

/// Swift: aSecondBackgroundWhileAutoPausedDoesNotPauseTwice.
#[test]
fn a_second_background_while_app_paused_does_not_pause_twice_and_keeps_the_first_time() {
    let mut g = Gate::new();
    assert_eq!(
        g.reduce(left(AppState::Background, true, false, 100.0)),
        Decision::Pause
    );
    assert_eq!(
        g.reduce(left(AppState::Background, true, false, 500.0)),
        Decision::Nothing
    );
    assert_eq!(g.phase, Phase::AppPaused { since: 100.0 });
    assert_eq!(
        g.reduce(Event::Returned { now: 560.0 }),
        Decision::Play { jump_back: 0.0 }
    );
}

/// F-28: Notification Center or Control Center pulled down for a moment arrives as a background transition. The film
/// goes on where it stopped, glance after glance; it used to lose five seconds each time.
#[test]
fn a_glance_at_the_control_center_never_sets_the_film_back() {
    let mut g = Gate::new();
    let mut now = 100.0;
    for away in [1.0, 5.0, 40.0, 599.0] {
        g.reduce(Event::Inactive);
        assert_eq!(
            g.reduce(left(AppState::Background, true, false, now)),
            Decision::Pause
        );
        now += away;
        assert_eq!(
            g.reduce(Event::Returned { now }),
            Decision::Play { jump_back: 0.0 },
            "away for {away} s"
        );
    }
}
