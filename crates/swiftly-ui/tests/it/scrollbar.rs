//! The overlay scroll bar of vertical scroll views: shows while scrolling or near the right edge, fades after about a
//! second, the thumb drags 1:1, a click in the track pages, and the bar never takes part of a finger scroll.

use swiftly_design::tokens::colour;
use swiftly_layout::{Align, Alignment, Axis, FlexFrame};
use swiftly_ui::components::color;
use swiftly_ui::harness::{Harness, Trace};
use swiftly_ui::{Cx, Env, Node, Ui};

#[derive(Clone, PartialEq)]
struct P;

/// A 390 x 800 window holding one vertical list of 40 rows of 50 pt.
fn list() -> Harness<P> {
    let view = |_: &P, _: &Env, _: &Cx| {
        let rows: Vec<Node> = (0..40)
            .map(|i| {
                Node::rect(color(colour::RAISED), 6.0)
                    .frame(Some(300.0), Some(50.0), Alignment::CENTER)
                    .key(i as u64)
            })
            .collect();
        let column = Node::vstack(Align::Start, Some(0.0), rows);
        Node::scroll(Axis::Vertical, None, column).flex_frame(FlexFrame {
            max_w: Some(f32::INFINITY),
            max_h: Some(f32::INFINITY),
            align: Some(Alignment::TOP_LEADING),
            ..FlexFrame::default()
        })
    };
    // The Mac table: the bar and its timing are the Mac's behaviour, whatever OS the test runs on.
    let mut ui = Ui::new(
        view,
        P,
        Env::new(
            swiftly_layout::Size::new(390.0, 800.0),
            2.0,
            swiftly_ui::Idiom::Desktop,
        ),
        Cx::deterministic(),
    );
    ui.set_scroll_tuning(swiftly_motion::ScrollTuning::for_os(
        swiftly_motion::Os::MacOs,
    ));
    Harness::new(ui)
}

#[test]
fn the_bar_shows_while_scrolling_and_fades_after_a_second() {
    let mut h = list();
    h.advance_to(300.0);
    assert!(
        h.ui.scroll_bar().is_some_and(|(_, a)| a == 0.0),
        "hidden at rest"
    );
    h.ui.wheel_scroll(200.0, 300.0, 0.0, -80.0, h.now);
    h.advance_to(h.now + 100.0);
    assert!(h.ui.scroll_bar().unwrap().1 > 0.99, "shown while scrolling");
    h.advance_to(h.now + 1000.0);
    assert!(
        h.ui.scroll_bar().unwrap().1 > 0.0,
        "still visible just after the first second"
    );
    h.advance_to(h.now + 1500.0);
    assert_eq!(h.ui.scroll_bar().unwrap().1, 0.0, "gone after the fade");
    assert!(!h.ui.needs_frame(), "no frames once it has faded");
}

#[test]
fn the_pointer_near_the_right_edge_does_not_wake_the_bar() {
    // reference is now Catalyst build 61: its scroll views hide the indicators (`.scrollIndicators(.hidden)`), a
    // pointer resting at the edge showed a grey thumb in the pictures; only a scroll shows the bar.
    let mut h = list();
    h.advance_to(300.0);
    let w = h.ui.env().size.w;
    h.ui.pointer_move(w - 6.0, 300.0, h.now);
    h.advance_to(h.now + 3000.0);
    assert_eq!(h.ui.scroll_bar().unwrap().1, 0.0, "pointer alone: no bar");
}

#[test]
fn dragging_the_thumb_moves_the_page_in_proportion() {
    let mut h = list();
    h.advance_to(300.0);
    let w = h.ui.env().size.w;
    h.ui.pointer_move(w - 6.0, 300.0, h.now);
    h.advance_to(h.now + 50.0);
    let (thumb, _) = h.ui.scroll_bar().unwrap();
    let (off0, max, view) = {
        let v = h.ui.scroll_offsets();
        (v[0], 0.0, v.len())
    };
    let _ = (max, view);
    let x = thumb.x + thumb.w / 2.0;
    let y0 = thumb.y + thumb.h / 2.0;
    h.play(
        &Trace::new()
            .down(h.now + 10.0, x, y0)
            .move_to(h.now + 30.0, x, y0 + 50.0)
            .move_to(h.now + 50.0, x, y0 + 100.0)
            .up(h.now + 60.0, x, y0 + 100.0),
    );
    let (t1, _) = h.ui.scroll_bar().unwrap();
    assert!(
        (t1.y - thumb.y - 100.0).abs() < 1.5,
        "thumb follows the pointer: {} -> {}",
        thumb.y,
        t1.y
    );
    assert!(
        h.ui.scroll_offsets()[0] > off0 + 100.0,
        "the page moved further than the thumb"
    );
    assert!(h.events.is_empty(), "no tap from a bar drag");
}

