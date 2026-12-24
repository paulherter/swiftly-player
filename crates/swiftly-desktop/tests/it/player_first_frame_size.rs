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
