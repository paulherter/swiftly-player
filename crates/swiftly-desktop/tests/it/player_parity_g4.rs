//! Player parity with the Mac (audit g4): what the player reads from settings and shows.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};

fn screen() -> PlayerScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let _ = s.frame(0.0);
    s
}

fn store(tag: &str) -> Arc<JsonFileStore> {
    let dir = std::env::temp_dir().join(format!("g4-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Arc::new(JsonFileStore::open(dir.join("settings.json")).unwrap())
}

/// The skip widths, auto skip and "next episode automatically" come from the settings, like `CorePlaybackBackend.prefs`.
#[test]
fn the_player_reads_its_prefs_from_the_settings() {
    let mut s = screen();
    // Nothing stored: the Mac's own defaults (back 10, forward 10), next episode on.
    let st = store("prefs");
    s.set_store(Arc::clone(&st), 0.0);
    assert_eq!(
        (s.prefs().back_seconds, s.prefs().forward_seconds),
        (10, 10)
    );
    assert!(s.prefs().next_automatic && !s.prefs().auto_skip);
    st.set("zurueckSek", Value::Int(15)).unwrap();
    st.set("vorSek", Value::Int(45)).unwrap();
    st.set("introAbspannAuto", Value::Bool(true)).unwrap();
    st.set("naechsteAuto", Value::Bool(false)).unwrap();
    s.set_store(Arc::clone(&st), 0.0);
    let p = s.prefs();
    assert_eq!((p.back_seconds, p.forward_seconds), (15, 45));
    assert!(p.auto_skip && !p.next_automatic);
}

/// A skip of the forward button moves by the stored width.
#[test]
fn the_forward_button_skips_the_stored_width() {
    let mut s = screen();
    let st = store("skip");
    st.set("vorSek", Value::Int(45)).unwrap();
    s.set_store(st, 0.0);
    let before = s.vm().transport().position;
    s.send_intent(swiftly_vm::PlayerIntent::Forward, 10.0);
    let _ = s.frame(20.0);
    let after = s.vm().transport().position;
    assert!(after - before >= 44.0, "moved {}", after - before);
}

fn boxes(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<[f32; 4]>) {
    for x in n {
        out.extend(x.bounds);
        boxes(&x.children, out);
    }
}

/// Reference is now Catalyst build 61: the glass circles of the top right are 40 x 40 with their centre 52 under the top
/// (`BarTop`; hand over only with a device to hand over to).
#[test]
fn the_circles_sit_on_the_catalyst_line() {
    let mut s = screen();
    for t in 0..120 {
        let _ = s.frame(f64::from(t) * 16.0);
    }
    let mut all = Vec::new();
    boxes(&s.a11y_nodes(), &mut all);
    let rail: Vec<_> = all
        .iter()
        .filter(|b| b[1] < 100.0 && (b[2] - 40.0).abs() < 0.1 && (b[3] - 40.0).abs() < 0.1)
        .collect();
    assert!(rail.len() >= 2, "the circles: {rail:?}");
    for b in rail {
        let mid = b[1] + b[3] / 2.0;
        assert!((mid - 52.0).abs() < 0.6, "circle centre {mid}");
    }
}

/// A film keeps its Folgen pill (it opens the chapters) and has no line under the title; the transcode warning is not part of
/// Catalyst's header (reference is now Catalyst build 61).
#[test]
fn a_film_keeps_the_pill_and_the_header_has_no_transcode_line() {
    let count = |s: &PlayerScreen| {
        let mut all = Vec::new();
        boxes(&s.a11y_nodes(), &mut all);
        all.iter()
            .filter(|b| (b[3] - 40.0).abs() < 0.1 && b[1] > 600.0)
            .count()
    };
    let mut s = screen();
    for t in 0..120 {
        let _ = s.frame(f64::from(t) * 16.0);
    }
    let with = count(&s);
    assert!(with >= 2, "Untertitel & Ton and Einstellungen at least");
    s.set_title_kind(false, false);
    for t in 120..240 {
        let _ = s.frame(f64::from(t) * 16.0);
    }
    assert_eq!(count(&s), with, "the Folgen pill stays for a film");
    let lines = |s: &PlayerScreen| {
        let mut all = Vec::new();
        boxes(&s.a11y_nodes(), &mut all);
        all.iter()
            .filter(|b| b[0] < 400.0 && b[1] > 60.0 && b[1] < 110.0)
            .count()
    };
    let before = lines(&s);
    s.set_title_kind(false, true);
    for t in 240..360 {
        let _ = s.frame(f64::from(t) * 16.0);
    }
    assert_eq!(lines(&s), before, "no transcode label in the header");
}

fn labels(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
    for x in n {
        out.push(x.label.clone());
        labels(&x.children, out);
    }
}

/// A failed start shows the Mac's page: "Das startet nicht", the text and the two buttons of the core's `Failure::START`.
#[test]
fn a_failed_start_shows_the_mac_page_with_two_buttons() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Failed, 0.0);
    for t in 0..60 {
        let _ = s.frame(f64::from(t) * 16.0);
    }
    let mut all = Vec::new();
    labels(&s.a11y_nodes(), &mut all);
    let text = all.join(" | ");
    for want in [
        "Das startet nicht",
        "Erneut versuchen",
        "Schließen",
        "Die Datei oder der Server liefert kein Bild",
    ] {
        assert!(text.contains(want), "{want:?} missing in {text}");
    }
    assert!(!text.contains("Die Wiedergabe hat nicht geklappt"));
}

