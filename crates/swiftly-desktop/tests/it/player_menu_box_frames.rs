//! The desktop player's bar capsule and menu box, drawn from the core's menus (software renderer, fixed clock).
//! With `SWIFTLY_PROOF_DIR` set the frames are written there as PNGs (proof for the redesign).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use swiftly_desktop::login_screen::Pending;
use swiftly_desktop::player_host::{EpisodeCardData, EpisodeSource, SeasonRow};
use swiftly_desktop::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Dir, Env, Idiom, NavKey};

const FRAME_MS: f64 = 1000.0 / 60.0;

fn screen(scenario: PlayerScenario) -> PlayerScreen {
    let env = Env::new(Size::new(1280.0, 560.0), 2.0, Idiom::Desktop);
    PlayerScreen::new(env, Cx::deterministic(), scenario, 0.0)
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

fn tap_key(s: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("no node {key}"));
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    s.touch_down(cx, cy, now);
    s.touch_up(cx, cy, now + 40.0);
    run(s, now + 40.0, 40)
}

/// The names of the buttons a screen reader finds: what the full-screen menu covers is not among them.
fn buttons(s: &PlayerScreen) -> Vec<String> {
    fn walk(nodes: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
        for n in nodes {
            if n.role == swiftly_ui::a11y::Role::Button {
                out.push(n.label.clone());
            }
            walk(&n.children, out);
        }
    }
    let mut out = Vec::new();
    walk(&s.a11y_nodes(), &mut out);
    out
}

#[test]
fn desktop_menu_covers_the_player_and_close_returns_to_playback() {
    let mut s = screen(PlayerScenario::ManyTracks);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = shot(&mut s, "01-capsule", now);
    let close = s.frame_of("close").unwrap();
    let covered = ["Player schließen", "Untertitel & Ton", "Pause"];
    for name in covered {
        assert!(buttons(&s).iter().any(|b| b == name), "{name} before");
    }
    now = tap_key(&mut s, "settings", now);
    assert_eq!(s.frame_of("pm-box"), Some([0.0, 0.0, 1280.0, 560.0]));
    assert_eq!(s.frame_of("pm-close"), Some(close));
    // The controls stay drawn and step back under the glass (`PlayerMenuStepBack`): none of them is a button any more.
    for name in covered {
        assert!(!buttons(&s).iter().any(|b| b == name), "{name} is covered");
    }
    now = shot(&mut s, "02-optionen", now);
    assert!(s.key(PlayerKey::Char('t'), now));
    now = run(&mut s, now, 40);
    assert_eq!(s.frame_of("pm-close"), Some(close));
    now = shot(&mut s, "03-ton-untertitel", now);
    // Arrows move inside the box and keep the highlighted row in view.
    for _ in 0..9 {
        assert!(s.key(PlayerKey::Down, now));
        now = run(&mut s, now, 8);
    }
    now = shot(&mut s, "04-scrolled", now);
    // Esc closes the box, the bar stays and the player plays on.
    assert!(s.key(PlayerKey::Escape, now));
    now = run(&mut s, now, 60);
    assert!(s.frame_of("pm-box").is_none(), "Esc closes the box");
    assert!(!s.is_closed());
    // The X closes only the menu.
    now = tap_key(&mut s, "settings", now);
    now = shot(&mut s, "05-open-mid", now);
    now = tap_key(&mut s, "pm-close", now);
    assert!(!s.is_closed());
    assert!(s.frame_of("pm-box").is_none());
    let _ = now;
}

fn form_screen(idiom: Idiom, size: Size, scenario: PlayerScenario) -> PlayerScreen {
    PlayerScreen::new(
        Env::new(size, 2.0, idiom),
        Cx::deterministic(),
        scenario,
        0.0,
    )
}

#[test]
fn the_folgen_half_opens_the_box_with_the_season_button_and_the_chapter_tab() {
    let mut s = screen(PlayerScenario::Playing);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    assert!(
        s.frame_of("folgen").is_some(),
        "the capsule has the Folgen half"
    );
    assert!(
        s.frame_of("chapters").is_none(),
        "no separate Kapitel button"
    );
    now = tap_key(&mut s, "folgen", now);
    assert!(s.frame_of("pm-box").is_some(), "Folgen opens the box");
    now = run(&mut s, now, 60);
    now = shot(&mut s, "02-folgen-box", now);
    // The Kapitel tab swaps the rows inside the same box.
    now = tap_key(&mut s, "pm:1", now);
    assert!(s.frame_of("pm-box").is_some());
    now = shot(&mut s, "03-kapitel-tab", now);
    let _ = now;
}

