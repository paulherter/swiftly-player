//! F-86: the pointer and the controls stay away while the mouse rests, in the states a viewer gets into: a channel instead
//! of a film, after a menu, after a pause, and after the pointer was out of the window (another window in front).
#![allow(clippy::unwrap_used)]

use swiftly_desktop::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{Phase, PlayerIntent, PlayerLayer, Stall};

const FRAME_MS: f64 = 1000.0 / 60.0;
const AT: (f32, f32) = (500.0, 300.0);

/// A player whose mouse has just moved, one second in.
fn player(scenario: PlayerScenario) -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), scenario, 0.0);
    let mut now = 0.0;
    run(&mut s, &mut now, 1000.0);
    s.pointer_move(AT.0, AT.1, now);
    run(&mut s, &mut now, 100.0);
    assert!(s.vm().controls().visible);
    assert!(!s.cursor_hidden());
    (s, now)
}

fn run(s: &mut PlayerScreen, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += FRAME_MS;
        let _ = s.frame(*now);
    }
}

/// Six seconds in which the window repeats the pointer's place, as it does when what lies under it changes.
fn rest(s: &mut PlayerScreen, now: &mut f64) {
    for _ in 0..12 {
        s.pointer_move(AT.0, AT.1, *now);
        run(s, now, 500.0);
    }
}

fn gone(s: &PlayerScreen, when: &str) {
    assert_eq!(s.vm().transport().phase, Phase::Playing, "{when}");
    assert!(!s.vm().controls().visible, "{when}: the controls stand");
    assert!(s.cursor_hidden(), "{when}: the pointer stands");
}

#[test]
fn a_channel_hides_them_like_a_film() {
    let (mut s, mut now) = player(PlayerScenario::LiveChannel);
    rest(&mut s, &mut now);
    gone(&s, "channel");
}

#[test]
fn they_stay_with_an_open_menu_and_go_after_it() {
    let (mut s, mut now) = player(PlayerScenario::Playing);
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Tracks)), now);
    rest(&mut s, &mut now);
    assert!(!s.cursor_hidden(), "a menu needs the pointer");
    s.send_intent(PlayerIntent::Layer(None), now);
    rest(&mut s, &mut now);
    gone(&s, "after the menu");
}

#[test]
fn they_stay_in_a_pause_and_go_after_it() {
    let (mut s, mut now) = player(PlayerScenario::Playing);
    assert!(s.key(PlayerKey::Space, now));
    rest(&mut s, &mut now);
    assert_eq!(s.vm().transport().phase, Phase::Paused);
    assert!(s.vm().controls().visible, "a pause keeps the controls");
    assert!(!s.cursor_hidden());
    assert!(s.key(PlayerKey::Space, now));
    rest(&mut s, &mut now);
    gone(&s, "after the pause");
}

#[test]
fn they_go_after_the_pointer_was_out_of_the_window() {
    let (mut s, mut now) = player(PlayerScenario::Playing);
    s.pointer_leave(now);
    run(&mut s, &mut now, 1000.0);
    rest(&mut s, &mut now);
    gone(&s, "back in the window");
}

/// A stream that stalls brings no pointer over the picture: the film still runs, as in the Mac app.
#[test]
fn they_stay_away_while_the_stream_stalls() {
    for scenario in [PlayerScenario::Playing, PlayerScenario::LiveChannel] {
        let (mut s, mut now) = player(scenario);
        rest(&mut s, &mut now);
        gone(&s, "before the stall");
        s.engine_event(EngineEvent::State(EngineState::Loading), now);
        run(&mut s, &mut now, 1000.0);
        assert_eq!(s.vm().transport().phase, Phase::Waiting(Stall::Loader));
        assert!(s.cursor_hidden(), "the loader brings no pointer");
        for _ in 0..2 {
            rest(&mut s, &mut now);
        }
        assert_eq!(s.vm().transport().phase, Phase::Waiting(Stall::Hint));
        assert!(s.cursor_hidden(), "nor does the hint");
        // A movement shows both, and they go again while it still stalls.
        s.pointer_move(AT.0 + 40.0, AT.1, now);
        run(&mut s, &mut now, 100.0);
        assert!(s.vm().controls().visible && !s.cursor_hidden());
        for _ in 0..12 {
            s.pointer_move(AT.0 + 40.0, AT.1, now);
            run(&mut s, &mut now, 500.0);
        }
        assert!(!s.vm().controls().visible && s.cursor_hidden());
        s.engine_event(EngineEvent::State(EngineState::Playing), now);
        run(&mut s, &mut now, 100.0);
        gone(&s, "after the stall");
    }
}
