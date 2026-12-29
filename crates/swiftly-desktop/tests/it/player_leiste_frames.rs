//! The desktop player's bar: the glass circles at the top right (speaker, full screen, X), the pills at the bottom left, the
//! volume dropping down from the speaker, and whole track titles in the box.
//! With `SWIFTLY_PROOF_DIR` set the frames are written there as PNGs.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{PlayerIntent, PlayerLayer};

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

/// Reference is now Catalyst build 61 (`catalyst-player.png`, `PlayerBar.swift`): the top right holds glass circles of 40 (speaker,
/// full screen, X) 8 apart, 20 from the edge, centred 52 under the top; the pills (Untertitel & Ton, Einstellungen) stand 8 apart from the
/// left margin 20, 40 high, ending 32 over the bottom edge. There is no capsule.
/// The speaker is the desktop's own (F-576).
#[test]
fn circles_at_the_top_right_and_pills_at_the_bottom_left() {
    let mut s = screen(1920.0, 1080.0);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(960.0, 600.0, now);
    now = run(&mut s, now, 30);
    shot(&mut s, "01-leiste", now);
    let f = |k: &str| s.frame_of(k).unwrap_or_else(|| panic!("no node {k}"));
    let (tracks, settings) = (f("tracks"), f("settings"));
    let (mute, full, close) = (f("mute"), f("fullscreen"), f("close"));
    for c in [mute, full, close] {
        assert_eq!((c[2], c[3]), (40.0, 40.0), "a circle is 40 across");
        assert_eq!(c[1] + c[3] / 2.0, 52.0, "centred 52 under the top");
    }
    assert!((mute[0] + mute[2] + 8.0 - full[0]).abs() < 0.5, "8 apart");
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
}

fn last_volume(s: &PlayerScreen) -> Option<String> {
    volume_calls(s).pop()
}

/// The player with the mouse on the speaker and the drop-down out; the time after that.
fn with_open_slider() -> (PlayerScreen, f64) {
    let mut s = screen(1920.0, 1080.0);
    s.cx().mouse_press.set(true);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(960.0, 600.0, now);
    now = run(&mut s, now, 30);
    let (mx, my) = centre(&s, "mute");
    s.pointer_move(mx, my, now);
    now = run(&mut s, now, 40);
    (s, now)
}

/// F-576: the pointer on the speaker opens the slider under it, it stays on the way down, and a press, a drag and the wheel set
/// the volume. Away from it the slider goes and its place takes no press.
#[test]
fn the_volume_drops_down_from_the_speaker_and_follows_drag_and_wheel() {
    let (mut s, mut now) = with_open_slider();
    now = shot(&mut s, "02-lautstaerke", now);
    let mute = s.frame_of("mute").unwrap();
    let panel = s.frame_of("vol-slider").expect("the drop-down exists");
    assert!(panel[1] >= mute[1] + mute[3], "it hangs under the speaker");
    assert!(
        (panel[0] - mute[0]).abs() < 0.5 && (panel[2] - mute[2]).abs() < 0.5,
        "as wide as the speaker"
    );
    assert!(volume_calls(&s).is_empty(), "opening changes nothing");
    // The way down, slowly: over the gap between the two as well.
    let x = mute[0] + mute[2] / 2.0;
    let middle = panel[1] + panel[3] / 2.0;
    let mut y = mute[1] + mute[3] / 2.0;
    while y < middle {
        y += 2.0;
        s.pointer_move(x, y, now);
        now = run(&mut s, now, 6);
    }
    // Drag: past the top is 100 %, past the bottom 0 %.
    s.touch_down(x, middle, now);
    let pressed = last_volume(&s).expect("the press sets the volume");
    assert!(
        pressed != "volume 100" && pressed != "volume 0",
        "{pressed}"
    );
    s.touch_move(x, panel[1] - 40.0, now + 20.0);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 100"));
    s.touch_move(x, panel[1] + panel[3] + 200.0, now + 40.0);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 0"));
    s.touch_up(x, middle, now + 60.0);
    assert_eq!(last_volume(&s), Some(pressed));
    now = run(&mut s, now + 60.0, 10);
    // The wheel, over the slider and over the speaker: a notch is 5 %.
    let level = |s: &PlayerScreen| -> i32 {
        let call = last_volume(s).unwrap();
        call.trim_start_matches("volume ").parse().unwrap()
    };
    let before = level(&s);
    assert!(s.volume_wheel(x, middle, -1.0, false, now));
    assert_eq!(level(&s), before - 5);
    assert!(s.volume_wheel(x, mute[1] + 5.0, 1.0, false, now));
    assert_eq!(level(&s), before);
    // Away: the slider goes, and a press where it was sets nothing.
    s.pointer_move(960.0, 600.0, now);
    now = run(&mut s, now, 120);
    let calls = volume_calls(&s).len();
    assert!(!s.volume_wheel(x, middle, -1.0, false, now));
    s.touch_down(x, middle, now);
    s.touch_up(x, middle, now + 30.0);
    assert_eq!(volume_calls(&s).len(), calls);
}

