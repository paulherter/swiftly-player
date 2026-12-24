//! The offer at the foot of the sidebar is the Mac app's `OfferingBadge` (`StylePlayer.swift` `Sidebar.padBar`,
//! `SharedViews.swift`): a glyph in a slot of 44, a counter from two entries, its words for the screen reader only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::desk::{self, Offer};
use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn with_offer(title: &str, under: &str, count: usize) -> HomeScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    desk::set_offer(Some(Offer {
        symbol: "television".into(),
        title: title.into(),
        under: under.into(),
        count,
    }));
    let mut s = HomeScreen::new(env, Cx::deterministic(), Scenario::Ready);
    for i in 0..4 {
        let _ = s.frame(f64::from(i) * 16.0);
    }
    desk::set_offer(None);
    s
}

#[test]
fn the_offer_is_a_44_slot_at_the_foot_of_the_sidebar_with_a_counter_from_two() {
    for (title, under, count) in [
        ("Hier weiterschauen", "Sommerregen", 1),
        ("Gemeinsam schauen", "Filmabend", 1),
        (
            "Hier weiterschauen",
            "Eine sehr lange Überschrift eines Films, die nicht passt",
            1,
        ),
        ("Läuft gerade", "Sommerregen, Nordlicht", 2),
    ] {
        let s = with_offer(title, under, count);
        let f = s.frame_of("go:offer").expect("the offer is on the sidebar");
        assert!(
            f[0].abs() < 0.5 && (f[2] - 44.0).abs() < 0.5 && (f[3] - 44.0).abs() < 0.5,
            "{title}: the slot is {f:?}"
        );
        assert!(
            (f[1] + f[3] + 12.0 - 800.0).abs() < 0.5,
            "{title}: 12 stay free under the slot, it is {f:?}"
        );
        assert_eq!(
            s.frame_of("offer-count").is_some(),
            count > 1,
            "{title}: the counter shows from two entries"
        );
        assert!(
            s.a11y_nodes()
                .iter()
                .any(|n| n.label == title && n.value.as_deref() == Some(under)),
            "{title}: the offer is named for the screen reader"
        );
    }
}