#[test]
fn touch_and_tv_forms_use_the_same_capsule_and_box() {
    // Touch: capsule with the X.
    let mut s = form_screen(
        Idiom::Phone,
        Size::new(844.0, 390.0),
        PlayerScenario::Playing,
    );
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(400.0, 300.0, now);
    now = run(&mut s, now, 30);
    assert!(s.frame_of("folgen").is_some() && s.frame_of("close").is_some());
    now = tap_key(&mut s, "folgen", now);
    assert!(
        s.frame_of("pm-box").is_some(),
        "touch: Folgen opens the core box"
    );
    shot(&mut s, "04-touch-folgen", now);
    // Tv: capsule without X; Up from the bar focuses the capsule, Select opens the Folgen box, Menu closes it.
    let mut s = form_screen(
        Idiom::Tv,
        Size::new(1920.0, 1080.0),
        PlayerScenario::Playing,
    );
    let mut now = run(&mut s, 0.0, 120);
    let nav = |s: &mut PlayerScreen, k: NavKey, now: &mut f64| {
        *now += 100.0;
        s.nav_key(k, true, *now);
        s.nav_key(k, false, *now + 10.0);
        *now = run(s, *now + 20.0, 30);
    };
    nav(&mut s, NavKey::Arrow(Dir::Right), &mut now);
    assert!(s.frame_of("folgen").is_some());
    assert!(s.frame_of("close").is_none(), "tv: no X");
    assert!(s.frame_of("handover").is_none(), "tv: no Uebergeben");
    nav(&mut s, NavKey::Arrow(Dir::Up), &mut now);
    nav(&mut s, NavKey::Enter, &mut now);
    assert!(
        s.frame_of("pm-box").is_some(),
        "tv: Select on Folgen opens the core box"
    );
    shot(&mut s, "05-tv-folgen", now);
    nav(&mut s, NavKey::Escape, &mut now);
    now = run(&mut s, now, 60);
    assert!(s.frame_of("pm-box").is_none(), "tv: Back closes the box");
    let _ = now;
}

/// The glass must cover the picture even in the first frame. Only its contents may scale.
fn opening_frames(s: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let [x, y, w, h] = s.frame_of(key).unwrap();
    s.touch_down(x + w / 2.0, y + h / 2.0, now);
    let mut t = now + 40.0;
    s.touch_up(x + w / 2.0, y + h / 2.0, t);
    for _ in 0..30 {
        t += FRAME_MS;
        let _ = s.frame(t);
        assert_eq!(s.frame_of("pm-glass"), Some([0.0, 0.0, 1280.0, 560.0]));
        assert!(s.frame_of("pm-close").is_some());
    }
    t
}

#[test]
fn desktop_menus_cover_the_picture_in_both_window_modes() {
    for fullscreen in [false, true] {
        for key in ["settings", "tracks", "folgen"] {
            let mut s = screen(PlayerScenario::Playing);
            s.set_fullscreen(fullscreen);
            let mut now = run(&mut s, 0.0, 120);
            s.pointer_move(640.0, 400.0, now);
            now = run(&mut s, now, 20);
            now = opening_frames(&mut s, key, now);
            let _ = tap_key(&mut s, "pm-close", now);
            assert!(s.frame_of("pm-box").is_none());
            assert!(!s.is_closed());
            assert!(!s.take_fullscreen_request());
        }
    }
}

