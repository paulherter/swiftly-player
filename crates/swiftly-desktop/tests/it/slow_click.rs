//! A slow click is still a click. A machine that draws slowly, or a hand that rests on the button, holds a press longer than
//! half a second; "Abspielen" of a title with several versions and every tile then opened their menu and the click was lost.
//! The menu on a long press belongs to fingers, the mouse has its right button.

use swiftly_desktop::shell::Shell;
use swiftly_ui::{Cx, Idiom};

fn run(s: &mut Shell, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += 1000.0 / 60.0;
        let _ = s.frame(*now);
    }
}

fn app() -> (Shell, f64) {
    let mut s = Shell::new_suite((1280, 800), 1.0, Cx::deterministic(), Idiom::Desktop);
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    // Start's first row plays at once, so the title pages are opened from Movies.
    assert!(s.suite_mut().is_some_and(|s| s.goto_tab(1, now)));
    run(&mut s, &mut now, 600.0);
    (s, now)
}

/// A point on a tile of Movies: the first of a grid of points where a quick click opens a title.
fn tile() -> (f64, f64) {
    for y in 0..14 {
        for x in 0..14 {
            let p = (384.0 + 64.0 * f64::from(x), 200.0 + 40.0 * f64::from(y));
            let (mut s, mut now) = app();
            s.cursor_moved(p, now);
            s.primary_button(true, now);
            s.primary_button(false, now + 40.0);
            now += 40.0;
            if title_opens(&mut s, &mut now) {
                return p;
            }
        }
    }
    panic!("no tile opens a title");
}

fn title_opens(s: &mut Shell, now: &mut f64) -> bool {
    run(s, now, 600.0);
    s.suite_mut().is_some_and(|s| s.title_open())
}

#[test]
fn a_mouse_button_held_on_a_tile_opens_the_title() {
    let tile = tile();
    for held in [60.0, 800.0, 3000.0] {
        let (mut s, mut now) = app();
        s.cursor_moved(tile, now);
        s.primary_button(true, now);
        run(&mut s, &mut now, held);
        s.primary_button(false, now);
        assert!(title_opens(&mut s, &mut now), "held for {held} ms");
    }
}

#[test]
fn a_finger_held_on_a_tile_still_opens_its_menu() {
    let tile = tile();
    let (mut s, mut now) = app();
    // A mouse press before it (dropped when the mouse leaves the window) must not count for the finger.
    s.cursor_moved(tile, now);
    s.primary_button(true, now);
    s.cursor_left(now);
    s.finger(0, tile, now);
    run(&mut s, &mut now, 800.0);
    s.finger(2, tile, now);
    assert!(!title_opens(&mut s, &mut now), "the long press is no tap");
    // A short tap of the finger opens the title.
    let (mut s, mut now) = app();
    s.finger(0, tile, now);
    run(&mut s, &mut now, 60.0);
    s.finger(2, tile, now);
    assert!(title_opens(&mut s, &mut now));
}
