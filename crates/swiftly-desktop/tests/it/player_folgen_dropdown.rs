//! L19: an episode tile of the player grows under the pointer like the tiles of the detail page (no colour under it), and
//! the season button opens its list as a dropdown right under the button, not as a level of its own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use swiftly_desktop::login_screen::Pending;
use swiftly_desktop::player_host::{EpisodeCardData, EpisodeSource, SeasonRow};
use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const FRAME_MS: f64 = 1000.0 / 60.0;

/// Two seasons, six episodes, answered at once.
struct Two;

impl EpisodeSource for Two {
    fn seasons(&self, _: &str, _: Option<&str>) -> Pending<Option<(Vec<SeasonRow>, usize)>> {
        let (tx, p) = Pending::channel();
        let row = |n: u32| SeasonRow {
            id: format!("s{n}"),
            name: format!("Staffel {n}"),
            number: Some(i64::from(n)),
        };
        let _ = tx.send(Some((vec![row(1), row(2)], 0)));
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
        let _ = tx.send(Some((1..=6).map(card).collect()));
        p
    }
    fn still(&self, _: &str, _: Option<&str>) -> swiftly_desktop::player_card::StillSource {
        Arc::new(|| None)
    }
}

fn run(s: &mut PlayerScreen, now: f64, frames: u32) -> f64 {
    let mut t = now;
    for _ in 0..frames {
        t += FRAME_MS;
        let _ = s.frame(t);
    }
    t
}

fn tap_at(s: &mut PlayerScreen, x: f32, y: f32, now: f64) -> f64 {
    s.touch_down(x, y, now);
    s.touch_up(x, y, now + 40.0);
    run(s, now + 40.0, 40)
}

fn tap_key(s: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("no node {key}"));
    tap_at(s, x + w / 2.0, y + h / 2.0, now)
}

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

fn opened() -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 560.0), 2.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    s.set_episode_source(Arc::new(Two));
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "folgen", now);
    now = run(&mut s, now, 60);
    (s, now)
}

fn picture(s: &mut PlayerScreen, now: f64) -> swiftly_render::RgbaImage {
    let (list, _) = s.frame(now + FRAME_MS);
    s.render_software(&list)
}

#[test]
fn an_episode_tile_grows_under_the_pointer_and_has_no_colour_under_it() {
    let (mut s, mut now) = opened();
    // pm:0 and pm:1 are the tabs, pm:2 the season button, the tiles follow.
    let key = "pm:4";
    let [x, y, w, h] = s.frame_of(key).expect("an episode tile");
    s.pointer_move(5.0, 5.0, now);
    now = run(&mut s, now, 60);
    let rest = picture(&mut s, now);
    let scale = rest.width as f32 / 1280.0;
    s.pointer_move(x + w / 2.0, y + h * 0.3, now);
    now = run(&mut s, now, 60);
    let hot = picture(&mut s, now);
    let pic_mid = y + w * 9.0 / 16.0 / 2.0;
    let at = |img: &swiftly_render::RgbaImage, px: f32, py: f32| {
        img.pixel((px * scale) as usize, (py * scale) as usize)
    };
    // 1. The picture grows: just outside its left edge, in the middle of the picture, the tile now stands.
    assert_ne!(
        at(&rest, x - 1.5, pic_mid),
        at(&hot, x - 1.5, pic_mid),
        "{key}: the picture did not grow under the pointer"
    );
    // 2. No colour under the tile: the strip at the right edge of the tile, beside its texts, below the picture, is as it was at rest.
    let below = y + w * 9.0 / 16.0 + 24.0;
    assert_eq!(
        at(&rest, x + w - 4.0, below),
        at(&hot, x + w - 4.0, below),
        "{key}: a hover fill lies under the tile"
    );
}

#[test]
fn the_season_button_opens_a_dropdown_under_itself_not_a_level_of_its_own() {
    let (mut s, mut now) = opened();
    let [bx, by, bw, bh] = s.frame_of("pm:2").expect("the season button");
    assert!(s.frame_of("pm-list-Episodes(Episodes)").is_some());
    now = tap_key(&mut s, "pm:2", now);
    assert!(
        s.frame_of("pm-list-Seasons").is_none(),
        "the season list is no level of its own"
    );
    assert!(
        s.frame_of("pm-list-Episodes(Episodes)").is_some(),
        "the Folgen strip stays under the dropdown"
    );
    let [rx, ry, rw, _] =
        find(&s.a11y_nodes(), "Staffel 2").expect("the second season in the dropdown");
    assert!(
        ry >= by + bh - 1.0,
        "the list opens under the button: {ry} vs {}",
        by + bh
    );
    assert!(
        rx + rw > bx && rx < bx + bw + 200.0,
        "the list stands at the button"
    );
    let [x, y, w, h] = s.frame_of("season-box").expect("the box");
    assert_eq!(
        (w, h),
        (300.0, 2.0 * 44.0 + 2.0 * swiftly_ui::corner::MENU_PAD),
        "300 wide, two rows"
    );
    assert!((y - (by + bh + 6.0)).abs() < 0.6, "6 under the button: {y}");
    assert!(
        (x - (bx + bw - 300.0).max(12.0)).abs() < 0.6,
        "right edge on the button's, inside the window: {x}"
    );
    let [x, y, w, h] = find(&s.a11y_nodes(), "Staffel 2").unwrap();
    now = tap_at(&mut s, x + w / 2.0, y + h / 2.0, now);
    assert!(
        find(&s.a11y_nodes(), "Staffel 2").is_some(),
        "the button shows the chosen season"
    );
    assert!(
        find(&s.a11y_nodes(), "Staffel 1").is_none(),
        "the dropdown closed after the choice"
    );
    let _ = now;
}

