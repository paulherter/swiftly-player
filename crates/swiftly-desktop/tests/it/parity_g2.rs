//! Shell, sidebar and Start parity with the Mac app (g2): the "Meins" rows follow their settings, the genre chips are a
//! scrolling paging rail, "Alle ›" is one button over the whole heading row, and the server-down text names the server.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn screen() -> HomeScreen {
    let mut s = HomeScreen::new(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        Scenario::Ready,
    );
    let mut t = 0.0;
    for _ in 0..40 {
        t += 16.0;
        let _ = s.frame(t);
    }
    s
}

fn labels(s: &HomeScreen) -> Vec<String> {
    s.a11y_nodes().into_iter().map(|n| n.label).collect()
}

#[test]
fn the_watchlist_follows_its_setting_and_downloads_have_no_row() {
    for (watchlist, downloads) in [(true, true), (true, false), (false, true), (false, false)] {
        swiftly_desktop::desk::set_mine(watchlist, downloads);
        let visible = labels(&screen());
        assert_eq!(
            visible.iter().any(|label| label == "Merkliste"),
            watchlist,
            "the sidebar's watchlist follows its setting: {visible:?}"
        );
        // `Sidebar.padBar` (`StylePlayer.swift`): "Downloads is a row in the profile".
        assert!(
            !visible.iter().any(|label| label == "Downloads"),
            "the sidebar has no Downloads row: {visible:?}"
        );
    }
    swiftly_desktop::desk::set_mine(true, true);
}

#[test]
fn the_new_arrivals_row_has_no_all_link_but_the_split_rows_do() {
    let s = screen();
    let rails = s.vm().rails();
    assert!(!rails.rails.is_empty());
    let names = labels(&s);
    for r in &rails.rails {
        let has = names
            .iter()
            .any(|l| *l == format!("Alle anzeigen: {}", r.title));
        let split = matches!(
            r.kind,
            swiftly_vm::RailKind::NewMovies | swiftly_vm::RailKind::NewSeries
        );
        assert_eq!(has, split || r.is_library(), "link of {}", r.id);
    }
}
