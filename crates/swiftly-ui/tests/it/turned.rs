//! `Node::turned` is SwiftUI's `rotationEffect`: the picture turns about its anchor and glides to a new angle.
#![allow(clippy::unwrap_used)]

use swiftly_layout::{Alignment, Size};
use swiftly_render::Color;
use swiftly_ui::{Cx, Env, Idiom, Motion, Node, Ui};

fn ui(motion: Motion) -> Ui<f32> {
    Ui::new(
        move |deg: &f32, _: &Env, _: &Cx| {
            Node::rect(Color::WHITE, 0.0)
                .frame(Some(20.0), Some(40.0), Alignment::CENTER)
                .scaled(1.0, motion)
                .turned(*deg, 0.5, 1.0)
                .frame(Some(200.0), Some(200.0), Alignment::CENTER)
        },
        0.0,
        Env::new(Size::new(200.0, 200.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
    )
}

#[test]
fn a_quarter_turn_about_the_foot_lays_the_card_to_the_right() {
    let mut u = ui(Motion::Instant);
    let up = u.frame(0.0);
    assert_eq!(up.quads()[0].turn, 0.0);
    u.set_parts(90.0);
    let list = u.frame(1000.0);
    let b = list.quads()[0].turned_bounds();
    // The foot of the card is (100, 120): it now reaches 40 to the right of it, 10 above and below.
    for (is, want) in [(b.x, 100.0), (b.y, 110.0), (b.w, 40.0), (b.h, 20.0)] {
        assert!((is - want).abs() < 0.01, "{b:?}");
    }
}

#[test]
fn a_new_angle_is_reached_with_the_motion() {
    let mut u = ui(swiftly_ui::feel::reveal());
    // The motion starts at the time of the last frame.
    u.frame(1000.0);
    u.set_parts(40.0);
    u.frame(1000.0);
    let mid = u.frame(1050.0).quads()[0].turn.to_degrees();
    assert!(mid > 0.5 && mid < 39.5, "on its way: {mid}");
    let end = u.frame(4000.0).quads()[0].turn.to_degrees();
    assert!((end - 40.0).abs() < 0.01, "arrived: {end}");
}