#[test]
fn a_click_in_the_track_pages_towards_the_click() {
    let mut h = list();
    h.advance_to(300.0);
    let w = h.ui.env().size.w;
    h.ui.pointer_move(w - 6.0, 600.0, h.now);
    h.advance_to(h.now + 50.0);
    let (thumb, _) = h.ui.scroll_bar().unwrap();
    let below = thumb.y + thumb.h + 60.0;
    h.play(&Trace::new().down(h.now + 10.0, thumb.x + 2.0, below).up(
        h.now + 40.0,
        thumb.x + 2.0,
        below,
    ));
    h.advance_to(h.now + 600.0);
    let o = h.ui.scroll_offsets()[0];
    let view = h.ui.env().size.h as f64;
    assert!(o > view * 0.5 && o < view, "paged by about one view: {o}");
}

#[test]
fn a_finger_beside_the_thumb_scrolls_instead_of_paging() {
    let mut h = list();
    h.advance_to(300.0);
    h.ui.wheel_scroll(200.0, 300.0, 0.0, -80.0, h.now);
    h.advance_to(h.now + 300.0);
    let (thumb, a) = h.ui.scroll_bar().unwrap();
    assert!(a > 0.5);
    let before = h.ui.scroll_offsets()[0];
    let x = thumb.x + 2.0;
    // Finger 400 pt below the thumb, dragged up 40 pt: the page moves about 40 pt, not a page.
    h.ui.pointer_leave(h.now);
    h.play(&Trace::new().drag(h.now + 10.0, 80.0, 8.0, (x, 700.0), (x, 660.0)));
    h.ui.touch_up(x, 660.0, h.now + 120.0);
    let moved = h.ui.scroll_offsets()[0] - before;
    assert!(
        moved > 10.0 && moved < 80.0,
        "finger moved the page by {moved}"
    );
}

#[test]
fn a_list_fades_only_at_the_end_where_it_goes_on() {
    let f = swiftly_ui::ScrollFade {
        ground: color(colour::RAISED),
        depth: 36.0,
        travel: 24.0,
    };
    assert_eq!(f.ends(0.0, 300.0), (0.0, 1.0), "at the top: only below");
    assert_eq!(f.ends(300.0, 300.0), (1.0, 0.0), "at the end: only above");
    assert_eq!(f.ends(150.0, 300.0), (1.0, 1.0));
    assert_eq!(f.ends(12.0, 300.0), (0.5, 1.0), "half way up to strength");
    assert_eq!(
        f.ends(0.0, 0.0),
        (0.0, 0.0),
        "a list that fits keeps clean ends"
    );
}

/// F-326: what floats over the foot of the window (the mini player of another device) never hides a page's last line: the page
/// scrolls that much further, and goes back when it is gone.
#[test]
fn a_page_scrolls_clear_of_what_floats_over_its_foot() {
    let mut h = list();
    h.advance_to(100.0);
    let end = |h: &mut Harness<P>| {
        for _ in 0..12 {
            h.ui.wheel_scroll(200.0, 400.0, 0.0, 400.0, h.now);
            h.advance_to(h.now + 400.0);
        }
        h.ui.scroll_offsets()[0]
    };
    // 40 rows of 50 in a window of 800.
    assert_eq!(end(&mut h).round(), 1200.0);
    let mut env = *h.ui.env();
    env.foot = 68.0;
    h.ui.set_env(env);
    assert_eq!(end(&mut h).round(), 1268.0);
    env.foot = 0.0;
    h.ui.set_env(env);
    h.advance_to(h.now + 1000.0);
    assert_eq!(end(&mut h).round(), 1200.0);
}

/// A window of 200 x 300 with a list of its own, in the middle over the same list on a shade that takes every click.
fn list_under_a_window() -> Harness<P> {
    let view = |_: &P, _: &Env, _: &Cx| {
        let rows = |key: &str| {
            let rows: Vec<Node> = (0..40)
                .map(|i| {
                    Node::rect(color(colour::RAISED), 6.0)
                        .frame(Some(100.0), Some(50.0), Alignment::CENTER)
                        .key(i as u64)
                })
                .collect();
            Node::scroll(
                Axis::Vertical,
                None,
                Node::vstack(Align::Start, Some(0.0), rows),
            )
            .key(key)
        };
        let all = Alignment::TOP_LEADING;
        let shade = Node::rect(color(colour::RAISED), 0.0)
            .frame(Some(390.0), Some(800.0), Alignment::CENTER)
            .on_tap_silent(swiftly_ui::Action::from("shade"));
        let window = rows("window")
            .frame(Some(200.0), Some(300.0), all)
            .on_tap_silent(swiftly_ui::Action::from("window"));
        Node::zstack(
            Alignment::CENTER,
            vec![
                rows("page").frame(Some(390.0), Some(800.0), all),
                shade,
                window,
            ],
        )
    };
    let env = Env::new(
        swiftly_layout::Size::new(390.0, 800.0),
        2.0,
        swiftly_ui::Idiom::Desktop,
    );
    Harness::new(Ui::new(view, P, env, Cx::deterministic()))
}

