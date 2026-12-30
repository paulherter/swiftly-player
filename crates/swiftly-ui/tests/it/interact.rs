//! Pointer interaction of the engine: hover, the press styles, secondary click, cursor, tooltip, disabled and selected,
//! wheel and keyboard scrolling, popover menus. Numbers are the app's (`swiftly_ui::feel`); goldens are written on first run
//! (`UPDATE_GOLDENS=1` rewrites them).

use crate::common;

use common::check_golden;
use swiftly_design::tokens::colour;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, Point, Rect};
use swiftly_motion::catalogue::Id;
use swiftly_render::{Color, QuadKind};
use swiftly_ui::components::color;
use swiftly_ui::feel;
use swiftly_ui::popover::{
    Anchor, DISMISS, MenuController, MenuEntry, MenuItem, MenuKey, MenuOutcome,
};
use swiftly_ui::shortcuts::ScrollKey;
use swiftly_ui::{Action, Cursor, Cx, Env, Idiom, NavKey, Node, PressStyle, Ui, UiEvent};

const CLEAR: Color = Color {
    r: 0.0627451,
    g: 0.0627451,
    b: 0.0627451,
    a: 1.0,
};

#[derive(Clone, PartialEq)]
struct Scene {
    menu: MenuController,
}

fn block(w: f32, h: f32, fill: Option<Color>) -> Node {
    match fill {
        Some(c) => Node::rect(c, 10.0).frame(Some(w), Some(h), Alignment::TOP_LEADING),
        None => Node::flexible().frame(Some(w), Some(h), Alignment::TOP_LEADING),
    }
}

fn view(scene: &Scene, env: &Env, cx: &Cx) -> Node {
    let raised = color(colour::RAISED);
    let tall = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![Node::rect(Color::new(0.2, 0.3, 0.5, 1.0), 0.0).frame(
            Some(300.0),
            Some(1000.0),
            Alignment::TOP_LEADING,
        )],
    );
    // Rows never overlap, so the layout is the hit map: padding 20, rows 16 apart.
    let row = |items: Vec<Node>| Node::hstack(Align::Start, Some(20.0), items);
    let items = vec![
        row(vec![
            block(120.0, 80.0, Some(raised))
                .hover_scale(feel::HOVER_TILE_SCALE)
                .on_hover("tile-hover")
                .on_hover_rest("tile-rest")
                .on_tap("tile")
                .key("tile"),
            block(300.0, 44.0, None)
                .hover_area()
                .press_style(PressStyle::Row)
                .on_tap("row")
                .key("row"),
        ]),
        row(vec![
            block(120.0, 44.0, Some(raised))
                .on_tap("button")
                .key("button"),
            block(80.0, 30.0, Some(raised))
                .on_tap("text")
                .press_style(PressStyle::Text)
                .key("text"),
            block(120.0, 44.0, Some(raised))
                .on_tap("off")
                .hover_scale(feel::HOVER_TILE_SCALE)
                .disabled(true)
                .key("off"),
        ]),
        row(vec![
            block(200.0, 30.0, Some(raised))
                .cursor(Cursor::Text)
                .key("field"),
            block(44.0, 44.0, Some(raised))
                .tooltip("Abspielen")
                .key("tip"),
            block(100.0, 44.0, Some(raised))
                .on_secondary("ctx")
                .key("sec"),
            block(100.0, 44.0, None)
                .hover_area()
                .selected(true)
                .key("sel"),
        ]),
        Node::scroll(Axis::Vertical, None, tall)
            .frame(Some(300.0), Some(150.0), Alignment::TOP_LEADING)
            .key("scroll"),
    ];
    let page = Node::vstack(Align::Start, Some(16.0), items).padding(EdgeInsets {
        top: 20.0,
        leading: 20.0,
        bottom: 20.0,
        trailing: 20.0,
    });
    let mut layers = vec![page];
    if let Some(o) = scene.menu.overlay(cx, env) {
        layers.push(o);
    }
    Node::zstack(Alignment::TOP_LEADING, layers).frame(
        Some(env.size.w),
        Some(env.size.h),
        Alignment::TOP_LEADING,
    )
}

fn ui_sized(w: f32, h: f32, reduce: bool) -> Ui<Scene> {
    let mut env = Env::new(swiftly_layout::Size::new(w, h), 1.0, Idiom::Desktop);
    env.reduce_motion = reduce;
    Ui::new(
        view,
        Scene {
            menu: MenuController::new(),
        },
        env,
        Cx::deterministic(),
    )
}

fn ui() -> Ui<Scene> {
    ui_sized(640.0, 420.0, false)
}

fn run(u: &mut Ui<Scene>, from: f64, to: f64) {
    let mut t = from;
    while t < to {
        t += 8.0;
        let _ = u.frame(t.min(to));
    }
}

fn px(u: &mut Ui<Scene>, t: f64, x: usize, y: usize) -> u8 {
    let list = u.frame(t);
    u.render(&list, CLEAR).pixel(x, y)[0]
}

fn menu_entries() -> Vec<MenuEntry> {
    vec![
        MenuEntry::Item(MenuItem::new("play", "Abspielen").shortcut("Enter")),
        MenuEntry::Item(MenuItem::new("info", "Info").shortcut("Ctrl+I")),
        MenuEntry::Item(
            MenuItem::new("later", "Merken")
                .shortcut("Ctrl+D")
                .checked(true),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("del", "Aus Weiterschauen entfernen").destructive()),
    ]
}

