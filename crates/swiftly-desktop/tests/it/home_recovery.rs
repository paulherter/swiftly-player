//! Start whose server is silent asks again by itself, as the library pages do, and only while someone looks at it (F-341).

use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn start(scenario: Scenario) -> HomeScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    HomeScreen::new(env, Cx::deterministic(), scenario)
}

/// Frames until `to`, one every 100 ms: the button of the notice has to stand in every one of them, a try or not.
fn quiet_until(s: &mut HomeScreen, now: &mut f64, to: f64) {
    while *now < to {
        *now += 100.0;
        let _ = s.frame(*now);
        assert!(s.frame_of("retry").is_some(), "blinked at {now} ms");
    }
}

#[test]
fn a_silent_start_asks_again_with_growing_pauses_and_the_notice_stays() {
    let mut s = start(Scenario::Offline);
    let mut now = 0.0;
    let _ = s.frame(now);
    quiet_until(&mut s, &mut now, 2_800.0);
    assert_eq!(s.auto_retries(), 0, "not before 3 s");
    quiet_until(&mut s, &mut now, 3_500.0);
    assert_eq!(s.auto_retries(), 1);
    quiet_until(&mut s, &mut now, 8_500.0);
    assert_eq!(s.auto_retries(), 1, "the second pause is 6 s");
    quiet_until(&mut s, &mut now, 9_800.0);
    assert_eq!(s.auto_retries(), 2);
    quiet_until(&mut s, &mut now, 22_000.0);
    assert_eq!(s.auto_retries(), 3, "then 12 s");
    assert_eq!(s.refreshes(), 0, "nobody pressed");
}

#[test]
fn nobody_looks_nobody_asks_and_coming_back_starts_over() {
    let mut s = start(Scenario::Offline);
    let mut now = 0.0;
    let _ = s.frame(now);
    quiet_until(&mut s, &mut now, 2_000.0);
    s.set_front(false);
    quiet_until(&mut s, &mut now, 60_000.0);
    assert_eq!(s.auto_retries(), 0);
    s.set_front(true);
    quiet_until(&mut s, &mut now, 62_500.0);
    assert_eq!(s.auto_retries(), 0, "3 s from the return");
    quiet_until(&mut s, &mut now, 63_500.0);
    assert_eq!(s.auto_retries(), 1);
}

#[test]
fn a_start_with_rows_never_asks_by_itself() {
    let mut s = start(Scenario::Ready);
    for t in 0..40 {
        let _ = s.frame(f64::from(t) * 1000.0);
    }
    assert_eq!(s.auto_retries(), 0);
}
