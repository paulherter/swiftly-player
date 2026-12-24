//! F-369: after a mouse click the keyboard begins at the clicked item. What must not come with that: a ring without a key, a
//! first Space or Return that presses the clicked item, a player whose keys go to a clicked button, a field that keeps or
//! loses the keyboard differently.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::focus_scene::{self, button_id};
use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use swiftly_desktop::shell::Shell;
use swiftly_layout::Size;
use swiftly_ui::components::focus_id;
use swiftly_ui::{Action, Cx, Env, Idiom, NavKey, UiEvent};
use swiftly_vm::{Phase, PlayerIntent, RailKind};

const FRAME_MS: f64 = 1000.0 / 60.0;

fn middle(f: [f32; 4]) -> (f32, f32) {
    (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0)
}

/// The rule itself, in the engine every page draws its ring with.
#[test]
fn a_click_shows_no_ring_and_the_first_key_only_shows_it() {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut ui = focus_scene::ui(env, Cx::deterministic());
    let _ = ui.frame(0.0);
    let (x, y) = middle(ui.frame_of("btn1").expect("the second button"));
    ui.pointer_move(x, y, 10.0);
    ui.touch_down(x, y, 20.0);
    ui.touch_up(x, y, 60.0);
    let _ = ui.frame(1000.0);
    let tap = UiEvent::Tap(Action::from("act.list"));
    assert!(ui.take_events().contains(&tap));
    assert!(!ui.focus_visible(), "a click shows no ring");
    for i in 0..3 {
        assert_eq!(ui.focus_amount(button_id(i)), Some(0.0), "button {i}");
    }
    assert_eq!(ui.focused(), Some(button_id(1)));

    ui.nav_key(NavKey::Enter, true, 1100.0);
    ui.nav_key(NavKey::Enter, false, 1150.0);
    assert!(!ui.take_events().contains(&tap), "the first key presses");
    assert!(ui.focus_visible());
    ui.nav_key(NavKey::Enter, true, 1200.0);
    ui.nav_key(NavKey::Enter, false, 1250.0);
    assert!(ui.take_events().contains(&tap), "the second one does");
}

fn run(s: &mut PlayerScreen, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += FRAME_MS;
        let _ = s.frame(*now);
    }
}

fn click(s: &mut PlayerScreen, now: &mut f64, (x, y): (f32, f32)) {
    s.pointer_move(x, y, *now);
    s.touch_down(x, y, *now);
    *now += 40.0;
    s.touch_up(x, y, *now);
    run(s, now, 400.0);
}

/// The player's buttons take no keyboard focus on the desktop: Space and the arrows are the player's own after any click.
#[test]
fn the_players_keys_stay_its_own_after_a_click_on_a_button_or_the_picture() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let mut now = 0.0;
    run(&mut s, &mut now, 1000.0);
    let at = |s: &PlayerScreen| s.vm().transport().position;
    let phase = |s: &PlayerScreen| s.vm().transport().phase;
    for (what, spot) in [("+ seconds", Some("fwd")), ("the picture", None)] {
        s.send_intent(PlayerIntent::WakeControls, now);
        run(&mut s, &mut now, 400.0);
        let spot = spot.map_or((300.0, 250.0), |key| {
            middle(s.frame_of(key).expect("the button"))
        });
        let before = at(&s);
        click(&mut s, &mut now, spot);
        if what == "+ seconds" {
            assert!(at(&s) > before + 4.0, "the click itself jumped");
        }
        assert_eq!(phase(&s), Phase::Playing, "{what}");
        assert_eq!(s.focused(), None, "{what}: nothing of the player has it");

        let before = at(&s);
        assert!(s.key(PlayerKey::Space, now), "{what}");
        run(&mut s, &mut now, 400.0);
        assert_eq!(phase(&s), Phase::Paused, "{what}: Space holds");
        assert!((at(&s) - before).abs() < 2.0, "{what}: and does not jump");
        // Return without an offer goes on to the focus engine: nothing there to press.
        for _ in 0..2 {
            let _ = s.nav_key(NavKey::Enter, true, now);
            let _ = s.nav_key(NavKey::Enter, false, now + 10.0);
            run(&mut s, &mut now, 100.0);
        }
        assert_eq!(phase(&s), Phase::Paused, "{what}: Return presses nothing");
        assert!((at(&s) - before).abs() < 2.0, "{what}: nor jumps");
        assert!(s.key(PlayerKey::Space, now));
        run(&mut s, &mut now, 400.0);
        assert_eq!(phase(&s), Phase::Playing, "{what}: Space goes on");

        let before = at(&s);
        assert!(s.key(PlayerKey::Right, now));
        run(&mut s, &mut now, 100.0);
        let there = at(&s);
        assert!(there > before + 4.0, "{what}: Right jumps ahead");
        assert!(s.key(PlayerKey::Left, now));
        run(&mut s, &mut now, 100.0);
        assert!(at(&s) < there - 4.0, "{what}: Left jumps back");
    }
}