/// `swiftlyHoverGrow`: 1.025 (`SwiftlyTileTheme.padHoverScale`) with `SwiftlyMotion.standard`, a spring without overshoot.
#[test]
fn a_hovered_tile_grows_to_1_025_with_the_standard_spring_and_returns() {
    let grow = Id::TileHover.curve();
    let mut u = ui();
    let _ = u.frame(0.0);
    u.pointer_move(50.0, 50.0, 0.0);
    let _ = u.frame(0.0);
    for ms in [30.0, 60.0, 120.0] {
        let _ = u.frame(ms);
        let scale = u.node_values("tile").unwrap().scale;
        let want = 1.0 + 0.025 * grow.progress(ms / 1000.0);
        assert!(scale > 1.0 && scale < 1.025, "moving: {scale}");
        assert!((scale - want).abs() < 1e-6, "{ms} ms: {scale} vs {want}");
    }
    let _ = u.frame(500.0);
    assert!((u.node_values("tile").unwrap().scale - 1.025).abs() < 1e-6);
    u.pointer_leave(600.0);
    let _ = u.frame(600.0);
    let _ = u.frame(660.0);
    let back = u.node_values("tile").unwrap().scale;
    let want = 1.0 + 0.025 * grow.displacement(0.06);
    assert!((back - want).abs() < 1e-6, "on its way back: {back}");
    let _ = u.frame(1100.0);
    assert!((u.node_values("tile").unwrap().scale - 1.0).abs() < 1e-6);
    assert!(!u.needs_frame(), "idle again");
}

/// `SwiftlySwitcherPress(.scale)` (`Switcher.swift`): under the pointer the person stands at 1.06, held at 0.97 without the
/// growth, released at 1.06 again; under Reduce Motion the size never changes.
#[test]
fn a_held_stage_picture_lets_go_of_its_growth_and_takes_it_back() {
    let scale_at = |reduce: bool| {
        let mut env = Env::new(swiftly_layout::Size::new(200.0, 200.0), 1.0, Idiom::Desktop);
        env.reduce_motion = reduce;
        let mut u = Ui::new(
            |_: &(), _: &Env, _: &Cx| {
                block(100.0, 100.0, None)
                    .on_tap("person")
                    .press_style(PressStyle::Stage)
                    .hover_scale(1.06)
                    .key("person")
                    .frame(Some(200.0), Some(200.0), Alignment::TOP_LEADING)
            },
            (),
            env,
            Cx::deterministic(),
        );
        let _ = u.frame(0.0);
        let mut seen = Vec::new();
        let mut rest = |u: &mut Ui<()>, t: f64| {
            let _ = u.frame(t);
            seen.push(u.node_values("person").unwrap().scale);
        };
        u.pointer_move(50.0, 50.0, 0.0);
        rest(&mut u, 1000.0);
        u.touch_down(50.0, 50.0, 1000.0);
        rest(&mut u, 2000.0);
        u.touch_up(50.0, 50.0, 2000.0);
        rest(&mut u, 4000.0);
        u.pointer_leave(4000.0);
        rest(&mut u, 5000.0);
        seen
    };
    for (reduce, want) in [(false, [1.06, 0.97, 1.06, 1.0]), (true, [1.0; 4])] {
        for (got, want) in scale_at(reduce).into_iter().zip(want) {
            assert!((got - want).abs() < 1e-3, "{reduce}: {got} vs {want}");
        }
    }
}

/// Under Reduce Motion nothing grows or shrinks (`SwiftlyHoverGrow`, `SwiftlyMotion.pressScale`); what still changes, a
/// surface or an opacity, runs the design's ease-out over 0.14 s (`SwiftlyMotion.reducedFade`), 96.6 % done at half its time.
#[test]
fn reduce_motion_keeps_the_size_and_fades_in_014() {
    let mut u = ui_sized(640.0, 420.0, true);
    let _ = u.frame(0.0);
    u.pointer_move(50.0, 50.0, 0.0);
    let _ = u.frame(70.0);
    let v = u.node_values("tile").unwrap();
    assert_eq!(v.scale, 1.0, "a hovered tile keeps its size");
    let lit = f64::from(v.highlight);
    assert!((lit - 0.966).abs() < 1e-3, "half of 0.14 s: {lit}");
    let _ = u.frame(141.0);
    let v = u.node_values("tile").unwrap();
    assert!((v.highlight - 1.0).abs() < 1e-6 && v.scale == 1.0);
    // PressText comes back from 0.6 on the same curve.
    u.touch_down(180.0, 125.0, 300.0);
    let _ = u.frame(300.0);
    assert!((u.node_values("text").unwrap().opacity - 0.6).abs() < 1e-9);
    u.touch_up(180.0, 125.0, 400.0);
    let _ = u.frame(400.0);
    let _ = u.frame(470.0);
    let back = u.node_values("text").unwrap().opacity;
    assert!((back - (0.6 + 0.4 * 0.966)).abs() < 1e-3, "{back}");
    let _ = u.frame(541.0);
    assert_eq!(u.node_values("text").unwrap().opacity, 1.0);
}

#[test]
fn the_hover_surface_is_white_6_percent_and_follows_the_pointer() {
    let mut u = ui();
    let rest = px(&mut u, 0.0, 170, 25);
    assert_eq!(rest, 16, "ground #101010");
    u.pointer_move(200.0, 40.0, 10.0);
    let on = px(&mut u, 300.0, 170, 25);
    assert!((29..=32).contains(&on), "16 + 239 x 0.06 = 30: {on}");
    u.pointer_leave(400.0);
    assert_eq!(px(&mut u, 700.0, 170, 25), 16);
}

