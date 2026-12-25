//! The frame that opens the player is already drawn at the player's size (1:1), not at the pages' Mac scale first.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::desk;
use swiftly_desktop::shell::Shell;
use swiftly_ui::{Cx, Idiom};

/// A window laid out for the pages in which a click on a tile has just started the demo film, and the time.
fn film_opened() -> (Shell, f64) {
    let mut shell = Shell::new_suite((1280, 800), 1.0, Cx::deterministic(), Idiom::Desktop);
    // The window is laid out for the pages (0.88), as the app does before any film plays.
    shell.resize((1280, 800), desk::render_factor());
    let mut now = 0.0;
    for _ in 0..20 {
        now += 16.0;
        let _ = shell.frame(now);
    }
    assert!(!shell.player_open());
    // Click through the screen until a tile starts a film (the Continue rail resumes at once).
    'scan: for yi in 0..14 {
        for xi in 0..14 {
            let p = (
                1280.0 * (0.2 + 0.05 * xi as f32),
                800.0 * (0.25 + 0.05 * yi as f32),
            );
            shell.tap_at(p, now);
            now += 80.0;
            if shell.player_open() {
                break 'scan;
            }
        }
    }
    assert!(shell.player_open(), "no tile started the demo film");
    (shell, now)
}

#[test]
fn the_frame_that_opens_the_player_is_built_at_the_players_scale() {
    let (mut shell, now) = film_opened();
    // The shell was still sized for the pages when the player came up: the settled frame fixes that before it is shown.
    let (list, _) = shell.frame_settled(now + 16.0, 1.0);
    assert!(
        (list.scale() - desk::ui_factor()).abs() < 1e-6,
        "the first player frame was drawn at {} instead of {}",
        list.scale(),
        desk::ui_factor()
    );
}

/// The controls leave as soon as the pointer goes up to the caption strip, but the pointer itself stays there: its
/// buttons (minimise, maximise, close) are hit with it.
#[test]
fn the_pointer_stays_over_the_caption_strip_of_a_playing_film() {
    let (mut shell, mut now) = film_opened();
    shell.set_strip(true, 1.0);
    let mut run = |shell: &mut Shell, ms: f64| {
        let end = now + ms;
        while now < end {
            now += 16.0;
            let _ = shell.frame_settled(now, 1.0);
        }
        now
    };
    let at = run(&mut shell, 1000.0);
    shell.cursor_moved((640.0, 400.0), at);
    let at = run(&mut shell, 100.0);
    assert!(!shell.cursor_hidden(), "a movement shows the pointer");
    let y = f64::from(shell.strip_px()) / 2.0;
    assert!(y > 0.0, "the strip is up");
    shell.cursor_moved((1200.0, y), at);
    let _ = run(&mut shell, 6000.0);
    assert!(!shell.cursor_hidden(), "the pointer stays over the strip");
    let at = run(&mut shell, 16.0);
    shell.cursor_moved((640.0, 400.0), at);
    let _ = run(&mut shell, 6000.0);
    assert!(shell.cursor_hidden(), "over the picture it goes");
}

/// Runs the shell until `ms` later and gives the time.
fn run(shell: &mut Shell, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += 16.0;
        let _ = shell.frame_settled(*now, 1.0);
    }
}

/// The middle of the control with one of these names in window points.
fn middle_of(shell: &Shell, names: &[&str]) -> (f32, f32) {
    fn find(n: &swiftly_ui::a11y::A11yNode, names: &[&str]) -> Option<[f32; 4]> {
        if names.contains(&n.label.as_str()) {
            return n.bounds;
        }
        n.children.iter().find_map(|c| find(c, names))
    }
    let (_, nodes) = shell.a11y_nodes();
    let b = nodes
        .iter()
        .find_map(|n| find(n, names))
        .unwrap_or_else(|| panic!("no control {names:?}"));
    (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0)
}

/// Back, play and forward stand in the middle of the whole window, title bar included, at every size; in full screen,
/// without the bar, in the middle of the screen.
#[test]
fn the_middle_buttons_stand_in_the_middle_of_the_whole_window() {
    let (mut shell, mut now) = film_opened();
    for (strip, size) in [
        (true, (1280, 800)),
        (true, (900, 640)),
        (true, (1920, 1010)),
        (false, (1920, 1080)),
    ] {
        shell.set_strip(strip, 1.0);
        shell.resize(size, desk::ui_factor());
        run(&mut shell, &mut now, 1500.0);
        shell.cursor_moved((f64::from(size.0) / 2.0, f64::from(size.1) / 3.0), now);
        run(&mut shell, &mut now, 600.0);
        assert_eq!(shell.strip_px() > 0, strip);
        let k = desk::ui_factor();
        let (w, h) = (size.0 as f32 / k, size.1 as f32 / k);
        let (x, y) = middle_of(
            &shell,
            &[swiftly_l10n::tr("Pause"), swiftly_l10n::tr("Wiedergabe")],
        );
        assert!((x - w / 2.0).abs() <= 1.0, "{size:?}: x {x} of {w}");
        assert!((y - h / 2.0).abs() <= 1.0, "{size:?}: y {y} of {h}");
    }
}

/// While a film is open the caption strip is black, with and without the controls; outside the player it is as before.
#[test]
fn the_caption_strip_of_a_film_is_black() {
    let (mut shell, mut now) = film_opened();
    shell.set_strip(true, 1.0);
    let strip = |shell: &mut Shell, now: f64| {
        let (list, _) = shell.frame_settled(now, 1.0);
        let out = shell.render_software(&list);
        [out.pixel(4, 4), out.pixel(400, 15), out.pixel(1000, 28)]
    };
    run(&mut shell, &mut now, 1500.0);
    shell.cursor_moved((640.0, 300.0), now);
    run(&mut shell, &mut now, 600.0);
    now += 16.0;
    assert_eq!(strip(&mut shell, now), [[0, 0, 0, 255]; 3], "with controls");
    run(&mut shell, &mut now, 7000.0);
    now += 16.0;
    assert_eq!(strip(&mut shell, now), [[0, 0, 0, 255]; 3], "without");

    let mut page = Shell::new_suite((1280, 800), 1.0, Cx::deterministic(), Idiom::Desktop);
    page.set_strip(true, 1.0);
    page.resize((1280, 800), desk::render_factor());
    let mut at = 0.0;
    run(&mut page, &mut at, 320.0);
    assert_ne!(strip(&mut page, at + 16.0)[1], [0, 0, 0, 255], "on a page");
}