/// Start: a click opened a title; back on the page the first Space or Return opens nothing, it shows where the keyboard is.
#[test]
fn the_first_key_after_a_clicked_tile_opens_nothing() {
    let env = Env::new(Size::new(1280.0, 3200.0), 1.0, Idiom::Desktop);
    let mut s = HomeScreen::new(env, Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let run = |s: &mut HomeScreen, now: &mut f64, ms: f64| {
        let end = *now + ms;
        while *now < end {
            *now += FRAME_MS;
            let _ = s.frame(*now);
        }
    };
    run(&mut s, &mut now, 600.0);
    let rails = s.vm().rails().rails.clone();
    let rail = rails
        .iter()
        .find(|r| r.kind != RailKind::ContinueWatching && r.tiles.len() > 1)
        .expect("a row whose tiles open their page");
    let (key, id) = (format!("{}:1", rail.id), rail.tiles[1].id.clone());
    let (x, y) = middle(s.frame_of(&key).expect("the tile"));
    s.touch_down(x, y, now);
    s.touch_up(x, y, now + 40.0);
    now += 40.0;
    run(&mut s, &mut now, 600.0);
    assert_eq!(s.opened(), std::slice::from_ref(&id));

    let _ = s.nav_key(NavKey::Enter, true, now);
    let _ = s.nav_key(NavKey::Enter, false, now + 10.0);
    run(&mut s, &mut now, 300.0);
    assert_eq!(
        s.opened(),
        std::slice::from_ref(&id),
        "the first key opened a title"
    );
    assert!(s.take_resumed().is_empty(), "or played one");
    assert_eq!(s.focused(), Some(focus_id(key.as_str())));
    let _ = s.nav_key(NavKey::Enter, true, now);
    let _ = s.nav_key(NavKey::Enter, false, now + 10.0);
    run(&mut s, &mut now, 300.0);
    assert_eq!(s.opened(), [id.clone(), id], "the shown tile opens");
}

/// The search field: a click gives it the keyboard and the next click elsewhere takes it away; with it, Space is a letter,
/// also after a click into the text.
#[test]
fn the_search_field_has_the_keyboard_from_its_click_on() {
    let mut s = Shell::new_suite((1440, 900), 1.0, Cx::deterministic(), Idiom::Desktop);
    let mut now = 0.0;
    let run = |s: &mut Shell, now: &mut f64, ms: f64| {
        let end = *now + ms;
        while *now < end {
            *now += FRAME_MS;
            let _ = s.frame(*now);
        }
    };
    let shown = |s: &mut Shell| s.suite_mut().unwrap().front_field_text(0);
    run(&mut s, &mut now, 900.0);
    let field = middle(s.suite_mut().unwrap().top_row_rects().0);
    s.tap_at(field, now);
    run(&mut s, &mut now, 200.0);
    assert!(s.wants_text(), "the click gives it the keyboard");
    s.tap_at((field.0, field.1 + 300.0), now);
    assert!(!s.wants_text(), "a click on the page takes it");

    let mut s = Shell::new_suite((1440, 900), 1.0, Cx::deterministic(), Idiom::Desktop);
    run(&mut s, &mut now, 900.0);
    s.tap_at(field, now);
    run(&mut s, &mut now, 200.0);
    // The first letter leads to Suche, the field goes along.
    assert!(s.text_key("n"));
    run(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().tab(), 3);
    assert!(s.wants_text() && s.text_key(" ") && s.text_key("l"));
    run(&mut s, &mut now, 300.0);
    let (text, spot) = shown(&mut s).expect("the field has the keyboard");
    assert_eq!(text, "n l");
    s.tap_at((spot[0], spot[1]), now);
    run(&mut s, &mut now, 900.0);
    assert!(s.wants_text() && s.text_key(" "));
    run(&mut s, &mut now, 300.0);
    let (text, _) = shown(&mut s).expect("still after a click into it");
    assert_eq!((text.len(), text.matches(' ').count()), (4, 2), "{text:?}");
}