/// With the settings open, the scroll bar of the page behind them must not react to the pointer.
#[test]
fn a_bar_behind_a_window_is_out_of_reach() {
    let mut h = list_under_a_window();
    h.advance_to(300.0);
    // On the thumb of the page behind, then in its track.
    for (from, to) in [(20.0, 220.0), (700.0, 700.0)] {
        h.ui.pointer_move(384.0, from, h.now);
        h.advance_to(h.now + 50.0);
        h.play(
            &Trace::new()
                .down(h.now + 10.0, 384.0, from)
                .move_to(h.now + 30.0, 384.0, to)
                .up(h.now + 60.0, 384.0, to),
        );
        h.advance_to(h.now + 600.0);
        assert_eq!(h.ui.scroll_offsets(), [0.0, 0.0], "pressed at {from}");
    }
    assert!(!h.events.is_empty(), "the shade has the click");

    // The window's own bar goes on working: it ends at 295, and its thumb is at the top of 250.
    h.ui.pointer_move(289.0, 262.0, h.now);
    h.advance_to(h.now + 50.0);
    h.play(
        &Trace::new()
            .down(h.now + 10.0, 289.0, 262.0)
            .move_to(h.now + 30.0, 289.0, 362.0)
            .up(h.now + 60.0, 289.0, 362.0),
    );
    let offsets = h.ui.scroll_offsets();
    assert_eq!(
        offsets.iter().filter(|o| **o > 100.0).count(),
        1,
        "{offsets:?}"
    );
}

/// A pointer that rests on the edge of the page behind a window does not wake that bar: once the window is gone, a press
/// without a move finds no bar there.
#[test]
fn a_pointer_over_a_window_leaves_the_bar_behind_it_cold() {
    let view = |open: &bool, _: &Env, _: &Cx| {
        let rows = Node::lazy_stack(
            Axis::Vertical,
            0.0,
            40,
            swiftly_layout::Size::new(390.0, 50.0),
            0.0,
            0.0,
            |i| Node::rect(color(colour::RAISED), 6.0).key(i as u64),
        );
        let page = Node::scroll(Axis::Vertical, None, rows).key("page").frame(
            Some(390.0),
            Some(800.0),
            Alignment::TOP_LEADING,
        );
        let mut all = vec![page];
        if *open {
            all.push(
                Node::rect(color(colour::RAISED), 0.0)
                    .frame(Some(390.0), Some(800.0), Alignment::CENTER)
                    .on_tap_silent(swiftly_ui::Action::from("shade")),
            );
        }
        Node::zstack(Alignment::CENTER, all)
    };
    for open in [true, false] {
        let env = Env::new(
            swiftly_layout::Size::new(390.0, 800.0),
            2.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut h = Harness::new(Ui::new(view, open, env, Cx::deterministic()));
        h.advance_to(300.0);
        h.ui.pointer_move(384.0, 20.0, h.now);
        h.advance_to(h.now + 50.0);
        h.ui.set_parts(false);
        h.play(
            &Trace::new()
                .down(h.now + 10.0, 384.0, 20.0)
                .move_to(h.now + 30.0, 384.0, 220.0)
                .up(h.now + 60.0, 384.0, 220.0),
        );
        h.advance_to(h.now + 1000.0);
        let at = h.ui.scroll_offsets()[0];
        // The lazy list's own bar is in reach as soon as nothing lies over it.
        assert_eq!(at > 100.0, !open, "window open: {open}, page at {at}");
    }
}

/// A list inside a row of a lazy list: its bar is found and follows the pointer, the list around it stays.
#[test]
fn a_bar_inside_a_row_of_a_lazy_list_can_be_dragged() {
    let view = |_: &P, _: &Env, _: &Cx| {
        let rows = Node::lazy_stack(
            Axis::Vertical,
            0.0,
            6,
            swiftly_layout::Size::new(390.0, 400.0),
            0.0,
            0.0,
            |i| {
                let tall = Node::rect(color(colour::RAISED), 6.0)
                    .frame(Some(100.0), Some(2000.0), Alignment::CENTER)
                    .key(format!("tall:{i}").as_str());
                Node::scroll(Axis::Vertical, None, tall)
                    .key(i as u64)
                    .frame(Some(390.0), Some(400.0), Alignment::TOP_LEADING)
            },
        );
        Node::scroll(Axis::Vertical, None, rows)
    };
    let env = Env::new(
        swiftly_layout::Size::new(390.0, 800.0),
        2.0,
        swiftly_ui::Idiom::Desktop,
    );
    let mut h = Harness::new(Ui::new(view, P, env, Cx::deterministic()));
    h.advance_to(300.0);
    // In the second row, on the strip that its list shares with the one around it: the inner one wins.
    let row = |h: &Harness<P>| h.ui.frame_of("tall:1").expect("the second row")[1];
    let y = row(&h);
    h.ui.pointer_move(384.0, y + 20.0, h.now);
    h.play(
        &Trace::new()
            .down(h.now + 10.0, 384.0, y + 20.0)
            .move_to(h.now + 30.0, 384.0, y + 120.0)
            .up(h.now + 60.0, 384.0, y + 120.0),
    );
    assert!(row(&h) < y - 100.0, "the row's list follows: {}", row(&h));
    assert_eq!(h.ui.scroll_offsets()[0], 0.0, "the list around it stays");
}
