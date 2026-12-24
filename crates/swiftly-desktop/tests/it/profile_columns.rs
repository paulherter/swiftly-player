//! The profile page keeps its two columns when the window is narrower than 964 points (the Mac's `HStack` of two
//! columns that shrink), and a really narrow window stacks them with the gap every other card has.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn profile(w: f32) -> SettingsScreen {
    let env = Env::new(Size::new(w, 900.0), 1.25, Idiom::Desktop);
    let mut s = SettingsScreen::new(env, Cx::deterministic(), false);
    let mut now = 0.0;
    for _ in 0..60 {
        now += 16.0;
        let _ = s.frame(now);
    }
    s
}

/// The desktop window cannot be narrower than this (`window_rules::MIN_SIZE`); the page was once checked at 800 and 480 points,
/// widths below it, where the list rows (356 points at least) do not fit their column any more.
const NARROWEST: f32 = swiftly_desktop::window_rules::MIN_SIZE.0 as f32;

#[test]
fn a_page_at_the_narrowest_window_keeps_two_columns() {
    let s = profile(NARROWEST);
    let left = s.frame_of("trow:wiedergabe").unwrap();
    let right = s.frame_of("go:signout").unwrap();
    assert!(
        right[0] >= left[0] + left[2] + 20.0,
        "the second column stands beside the first, not below it: {left:?} {right:?}"
    );
}

/// Changed with the Catalyst pass: the profile is a place with its list column beside the page (`PadProfile`, list at least 340);
/// it never stacks the page under the list, so a narrow window keeps them side by side (the page column is only narrower).
#[test]
fn a_page_at_the_narrowest_window_keeps_the_list_beside_the_page() {
    let s = profile(NARROWEST);
    let left = s.frame_of("trow:wiedergabe").unwrap();
    let right = s.frame_of("go:signout").unwrap();
    assert!(
        right[0] >= left[0] + left[2],
        "the page stands beside the list: {left:?} {right:?}"
    );
}
