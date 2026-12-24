//! A double click in a text field takes the word under the pointer, through the app's real pointer path. Before, no field of
//! the app did: every click only set the caret.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

use swiftly_desktop::suite::Suite;

fn settle(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += 1000.0 / 60.0;
        let _ = s.frame(*now);
    }
}

fn click(s: &mut Suite, now: &mut f64, [x, y]: [f32; 2]) {
    s.touch_down(x, y, *now);
    // A hand is never quite still.
    s.touch_move(x + 1.0, y, *now + 10.0);
    *now += 60.0;
    s.touch_up(x + 1.0, y, *now);
    settle(s, now, 90.0);
}

fn double_click(s: &mut Suite, now: &mut f64, at: usize) {
    let (_, spot) = s.front_field_text(at).expect("a field has the keyboard");
    click(s, now, spot);
    click(s, now, spot);
}

fn shown(s: &Suite) -> String {
    s.front_field_text(0).expect("a field has the keyboard").0
}

fn app() -> (Suite, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    settle(&mut s, &mut now, 200.0);
    (s, now)
}

/// Types three words, double clicks the middle one and types over it.
fn the_word_goes(s: &mut Suite, now: &mut f64) {
    s.type_text("nord big licht");
    settle(s, now, 700.0);
    assert_eq!(shown(s), "nord big licht");
    double_click(s, now, 6);
    s.type_text("X");
    settle(s, now, 100.0);
    assert_eq!(shown(s), "nord X licht", "the double click took the word");
}

fn tap(s: &mut Suite, now: &mut f64, key: &str) {
    let f = s
        .top_frame_of(key)
        .unwrap_or_else(|| panic!("no control {key}"));
    click(s, now, [f[0] + f[2] * 0.5, f[1] + f[3] * 0.5]);
    settle(s, now, 700.0);
}

#[test]
fn a_double_click_takes_the_word_in_the_search_field() {
    let (mut s, mut now) = app();
    assert!(s.run_command("cmd.search", now));
    settle(&mut s, &mut now, 700.0);
    the_word_goes(&mut s, &mut now);
}

#[test]
fn two_slow_clicks_only_set_the_caret() {
    let (mut s, mut now) = app();
    assert!(s.run_command("cmd.search", now));
    settle(&mut s, &mut now, 700.0);
    s.type_text("nord big licht");
    settle(&mut s, &mut now, 700.0);
    // On a wide letter: one point of tremble is no selection there.
    let (_, spot) = s.front_field_text(5).expect("the search field");
    click(&mut s, &mut now, spot);
    settle(&mut s, &mut now, 600.0);
    click(&mut s, &mut now, spot);
    s.type_text("X");
    settle(&mut s, &mut now, 100.0);
    assert_eq!(shown(&s).len(), "nord big licht".len() + 1);
}

#[test]
fn a_double_click_takes_the_word_in_the_sign_in_fields_and_all_of_a_masked_one() {
    let (mut s, mut now) = app();
    assert!(s.open_settings(now));
    settle(&mut s, &mut now, 1500.0);
    tap(&mut s, &mut now, "go:server");
    tap(&mut s, &mut now, "kind:0");
    the_word_goes(&mut s, &mut now);
    tap(&mut s, &mut now, "adv:toggle");
    tap(&mut s, &mut now, "adv:add");
    tap(&mut s, &mut now, "field:hn0");
    the_word_goes(&mut s, &mut now);
    tap(&mut s, &mut now, "field:hv0");
    s.type_text("two words");
    settle(&mut s, &mut now, 700.0);
    // The index counts the bullets, three bytes each.
    double_click(&mut s, &mut now, 6);
    s.type_text("X");
    settle(&mut s, &mut now, 100.0);
    assert_eq!(
        shown(&s),
        "\u{2022}",
        "a masked field gives no word borders away"
    );
}