/// The page of a failed start lies under the top bar of the player (`player_desktop_error` on the Mac: the title, hand over,
/// full screen and X); it stays up, its buttons work, and what they open lies over the page.
#[test]
fn a_failed_start_keeps_the_top_bar() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Failed, 0.0);
    let mut now = 0.0;
    let run = |s: &mut PlayerScreen, now: &mut f64, ms: f64| {
        let to = *now + ms;
        while *now < to {
            *now += 16.0;
            let _ = s.frame(*now);
        }
        let (list, _) = s.frame(*now);
        s.render_software(&list)
    };
    // Pixels of white words or symbols in a frame.
    let white = |img: &swiftly_render::RgbaImage, [x, y, w, h]: [f32; 4]| {
        (x as usize..(x + w) as usize)
            .flat_map(|x| (y as usize..(y + h) as usize).map(move |y| (x, y)))
            .filter(|&(x, y)| img.pixel(x, y)[..3].iter().all(|v| *v > 200))
            .count()
    };
    let title = [16.0, 16.0, 500.0, 60.0];
    // Longer than the four seconds after which the controls of a running film go.
    for wait in [600.0, 6_000.0] {
        let img = run(&mut s, &mut now, wait);
        assert!(white(&img, title) > 50, "the title after {now} ms");
        let mut right = 0.0;
        for key in ["handover", "mute", "fullscreen", "close"] {
            let at = s.frame_of(key).unwrap_or_else(|| panic!("no {key}"));
            assert!(at[0] > right, "{key} stands right of the one before");
            right = at[0];
            assert!(white(&img, at) > 10, "{key} after {now} ms");
        }
    }
    let press = |s: &mut PlayerScreen, now: f64, key: &str| {
        let [x, y, w, h] = s.frame_of(key).unwrap();
        s.touch_down(x + w / 2.0, y + h / 2.0, now);
        s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    };
    let _ = s.take_fullscreen_request();
    press(&mut s, now, "fullscreen");
    assert!(s.take_fullscreen_request());
    now += 1_000.0;
    let before = run(&mut s, &mut now, 100.0);
    press(&mut s, now, "handover");
    now += 40.0;
    let after = run(&mut s, &mut now, 900.0);
    let row = s.frame_of("pm-device-icon").expect("the device's row");
    let near = [row[0], row[1], 160.0, row[3]];
    assert!(
        white(&after, near) > white(&before, near) + 10,
        "the list of devices lies over the page"
    );
}

/// The media key "next" is the next episode (the demo has one); the key does not act without one.
#[test]
fn the_next_media_key_starts_the_next_episode() {
    let mut s = screen();
    assert!(s.key(swiftly_desktop::player_screen::PlayerKey::NextEpisode, 10.0));
}

/// The lists of the speed, sleep and quality menus are the core's (the Mac has no 0.5x).
#[test]
fn the_menu_lists_are_the_cores() {
    use swiftly_desktop::player_screen::{QUALITY_CAPS, SLEEP_CHOICES, TEMPOS};
    assert_eq!(TEMPOS, swiftly_rules::playback_levels::SPEED_VALUES);
    assert!(!TEMPOS.contains(&0.5));
    assert_eq!(
        SLEEP_CHOICES.map(i64::from),
        swiftly_rules::playback_levels::SLEEP_TIMES
    );
    assert_eq!(
        QUALITY_CAPS,
        swiftly_rules::playback_selection::BITRATE_LEVELS
    );
}
