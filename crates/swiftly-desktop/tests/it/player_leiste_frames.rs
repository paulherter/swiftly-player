//! The desktop player's top bar: the menu capsule (Folgen, Ton & Untertitel, Einstellungen, volume) and the system
//! capsule (fullscreen, close), the volume dropping down from its button, and whole track titles in the box.
//! With `SWIFTLY_PROOF_DIR` set the frames are written there as PNGs.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const FRAME_MS: f64 = 1000.0 / 60.0;

fn screen(w: f32, h: f32) -> PlayerScreen {
    let env = Env::new(Size::new(w, h), 1.0, Idiom::Desktop);
    PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::ManyTracks, 0.0)
}

fn run(s: &mut PlayerScreen, now: f64, frames: u32) -> f64 {
    let mut t = now;
    for _ in 0..frames {
        t += FRAME_MS;
        let _ = s.frame(t);
    }
    t
}

fn shot(s: &mut PlayerScreen, name: &str, now: f64) -> f64 {
    let t = run(s, now, 1);
    let (list, _) = s.frame(t);
    if let Some(dir) = std::env::var_os("SWIFTLY_PROOF_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        s.render_software(&list)
            .write_png(&dir.join(format!("{name}.png")))
            .unwrap();
    }
    t
}

fn centre(s: &PlayerScreen, key: &str) -> (f32, f32) {
    let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("no node {key}"));
    (x + w / 2.0, y + h / 2.0)
}

fn tap_key(s: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let (cx, cy) = centre(s, key);
    s.touch_down(cx, cy, now);
    s.touch_up(cx, cy, now + 40.0);
    run(s, now + 40.0, 40)
}

fn volume_calls(s: &PlayerScreen) -> Vec<String> {
    s.engine_calls()
        .into_iter()
        .filter(|c| c.starts_with("volume"))
        .collect()
}

/// Reference is now Catalyst build 61 (`catalyst-player.png`, `PlayerBar.swift`): the top right holds glass circles of 40 (full
/// screen, X) 8 apart, 20 from the edge, centred 52 under the top; the pills (Untertitel & Ton, Einstellungen) stand 8 apart from the
/// left margin 20, 40 high, ending 32 over the bottom edge. There is no capsule and no speaker.
#[test]
fn circles_at_the_top_right_and_pills_at_the_bottom_left() {
    let mut s = screen(1920.0, 1080.0);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(960.0, 600.0, now);
    now = run(&mut s, now, 30);
    shot(&mut s, "01-leiste", now);
    let f = |k: &str| s.frame_of(k).unwrap_or_else(|| panic!("no node {k}"));
    let (tracks, settings) = (f("tracks"), f("settings"));
    let (full, close) = (f("fullscreen"), f("close"));
    for c in [full, close] {
        assert_eq!((c[2], c[3]), (40.0, 40.0), "a circle is 40 across");
        assert_eq!(c[1] + c[3] / 2.0, 52.0, "centred 52 under the top");
    }
    assert!((full[0] + full[2] + 8.0 - close[0]).abs() < 0.5, "8 apart");
    assert!(
        (close[0] + close[2] - (1920.0 - 20.0)).abs() < 0.5,
        "20 from the edge"
    );
    for p in [tracks, settings] {
        assert_eq!(p[3], 40.0, "a pill is 40 high");
        assert!(
            (p[1] + p[3] - (1080.0 - 32.0)).abs() < 0.5,
            "pill ends 32 over the bottom"
        );
    }
    // A title with episodes or chapters starts the row with its Folgen pill.
    let first = s.frame_of("folgen").unwrap_or(tracks);
    assert!(
        (first[0] - 20.0).abs() < 0.5,
        "first pill at the margin: {first:?}"
    );
    if first != tracks {
        assert!(
            (first[0] + first[2] + 8.0 - tracks[0]).abs() < 0.5,
            "8 apart"
        );
    }
    assert!(
        (tracks[0] + tracks[2] + 8.0 - settings[0]).abs() < 0.5,
        "8 apart"
    );
    assert!(
        s.frame_of("mute").is_none(),
        "no speaker button on Catalyst"
    );
}

/// Reference is now Catalyst build 61: there is no volume compartment (the system sets the volume); a hover where the speaker used
/// to be draws nothing and the wheel over that spot is not taken.
#[test]
fn there_is_no_volume_drop_down() {
    let mut s = screen(1920.0, 1080.0);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(1700.0, 52.0, now);
    now = run(&mut s, now, 40);
    assert!(s.frame_of("vol-slider").is_none(), "no drop-down");
    assert!(!s.volume_wheel(1700.0, 52.0, -1.0, false, now));
    assert!(volume_calls(&s).is_empty());
}

#[test]
fn a_long_subtitle_title_uses_the_width_of_its_row() {
    for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0)] {
        let mut s = screen(w, h);
        let mut now = run(&mut s, 0.0, 120);
        s.pointer_move(w / 2.0, h / 2.0, now);
        now = run(&mut s, now, 30);
        now = tap_key(&mut s, "tracks", now);
        now = shot(&mut s, &format!("03-untertitel-{w}"), now);
        let _ = now;
        let [bx, _, bw, _] = s.frame_of("pm-box").expect("the box is open");
        assert!(bx >= 0.0 && bx + bw <= w, "the box stays in the window");
        let mut widest = 0.0_f32;
        for k in 0..40 {
            let (Some(t), Some(r)) = (
                s.frame_of(&format!("pmt:{k}")),
                s.frame_of(&format!("pm:{k}")),
            ) else {
                continue;
            };
            // The label ends inside its row (padding 10 on the right) and has not been given half of it only.
            assert!(
                t[0] + t[2] + 10.0 <= r[0] + r[2] + 0.5,
                "row {k}: {t:?} in {r:?}"
            );
            widest = widest.max(t[2]);
        }
        // Before the fix the longest title was offered 136 pt of a 328 pt row. In Onest, the default face since 18.12., the
        // longest sample title is 250 pt wide (over 300 in Inter), so the bar sits at 200: still above what the bug gave.
        assert!(widest > 200.0, "the long title keeps its width: {widest}");
        assert!(bw > 340.0, "the box grows for a long title: {bw}");
    }
}