/// A server whose answers wait until the test lets them go (a request made later is answered later).
#[derive(Default)]
struct Slow {
    waiting: std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Slow {
    fn answer_all(&self) {
        let all: Vec<_> = self.waiting.lock().unwrap().drain(..).collect();
        for send in all {
            send();
        }
    }
}

impl EpisodeSource for Slow {
    fn seasons(&self, _: &str, _: Option<&str>) -> Pending<Option<(Vec<SeasonRow>, usize)>> {
        let (tx, p) = Pending::channel();
        let row = SeasonRow {
            id: "s1".into(),
            name: "Staffel 1".into(),
            number: Some(1),
        };
        self.waiting.lock().unwrap().push(Box::new(move || {
            let _ = tx.send(Some((vec![row], 0)));
        }));
        p
    }
    fn episodes(&self, _: &str, _: &str) -> Pending<Option<Vec<EpisodeCardData>>> {
        let (tx, p) = Pending::channel();
        let card = |n: u32| EpisodeCardData {
            id: format!("e{n}"),
            title: format!("Folge {n}"),
            number: Some(i64::from(n)),
            overview: None,
            header: format!("F{n} · Folge {n}"),
            runtime_seconds: Some(52.0 * 60.0),
            stored_seconds: None,
            sub: Some("52 Min.".into()),
            progress: None,
            watched: false,
            image: None,
        };
        self.waiting.lock().unwrap().push(Box::new(move || {
            let _ = tx.send(Some((1..=6).map(card).collect()));
        }));
        p
    }
    fn still(&self, _: &str, _: Option<&str>) -> swiftly_desktop::player_card::StillSource {
        Arc::new(|| None)
    }
}

#[test]
fn folgen_opens_after_the_server_answers_while_settings_is_open() {
    // Seen live: menu -> Folgen showed a sliver in frame 0 and grew over the next frames, because the seasons and
    // episodes were only asked for once the layer opened. They are asked for as soon as the episode plays, so the
    // answers are in by the time anyone taps (here: released while the Optionen box is open).
    let source = Arc::new(Slow::default());
    let mut s = screen(PlayerScenario::Playing);
    s.set_episode_source(Arc::<Slow>::clone(&source));
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "settings", now);
    source.answer_all(); // the seasons
    now = run(&mut s, now, 10);
    source.answer_all(); // the episodes of the season the seasons asked for
    now = run(&mut s, now, 40);
    now = tap_key(&mut s, "pm-close", now);
    let _ = opening_frames(&mut s, "folgen", now);
    assert!(
        s.frame_of("pm:5").is_some(),
        "the loaded episodes are present"
    );
}

#[test]
fn desktop_settings_and_tracks_use_both_columns() {
    for key in ["tracks", "settings"] {
        let mut s = screen(PlayerScenario::ManyTracks);
        let mut now = run(&mut s, 0.0, 120);
        s.pointer_move(640.0, 400.0, now);
        now = tap_key(&mut s, key, now);
        let _ = run(&mut s, now, 40);
        let left = s.frame_of("pm-left").unwrap();
        let right = s.frame_of("pm-right").unwrap();
        assert_eq!((left[2], right[2]), (340.0, 340.0));
        assert_eq!(right[0] - left[0] - left[2], 24.0);
    }
}

/// F-322: the two lists of the settings stand in the middle of the room under the header together with 20 of air below them
/// (`PlayerSettingsContent`), so the room under the last row is 20 more than the room over the first.
#[test]
fn the_settings_lists_stand_where_the_mac_has_them() {
    let height = 870.0;
    let mut s = form_screen(
        Idiom::Desktop,
        Size::new(1440.0, height),
        PlayerScenario::Playing,
    );
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "settings", now);
    let _ = run(&mut s, now, 40);
    let close = s.frame_of("pm-close").unwrap();
    let left = s.frame_of("pm-left").unwrap();
    let right = s.frame_of("pm-right").unwrap();
    // The header's gap of 16 above, the sheet's margin of 20 below.
    let (top, end) = (close[1] + close[3] + 16.0, height - 20.0);
    let above = left[1] - top;
    let below = end - (left[1] + left[3].max(right[3]));
    assert!(above > 0.0, "it fits: {left:?}");
    assert!(
        (below - above - 20.0).abs() < 0.6,
        "{above} over, {below} under"
    );
}

#[test]
fn narrow_desktop_has_reachable_close_tools_and_current_episode() {
    for key in ["tracks", "settings", "folgen"] {
        let mut s = form_screen(
            Idiom::Desktop,
            Size::new(480.0, 360.0),
            PlayerScenario::Playing,
        );
        let mut now = run(&mut s, 0.0, 60);
        s.pointer_move(240.0, 160.0, now);
        now = run(&mut s, now, 12);
        now = tap_key(&mut s, key, now);
        now = run(&mut s, now, 40);
        let [x, y, w, h] = s.frame_of("pm-close").unwrap();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 480.0 && y + h <= 360.0);
        if key == "tracks" {
            let [x, _, w, _] = s.frame_of("pm-tools").unwrap();
            assert!(x >= 0.0 && x + w <= 480.0);
        }
        if key == "folgen" {
            let [x, _, w, _] = s.frame_of("pm-current").unwrap();
            assert!(x >= 0.0 && x + w <= 480.1);
        }
        let _ = tap_key(&mut s, "pm-close", now);
        assert!(s.frame_of("pm-box").is_none());
    }
}

