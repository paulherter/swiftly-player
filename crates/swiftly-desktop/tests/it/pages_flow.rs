#![allow(unused_assignments)]
//! Mac-parity flows of the Detail, Series and the new pages (headless, software renderer, fixed clock): the More panel and
//! the season list are anchored popovers, a right click opens the menu at the pointer, hover shows a tooltip, Esc closes
//! a panel before it goes back, and the new pages (person, playlist, genre, collection, Seerr) have goldens.
//! `UPDATE_GOLDENS=1` rewrites the goldens in `swiftly-ui/tests/golden`; tolerance as in `detail_frames`.

use crate::common;

use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::pages_screen::{Kind, PageScreen};
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_layout::Size;
use swiftly_render::RgbaImage;
use swiftly_ui::{Cx, Dir, Env, Idiom, NavKey};

const FRAME_MS: f64 = 1000.0 / 60.0;

fn env() -> Env {
    crate::common::pin_german();
    Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop)
}

const TOLERANCE: u8 = 2;

fn check(name: &str, img: &RgbaImage) {
    let path = common::manifest_dir()
        .join("../swiftly-ui/tests/golden")
        .join(format!("{name}.png"));
    if swiftly_test_support::golden_write(&path) {
        img.write_png(&path)
            .unwrap_or_else(|e| panic!("golden {name}: {e}"));
        return;
    }
    let golden = RgbaImage::read_png(&path).unwrap_or_else(|e| panic!("golden {name}: {e}"));
    assert_eq!(
        (img.width, img.height),
        (golden.width, golden.height),
        "golden {name}: size"
    );
    let (max, _) = img.diff(&golden);
    common::keep_drawn(name, img, max);
    assert!(max <= TOLERANCE, "golden {name} differs by {max}");
}

macro_rules! settle {
    ($s:expr, $now:expr, $to:expr) => {{
        while $now + FRAME_MS < $to {
            $now += FRAME_MS;
            let _ = $s.frame($now);
        }
        $now = $to;
        $s.frame($to)
    }};
}