#[test]
fn the_press_styles_of_buttons_text_and_rows() {
    let mut u = ui();
    let _ = u.frame(0.0);
    // PressButton: 0.97 at once and no dimming (`State.pressedScale`, `pressedOpacity` 1), back with `motion.press`.
    u.touch_down(60.0, 130.0, 10.0);
    let _ = u.frame(10.0);
    let v = u.node_values("button").unwrap();
    assert!((v.scale - 0.97).abs() < 1e-9 && (v.opacity - 1.0).abs() < 1e-9 && v.pressed);
    u.touch_up(60.0, 130.0, 60.0);
    assert_eq!(u.take_events(), vec![UiEvent::Tap(Action::from("button"))]);
    let _ = u.frame(60.0);
    let _ = u.frame(280.0);
    let v = u.node_values("button").unwrap();
    assert!((v.scale - 1.0).abs() < 1e-9 && (v.opacity - 1.0).abs() < 1e-9);
    // PressText: opacity 0.6, no scale.
    u.touch_down(180.0, 125.0, 300.0);
    let _ = u.frame(300.0);
    let v = u.node_values("text").unwrap();
    assert!((v.scale - 1.0).abs() < 1e-9 && (v.opacity - 0.6).abs() < 1e-9);
    u.touch_up(180.0, 125.0, 320.0);
    let _ = u.take_events();
    // PressRow: the surface of the pointer (white 6 %) 1.6 times as strong (`SwiftlyWashPressStyle.wash`), no scale and
    // no opacity change; what is drawn on the row is lit no further than under the pointer.
    let _ = u.frame(500.0);
    u.touch_down(170.0, 25.0, 600.0);
    let on = px(&mut u, 600.0, 170, 25);
    assert!((37..=41).contains(&on), "16 + 239 x 0.096 = 39: {on}");
    let v = u.node_values("row").unwrap();
    assert!((v.scale - 1.0).abs() < 1e-9 && (v.opacity - 1.0).abs() < 1e-9);
    assert!((v.highlight - 1.0).abs() < 1e-6, "{}", v.highlight);
    u.touch_up(170.0, 25.0, 650.0);
    assert_eq!(px(&mut u, 900.0, 170, 25), 16, "released");
}