/// The controls of a running film go after four seconds, but not while the slider is out.
#[test]
fn the_controls_stay_while_the_volume_slider_is_out() {
    let (mut s, mut now) = with_open_slider();
    now = run(&mut s, now, 60 * 9);
    assert!(
        s.vm().controls().visible,
        "the pointer rests on the speaker"
    );
    s.pointer_move(960.0, 600.0, now);
    run(&mut s, now, 60 * 6);
    assert!(!s.vm().controls().visible, "and they go once it has left");
}

/// The pill is as wide as the speaker, so it holds the bare number with air on both sides ("100 %" touched both edges); a
/// screen reader still hears the percent. The line is white like the time bar.
#[test]
fn the_volume_pill_has_the_bare_number_and_a_white_line() {
    fn value(nodes: &[swiftly_ui::a11y::A11yNode]) -> Option<String> {
        nodes.iter().find_map(|n| {
            (n.key == "volume")
                .then(|| n.value.clone())
                .flatten()
                .or_else(|| value(&n.children))
        })
    }
    let (mut s, mut now) = with_open_slider();
    let pill = s.frame_of("vol-slider").unwrap();
    let figure = s.frame_of("vol-figure").unwrap();
    assert!(
        figure[0] - pill[0] >= 8.0 && pill[0] + pill[2] - figure[0] - figure[2] >= 8.0,
        "{figure:?} in {pill:?}"
    );
    assert_eq!(value(&s.a11y_nodes()).as_deref(), Some("100 %"));
    for _ in 0..10 {
        s.key(PlayerKey::Down, now);
    }
    now = run(&mut s, now, 40);
    assert_eq!(value(&s.a11y_nodes()).as_deref(), Some("50 %"));
    let (list, _) = s.frame(now);
    let img = s.render_software(&list);
    let column = (pill[0] + pill[2] / 2.0) as usize;
    let white = |down: f32| {
        img.pixel(column, (pill[1] + down) as usize)[..3]
            .iter()
            .all(|v| *v > 240)
    };
    // The track runs from 12 to 100 below the pill's top; at 50 the thumb's centre is at 56.
    assert!(white(90.0), "the line below the thumb is white");
    assert!(!white(25.0), "the track above it is not");
}

/// Held longer than the controls stay, and beside the pill: neither the controls nor the slider go before the button is let go.
#[test]
fn a_held_drag_keeps_the_slider_and_the_controls() {
    let (mut s, mut now) = with_open_slider();
    let [x, y, w, h] = s.frame_of("vol-slider").unwrap();
    let x = x + w / 2.0;
    s.pointer_move(x, y + h / 2.0, now);
    s.touch_down(x, y + h / 2.0, now);
    // Out of the pill to the side, as the window sends it: the pointer and the press.
    s.pointer_move(x - 300.0, y + 47.0, now + 20.0);
    s.touch_move(x - 300.0, y + 47.0, now + 20.0);
    let held = last_volume(&s);
    now = run(&mut s, now + 20.0, 60 * 7);
    assert!(s.vm().controls().visible, "the controls stay");
    assert!(slider_drawn(&mut s, now), "the slider stays");
    assert_eq!(last_volume(&s), held);
    s.touch_up(x - 300.0, y + 47.0, now);
    run(&mut s, now, 60 * 7);
    assert!(!s.vm().controls().visible, "and they go after it");
}

/// A click on the speaker mutes, the next one brings the volume back. A finger has no hover: its first tap opens the slider.
#[test]
fn the_speaker_mutes_and_a_finger_opens_the_slider_first() {
    let (mut s, mut now) = with_open_slider();
    s.key(PlayerKey::Down, now);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 95"));
    now = tap_key(&mut s, "mute", now);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 0"));
    now = tap_key(&mut s, "mute", now);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 95"));

    let mut s2 = screen(1920.0, 1080.0);
    now = run(&mut s2, now, 120);
    s2.send_intent(PlayerIntent::WakeControls, now);
    now = run(&mut s2, now, 30);
    now = tap_key(&mut s2, "mute", now);
    assert!(volume_calls(&s2).is_empty(), "the first tap only opens");
    let [x, y, w, h] = s2.frame_of("vol-slider").unwrap();
    s2.touch_down(x + w / 2.0, y + h / 2.0, now);
    s2.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    now = run(&mut s2, now + 40.0, 5);
    assert!(!volume_calls(&s2).is_empty(), "the finger sets the volume");
    let _ = tap_key(&mut s2, "mute", now);
    assert_eq!(last_volume(&s2).as_deref(), Some("volume 0"));
}