#[test]
fn detail_more_is_an_anchored_popover_and_escape_closes_it_first() {
    let mut s = DetailScreen::new(env(), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    let f = s.frame_of("more").expect("more button");
    let (x, y) = (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5);
    s.touch_down(x, y, now);
    s.touch_up(x, y, now + 40.0);
    now += 40.0;
    let _ = settle!(s, now, 1500.0);
    assert!(s.menu_open(), "a tap on More opens the panel");
    assert_eq!(s.sheet_kind(), 0, "no bottom sheet on the Mac");
    let (list, _) = s.frame(1600.0);
    check("detail_desktop_more_popover", &s.render_software(&list));
    s.nav_key(NavKey::Escape, true, 1700.0);
    assert!(!s.menu_open(), "Esc closes the panel");
    assert!(s.is_open(), "and the page stays");
}

#[test]
fn detail_hover_shows_the_tooltip_and_the_play_button_takes_a_right_click() {
    let mut s = DetailScreen::new(env(), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    let f = s.frame_of("watched").expect("watched button");
    s.pointer_move(f[0] + 10.0, f[1] + 10.0, now);
    let _ = settle!(s, now, 2000.0);
    // The Mac's action row fields carry their word under the glyph and no `.help` (`SwiftlyTitleActionRow`).
    assert!(
        s.visible_tooltip(2000.0).is_none(),
        "the action row has no tooltip"
    );
    let p = s.frame_of("play").expect("play");
    assert!(
        s.secondary_click(p[0] + 20.0, p[1] + 20.0, now),
        "right click on play"
    );
    assert!(s.menu_open());
}

#[test]
fn series_season_list_toggles_under_its_tab_and_selecting_closes_it() {
    let mut s = SeriesScreen::new(env(), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    assert!(s.vm().seasons().seasons.len() > 1);
    let f = s.frame_of("tab:0").expect("tab");
    s.touch_down(f[0] + 4.0, f[1] + 4.0, now);
    s.touch_up(f[0] + 4.0, f[1] + 4.0, now + 30.0);
    now += 30.0;
    let (list, _) = settle!(s, now, 1500.0);
    assert!(s.menu_open(), "the first tab opens the season list");
    check("series_desktop_seasons_popover", &s.render_software(&list));
    s.nav_key(NavKey::Arrow(Dir::Down), true, now);
    s.nav_key(NavKey::Enter, true, now + 10.0);
    assert!(!s.menu_open(), "a choice closes the list");
}

#[test]
fn series_episode_right_click_opens_the_menu_and_no_more_button_exists() {
    let mut s = SeriesScreen::new(env(), Cx::deterministic(), Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    assert!(
        s.frame_of("more-episodes").is_none(),
        "the Mac has no 'Mehr Folgen' button"
    );
    let f = s.frame_of("ep:0").expect("first episode row");
    assert!(
        // Catalyst `EpisodesRowsLayout` row (the port): the 83 pt still with 14 above and below, not the Mac's 110.
        (f[3] - 111.0).abs() < 0.5,
        "an episode row is 111 high, got {}",
        f[3]
    );
    assert!(s.secondary_click(f[0] + 300.0, f[1] + 30.0, now));
    assert!(s.menu_open());
}

#[test]
fn new_pages_goldens() {
    for (kind, name) in [
        (Kind::Person, "person"),
        (Kind::Playlist, "playlist"),
        (Kind::Genre, "genre"),
        (Kind::Collection, "collection"),
        (Kind::SeerrSearch, "seerr_search"),
        (Kind::SeerrDetail, "seerr_detail"),
    ] {
        for (state, scenario) in [
            ("initial", Scenario::Ready),
            ("loading", Scenario::Loading),
            ("offline", Scenario::Offline),
            ("empty", Scenario::Empty),
        ] {
            let mut s = PageScreen::new(env(), Cx::deterministic(), kind, scenario);
            let mut now = 0.0;
            let _ = s.frame(0.0);
            s.open(0.0);
            assert!(s.is_open());
            let (list, _) = settle!(s, now, 1200.0);
            check(
                &format!("{name}_desktop_{state}"),
                &s.render_software(&list),
            );
        }
    }
}

/// The large title of an opened page stands clear of the window's top row with the way back, on every page of the kind and in every state
/// (the genre, playlist and Seerr search titles began under it).
#[test]
fn the_title_of_an_opened_page_stands_below_the_back_button() {
    fn flat(n: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<(String, [f32; 4])>) {
        for a in n {
            if let Some(b) = a.bounds {
                out.push((a.label.clone(), b));
            }
            flat(&a.children, out);
        }
    }
    for (kind, title) in [
        (Kind::Playlist, "Wochenende"),
        (Kind::Genre, "Drama"),
        (Kind::Collection, ""),
        (Kind::SeerrSearch, "Über Seerr anfragen"),
    ] {
        for scenario in [
            Scenario::Ready,
            Scenario::Loading,
            Scenario::Offline,
            Scenario::Empty,
        ] {
            let mut s = PageScreen::new(env(), Cx::deterministic(), kind, scenario);
            let mut now = 0.0;
            let _ = s.frame(0.0);
            s.open(0.0);
            let _ = settle!(s, now, 1200.0);
            let mut nodes = Vec::new();
            flat(&s.a11y_nodes(), &mut nodes);
            // The way back is in the window's top row, which stands over every page.
            assert!(
                nodes.iter().all(|(l, _)| l != "Zurück"),
                "{kind:?}: a second way back"
            );
            let row = swiftly_desktop::desk::TopRow::new(env(), Cx::deterministic());
            let back = row.control_rects().0;
            let below = back[1] + back[3];
            let heads: Vec<_> = nodes
                .iter()
                .filter(|(l, b)| {
                    !l.is_empty() && l != "Zurück" && b[0] < back[0] + back[2] && b[1] < 120.0
                })
                .collect();
            assert!(
                heads.iter().any(|(l, _)| l.contains(title)),
                "{kind:?}: no title in {nodes:?}"
            );
            // `SubpageHeader.topRowHeader`: the title's 32 high line `Theme.padTitleTop` (24) under the window's top row.
            if kind != Kind::Collection {
                let (_, b) = heads.iter().find(|(l, _)| l == title).expect("title");
                assert_eq!((b[1] - below, b[3]), (24.0, 32.0), "{kind:?}");
            }
            for (l, b) in heads {
                assert!(
                    b[1] >= below,
                    "{kind:?}: \"{l}\" starts at {} under the Back button that ends at {below}",
                    b[1]
                );
            }
        }
    }
}

/// Title to content as in the Mac's `GenreView` (38) and `PlaylistPage` (12 to the chip of 32, 20 to the tiles).
#[test]
fn the_content_of_an_opened_page_starts_where_the_mac_starts_it() {
    // The top row ends at 64, the title stands 24 under it and is 32 high.
    let title_end = 64.0 + 24.0 + 32.0;
    let first = |kind: Kind, key: &str| {
        let mut s = PageScreen::new(env(), Cx::deterministic(), kind, Scenario::Ready);
        let mut now = 0.0;
        let _ = s.frame(0.0);
        s.open(0.0);
        let _ = settle!(s, now, 1200.0);
        let f = s.frame_of(key).unwrap_or_else(|| panic!("{key}"));
        f.y
    };
    assert_eq!(first(Kind::Genre, "tile:0") - title_end, 38.0);
    let chip = first(Kind::Playlist, "play");
    assert_eq!(chip - title_end, 12.0);
    assert_eq!(first(Kind::Playlist, "entry:0") - chip - 32.0, 20.0);
}

/// The collection page is a library page (`CollectionView`): the round chips 12 under the title and 20 over the grid, the
/// number of titles at the end of the title's line, and no chips while there is nothing to filter or sort.
#[test]
fn a_collection_has_the_library_s_chips_and_its_number_of_titles() {
    let page = |scenario: Scenario| {
        let mut s = PageScreen::new(env(), Cx::deterministic(), Kind::Collection, scenario);
        let mut now = 0.0;
        let _ = s.frame(0.0);
        s.open(0.0);
        let _ = settle!(s, now, 1200.0);
        s
    };
    fn says(nodes: &[swiftly_ui::a11y::A11yNode], word: &str) -> bool {
        nodes
            .iter()
            .any(|n| n.label.ends_with(word) || says(&n.children, word))
    }
    // The top row ends at 64, the title stands 24 under it and is 32 high.
    let title_end = 64.0 + 24.0 + 32.0;
    let mut s = page(Scenario::Ready);
    let filter = s.frame_of("pill:filter").expect("filter chip");
    let sort = s.frame_of("pill:sort").expect("sort chip");
    assert_eq!(filter.y - title_end, 12.0);
    assert_eq!(sort.y, filter.y);
    assert_eq!(
        s.frame_of("tile:0").expect("tile").y - filter.y - 32.0,
        20.0
    );
    assert!(says(&s.a11y_nodes(), " Titel"), "the number of titles");
    for scenario in [Scenario::Empty, Scenario::Offline] {
        let mut s = page(scenario);
        assert!(s.frame_of("pill:filter").is_none(), "{scenario:?}");
        assert!(s.frame_of("pill:sort").is_none(), "{scenario:?}");
        assert!(!says(&s.a11y_nodes(), " Titel"), "{scenario:?}");
    }
    assert!(page(Scenario::Loading).frame_of("pill:filter").is_some());
}

/// The grids of the opened pages are the library's (`Theme.columns`): tiles of at least 160, 12 apart, from edge to edge.
#[test]
fn the_grid_of_an_opened_page_fills_the_width_like_the_library() {
    let usable: f32 = 1280.0 - 2.0 * 16.0;
    let columns = ((usable + 12.0) / 172.0).floor();
    let tile = (usable + 12.0) / columns - 12.0;
    for (kind, key) in [
        (Kind::Genre, "tile"),
        (Kind::Collection, "tile"),
        (Kind::Playlist, "entry"),
    ] {
        let mut s = PageScreen::new(env(), Cx::deterministic(), kind, Scenario::Ready);
        let mut now = 0.0;
        let _ = s.frame(0.0);
        s.open(0.0);
        let _ = settle!(s, now, 1200.0);
        let mut at = |i: usize| s.frame_of(&format!("{key}:{i}")).expect("tile");
        let (first, second) = (at(0), at(1));
        assert_eq!(first.x, 16.0, "{kind:?}");
        assert!((second.x - first.x - tile - 12.0).abs() < 0.6, "{kind:?}");
        // The demo playlist has fewer entries than one row holds.
        if kind != Kind::Playlist {
            let next = at(columns as usize);
            assert_eq!(next.x, first.x, "{kind:?}: the row holds {columns}");
            assert!(next.y > first.y, "{kind:?}");
        }
    }
}

#[test]
fn collection_pills_open_a_dropdown_and_genre_has_none() {
    let mut s = PageScreen::new(
        env(),
        Cx::deterministic(),
        Kind::Collection,
        Scenario::Ready,
    );
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    let f = s.frame_of("pill:filter").expect("filter pill");
    s.touch_down(f.x + 4.0, f.y + 4.0, now);
    s.touch_up(f.x + 4.0, f.y + 4.0, now + 30.0);
    assert!(s.menu_open());
    // The box stands under the click, not at the pill's edge.
    let _ = settle!(s, now, 600.0);
    let row = s.frame_of("filter:0").expect("the first choice");
    assert!(row.y > f.y + 4.0 + 18.0, "under the click: {}", row.y);
    let mut g = PageScreen::new(env(), Cx::deterministic(), Kind::Genre, Scenario::Ready);
    let _ = g.frame(0.0);
    g.open(0.0);
    let _ = g.frame(1200.0);
    assert!(
        g.frame_of("pill:filter").is_none() && g.frame_of("pill:sort").is_none(),
        "the genre page has no filter or sort row"
    );
}

/// U8: with nothing to play (empty, loading, no server) "Abspielen" is as bright as with a full list, and a click does nothing.
#[test]
fn playlist_play_is_bright_and_dead_with_nothing_to_play() {
    // The strengths of what is drawn on the chip.
    let chip = |scenario: Scenario, key: &str| {
        crate::common::pin_german();
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = PageScreen::new(env, Cx::deterministic(), Kind::Playlist, scenario);
        let mut now = 0.0;
        let _ = s.frame(0.0);
        s.open(0.0);
        let _ = settle!(s, now, 1200.0);
        let f = s.frame_of(key).unwrap_or_else(|| panic!("{key}"));
        let (list, _) = s.frame(now + 16.0);
        let on_chip: Vec<(f32, f32)> = list
            .quads()
            .iter()
            .filter(|q| {
                let r = q.rect;
                // 32 high, with air around it.
                r.w > 0.0
                    && r.x >= f.x - 0.5
                    && r.x + r.w <= f.x + 160.0
                    && r.y >= f.y - 0.5
                    && r.y + r.h <= f.y + 32.5
            })
            .map(|q| (q.color.a, q.opacity))
            .collect();
        s.touch_down(f.x + 10.0, f.y + 10.0, now + 32.0);
        s.touch_up(f.x + 10.0, f.y + 10.0, now + 62.0);
        (on_chip, s.take_play().is_some())
    };
    let (full, plays) = chip(Scenario::Ready, "play");
    assert!(plays && full.len() > 5, "{full:?}");
    for scenario in [Scenario::Empty, Scenario::Loading, Scenario::Offline] {
        let (off, plays) = chip(scenario, "play.off");
        assert!(!plays);
        assert_eq!(off, full);
    }
}

#[test]
fn playlist_play_starts_the_first_entry_and_person_biography_toggles() {
    let mut s = PageScreen::new(env(), Cx::deterministic(), Kind::Playlist, Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    let f = s.frame_of("play").expect("play");
    s.touch_down(f.x + 10.0, f.y + 10.0, now);
    s.touch_up(f.x + 10.0, f.y + 10.0, now + 30.0);
    assert_eq!(s.take_play().map(|p| p.item_id), Some("t0".to_owned()));
    let mut p = PageScreen::new(env(), Cx::deterministic(), Kind::Person, Scenario::Ready);
    let mut now = 0.0;
    let _ = p.frame(0.0);
    p.open(0.0);
    let _ = settle!(p, now, 1200.0);
    let f = p.frame_of("bio-toggle").expect("Mehr");
    p.touch_down(f.x + 4.0, f.y + 4.0, now);
    p.touch_up(f.x + 4.0, f.y + 4.0, now + 30.0);
    let _ = settle!(p, now, 1600.0);
    assert!(
        p.frame_of("bio-toggle").is_some(),
        "the toggle is still there (Weniger)"
    );
}

/// `PersonView` on the wide layout: the page margin 16, own titles 116 wide and the Seerr row's 172, both 12 apart,
/// three lines of the biography and "Mehr" 4 under them.
#[test]
fn the_person_page_has_the_measures_of_the_mac() {
    let mut p = PageScreen::new(env(), Cx::deterministic(), Kind::Person, Scenario::Ready);
    let mut now = 0.0;
    let _ = p.frame(0.0);
    p.open(0.0);
    let _ = settle!(p, now, 1200.0);
    let at = |p: &mut PageScreen, key: &str| p.frame_of(key).unwrap_or_else(|| panic!("{key}"));
    let near = |a: f32, b: f32| (a - b).abs() < 0.6;
    let (one, two) = (at(&mut p, "titles:0"), at(&mut p, "titles:1"));
    assert!(near(one.x, 16.0), "own title: {one:?}");
    assert!(near(two.x - one.x, 116.0 + 12.0), "{one:?} {two:?}");
    let (bio, more) = (at(&mut p, "bio-text"), at(&mut p, "bio-toggle"));
    assert!(near(bio.x, 16.0), "biography: {bio:?}");
    assert!(
        bio.y > 420.0,
        "the text stands under the photo of 420: {bio:?}"
    );
    let lines = more.y - bio.y - 4.0;
    assert!((50.0..75.0).contains(&lines), "three lines, got {lines}");
    let (card, next) = (at(&mut p, "part:0"), at(&mut p, "part:1"));
    assert!(near(card.x, 16.0), "Seerr card: {card:?}");
    assert!(near(next.x - card.x, 172.0 + 12.0), "{card:?} {next:?}");
}

/// The photo of the person page runs out into the page's own colour at its foot, across the whole width, and shows above: a cover
/// in another colour or one that stops short leaves a hard edge.
#[test]
fn the_photo_of_a_person_ends_in_the_page_colour() {
    let mut p = PageScreen::new(env(), Cx::deterministic(), Kind::Person, Scenario::Ready);
    let mut now = 0.0;
    let _ = p.frame(0.0);
    p.open(0.0);
    let (list, _) = settle!(p, now, 1200.0);
    let img = p.render_software(&list);
    // The picture has two pixels a point; the photo is 420 points high.
    let at = |x: usize, y: usize| {
        let c = img.pixel(x * 2, y * 2);
        [i32::from(c[0]), i32::from(c[1]), i32::from(c[2])]
    };
    let apart = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap();
    for x in [2, 320, 640, 960, 1277] {
        let (foot, page) = (at(x, 419), at(x, 423));
        assert!(
            apart(foot, page) <= 4,
            "x {x}: foot {foot:?}, page {page:?}"
        );
        assert!(
            apart(at(x, 100), page) > 20,
            "x {x}: the photo does not show"
        );
    }
}

#[test]
fn the_tiles_of_the_pushed_pages_take_a_right_click_menu() {
    for (kind, key) in [
        (Kind::Genre, "tile:0"),
        (Kind::Collection, "tile:0"),
        (Kind::Playlist, "entry:0"),
        // `PersonView`: `.tileMenu(item, model:)` on every own title.
        (Kind::Person, "titles:0"),
    ] {
        let mut s = PageScreen::new(env(), Cx::deterministic(), kind, Scenario::Ready);
        let mut now = 0.0;
        let _ = s.frame(0.0);
        s.open(0.0);
        let _ = settle!(s, now, 1200.0);
        let f = s.frame_of(key).expect("first tile");
        assert!(s.secondary_click(f.x + 20.0, f.y + 20.0, now));
        assert!(
            s.menu_open(),
            "{kind:?}: the right click opens the tile menu"
        );
        assert!(s.back(now), "{kind:?}: Esc closes the menu first");
        assert!(!s.menu_open());
    }
}

#[test]
fn seerr_detail_offers_the_request_button() {
    let mut s = PageScreen::new(
        env(),
        Cx::deterministic(),
        Kind::SeerrDetail,
        Scenario::Ready,
    );
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    assert!(
        s.frame_of("press").is_some(),
        "the request button is there for a requestable title"
    );
}

/// Layout-only render for `cargo xtask swiftui-parity`: pictures blank, written to `$PARITY_OUT` when it is set.
#[test]
fn detail_layout_only_render() {
    let mut s = DetailScreen::new(env(), Cx::deterministic(), Scenario::Ready);
    s.blank_pictures();
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let (list, _) = settle!(s, now, 1200.0);
    let img = s.render_software(&list);
    if let Some(dir) = std::env::var_os("PARITY_OUT") {
        img.write_png(&std::path::PathBuf::from(dir).join("detail_desktop_initial.png"))
            .unwrap();
    }
}

/// The menu key opens the menu of the tile the keyboard stands on, on a genre's page.
#[test]
fn the_menu_key_opens_the_menu_of_the_focused_tile_of_a_page() {
    let mut s = PageScreen::new(env(), Cx::deterministic(), Kind::Genre, Scenario::Ready);
    let mut now = 0.0;
    let _ = s.frame(0.0);
    s.open(0.0);
    let _ = settle!(s, now, 1200.0);
    assert!(!s.open_menu_at_focus(now), "nothing has the focus yet");
    let mut took = false;
    for _ in 0..40 {
        let _ = s.nav_key(NavKey::Tab, true, now);
        let _ = s.nav_key(NavKey::Tab, false, now + 8.0);
        let until = now + 100.0;
        let _ = settle!(s, now, until);
        if s.open_menu_at_focus(now) {
            took = true;
            break;
        }
    }
    assert!(took && s.menu_open(), "the menu key opened nothing");
}
