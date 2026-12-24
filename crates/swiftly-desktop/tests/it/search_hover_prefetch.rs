//! A result of the search page that the pointer rests on for 150 ms is reported, so the shell fetches its title ahead
//! (as the Start tiles do): a series opened from the search then starts from the whole title, not cold.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::browse::Scenario;
use swiftly_desktop::search_screen::SearchScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

#[test]
fn a_result_at_rest_is_reported_for_prefetch() {
    let mut s = SearchScreen::new(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        Scenario::Ready,
        &[],
    );
    let mut now = 0.0;
    for _ in 0..10 {
        now += 16.0;
        let _ = s.frame(now);
    }
    s.type_text("Nord");
    std::thread::sleep(std::time::Duration::from_millis(50));
    SearchScreen::settle(s.vm());
    for _ in 0..20 {
        now += 16.0;
        let _ = s.frame(now);
    }
    let first = s
        .vm()
        .results()
        .groups
        .iter()
        .flat_map(|g| g.tiles.iter())
        .next()
        .map(|t| t.id.clone())
        .expect("the search has results");
    let f = (0..4)
        .find_map(|i| s.frame_of(&format!("h:{i}")))
        .expect("a result tile is on screen");
    s.pointer_move(f[0] + f[2] / 2.0, f[1] + 30.0, now);
    assert!(s.take_rested().is_empty(), "nothing at rest yet");
    for _ in 0..30 {
        now += 16.0;
        let _ = s.frame(now);
    }
    let rested = s.take_rested();
    assert!(!rested.is_empty(), "the rested result is reported");
    assert!(rested.contains(&first) || rested.len() == 1, "{rested:?}");
}
