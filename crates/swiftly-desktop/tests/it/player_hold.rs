//! Hold on the picture (desktop): the primary button held about half a second on the bare picture runs the engine at 2x
//! and shows the "2×" label; the release goes back to the chosen speed and is no click (no controls, no double click).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::player_screen::{HOLD_AFTER, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{Phase, PlayerIntent, PlayerLayer};

const FRAME_MS: f64 = 1000.0 / 60.0;
/// A point of the bare picture, away from every control.
const BARE: (f32, f32) = (300.0, 420.0);

fn player() -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let _ = s.frame(0.0);
    let mut now = 0.0;
    run(&mut s, &mut now, 1000.0);
    (s, now)
}

fn run(s: &mut PlayerScreen, now: &mut f64, ms: f64) {
    let to = *now + ms;
    while *now + FRAME_MS < to {
        *now += FRAME_MS;
        let _ = s.frame(*now);
    }
    *now = to;
    let _ = s.frame(to);
}

fn rates(s: &PlayerScreen) -> Vec<String> {
    s.engine_calls()
        .into_iter()
        .filter(|c| c.starts_with("rate "))
        .collect()
}

#[test]
fn hold_runs_at_2x_and_the_release_goes_back_and_is_no_click() {
    let (mut s, mut now) = player();
    assert_eq!(s.vm().transport().phase, Phase::Playing);
    s.touch_down(BARE.0, BARE.1, now);
    run(&mut s, &mut now, HOLD_AFTER * 1000.0 - 100.0);
    assert!(!s.vm().transport().holding, "not before the delay");
    run(&mut s, &mut now, 200.0);
    assert!(s.vm().transport().holding);
    assert_eq!(rates(&s), vec!["rate 2"]);
    assert_eq!(
        s.vm().transport().tempo,
        1.0,
        "the chosen speed is untouched"
    );

    s.touch_up(BARE.0, BARE.1, now);
    assert!(!s.vm().transport().holding);
    assert_eq!(rates(&s), vec!["rate 2", "rate 1"]);

    // The release was no click: a single click right after it is a first click, not the second of a double click.
    run(&mut s, &mut now, 50.0);
    s.touch_down(BARE.0, BARE.1, now);
    s.touch_up(BARE.0, BARE.1, now + 40.0);
    assert!(
        !s.take_fullscreen_request(),
        "hold release + click is no double click"
    );
    // Two plain clicks still toggle fullscreen.
    run(&mut s, &mut now, 100.0);
    s.touch_down(BARE.0, BARE.1, now);
    s.touch_up(BARE.0, BARE.1, now + 40.0);
    assert!(
        s.take_fullscreen_request(),
        "a real double click is unchanged"
    );
}

#[test]
fn a_short_press_a_move_a_pause_and_a_panel_do_not_start_it() {
    // A click: no hold, and it is a click (two of them are a double click).
    let (mut s, mut now) = player();
    s.touch_down(BARE.0, BARE.1, now);
    s.touch_up(BARE.0, BARE.1, now + 100.0);
    now += 150.0;
    s.touch_down(BARE.0, BARE.1, now);
    s.touch_up(BARE.0, BARE.1, now + 100.0);
    assert!(s.take_fullscreen_request());
    assert!(rates(&s).is_empty());

    // A move past the slop cancels the arm: a window drag, never a hold.
    let (mut s, mut now) = player();
    s.touch_down(BARE.0, BARE.1, now);
    s.touch_move(BARE.0 + 12.0, BARE.1, now + 50.0);
    run(&mut s, &mut now, 800.0);
    assert!(!s.vm().transport().holding && rates(&s).is_empty());
    s.touch_up(BARE.0 + 12.0, BARE.1, now);

    // Paused: nothing to speed up, and the release is a normal click.
    let (mut s, mut now) = player();
    s.send_intent(PlayerIntent::TogglePlay, now);
    run(&mut s, &mut now, 300.0);
    assert_eq!(s.vm().transport().phase, Phase::Paused);
    s.touch_down(BARE.0, BARE.1, now);
    run(&mut s, &mut now, 800.0);
    assert!(!s.vm().transport().holding && rates(&s).is_empty());
    s.touch_up(BARE.0, BARE.1, now);

    // A panel open: the press is on the panel's own ground, no hold.
    let (mut s, mut now) = player();
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Settings)), now);
    run(&mut s, &mut now, 300.0);
    s.touch_down(BARE.0, BARE.1, now);
    run(&mut s, &mut now, 800.0);
    assert!(!s.vm().transport().holding && rates(&s).is_empty());
    s.touch_up(BARE.0, BARE.1, now);
}

#[test]
fn a_pause_a_panel_and_a_lost_focus_end_a_running_hold() {
    for end in ["pause", "panel", "cancel", "tempo"] {
        let (mut s, mut now) = player();
        s.touch_down(BARE.0, BARE.1, now);
        run(&mut s, &mut now, 700.0);
        assert!(s.vm().transport().holding, "{end}");
        match end {
            "pause" => s.send_intent(PlayerIntent::TogglePlay, now),
            "panel" => s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Settings)), now),
            "tempo" => s.send_intent(PlayerIntent::Tempo(1.5), now),
            _ => s.touch_cancel(now),
        }
        assert!(!s.vm().transport().holding, "{end}");
        let last = rates(&s).last().cloned().unwrap();
        assert_eq!(
            last,
            if end == "tempo" { "rate 1.5" } else { "rate 1" },
            "{end}"
        );
        // The release that follows is no click.
        s.touch_up(BARE.0, BARE.1, now + 20.0);
        assert!(!s.take_fullscreen_request(), "{end}");
    }
}

#[test]
fn nothing_starts_at_2x_already() {
    let (mut s, mut now) = player();
    s.send_intent(PlayerIntent::Tempo(2.0), now);
    s.touch_down(BARE.0, BARE.1, now);
    run(&mut s, &mut now, 800.0);
    assert!(!s.vm().transport().holding);
    assert_eq!(
        rates(&s),
        vec!["rate 2"],
        "only the chosen speed went to the engine"
    );
    s.touch_up(BARE.0, BARE.1, now);
    assert_eq!(rates(&s), vec!["rate 2"]);
}