/// A series without chapters has the plain word "Folgen" before the button instead of the two tabs: the button is as wide as
/// beside the tabs, its text whole.
#[test]
fn the_season_button_is_as_wide_without_the_chapter_tab() {
    let (s, _) = opened();
    let beside_tabs = s.frame_of("pm:2").expect("the season button")[2];
    let env = Env::new(Size::new(1280.0, 560.0), 2.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    s.set_marks(Vec::new(), Vec::new());
    s.set_episode_source(Arc::new(Two));
    let mut now = run(&mut s, 0.0, 120);
    s.pointer_move(640.0, 400.0, now);
    now = tap_key(&mut s, "folgen", now);
    let _ = run(&mut s, now, 60);
    let act = s
        .menu_action(|a| {
            matches!(
                a,
                swiftly_vm::MenuAction::Open(swiftly_vm::MenuLevel::Seasons)
            )
        })
        .expect("the season button");
    let alone = s.frame_of(&format!("pm:{act}")).expect("drawn")[2];
    assert!(
        (alone - beside_tabs).abs() < 0.6,
        "{alone}, not {beside_tabs}"
    );
}

/// A German server names its seasons "Staffel 1"; an English app said "Season Staffel 1". The number travels to the core, which
/// names the season in the language of the app.
#[test]
fn the_season_button_says_the_season_once_in_the_language_of_the_app() {
    for (lang, first, second) in [
        ("de", "Staffel 1", "Staffel 2"),
        ("en", "Season 1", "Season 2"),
        ("ru", "Сезон 1", "Сезон 2"),
    ] {
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(lang)));
        let (mut s, now) = opened();
        assert!(
            find(&s.a11y_nodes(), first).is_some(),
            "{lang}: the button says {first}"
        );
        let _ = tap_key(&mut s, "pm:2", now);
        assert!(
            find(&s.a11y_nodes(), second).is_some(),
            "{lang}: the list says {second}"
        );
    }
}

/// The episodes of [`Two`] with a white picture each, and how often one was fetched.
struct Pictures(Arc<std::sync::atomic::AtomicUsize>);

impl EpisodeSource for Pictures {
    fn seasons(&self, a: &str, b: Option<&str>) -> Pending<Option<(Vec<SeasonRow>, usize)>> {
        Two.seasons(a, b)
    }
    fn episodes(&self, a: &str, b: &str) -> Pending<Option<Vec<EpisodeCardData>>> {
        let (tx, p) = Pending::channel();
        let mut cards = Two.episodes(a, b).0.try_recv().unwrap().unwrap();
        for c in &mut cards {
            c.image = Some(format!("http://127.0.0.1/{}", c.id));
        }
        let _ = tx.send(Some(cards));
        p
    }
    fn still(&self, _: &str, _: Option<&str>) -> swiftly_desktop::player_card::StillSource {
        let count = Arc::clone(&self.0);
        Arc::new(move || {
            let white = swiftly_render::Color::new(1.0, 1.0, 1.0, 1.0);
            let white = swiftly_render::RgbaImage::filled(320, 180, white);
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            white.to_png().ok()
        })
    }
}

/// The list opens with its pictures: they are fetched while the episode plays, and the list read again on opening does not
/// fetch them again. All of them went dark and came back once over the open list.
#[test]
fn the_pictures_of_the_strip_stand_while_it_opens() {
    use std::sync::atomic::Ordering::SeqCst;
    let env = Env::new(Size::new(1280.0, 560.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    s.set_episode_source(Arc::new(Pictures(Arc::clone(&count))));
    let mut now = run(&mut s, 0.0, 120);
    for _ in 0..200 {
        if count.load(SeqCst) >= 6 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(count.load(SeqCst), 6, "fetched before the strip opens");
    std::thread::sleep(std::time::Duration::from_millis(100));
    for time in ["first", "second"] {
        s.pointer_move(640.0, 400.0, now);
        now = run(&mut s, now, 30);
        let [x, y, w, h] = s.frame_of("folgen").expect("the key");
        s.touch_down(x + w / 2.0, y + h / 2.0, now);
        s.touch_up(x + w / 2.0, y + h / 2.0, now + 40.0);
        now += 40.0;
        let mut light: Vec<i32> = Vec::new();
        let mut tile = (0.0, 0.0);
        for _ in 0..50 {
            now = run(&mut s, now, 1);
            // The third tile: neither the running one nor under the pointer.
            let Some([x, y, w, _]) = s.frame_of("pm:5") else {
                continue;
            };
            let img = picture(&mut s, now);
            let p = img.pixel((x + w / 2.0) as usize, (y + w * 9.0 / 32.0) as usize);
            light.push(i32::from(p[0]));
            tile = (x + w / 2.0, y + w * 9.0 / 32.0);
        }
        assert!(
            light.last().is_some_and(|l| *l > 200),
            "{time} time, no picture: {light:?}"
        );
        assert!(
            light.windows(2).all(|p| p[1] + 3 >= p[0]),
            "{time} time, the picture goes dark while the strip opens: {light:?}"
        );
        assert_eq!(count.load(SeqCst), 6, "{time} time, fetched again");
        now = tap_key(&mut s, "pm-close", now);
        let mut going = Vec::new();
        for _ in 0..20 {
            let p = picture(&mut s, now).pixel(tile.0 as usize, tile.1 as usize);
            going.push(i32::from(p[0]));
            now = run(&mut s, now, 1);
        }
        assert!(
            going.windows(2).all(|p| p[0] - p[1] < 100),
            "{time} time, the picture is gone before the strip: {going:?}"
        );
        now = run(&mut s, now, 60);
    }
}