/// Untertitel & Ton: the two columns scroll on their own (build 9 review, point 16), and the chosen row is lit like the
/// Mac's (point 15): a turquoise check mark.
#[test]
fn the_tracks_columns_scroll_on_their_own_and_the_chosen_row_has_a_turquoise_check() {
    let mut s = screen(PlayerScenario::ManyTracks);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "tracks", now);
    let a = s
        .frame_of("pm-scroll-left")
        .expect("the Ton column scrolls");
    let b = s
        .frame_of("pm-scroll-right")
        .expect("the Untertitel column scrolls");
    assert_eq!(a[2], b[2], "same width");
    assert!(b[0] > a[0] + a[2] - 0.5, "side by side");
    let (list, _) = s.frame(now + FRAME_MS);
    let img = s.render_software(&list);
    let scale = img.width as f32 / 1280.0;
    let mut teal = false;
    for k in 0..60 {
        let Some([x, y, _, h]) = s.frame_of(&format!("pm:{k}")) else {
            continue;
        };
        for py in (y * scale) as usize..((y + h) * scale) as usize {
            for px in (x * scale) as usize..((x + 34.0) * scale) as usize {
                let [r, g, bl, _] = img.pixel(px, py);
                teal |= g > 140 && bl > 140 && r < 110;
            }
        }
    }
    assert!(teal, "the check of a chosen row is turquoise");
}

/// The chosen row of Untertitel & Ton stands on a faint fill like the Mac's, the others do not (point 15), and the column
/// headings are small capitals (TON, UNTERTITEL).
#[test]
fn the_chosen_track_row_stands_on_a_fill() {
    let mut s = screen(PlayerScenario::ManyTracks);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "tracks", now);
    // Pointer away from every row: no hover fill.
    s.pointer_move(5.0, 300.0, now);
    now = run(&mut s, now, 20);
    let (list, _) = s.frame(now + FRAME_MS);
    let img = s.render_software(&list);
    let scale = img.width as f32 / 1280.0;
    let mut lit = Vec::new();
    for k in 0..60 {
        let Some([x, y, w, h]) = s.frame_of(&format!("pm:{k}")) else {
            continue;
        };
        let [r, g, b, _] = img.pixel(
            ((x + w - 12.0) * scale) as usize,
            ((y + h / 2.0) * scale) as usize,
        );
        lit.push((k, u32::from(r) + u32::from(g) + u32::from(b)));
    }
    let max = lit.iter().map(|l| l.1).max().unwrap();
    let min = lit.iter().map(|l| l.1).min().unwrap();
    assert!(
        max > min + 12,
        "a chosen row is lighter than the others: {lit:?}"
    );
    assert!(s.frame_of("pm-scroll-left").is_some());
    fn flat(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
        for x in n {
            out.push(x.label.clone());
            flat(&x.children, out);
        }
    }
    let mut names = Vec::new();
    flat(&s.a11y_nodes(), &mut names);
    assert!(
        names.iter().any(|n| n == "TON") && names.iter().any(|n| n == "UNTERTITEL"),
        "headings in capitals: {names:?}"
    );
}

