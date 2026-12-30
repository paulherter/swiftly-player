//! The Mac has no account footer in the sidebar: the profile is the round avatar at the right end of the top row. A click
//! anywhere on the avatar opens the menu that leads to the settings, and its accessibility bounds are the click area.
#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use swiftly_desktop::shell::Shell;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Idiom};

const STEP: f64 = 1000.0 / 60.0;

fn shell() -> Shell {
    Shell::new_suite((1440, 900), 1.0, Cx::deterministic(), Idiom::Desktop)
}

fn run(s: &mut Shell, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
    }
}

fn flat(nodes: &[A11yNode], out: &mut Vec<A11yNode>) {
    for n in nodes {
        out.push(n.clone());
        flat(&n.children, out);
    }
}

fn avatar(s: &Shell) -> [f32; 4] {
    named(s, "Profil").expect("the profile avatar is announced")
}

fn named(s: &Shell, label: &str) -> Option<[f32; 4]> {
    let mut v = Vec::new();
    flat(&s.a11y_nodes().1, &mut v);
    v.into_iter()
        .find(|n| n.label == label)
        .and_then(|n| n.bounds)
}

#[test]
fn a_screen_reader_can_press_the_profile_avatar() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    let mut v = Vec::new();
    flat(&s.a11y_nodes().1, &mut v);
    let face = v
        .iter()
        .find(|n| n.label == "Profil")
        .expect("the profile avatar is announced");
    assert!(face.activatable, "the avatar offers no press: {face:?}");
}

#[test]
fn a_click_anywhere_on_the_profile_avatar_leads_to_the_settings() {
    // Fractions of the avatar's width and height.
    for (fx, long) in [0.2_f32, 0.5, 0.8]
        .into_iter()
        .flat_map(|f| [(f, false), (f, true)])
    {
        swiftly_desktop::desk::set_card(if long {
            swiftly_desktop::desk::Card::account(
                "A very long display name for the footer",
                "https://media.example-server-with-a-long-name.org:32400/",
            )
        } else {
            swiftly_desktop::desk::Card::Demo
        });
        let mut s = shell();
        let mut now = 0.0;
        run(&mut s, &mut now, 600.0);
        let b = avatar(&s);
        assert!(
            (b[2] - 42.0).abs() < 4.0 && (b[3] - 42.0).abs() < 4.0,
            "the avatar is 42 pt round: {b:?}"
        );
        let p = (b[0] + b[2] * fx, b[1] + b[3] / 2.0);
        s.tap_at(p, now + 50.0);
        now += 200.0;
        run(&mut s, &mut now, 400.0);
        let row = named(&s, "Einstellungen").unwrap_or_else(|| {
            panic!("a click at {fx} of the avatar ({p:?}, box {b:?}) opens its menu")
        });
        s.tap_at((row[0] + row[2] / 2.0, row[1] + row[3] / 2.0), now);
        now += 200.0;
        run(&mut s, &mut now, 300.0);
        assert_eq!(
            s.suite_mut().unwrap().form_open(),
            Some("settings"),
            "at {fx}"
        );
    }
}

fn tap_top_search(s: &mut Shell, now: f64) {
    let ([x, y, w, h], _) = s.suite_mut().unwrap().top_row_rects();
    s.tap_at((x + w / 2.0, y + h / 2.0), now);
}

#[test]
fn top_search_keeps_the_first_letter_before_the_next_frame() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    tap_top_search(&mut s, now);
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
    assert!(s.wants_text());
    assert!(s.text_key("N"));
    assert_eq!(s.suite_mut().unwrap().tab(), 3);
    assert!(s.text_key("ord"));
    assert_eq!(s.suite_mut().unwrap().search().text(), "Nord");
    assert!(s.suite_mut().unwrap().run_command("cmd.movies", now + 60.0));
    now += 80.0;
    run(&mut s, &mut now, 500.0);
    tap_top_search(&mut s, now);
    assert_eq!(s.suite_mut().unwrap().tab(), 1);
    assert!(s.text_key("Film"));
    assert_eq!(s.suite_mut().unwrap().search().text(), "Film");
}

#[test]
fn top_search_commits_only_after_composition_and_escape_drops_preedit() {
    use swiftly_text::TextInputEvent as E;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    tap_top_search(&mut s, now);
    let preedit = E::Preedit {
        text: "にほん".into(),
        cursor: None,
    };
    assert!(s.text_event(&preedit));
    now += 50.0;
    run(&mut s, &mut now, 80.0);
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
    let mut nodes = Vec::new();
    flat(&s.a11y_nodes().1, &mut nodes);
    assert!(
        nodes
            .iter()
            .any(|n| n.key == "top.search" && n.focused && n.editable && n.bounds.is_some())
    );
    assert!(s.ime_state().allowed && s.ime_state().area.is_some());
    assert!(s.text_key("\u{1b}"));
    assert!(!s.wants_text());
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
    tap_top_search(&mut s, now);
    assert!(s.text_event(&preedit));
    assert!(s.text_event(&E::Commit("日本".into())));
    assert_eq!(s.suite_mut().unwrap().tab(), 3);
    assert_eq!(s.suite_mut().unwrap().search().text(), "日本");
    assert!(s.wants_text());
}