/// Dragged to 0, the speaker brings back the value from before the drag: not the one of an earlier mute, not 1 %, and not a
/// value the drag only passed.
#[test]
fn after_a_drag_to_zero_the_speaker_brings_back_the_value_before_the_drag() {
    let (mut s, mut now) = with_open_slider();
    // An earlier mute, at 100.
    now = tap_key(&mut s, "mute", now);
    now = tap_key(&mut s, "mute", now);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 100"));
    for _ in 0..4 {
        assert!(s.key(PlayerKey::Down, now));
    }
    assert_eq!(last_volume(&s).as_deref(), Some("volume 80"));
    let [x, y, w, h] = s.frame_of("vol-slider").unwrap();
    let x = x + w / 2.0;
    s.pointer_move(x, y + h / 2.0, now);
    now = run(&mut s, now, 5);
    s.touch_down(x, y + h / 2.0, now);
    s.touch_move(x, y + h * 0.6, now + 20.0);
    s.touch_move(x, y + h + 200.0, now + 40.0);
    s.touch_up(x, y + h + 200.0, now + 60.0);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 0"));
    now = run(&mut s, now + 60.0, 5);
    let _ = tap_key(&mut s, "mute", now);
    assert_eq!(last_volume(&s).as_deref(), Some("volume 80"));
}

/// Steps of the wheel or the arrows in a row are one movement: at 0 the mute key brings back the value it started from. After a
/// pause a new movement starts.
#[test]
fn after_steps_to_zero_the_mute_key_brings_back_the_value_before_them() {
    type Step = fn(&mut PlayerScreen, f64) -> bool;
    let ways: [(&str, Step); 2] = [
        ("wheel", |s, now| {
            s.volume_wheel_on_picture(-1.0, false, now)
        }),
        ("down", |s, now| s.key(PlayerKey::Down, now)),
    ];
    for (name, step) in ways {
        let mut s = screen(1280.0, 800.0);
        let mut now = run(&mut s, 0.0, 120);
        // An earlier mute, at 100, then down to 60.
        s.key(PlayerKey::Char('m'), now);
        s.key(PlayerKey::Char('m'), now);
        for _ in 0..8 {
            now = run(&mut s, now, 6);
            assert!(step(&mut s, now), "{name}");
        }
        assert_eq!(last_volume(&s).as_deref(), Some("volume 60"), "{name}");
        // The pause, then all the way down.
        now = run(&mut s, now, 120);
        for _ in 0..13 {
            now = run(&mut s, now, 6);
            assert!(step(&mut s, now), "{name}");
        }
        assert_eq!(last_volume(&s).as_deref(), Some("volume 0"), "{name}");
        s.key(PlayerKey::Char('m'), now);
        assert_eq!(last_volume(&s).as_deref(), Some("volume 60"), "{name}");
    }
}

/// Whether the slider is drawn: its white thumb is on the track.
fn slider_drawn(s: &mut PlayerScreen, now: f64) -> bool {
    let (list, _) = s.frame(now);
    let img = s.render_software(&list);
    let [x, y, w, h] = s.frame_of("vol-slider").unwrap();
    let column = (x + w / 2.0) as usize;
    ((y as usize + 8)..(y + h) as usize - 30)
        .filter(|&row| img.pixel(column, row)[..3].iter().all(|v| *v > 240))
        .count()
        >= 6
}

/// The wheel over the picture, the arrows and M show the value at once, also with the controls away, and the slider goes by
/// itself. The same code runs on Windows and Linux, so the test asks for no system.
#[test]
fn wheel_arrows_and_mute_show_the_slider_from_hidden_controls() {
    type Change = fn(&mut PlayerScreen, f64) -> bool;
    let ways: [(&str, Change); 4] = [
        ("wheel", |s, now| {
            s.volume_wheel_on_picture(-1.0, false, now)
        }),
        ("up", |s, now| s.key(PlayerKey::Up, now)),
        ("down", |s, now| s.key(PlayerKey::Down, now)),
        ("m", |s, now| s.key(PlayerKey::Char('m'), now)),
    ];
    for (name, change) in ways {
        let mut s = screen(1280.0, 800.0);
        let mut now = run(&mut s, 0.0, 60 * 7);
        assert!(!s.vm().controls().visible, "{name}: the controls are away");
        assert!(!slider_drawn(&mut s, now), "{name}: and the slider too");
        assert!(change(&mut s, now), "{name}");
        now = run(&mut s, now, 40);
        assert!(slider_drawn(&mut s, now), "{name}: the value is seen");
        now = run(&mut s, now, 90);
        assert!(!slider_drawn(&mut s, now), "{name}: it goes by itself");
    }
}

/// Windows sends a touchpad as small fractions of a line: ten tenths are one notch, none is lost or rounded up.
#[test]
fn fractions_of_a_notch_add_up() {
    let mut s = screen(1280.0, 800.0);
    let now = run(&mut s, 0.0, 120);
    for i in 0..10 {
        assert!(s.volume_wheel_on_picture(-0.1, false, now + f64::from(i)));
    }
    assert_eq!(last_volume(&s).as_deref(), Some("volume 95"));
}

/// F-382: under an open list or menu the wheel belongs to the list, also where the speaker stands.
#[test]
fn the_wheel_over_an_open_list_leaves_the_volume_alone() {
    let (mut s, mut now) = with_open_slider();
    let (x, y) = centre(&s, "mute");
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Tracks)), now);
    now = run(&mut s, now, 40);
    assert!(!s.volume_wheel(x, y, -1.0, false, now));
    assert!(!s.volume_wheel_on_picture(-1.0, false, now));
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
