//! The player's reading list: in window points like the buttons (no sidebar shift) and with the Mac's German labels.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
    }
}

fn flat<'a>(n: &'a [A11yNode], out: &mut Vec<&'a A11yNode>) {
    for x in n {
        out.push(x);
        flat(&x.children, out);
    }
}

fn open_title(s: &mut Suite, now: &mut f64, size: (f32, f32)) {
    // The Movies grid, then taps on a 48 pt grid over the content column until a cover opens its title page.
    assert!(s.goto_tab(1, *now));
    run_for(s, now, 600.0);
    let mut y = size.1 * 0.2;
    while y < size.1 - 10.0 {
        let mut x = 240.0;
        while x < size.0 - 10.0 {
            s.touch_down(x, y, *now);
            s.touch_up(x, y, *now + 40.0);
            *now += 80.0;
            if s.title_open() {
                return;
            }
            x += 48.0;
        }
        y += 48.0;
    }
    panic!("no title at {size:?}");
}

fn open_player(size: (f32, f32)) -> (Suite, f64) {
    let env = Env::new(Size::new(size.0, size.1), 1.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    run_for(&mut s, &mut now, 300.0);
    open_title(&mut s, &mut now, size);
    run_for(&mut s, &mut now, 1300.0);
    // reference is now Catalyst build 61: the title page has the "Zurück" button at the top left (catalyst-film.png); the old
    // blind scan from 20 % of the width / 8 % of the height tapped it first and left the page. Tap the play button itself.
    {
        let (_, ns) = s.a11y_nodes();
        let mut v = Vec::new();
        flat(&ns, &mut v);
        let b = v
            .iter()
            .find(|n| n.label.starts_with("Fortsetzen") || n.label.starts_with("Abspielen"))
            .and_then(|n| n.bounds)
            .expect("the play button");
        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        now += 80.0;
    }
    assert!(s.player_open());
    run_for(&mut s, &mut now, 800.0);
    (s, now)
}

#[test]
fn the_player_nodes_sit_on_the_buttons_and_speak_german() {
    let (mut s, _) = open_player((1280.0, 800.0));
    let mine = s.player().unwrap().a11y_nodes();
    let own: Vec<[f32; 4]> = {
        let mut v = Vec::new();
        flat(&mine, &mut v);
        v.iter().filter_map(|n| n.bounds).collect()
    };
    let (_, nodes) = s.a11y_nodes();
    let mut all = Vec::new();
    flat(&nodes, &mut all);
    let shown: Vec<[f32; 4]> = all.iter().filter_map(|n| n.bounds).collect();
    assert_eq!(
        shown, own,
        "the window nodes are the player's own, unshifted"
    );
    let labels: Vec<&str> = all.iter().map(|n| n.label.as_str()).collect();
    for raw in [
        "fullscreen",
        "mute",
        "close",
        "tracks",
        "episodes",
        "settings",
    ] {
        assert!(!labels.contains(&raw), "raw label {raw}: {labels:?}");
    }
    assert!(
        labels.iter().any(|l| l.starts_with("Vollbild")),
        "{labels:?}"
    );
    // Reference is now Catalyst build 61: the pills carry the visible words; the speaker is the desktop's own (F-576).
    for word in ["Untertitel & Ton", "Einstellungen", "Ton aus"] {
        assert!(labels.contains(&word), "{word}: {labels:?}");
    }
}

/// The detail page has one "Zurück": the back disc of the window's top row (48 wide, its edge 16 from the content column, its
/// centre on the row's line at 40). Reworked with the Catalyst port: the history arrows and their chevron in a 52 pt strip are
/// gone (the Catalyst app has none), so the node sits on the disc, 220 + 16 + 24 from the left and 40 down.
#[test]
fn the_detail_back_node_sits_on_the_back_disc() {
    for size in [(1280.0_f32, 800.0_f32), (1920.0, 1080.0)] {
        let env = Env::new(Size::new(size.0, size.1), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let mut now = 0.0;
        run_for(&mut s, &mut now, 300.0);
        open_title(&mut s, &mut now, size);
        run_for(&mut s, &mut now, 1300.0);
        let (_, nodes) = s.a11y_nodes();
        let mut all = Vec::new();
        flat(&nodes, &mut all);
        let back: Vec<[f32; 4]> = all
            .iter()
            .filter(|n| n.label == "Zurück")
            .filter_map(|n| n.bounds)
            .collect();
        assert_eq!(back.len(), 1, "{size:?}: one back node, got {back:?}");
        for b in &back {
            let (cx, cy) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
            assert!(
                // `SwiftlyTopRow`: the disc is 48 wide, 16 from the column and from the window's top.
                (cx - (220.0 + 16.0 + 24.0)).abs() < 1.0 && (cy - 40.0).abs() < 1.0,
                "{size:?}: back centred at ({cx}, {cy})"
            );
        }
    }
}
