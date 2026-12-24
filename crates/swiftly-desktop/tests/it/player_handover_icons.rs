//! The hand-over menu lists every device with the icon of its kind, like the Mac's device rows.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn run(s: &mut PlayerScreen, now: f64, frames: u32) -> f64 {
    let mut t = now;
    for _ in 0..frames {
        t += 16.0;
        let _ = s.frame(t);
    }
    t
}

#[test]
fn every_device_row_of_the_handover_menu_has_its_icon() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(600.0, 500.0, now);
    now = run(&mut s, now, 30);
    let [x, y, w, h] = s.frame_of("handover").expect("no hand-over button");
    s.touch_down(x + w / 2.0, y + h / 2.0, now);
    s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    run(&mut s, now + 40.0, 60);
    let icon = s
        .frame_of("pm-device-icon")
        .expect("the demo's TV row has no device icon");
    assert!(icon[2] > 0.0 && icon[3] > 0.0);
}