/// A row of the sidebar shows the surface of the pointer while it is held, not a stronger one (`TabBar.swift`).
#[test]
fn a_held_sidebar_row_is_as_strong_as_under_the_pointer() {
    let mut u = Ui::new(
        |_: &(), _: &Env, _: &Cx| {
            let row = block(200.0, 44.0, None)
                .hover_area()
                .press_style(PressStyle::Side)
                .on_tap("side")
                .key("side");
            Node::zstack(Alignment::TOP_LEADING, vec![row])
        },
        (),
        Env::new(swiftly_layout::Size::new(300.0, 100.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
    );
    let _ = u.frame(0.0);
    u.touch_down(20.0, 20.0, 10.0);
    let list = u.frame(10.0);
    let on = u.render(&list, CLEAR).pixel(100, 20)[0];
    assert!((29..=32).contains(&on), "16 + 239 x 0.06 = 30: {on}");
    let v = u.node_values("side").unwrap();
    assert!((v.scale - 1.0).abs() < 1e-9 && (v.opacity - 1.0).abs() < 1e-9);
    u.touch_up(20.0, 20.0, 60.0);
    let list = u.frame(400.0);
    let off = u.render(&list, CLEAR).pixel(100, 20)[0];
    assert_eq!(off, 16, "released");
}

#[test]
fn hover_events_and_the_150_ms_rest_hint() {
    let mut u = ui();
    let _ = u.frame(0.0);
    u.pointer_move(50.0, 50.0, 0.0);
    assert_eq!(
        u.take_events(),
        vec![UiEvent::HoverChanged {
            action: Action::from("tile-hover"),
            entered: true
        }]
    );
    let _ = u.frame(100.0);
    assert!(u.take_events().is_empty(), "not rested yet");
    u.pointer_move(52.0, 52.0, 120.0);
    let _ = u.frame(149.0);
    assert!(
        u.take_events().is_empty(),
        "moving inside the node keeps the rest running from the first entry"
    );
    let _ = u.frame(151.0);
    assert_eq!(
        u.take_events(),
        vec![UiEvent::HoverRest(Action::from("tile-rest"))]
    );
    let _ = u.frame(400.0);
    assert!(u.take_events().is_empty(), "once");
    u.pointer_leave(500.0);
    assert_eq!(
        u.take_events(),
        vec![UiEvent::HoverChanged {
            action: Action::from("tile-hover"),
            entered: false
        }]
    );
}

#[test]
fn a_disabled_node_is_dim_takes_no_tap_and_no_hover() {
    let mut u = ui();
    let _ = u.frame(0.0);
    let v = u.node_values("off").unwrap();
    assert!((v.opacity - 0.4).abs() < 1e-9);
    u.pointer_move(300.0, 130.0, 0.0);
    let _ = u.frame(200.0);
    assert!((u.node_values("off").unwrap().scale - 1.0).abs() < 1e-9);
    u.touch_down(300.0, 130.0, 300.0);
    u.touch_up(300.0, 130.0, 340.0);
    assert!(u.take_events().is_empty());
}

#[test]
fn cursor_shapes_follow_the_node_and_the_arrow_is_the_default() {
    let mut u = ui();
    let _ = u.frame(0.0);
    assert_eq!(u.cursor(), Cursor::Arrow);
    u.pointer_move(50.0, 190.0, 0.0);
    assert_eq!(u.cursor(), Cursor::Text);
    u.pointer_move(50.0, 50.0, 10.0);
    assert_eq!(
        u.cursor(),
        Cursor::Arrow,
        "the Mac never sets the pointing hand"
    );
    u.set_tap_cursor(Some(Cursor::Pointer));
    u.pointer_move(51.0, 50.0, 20.0);
    assert_eq!(
        u.cursor(),
        Cursor::Pointer,
        "opt-in hand over tappable nodes"
    );
    u.pointer_leave(30.0);
    assert_eq!(u.cursor(), Cursor::Arrow);
}

#[test]
fn a_tooltip_shows_after_half_a_second_of_hover_and_a_click_hides_it() {
    let mut u = ui();
    let _ = u.frame(0.0);
    u.pointer_move(250.0, 200.0, 0.0);
    assert_eq!(u.visible_tooltip(400.0), None);
    assert!(u.needs_frame(), "waits for the timer");
    let quiet = u.frame(400.0).quads().len();
    let shown = u.frame(500.0).quads().len();
    assert!(
        shown > quiet,
        "the panel and the text are drawn: {quiet} -> {shown}"
    );
    assert_eq!(u.visible_tooltip(500.0).unwrap().0, "Abspielen");
    u.touch_down(250.0, 200.0, 600.0);
    assert_eq!(u.visible_tooltip(700.0), None);
    u.touch_up(250.0, 200.0, 650.0);
    u.pointer_leave(800.0);
    u.pointer_move(250.0, 200.0, 900.0);
    assert_eq!(u.visible_tooltip(1000.0), None, "the delay starts again");
    assert!(u.visible_tooltip(1450.0).is_some());
}

#[test]
fn a_secondary_click_reports_its_place_and_ignores_nodes_without_one() {
    let mut u = ui();
    let _ = u.frame(0.0);
    assert!(u.secondary_click(320.0, 200.0, 10.0));
    assert_eq!(
        u.take_events(),
        vec![UiEvent::Secondary {
            action: Action::from("ctx"),
            x: 320.0,
            y: 200.0
        }]
    );
    assert!(!u.secondary_click(50.0, 50.0, 20.0));
    assert!(!u.secondary_at_focus(30.0), "no focus is shown");
    assert!(u.take_events().is_empty());
}

/// A tile's picture has the focus while the tile around it has the menu: the menu key finds it, at the picture.
#[test]
fn the_menu_key_takes_the_secondary_click_of_the_node_around_the_focus() {
    let mut u = Ui::new(
        |_: &(), _: &Env, _: &Cx| {
            let pic = |k: &str| block(100.0, 60.0, None).focusable(k, None).key(k);
            Node::hstack(
                Align::Start,
                Some(0.0),
                vec![
                    Node::vstack(Align::Start, Some(0.0), vec![pic("a")]).on_secondary("menu"),
                    pic("b"),
                ],
            )
        },
        (),
        Env::new(swiftly_layout::Size::new(400.0, 300.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
    );
    let _ = u.frame(0.0);
    let mut seen = Vec::new();
    for i in 0..2 {
        let now = 20.0 + f64::from(i) * 20.0;
        let _ = u.nav_key(NavKey::Tab, true, now);
        let _ = u.nav_key(NavKey::Tab, false, now + 8.0);
        let _ = u.take_events();
        let took = u.secondary_at_focus(now + 10.0);
        let menu = u.take_events().iter().any(
            |e| matches!(e, UiEvent::Secondary { action, .. } if *action == Action::from("menu")),
        );
        assert_eq!(took, menu);
        seen.push(took);
    }
    seen.sort_unstable();
    assert_eq!(seen, [false, true], "only the picture inside the tile");
}

#[test]
fn a_selected_node_keeps_its_surface_on() {
    let mut u = ui();
    let p = px(&mut u, 300.0, 430, 185);
    assert!(
        (29..=32).contains(&p),
        "selected = hover surface at rest: {p}"
    );
}

#[test]
fn a_wheel_notch_scrolls_clamped_bounces_at_the_end_and_page_keys_animate() {
    let mut u = ui();
    let _ = u.frame(0.0);
    assert!(u.wheel_scroll(100.0, 300.0, 0.0, 100.0, 10.0));
    assert_eq!(u.scroll_offsets()[0], 100.0);
    assert!(
        !u.wheel_scroll(100.0, 50.0, 0.0, 100.0, 20.0),
        "nothing scrollable under the pointer"
    );
    assert!(u.wheel_scroll(100.0, 300.0, 0.0, 5000.0, 30.0));
    // The Mac's table gives at the end (28 pt bounce); Windows and Linux stop dead.
    let bounce = u.scroll_tuning().rubber_band;
    assert_eq!(
        u.scroll_offsets()[0],
        if bounce { 878.0 } else { 850.0 },
        "bounce: 1000 - 150 + 28, none: 1000 - 150"
    );
    run(&mut u, 30.0, 1000.0);
    assert!(
        (u.scroll_offsets()[0] - 850.0).abs() < 0.5,
        "springs back to the end: {}",
        u.scroll_offsets()[0]
    );
    assert!(u.scroll_key(ScrollKey::Home, 1100.0));
    run(&mut u, 1100.0, 1900.0);
    assert!(u.scroll_offsets()[0].abs() < 0.5);
    assert!(u.scroll_key(ScrollKey::PageDown, 2000.0));
    run(&mut u, 2000.0, 2800.0);
    assert!(
        (u.scroll_offsets()[0] - 110.0).abs() < 0.5,
        "150 - 40 overlap: {}",
        u.scroll_offsets()[0]
    );
    assert!(u.scroll_key(ScrollKey::End, 2900.0));
    run(&mut u, 2900.0, 3700.0);
    assert!((u.scroll_offsets()[0] - 850.0).abs() < 0.5);
}

#[test]
fn a_precision_touchpad_moves_1_to_1_and_stops_dead_at_the_ends() {
    let mut u = ui();
    let _ = u.frame(0.0);
    swiftly_ui::set_precise_wheel(true);
    assert!(u.wheel_scroll(100.0, 300.0, 0.0, 70.0, 10.0));
    assert_eq!(u.scroll_offsets()[0], 70.0);
    // Far past the end: the offset is the end (850), never past it, and it stays there when time passes.
    u.wheel_scroll(100.0, 300.0, 0.0, 5000.0, 20.0);
    swiftly_ui::set_precise_wheel(false);
    assert_eq!(u.scroll_offsets()[0], 850.0, "no rubber band");
    run(&mut u, 20.0, 600.0);
    assert_eq!(u.scroll_offsets()[0], 850.0);
    // Past the start likewise.
    swiftly_ui::set_precise_wheel(true);
    u.wheel_scroll(100.0, 300.0, 0.0, -5000.0, 700.0);
    swiftly_ui::set_precise_wheel(false);
    assert_eq!(u.scroll_offsets()[0], 0.0, "no rubber band at the start");
}

#[test]
fn the_desktop_scroll_table_has_no_rail_snapping_and_the_mac_glide() {
    let u = ui();
    assert!(!u.scroll_tuning().rail_snaps);
    assert_eq!(
        u.scroll_tuning().release,
        swiftly_motion::Glide::MacTrackpad
    );
    let phone = Ui::new(
        view,
        Scene {
            menu: MenuController::new(),
        },
        Env::phone(390.0, 600.0, 1.0),
        Cx::deterministic(),
    );
    assert!(phone.scroll_tuning().rail_snaps);
    assert_eq!(
        phone.scroll_tuning().release,
        swiftly_motion::Glide::Exponential(0.998)
    );
}

#[test]
fn a_popover_grows_out_of_its_corner_taps_choose_and_the_catcher_dismisses() {
    let mut u = ui();
    let _ = u.frame(0.0);
    let mut menu = MenuController::new();
    menu.open(
        menu_entries(),
        Anchor::Button(Rect::new(200.0, 60.0, 120.0, 34.0)),
        0.0,
        false,
    );
    assert!(menu.is_open());
    let _ = u.frame(1000.0);
    u.set_parts(Scene { menu: menu.clone() });
    let _ = u.frame(1000.0);
    let v0 = u.node_values("menu-panel").unwrap();
    assert!(
        (v0.scale - 0.94).abs() < 1e-6 && v0.opacity < 1e-6,
        "starts at 0.94 and clear: {v0:?}"
    );
    run(&mut u, 1000.0, 1100.0);
    let v1 = u.node_values("menu-panel").unwrap();
    assert!(v1.scale > 0.94 && v1.opacity > 0.3, "{v1:?}");
    // `motion.menu` in a desktop window: response 0.16.
    let want = Id::Menu.curve().progress(0.1);
    assert!((v1.opacity - want).abs() < 0.01, "{v1:?} against {want}");
    run(&mut u, 1100.0, 1700.0);
    let v2 = u.node_values("menu-panel").unwrap();
    assert!((v2.scale - 1.0).abs() < 1e-3 && (v2.opacity - 1.0).abs() < 1e-3);
    // The second row ("Info") sits below the first: tap it.
    u.touch_down(220.0, 100.0 + 6.0 + 28.0 + 14.0, 1800.0);
    u.touch_up(220.0, 100.0 + 6.0 + 28.0 + 14.0, 1850.0);
    assert_eq!(u.take_events(), vec![UiEvent::Tap(Action::from("info"))]);
    // A click outside is the catcher.
    u.touch_down(500.0, 350.0, 1900.0);
    u.touch_up(500.0, 350.0, 1950.0);
    assert_eq!(u.take_events(), vec![UiEvent::Tap(DISMISS)]);
    // A right click outside dismisses too.
    assert!(u.secondary_click(500.0, 350.0, 2000.0));
    assert_eq!(
        u.take_events(),
        vec![UiEvent::Secondary {
            action: DISMISS,
            x: 500.0,
            y: 350.0
        }]
    );
}

#[test]
fn menu_keys_through_the_controller() {
    let mut menu = MenuController::new();
    menu.open(
        menu_entries(),
        Anchor::Button(Rect::new(10.0, 10.0, 100.0, 34.0)),
        190.0,
        true,
    );
    assert_eq!(menu.highlighted(), Some(0));
    assert_eq!(menu.key(MenuKey::Down, 0.0), MenuOutcome::Highlight(1));
    assert_eq!(menu.key(MenuKey::End, 0.0), MenuOutcome::Highlight(4));
    assert_eq!(
        menu.key(MenuKey::Enter, 0.0),
        MenuOutcome::Activate(Action::from("del"))
    );
    assert!(!menu.is_open(), "a choice closes it");
    menu.open(
        menu_entries(),
        Anchor::Pointer(Point::new(0.0, 0.0)),
        0.0,
        true,
    );
    assert_eq!(menu.key(MenuKey::Escape, 0.0), MenuOutcome::Close);
    assert!(!menu.is_open());
}

fn shot(name: &str, mut u: Ui<Scene>, t: f64) {
    let list = u.frame(t);
    check_golden(name, &u.render(&list, CLEAR));
}

#[test]
fn frame_goldens_hover_pressed_and_tooltip() {
    let mut u = ui();
    let _ = u.frame(0.0);
    u.pointer_move(200.0, 40.0, 0.0);
    let _ = u.frame(300.0);
    u.pointer_move(50.0, 50.0, 310.0);
    let list = u.frame(600.0);
    check_golden("interact_hover", &u.render(&list, CLEAR));

    let mut u = ui();
    let _ = u.frame(0.0);
    u.touch_down(60.0, 130.0, 10.0);
    u.touch_down(170.0, 25.0, 20.0);
    let list = u.frame(30.0);
    check_golden("interact_pressed", &u.render(&list, CLEAR));

    let mut u = ui();
    let _ = u.frame(0.0);
    u.pointer_move(250.0, 200.0, 0.0);
    let list = u.frame(600.0);
    check_golden("interact_tooltip", &u.render(&list, CLEAR));
}

#[test]
fn frame_goldens_popover_in_three_window_sizes() {
    for (w, h, name) in [
        (1280.0, 800.0, "interact_popover_1280x800"),
        (900.0, 600.0, "interact_popover_900x600"),
        (640.0, 420.0, "interact_popover_640x420"),
    ] {
        let mut u = ui_sized(w, h, false);
        let _ = u.frame(0.0);
        let mut menu = MenuController::new();
        // Near the lower right corner: the menu flips up and left in the small windows.
        let anchor = Point::new(w - 150.0, h - 120.0);
        menu.open(menu_entries(), Anchor::Pointer(anchor), 0.0, true);
        u.set_parts(Scene { menu });
        let _ = u.frame(100.0);
        run(&mut u, 100.0, 900.0);
        shot(name, u, 900.0);
    }
}

#[test]
fn quads_of_an_idle_frame_do_not_grow_with_hover_support() {
    // Both pictures are taken after the animations of the first frames have run (a surface that is still at alpha 0
    // is not drawn, so a frame at time 0 is not comparable with a later one).
    let mut u = ui();
    let _ = u.frame(0.0);
    let list = u.frame(500.0);
    let shapes = list
        .quads()
        .iter()
        .filter(|q| q.kind == QuadKind::Shape)
        .count();
    let mut u2 = ui();
    u2.pointer_move(50.0, 50.0, 0.0);
    let _ = u2.frame(0.0);
    let list2 = u2.frame(500.0);
    let shapes2 = list2
        .quads()
        .iter()
        .filter(|q| q.kind == QuadKind::Shape)
        .count();
    assert_eq!(
        shapes, shapes2,
        "hover adds no quad to a tile without a surface"
    );
}

/// Opacity and width of the menu panel's background quad (radius 12) in a frame, if it is drawn.
fn panel_quad(list: &swiftly_render::DrawList) -> Option<(f32, f32)> {
    list.quads()
        .iter()
        .filter(|q| q.kind == QuadKind::Shape && (11.0..12.01).contains(&q.radii.tl))
        .max_by(|a, b| a.rect.w.total_cmp(&b.rect.w))
        .map(|q| (q.opacity, q.rect.w))
}

#[test]
fn a_closing_menu_leaves_with_quick_and_is_gone_afterwards() {
    let mut u = ui_sized(800.0, 600.0, false);
    let _ = u.frame(0.0);
    let mut menu = MenuController::new();
    menu.open(
        menu_entries(),
        Anchor::Button(Rect::new(100.0, 60.0, 120.0, 34.0)),
        0.0,
        true,
    );
    u.set_parts(Scene { menu });
    run(&mut u, 0.0, 800.0);
    let (open_opacity, open_w) = panel_quad(&u.frame(800.0)).expect("the open menu is drawn");
    assert!((open_opacity - 1.0).abs() < 1e-3);
    // Close: the panel does not vanish, it shrinks to 0.94 and fades out with
    // `SwiftlyMotion.quick`, quicker than it came (`SwiftlyDesign/Parts/MenuHost.swift`).
    u.set_parts(Scene {
        menu: MenuController::new(),
    });
    let quick = Id::Float.curve();
    let mut worst: f32 = 0.0;
    let mut saw_ghost = false;
    for ms in (8..=200).step_by(8) {
        let list = u.frame(800.0 + f64::from(ms));
        if let Some((o, w)) = panel_quad(&list) {
            saw_ghost = true;
            let want = quick.displacement(f64::from(ms) / 1000.0) as f32;
            worst = worst.max((o - want).abs());
            assert!(w <= open_w + 0.01, "the closing panel only shrinks");
        }
    }
    assert!(saw_ghost, "the panel stays drawn while it fades out");
    assert!(
        worst < 0.01,
        "exit opacity follows the quick spring, off by {worst}"
    );
    run(&mut u, 1000.0, 1800.0);
    assert!(
        panel_quad(&u.frame(1800.0)).is_none(),
        "the ghost is gone once the exit has run"
    );
    assert!(!u.needs_frame(), "nothing keeps animating");
}

#[test]
fn reopening_a_menu_during_its_exit_takes_the_ghost_over() {
    let mut u = ui_sized(800.0, 600.0, false);
    let _ = u.frame(0.0);
    let open = |p: Point| {
        let mut menu = MenuController::new();
        menu.open(menu_entries(), Anchor::Pointer(p), 0.0, true);
        Scene { menu }
    };
    u.set_parts(open(Point::new(100.0, 100.0)));
    run(&mut u, 0.0, 800.0);
    u.set_parts(Scene {
        menu: MenuController::new(),
    });
    let _ = u.frame(840.0);
    u.set_parts(open(Point::new(100.0, 100.0)));
    run(&mut u, 840.0, 1700.0);
    let (o, _) = panel_quad(&u.frame(1700.0)).expect("drawn");
    assert!((o - 1.0).abs() < 1e-3, "fully open again, one panel: {o}");
}

#[test]
fn a_context_menu_opens_at_once_and_fades_out_with_the_native_curve() {
    let mut u = ui_sized(800.0, 600.0, false);
    let _ = u.frame(0.0);
    let mut menu = MenuController::new();
    menu.open(
        menu_entries(),
        Anchor::Pointer(Point::new(100.0, 100.0)),
        0.0,
        true,
    );
    u.set_parts(Scene { menu });
    // Opened by the system menu: fully there on the first frame, no scale-up.
    let (o, w) = panel_quad(&u.frame(8.0)).expect("drawn at once");
    assert!((o - 1.0).abs() < 1e-3, "opaque at once: {o}");
    run(&mut u, 8.0, 800.0);
    let (_, open_w) = panel_quad(&u.frame(800.0)).expect("open");
    assert!((w - open_w).abs() < 0.01, "full size at once");
    u.set_parts(Scene {
        menu: MenuController::new(),
    });
    let fade = Id::NativeFade.curve();
    let mut worst: f32 = 0.0;
    for ms in (8..=340).step_by(8) {
        let (o, w) = panel_quad(&u.frame(800.0 + f64::from(ms))).expect("still drawn");
        assert!(
            (w - open_w).abs() < 0.01,
            "a native menu fades, it does not shrink"
        );
        worst = worst.max((o - fade.displacement(f64::from(ms) / 1000.0) as f32).abs());
    }
    assert!(worst < 0.01, "fade off by {worst}");
}

/// The tip a node over a button has earned after a full second of rest.
fn earned(button: impl Fn(&Cx) -> Node + 'static) -> Option<String> {
    let mut u = Ui::new(
        move |_: &(), _: &Env, cx: &Cx| {
            Node::zstack(Alignment::TOP_LEADING, vec![button(cx).key("button")])
        },
        (),
        Env::new(swiftly_layout::Size::new(300.0, 100.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
    );
    let _ = u.frame(0.0);
    u.pointer_move(10.0, 10.0, 0.0);
    let _ = u.frame(1000.0);
    u.visible_tooltip(1000.0).map(|(t, _)| t)
}

fn word(cx: &Cx, text: &str) -> Node {
    Node::text(
        cx,
        text,
        &swiftly_text::TextStyle::new(13.0, 500),
        Color::WHITE,
        Some(1),
        swiftly_text::Align::Start,
    )
}

/// A tip names a button that shows no word. A button that already says its name gets none, whatever the tip says; the name
/// for assistive tools is not touched by that.
#[test]
fn a_tooltip_shows_only_on_a_button_without_a_visible_label() {
    let glyph = || block(44.0, 44.0, Some(color(colour::RAISED)));
    assert_eq!(
        earned(move |_| glyph().tooltip("Zeit anpassen")).as_deref(),
        Some("Zeit anpassen"),
        "a glyph alone needs its name"
    );
    let pill = move |cx: &Cx| {
        Node::hstack(
            Align::Center,
            Some(8.0),
            vec![glyph(), word(cx, "Zeit anpassen")],
        )
    };
    assert_eq!(earned(move |cx| pill(cx).tooltip("Zeit anpassen")), None);
    assert_eq!(
        earned(move |cx| pill(cx).tooltip("Zeit anpassen\u{1f}T")),
        None,
        "nor with its key"
    );
    // `.help` of the Mac's "Zum Kopieren klicken": it says what a click does, the visible word is not the button's name.
    assert_eq!(
        earned(move |cx| pill(cx).help("Zum Kopieren klicken")).as_deref(),
        Some("Zum Kopieren klicken")
    );
}

/// The click hid a tip and opened another page under the resting pointer: the new page's same tip stays away until the
/// pointer left the button.
#[test]
fn a_tip_hidden_on_the_page_before_stays_hidden_until_the_pointer_leaves() {
    let mut u = ui();
    let _ = u.frame(0.0);
    u.inherit_dismissed_tooltip(Some("Abspielen".into()));
    u.pointer_move(250.0, 200.0, 0.0);
    let _ = u.frame(900.0);
    assert_eq!(u.visible_tooltip(900.0), None, "born hidden");
    u.pointer_leave(1000.0);
    u.pointer_move(250.0, 200.0, 1100.0);
    let _ = u.frame(1700.0);
    assert!(u.visible_tooltip(1700.0).is_some(), "earned again");
}

/// Two blocks lie on top of each other in the layout; the second is drawn 100 to the right and 60 down.
fn moved(_: &Scene, _: &Env, _: &Cx) -> Node {
    Node::zstack(
        Alignment::TOP_LEADING,
        vec![
            block(40.0, 40.0, None).on_tap("still").key("still"),
            Node::hstack(
                Align::Start,
                Some(0.0),
                vec![block(40.0, 40.0, None).on_tap("moved").key("moved")],
            )
            .offset(100.0, 60.0, swiftly_ui::Motion::Instant),
        ],
    )
    .frame(Some(400.0), Some(300.0), Alignment::TOP_LEADING)
}

#[test]
fn a_moved_node_is_met_where_it_is_drawn() {
    let env = Env::new(swiftly_layout::Size::new(400.0, 300.0), 1.0, Idiom::Desktop);
    let scene = Scene {
        menu: MenuController::new(),
    };
    let mut ui = Ui::new(moved, scene, env, Cx::deterministic());
    let _ = ui.frame(0.0);
    let _ = ui.frame(1000.0);
    assert_eq!(ui.frame_of("moved"), Some([100.0, 60.0, 40.0, 40.0]));
    let mut tapped = |x: f32, y: f32, now: f64| {
        ui.touch_down(x, y, now);
        ui.touch_up(x, y, now + 40.0);
        let taps: Vec<Action> = ui
            .take_events()
            .into_iter()
            .filter_map(|e| match e {
                UiEvent::Tap(a) => Some(a),
                _ => None,
            })
            .collect();
        taps
    };
    assert_eq!(tapped(120.0, 80.0, 1010.0), [Action::from("moved")]);
    assert_eq!(tapped(20.0, 20.0, 2010.0), [Action::from("still")]);
    assert!(tapped(120.0, 20.0, 3010.0).is_empty());
}

/// The screen-reader tree of `view`, each node as "role label" with its children in brackets.
fn spoken(view: impl Fn(&Cx) -> Node + 'static) -> String {
    fn line(nodes: &[swiftly_ui::a11y::A11yNode]) -> String {
        let one = |n: &swiftly_ui::a11y::A11yNode| {
            let inner = match line(&n.children) {
                s if s.is_empty() => s,
                s => format!(" [{s}]"),
            };
            format!("{:?} {:?}{inner}", n.role, n.label)
        };
        nodes.iter().map(one).collect::<Vec<_>>().join(", ")
    }
    let env = Env::new(swiftly_layout::Size::new(400.0, 300.0), 1.0, Idiom::Desktop);
    let scene = Scene {
        menu: MenuController::new(),
    };
    let mut ui = Ui::new(
        move |_: &Scene, _: &Env, cx: &Cx| view(cx),
        scene,
        env,
        Cx::deterministic(),
    );
    let _ = ui.frame(0.0);
    line(&ui.a11y_nodes())
}

/// A card that only keeps clicks from what lies under it was read as one button with every word on it, and its own buttons
/// were out of reach for a screen reader.
#[test]
fn a_surface_that_catches_clicks_leaves_its_buttons_to_the_screen_reader() {
    let card = |cx: &Cx| {
        let row = vec![
            word(cx, "Abbrechen").on_tap("no"),
            word(cx, "Laden").on_tap_silent("yes"),
        ];
        let rows = vec![
            word(cx, "Film laden?"),
            Node::hstack(Align::Center, Some(8.0), row),
        ];
        Node::vstack(Align::Start, Some(8.0), rows)
            .background(block(200.0, 100.0, Some(CLEAR)), Alignment::CENTER)
            .on_tap_silent("nothing")
    };
    let want = r#"Text "Film laden?", Button "Abbrechen", Button "Laden""#;
    assert_eq!(spoken(card), want);
    // The same with a shade behind that closes it, and the card on the shade.
    let over = move |cx: &Cx| {
        let shade = block(400.0, 300.0, Some(CLEAR)).on_tap_silent("close");
        Node::zstack(Alignment::CENTER, vec![shade, card(cx)])
    };
    assert_eq!(spoken(over), want);
    let on = move |cx: &Cx| {
        block(400.0, 300.0, Some(CLEAR))
            .on_tap_silent("close")
            .overlay(card(cx), Alignment::CENTER)
    };
    assert_eq!(spoken(on), want);
}

/// What is a button without press feedback stays one: a word, a picture, a row that takes focus, a described node, and a
/// button with feedback that has another one inside.
#[test]
fn buttons_without_feedback_stay_buttons() {
    use swiftly_ui::a11y::{A11yNode, Role};
    let close = |cx: &Cx| word(cx, "Schließen").on_tap_silent("close");
    assert_eq!(spoken(close), r#"Button "Schließen""#);
    let picture = |cx: &Cx| {
        let id = cx.add_image(1, 1, &[255; 4]).expect("room");
        Node::image(id, 40.0, 40.0, 0.0).on_tap_silent("icon.3")
    };
    assert_eq!(spoken(picture), r#"Button """#);
    let focus = |cx: &Cx| {
        word(cx, "Film")
            .on_tap_silent("row")
            .focusable(swiftly_ui::components::focus_id("row"), None)
    };
    assert_eq!(spoken(focus), r#"Button "Film""#);
    let described = |cx: &Cx| {
        word(cx, "x")
            .on_tap("in")
            .padding(EdgeInsets::all(8.0))
            .on_tap_silent("out")
            .a11y(A11yNode::new("", Role::Button, "Maximieren"))
    };
    assert_eq!(spoken(described), r#"Button "Maximieren""#);
    let tile = |cx: &Cx| {
        let picture = block(40.0, 40.0, Some(CLEAR))
            .on_tap_silent("tile")
            .focusable(swiftly_ui::components::focus_id("tile"), None);
        Node::vstack(
            Align::Start,
            Some(4.0),
            vec![picture, word(cx, "Nordlicht")],
        )
        .on_tap("tile")
    };
    assert_eq!(spoken(tile), r#"Button "Nordlicht""#);
}