/// Untertitel > Aussehen (point 17): the example stands beside the settings, the chips are not cut, and the way back is the
/// sheet's round back button with a title at the heading's size.
#[test]
fn the_subtitle_look_page_has_an_example_and_a_back_button() {
    let mut s = screen(PlayerScenario::ManyTracks);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "tracks", now);
    fn find(n: &[swiftly_ui::a11y::A11yNode], label: &str) -> Option<[f32; 4]> {
        for x in n {
            if x.label == label && x.bounds.is_some() {
                return x.bounds;
            }
            if let Some(b) = find(&x.children, label) {
                return Some(b);
            }
        }
        None
    }
    let [x, y, w, h] = find(&s.a11y_nodes(), "Aussehen").expect("the Aussehen pill");
    s.touch_down(x + w / 2.0, y + h / 2.0, now);
    s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    now = run(&mut s, now + 40.0, 40);
    let list = s
        .frame_of("pm-list-SubtitleLook")
        .expect("the settings list");
    let example = s
        .frame_of("pm-look-preview")
        .expect("the example beside it");
    assert!(
        (example[0] - list[0] - list[2] - 20.0).abs() < 0.1,
        "the example is on the right, 20 away"
    );
    let back = s.frame_of("pm-back").expect("the normal back button");
    for part in [list, example] {
        assert!(
            (part[1] - back[1] - back[3] - 16.0).abs() < 0.6,
            "16 under the header: {part:?}, {back:?}"
        );
    }
    // Every group's choices share the row: one width, 32 high, 6 apart, from 12 to 12 inside the list of 360.
    assert_eq!(list[2], 360.0);
    let cells: Vec<[f32; 4]> = (0..40)
        .filter_map(|act| s.frame_of(&format!("pm:{act}")))
        .collect();
    let row: Vec<[f32; 4]> = cells
        .iter()
        .copied()
        .filter(|cell| cell[1] == cells[0][1])
        .collect();
    assert!(row.len() >= 2 && cells.len() > row.len(), "{cells:?}");
    let share = (336.0 - 6.0 * (row.len() - 1) as f32) / row.len() as f32;
    for (n, cell) in row.iter().enumerate() {
        assert!((cell[2] - share).abs() < 0.6 && cell[3] == 32.0, "{cell:?}");
        let left = list[0] + 12.0 + n as f32 * (share + 6.0);
        assert!((cell[0] - left).abs() < 0.6, "{cell:?} at {left}");
    }
    let _ = shot(&mut s, "17-look", now);
}

/// Zeit anpassen (point 18): a pushed page of the sheet is one list in the middle at the menu's width (300), as in
/// `PlayerMenuLayer.levelView`, not the width of both columns, and it starts 16 under the header: first the choice between
/// Untertitel and Ton (`MenuSegments`, 44 high), then the list.
#[test]
fn a_pushed_page_of_the_sheet_is_one_centred_list_of_300_at_the_top() {
    let mut s = screen(PlayerScenario::ManyTracks);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "tracks", now);
    fn find(n: &[swiftly_ui::a11y::A11yNode], label: &str) -> Option<[f32; 4]> {
        for x in n {
            if x.label == label && x.bounds.is_some() {
                return x.bounds;
            }
            if let Some(b) = find(&x.children, label) {
                return Some(b);
            }
        }
        None
    }
    let [x, y, w, h] = find(&s.a11y_nodes(), "Zeit anpassen").expect("the Zeit anpassen pill");
    s.touch_down(x + w / 2.0, y + h / 2.0, now);
    s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    now = run(&mut s, now + 40.0, 40);
    let list = s
        .frame_of("pm-list-TimeAdjust(Subtitles)")
        .expect("the time page");
    assert_eq!(list[2], 300.0);
    assert!(
        (list[0] + list[2] / 2.0 - 640.0).abs() < 1.0,
        "centred: {list:?}"
    );
    let back = s.frame_of("pm-back").expect("the back button");
    assert!(
        (list[1] - back[1] - back[3] - 16.0 - 44.0).abs() < 0.6,
        "{list:?} under {back:?}"
    );
    let _ = shot(&mut s, "18-zeit", now);
}

