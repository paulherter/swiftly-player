//! The pointer rests on a sidebar row while a page is pushed over the base page, then jumps straight into the pushed page in
//! one move. The sidebar belongs to the base page's `Ui` and the pushed page is another one: the base page must be told the
//! pointer left, or its row keeps the hover fill (and any help tag; a row with its name in view has none).
#![allow(clippy::unwrap_used)]

use swiftly_desktop::a11y_bridge;
use swiftly_desktop::shell::Shell;
use swiftly_ui::{Cx, Idiom};

const STEP: f64 = 1000.0 / 60.0;
const SCALE: f32 = 1.5;

fn frames(s: &mut Shell, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
    }
}

fn row_centre_px(s: &mut Shell, label: &str) -> (f64, f64) {
    let (title, tree) = s.suite_mut().unwrap().a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label() == Some(label))
        .map(|(i, _)| i.0)
        .unwrap_or_else(|| panic!("no row {label}"));
    let &(x, y) = built.centres.get(&id).unwrap();
    (f64::from(x * SCALE), f64::from(y * SCALE))
}

#[test]
fn a_jump_from_a_sidebar_row_into_the_pushed_page_clears_the_row() {
    let mut s = Shell::new_suite((1920, 1200), SCALE, Cx::deterministic(), Idiom::Desktop);
    let mut now = 0.0;
    frames(&mut s, &mut now, 600.0);
    let (x, y) = row_centre_px(&mut s, "Filme");
    for i in 0..6 {
        now += STEP;
        s.cursor_moved((x - 40.0 + f64::from(i) * 8.0, y), now);
        let _ = s.frame(now);
    }
    s.cursor_moved((x, y), now);
    frames(&mut s, &mut now, 900.0);
    assert!(
        s.suite_mut().unwrap().home_highlight("tab:1") > 0.9,
        "the row under the pointer is filled"
    );
    assert!(s.suite_mut().unwrap().open_settings(now));
    frames(&mut s, &mut now, 700.0);
    // One move, from the row to the middle of the pushed page.
    now += STEP;
    s.cursor_moved((1200.0, 600.0), now);
    frames(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().base_tooltip(now), None);
    assert_eq!(
        s.suite_mut().unwrap().home_highlight("tab:1"),
        0.0,
        "the base page was told the pointer left"
    );
}