/// Zeit anpassen: "Später" and "Früher" keep their place whatever the value says (`MenuStepRow` on Apple: "Zurücksetzen"
/// always has its room and only fades in). The first press brought a row up, the centred list jumped 22 points and every
/// further press at the same spot went nowhere.
#[test]
fn two_presses_at_the_same_spot_of_the_time_page_both_count() {
    fn all(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<(String, [f32; 4])>) {
        for x in n {
            if let Some(b) = x.bounds {
                out.push((x.label.clone(), b));
            }
            all(&x.children, out);
        }
    }
    fn at(s: &PlayerScreen, label: &str) -> Option<[f32; 4]> {
        let mut nodes = Vec::new();
        all(&s.a11y_nodes(), &mut nodes);
        nodes.into_iter().find(|(l, _)| l == label).map(|(_, b)| b)
    }
    fn press(s: &mut PlayerScreen, x: f32, y: f32, now: f64) -> f64 {
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        run(s, now + 40.0, 40)
    }
    for (button, other, values) in [
        ("Später", "Früher", ["+0,1 s", "+0,2 s", "+2 s", "+2,8 s"]),
        (
            "Früher",
            "Später",
            [
                "\u{2212}0,1 s",
                "\u{2212}0,2 s",
                "\u{2212}2 s",
                "\u{2212}2,8 s",
            ],
        ),
    ] {
        let mut s = form_screen(
            Idiom::Desktop,
            Size::new(1280.0, 770.0),
            PlayerScenario::ManyTracks,
        );
        let mut now = run(&mut s, 0.0, 120);
        s.pointer_move(640.0, 400.0, now);
        now = tap_key(&mut s, "tracks", now);
        let [x, y, w, h] = at(&s, "Zeit anpassen").expect("the Zeit anpassen pill");
        now = press(&mut s, x + w / 2.0, y + h / 2.0, now);
        assert!(at(&s, "0 s").is_some(), "no delay at first");
        assert!(at(&s, "Zurücksetzen").is_none(), "nothing to reset yet");
        let (spot, still) = (at(&s, button).unwrap(), at(&s, other).unwrap());
        for count in 1..=28 {
            now = press(
                &mut s,
                spot[0] + spot[2] / 2.0,
                spot[1] + spot[3] / 2.0,
                now,
            );
            assert_eq!(
                at(&s, button),
                Some(spot),
                "{button} moved at press {count}"
            );
            assert_eq!(at(&s, other), Some(still), "{other} moved at press {count}");
            for (when, value) in [1, 2, 20, 28].into_iter().zip(values) {
                if when == count {
                    assert!(
                        at(&s, value).is_some(),
                        "press {count} of {button}: no {value}"
                    );
                }
            }
        }
        let [x, y, w, h] = at(&s, "Zurücksetzen").expect("now there is something to reset");
        let _ = shot(&mut s, "19-zeit-verschoben", now);
        let _ = press(&mut s, x + w / 2.0, y + h / 2.0, now);
        assert!(at(&s, "0 s").is_some(), "reset");
        assert_eq!(at(&s, button), Some(spot), "{button} moved at the reset");
    }
}

/// Zeit anpassen looks as on the Mac (`MenuStepRow`): two buttons of one width side by side over the whole list, 48 high and 6
/// apart, the value over them and "Zurücksetzen" at the right on the value's line. The arrow keys reach all three.
#[test]
fn the_time_page_has_two_wide_buttons_under_the_value() {
    fn all(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<(String, [f32; 4])>) {
        for x in n {
            if let Some(b) = x.bounds {
                out.push((x.label.clone(), b));
            }
            all(&x.children, out);
        }
    }
    fn at(s: &PlayerScreen, label: &str) -> Option<[f32; 4]> {
        let mut nodes = Vec::new();
        all(&s.a11y_nodes(), &mut nodes);
        nodes.into_iter().find(|(l, _)| l == label).map(|(_, b)| b)
    }
    let mut s = form_screen(
        Idiom::Desktop,
        Size::new(1280.0, 800.0),
        PlayerScenario::ManyTracks,
    );
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "tracks", now);
    let [x, y, w, h] = at(&s, "Zeit anpassen").expect("the Zeit anpassen pill");
    s.touch_down(x + w / 2.0, y + h / 2.0, now);
    s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
    now = run(&mut s, now + 40.0, 40);
    let (earlier, later) = (at(&s, "Früher").unwrap(), at(&s, "Später").unwrap());
    assert_eq!(
        (earlier[1], earlier[2], earlier[3]),
        (later[1], later[2], 48.0)
    );
    assert!((later[0] - earlier[0] - earlier[2] - 6.0).abs() < 0.1);
    assert!(
        (earlier[2] - (300.0 - 4.0 - 6.0) / 2.0).abs() < 0.6,
        "half the list each: {earlier:?}"
    );
    // Down lands on "Früher", Return presses it.
    s.key(PlayerKey::Down, now);
    s.key(PlayerKey::Enter, now);
    now = run(&mut s, now, 40);
    let value = at(&s, "\u{2212}0,1 s").expect("the arrow keys and Return moved the time");
    assert!(
        value[1] + value[3] <= earlier[1],
        "the value stands over the buttons"
    );
    let reset = at(&s, "Zurücksetzen").expect("something to reset");
    assert!(
        reset[0] > later[0] && reset[1] + reset[3] <= later[1],
        "{reset:?}"
    );
    s.key(PlayerKey::Down, now);
    s.key(PlayerKey::Down, now);
    s.key(PlayerKey::Enter, now);
    let _ = run(&mut s, now, 40);
    assert!(at(&s, "0 s").is_some(), "the third stop is Zurücksetzen");
}

/// From 700 points of window height on, short lists stand in the middle of the room above the tools (`swiftlySheetCentred`
/// asks the whole window). A 752 high Windows window is 722 without its title strip; the tools' own row used to count
/// against it and the lists stood at the top.
#[test]
fn the_tracks_stand_in_the_middle_from_a_window_of_700_on() {
    for (height, middle) in [(722.0, true), (700.0, true), (690.0, false)] {
        let mut s = form_screen(
            Idiom::Desktop,
            Size::new(1280.0, height),
            PlayerScenario::Playing,
        );
        let mut now = run(&mut s, 0.0, 120);
        s.pointer_move(640.0, 300.0, now);
        now = run(&mut s, now, 12);
        now = tap_key(&mut s, "tracks", now);
        let _ = run(&mut s, now, 40);
        let close = s.frame_of("pm-close").unwrap();
        let tools = s.frame_of("pm-tools").unwrap();
        let list = s.frame_of("pm-scroll-left").unwrap();
        let above = list[1] - (close[1] + close[3] + 16.0);
        let below = tools[1] - 14.0 - (list[1] + list[3]);
        assert!(below > 100.0, "{height}: a short list, {below} left");
        if middle {
            assert!(
                (above - below).abs() < 1.0,
                "{height}: {above} above, {below} below"
            );
        } else {
            assert!(above.abs() < 1.0, "{height}: at the top, not {above} lower");
        }
    }
}

/// The settings sheet reads like the app on the Mac (`PlayerSettingsContent`): a symbol in front of every row, a chevron only on
/// the row that leaves the list, a line before it, and every choice a row with a check: no capsules, no Technikschild.
#[test]
fn the_settings_sheet_has_symbols_and_only_rows_of_choices() {
    fn names(s: &PlayerScreen) -> Vec<String> {
        fn flat(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
            for x in n {
                out.push(x.label.clone());
                flat(&x.children, out);
            }
        }
        let mut out = Vec::new();
        flat(&s.a11y_nodes(), &mut out);
        out
    }
    let has = |s: &PlayerScreen, t: &str| names(s).iter().any(|n| n.contains(t));
    /// Presses the settings row that carries `symbol`.
    fn pick(s: &mut PlayerScreen, symbol: &str, now: f64) -> f64 {
        tap_key(s, &format!("pm-symbol-{symbol}"), now)
    }
    let mut s = screen(PlayerScenario::Playing);
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "settings", now);
    let rows = ["gauge", "moon", "expand"].map(|n| {
        s.frame_of(&format!("pm-symbol-{n}"))
            .unwrap_or_else(|| panic!("no symbol {n}"))
    });
    assert!(
        rows.iter().all(|r| r[0] == rows[0][0]),
        "one column: {rows:?}"
    );
    let chevrons = (0..20)
        .filter(|k| s.frame_of(&format!("pm-chevron-{k}")).is_some())
        .count();
    assert_eq!(
        chevrons,
        usize::from(s.frame_of("pm-symbol-users").is_some()),
        "a chevron only where a row opens a page"
    );
    now = pick(&mut s, "moon", now);
    for t in ["15 Min.", "30 Min.", "1 Std."] {
        assert!(has(&s, t), "{t} is a row: {:?}", names(&s));
    }
    assert!(!has(&s, "In Minuten") && !names(&s).iter().any(|n| n == "45"));
    now = pick(&mut s, "expand", now);
    assert!(has(&s, "Zoomen"));
    assert!(
        !has(&s, "Zoomen füllt"),
        "the hint only with the zoom chosen"
    );
    if s.frame_of("pm-symbol-chart-bar").is_some() {
        let _ = pick(&mut s, "chart-bar", now);
        assert!(has(&s, "Original") && !has(&s, "Technikschild"));
        assert!(!has(&s, "Höchstens"));
    }
}
