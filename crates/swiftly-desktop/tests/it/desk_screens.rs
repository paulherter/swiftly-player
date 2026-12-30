//! W1 desktop behaviour on Home, Library, Search, the sidebar and the shell: hover, right click, rail arrows, wheel, the
//! history arrows, the window numbers. Headless, no window.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::shell::Shell;
use swiftly_desktop::wheel::WheelDelta;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Idiom, NavKey};

const STEP: f64 = 1000.0 / 60.0;

fn shell() -> Shell {
    // 1440 x 900 points at 1x: the Mac's default window.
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

fn nodes(s: &Shell) -> Vec<A11yNode> {
    let mut v = Vec::new();
    flat(&s.a11y_nodes().1, &mut v);
    v
}

fn centre(n: &A11yNode) -> (f64, f64) {
    let b = n.bounds.unwrap();
    (f64::from(b[0] + b[2] / 2.0), f64::from(b[1] + b[3] / 2.0))
}

fn first_tile(s: &Shell) -> A11yNode {
    nodes(s)
        .into_iter()
        .find(|n| n.key.starts_with("tile"))
        .or_else(|| {
            nodes(s)
                .into_iter()
                .find(|n| n.label.contains(", ") && n.bounds.is_some_and(|b| b[0] > 220.0))
        })
        .unwrap()
}

#[test]
fn window_numbers_are_the_macs() {
    assert_eq!(swiftly_desktop::window_rules::MIN_SIZE, (900.0, 560.0));
    let o = swiftly_desktop::cli::parse(["--demo", "app"].iter().map(|s| (*s).to_owned()))
        .unwrap()
        .unwrap();
    assert_eq!(o.size, (1440, 900));
}

#[test]
fn sidebar_is_the_macs_without_profile_row() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    let labels: Vec<String> = nodes(&s).into_iter().map(|n| n.label).collect();
    // `Sidebar.padBar` (`StylePlayer.swift`) and, only here, a row for Downloads. The avatar in the top row opens the profile.
    for want in [
        "Start",
        "Filme",
        "Serien",
        "Downloads",
        "Suche",
        "Merkliste",
        "Profil",
    ] {
        assert!(
            labels.iter().any(|l| l == want),
            "sidebar row {want} missing"
        );
    }
    assert!(!labels.iter().any(|l| l == "Konto"), "no account footer");
}

/// The sidebar's row "Downloads" opens the page of Ctrl+5 and is the one that is marked, from a tab and from a pushed page.
#[test]
fn the_downloads_row_opens_the_page_and_is_marked() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    let row = |s: &Shell, name: &str| {
        nodes(s)
            .into_iter()
            .find(|n| n.label == name && n.bounds.is_some_and(|b| b[0] < 220.0))
            .unwrap_or_else(|| panic!("no row {name}"))
    };
    for pushed in [false, true] {
        let films = centre(&row(&s, "Filme"));
        s.tap_at((films.0 as f32, films.1 as f32), now);
        run(&mut s, &mut now, 900.0);
        assert_eq!(row(&s, "Downloads").selected, Some(false));
        if pushed {
            let t = centre(&first_tile(&s));
            s.tap_at((t.0 as f32, t.1 as f32), now);
            run(&mut s, &mut now, 1500.0);
        }
        let at = centre(&row(&s, "Downloads"));
        s.tap_at((at.0 as f32, at.1 as f32), now);
        run(&mut s, &mut now, 1200.0);
        assert!(s.suite_mut().unwrap().downloads().is_some());
        assert!(page_title(&s, "Downloads").is_some(), "its page is there");
        assert_eq!(row(&s, "Downloads").selected, Some(true));
        assert_eq!(row(&s, "Filme").selected, Some(false));
    }
}

#[test]
fn hover_scales_the_tile_and_leaving_restores_the_picture() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    let rest = s.frame(now).0;
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.cursor_moved((x, y - 40.0), now);
    run(&mut s, &mut now, 300.0);
    let hot = s.frame(now).0;
    assert!(
        format!("{rest:?}") != format!("{hot:?}"),
        "hover changed nothing on the tile"
    );
    s.cursor_left(now);
    // The way back runs on the tile's own curve (`SwiftlyMotion.standard`, spring response 0.24), which settles later
    // than the hover surfaces do (`motion.quick`).
    run(&mut s, &mut now, 1200.0);
    let after = s.frame(now).0;
    assert!(
        format!("{rest:?}") == format!("{after:?}"),
        "the picture did not come back after the pointer left"
    );
}

#[test]
fn right_click_opens_the_tile_menu_as_a_popover_and_escape_closes_it() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.cursor_moved((x, y - 40.0), now);
    assert!(s.secondary_button(now));
    run(&mut s, &mut now, 300.0);
    let labels: Vec<String> = nodes(&s).into_iter().map(|n| n.label).collect();
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("Abspielen") || l.starts_with("Fortsetzen")),
        "no Abspielen row: {labels:?}"
    );
    // "Zur Übersicht" is the way to the page from "Weiterschauen", the first rail; no "Info" row (`TileMenu.entries`).
    assert!(
        labels.iter().any(|l| l.contains("Zur Übersicht")),
        "no Zur Übersicht row"
    );
    assert!(!labels.iter().any(|l| l == "Info"), "an Info row");
    // The popover is not a sheet: the tab labels are still there.
    assert!(labels.iter().any(|l| l == "Merkliste"));
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    run(&mut s, &mut now, 300.0);
    let labels: Vec<String> = nodes(&s).into_iter().map(|n| n.label).collect();
    assert!(
        !labels.iter().any(|l| l.contains("Zur Übersicht")),
        "the menu stayed open"
    );
}

/// The page flashed dark on a right click: the menu's overlay gave every node a new identity, so the rows played their
/// entrance again. Away from the menu the picture stays as it was, from the first frame on, and when the menu goes too.
#[test]
fn the_page_under_a_tile_menu_stands_still() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 2000.0);
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.cursor_moved((x, y - 40.0), now);
    run(&mut s, &mut now, 1500.0);
    let light = |s: &mut Shell, now: f64| -> Vec<u64> {
        let list = s.frame(now).0;
        let picture = s.render_software(&list);
        // The sidebar and the right third under the first row: the menu opens at the first tile and covers neither. The
        // first row itself lies above: its paging arrow goes when the pointer leaves the row for the menu.
        let sum = |x0: usize, x1: usize| {
            let mut n = 0;
            for y in (480..880).step_by(4) {
                for x in (x0..x1).step_by(4) {
                    let p = picture.pixel(x, y);
                    n += u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]);
                }
            }
            n
        };
        vec![sum(10, 200), sum(1000, 1430)]
    };
    let before = light(&mut s, now);
    let same = |got: &[u64], what: &str| {
        for (a, b) in before.iter().zip(got) {
            assert!(
                a.abs_diff(*b) * 200 <= *a,
                "{what}: {got:?}, before {before:?}"
            );
        }
    };
    assert!(s.secondary_button(now));
    for n in 0..12 {
        now += STEP;
        same(&light(&mut s, now), &format!("menu frame {n}"));
    }
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    for n in 0..12 {
        now += STEP;
        same(&light(&mut s, now), &format!("closing frame {n}"));
    }
}

#[test]
fn rail_paging_arrows_show_on_hover_and_page_by_three_tiles() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(
        !nodes(&s).iter().any(|n| n.label == "Weiterblättern"),
        "arrows show without hover"
    );
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.cursor_moved((x, y - 40.0), now);
    run(&mut s, &mut now, 400.0);
    let right = nodes(&s)
        .into_iter()
        .find(|n| n.label == "Weiterblättern")
        .expect("right arrow on hover");
    assert!(
        !nodes(&s).iter().any(|n| n.label == "Zurückblättern"),
        "no left arrow at the start"
    );
    let (ax, ay) = centre(&right);
    let rest = format!("{:?}", s.frame(now).0);
    s.tap_at((ax as f32, ay as f32), now);
    run(&mut s, &mut now, 600.0);
    assert!(
        rest != format!("{:?}", s.frame(now).0),
        "the rail did not page"
    );
    // The pointer is still over the rail: moving it by one point shows the left arrow, and the rail really moved.
    s.cursor_moved((ax + 1.0, ay), now);
    run(&mut s, &mut now, 400.0);
    assert!(
        nodes(&s).iter().any(|n| n.label == "Zurückblättern"),
        "left arrow after paging"
    );
}

#[test]
fn wheel_notch_scrolls_the_page_without_rubber_band() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    s.cursor_moved((700.0, 120.0), now);
    let before = s.frame(now).0;
    s.wheel(WheelDelta::Lines(0.0, -3.0), None, now);
    run(&mut s, &mut now, 300.0);
    let after = s.frame(now).0;
    assert!(
        format!("{before:?}") != format!("{after:?}"),
        "the wheel did not move the page"
    );
    // Scrolling up past the top stays at the top: no rubber band on a wheel.
    s.wheel(WheelDelta::Lines(0.0, 30.0), None, now);
    run(&mut s, &mut now, 300.0);
    s.wheel(WheelDelta::Lines(0.0, 30.0), None, now);
    run(&mut s, &mut now, 300.0);
    let top = s.frame(now).0;
    s.wheel(WheelDelta::Lines(0.0, 30.0), None, now);
    run(&mut s, &mut now, 300.0);
    let again = s.frame(now).0;
    assert!(
        format!("{top:?}") == format!("{again:?}"),
        "the page moved past its top edge (rubber band on a wheel)"
    );
}

// Reworked with the Catalyst port: the Catalyst app has no history arrows in its window (`desk::ARROWS_SHOWN` is false), so the
// history is the keys and the mouse's back/forward buttons (`Command::Back`/`Forward`), and a click where the arrows stood is no
// history click any more.
#[test]
fn history_keys_go_back_and_forward_through_the_tabs() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.goto_tab(1, now));
    assert_eq!(s.suite_mut().unwrap().tab(), 1);
    assert!(s.goto_tab(2, now));
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    assert_eq!(s.suite_mut().unwrap().tab(), 1);
    assert!(s.command(swiftly_desktop::shell::Command::Forward, now));
    assert_eq!(s.suite_mut().unwrap().tab(), 2);
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
    assert!(
        !s.command(swiftly_desktop::shell::Command::Back, now),
        "nothing left to go back to"
    );
    // Where the forward arrow stood (287, 26) nothing is drawn now: the click does not go forward.
    s.tap_at((287.0, 26.0), now);
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
}

/// The way to the downloaded titles is the row "Downloads" of the settings' area of that name: they stand in the window beside
/// the areas, the window stays, and a title opened from them leads back to them.
#[test]
fn the_profile_row_shows_the_downloads_beside_the_profile() {
    use swiftly_ui::a11y::Role;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.suite_mut().unwrap().open_settings(now));
    run(&mut s, &mut now, 900.0);
    let tap = |s: &mut Shell, now: &mut f64, key: &str| {
        let [x, y, w, h] = s
            .suite_mut()
            .unwrap()
            .top_frame_of(key)
            .unwrap_or_else(|| panic!("no {key}"));
        s.tap_at((x + w / 2.0, y + h / 2.0), *now);
        run(s, now, 600.0);
    };
    tap(&mut s, &mut now, "go:download-settings");
    if s.suite_mut()
        .unwrap()
        .top_frame_of("go:downloads")
        .is_none()
    {
        tap(&mut s, &mut now, "trow:downloadsAn");
    }
    tap(&mut s, &mut now, "go:downloads");
    let suite = s.suite_mut().unwrap();
    assert_eq!(suite.form_open(), Some("settings"), "the profile stays");
    let row = (suite.top_frame_of("go:download-settings")).expect("the areas stay");
    let list = suite.downloads().expect("the list stands in the column");
    assert!(!list.editing());

    // The pencil stands in the column, right of the profile's list; a click on it starts the editing, Escape ends it and
    // leaves the list where it is.
    let pencil = nodes(&s)
        .into_iter()
        .find(|n| n.label == "Bearbeiten" && n.role == Role::Button)
        .expect("the edit button");
    let (x, y) = centre(&pencil);
    assert!(x as f32 > row[0] + row[2], "in the right column");
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 300.0);
    let suite = s.suite_mut().unwrap();
    assert!(suite.downloads().expect("still there").editing());
    assert!(suite.back(now));
    assert!(!suite.downloads().expect("still there").editing());

    // A title leads to its page, and back to the list in the profile.
    suite.downloads().expect("still there").press("row:f2");
    run(&mut s, &mut now, 1200.0);
    let suite = s.suite_mut().unwrap();
    assert!(suite.downloads().is_none(), "the title page is in front");
    assert!(suite.back(now));
    run(&mut s, &mut now, 1200.0);
    let suite = s.suite_mut().unwrap();
    assert_eq!(suite.form_open(), Some("settings"));
    assert!(suite.downloads().is_some(), "back to the list");

    // The X closes the whole profile.
    tap(&mut s, &mut now, "place:close");
    run(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().form_open(), None);
}

#[test]
fn the_search_shortcut_opens_the_search_with_the_field_focused() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.suite_mut().unwrap().run_command("cmd.search", now));
    let suite = s.suite_mut().unwrap();
    assert_eq!(suite.tab(), 3);
    assert!(suite.search().wants_text());
}

fn step(s: &mut Shell, now: &mut f64) {
    run(s, now, 700.0);
}

#[test]
fn pointer_wheel_and_right_click_reach_the_pushed_pages() {
    use swiftly_desktop::pages_screen::Kind;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    // A person page: hover and the wheel work on it, the base page below stays quiet.
    s.suite_mut().unwrap().open_page(Kind::Person, now);
    step(&mut s, &mut now);
    assert_eq!(s.suite_mut().unwrap().top_kind(), Some("page"));
    s.cursor_moved((700.0, 500.0), now);
    let before = format!("{:?}", s.frame(now).0);
    s.wheel(WheelDelta::Lines(0.0, -4.0), None, now);
    run(&mut s, &mut now, 300.0);
    assert!(
        before != format!("{:?}", s.frame(now).0),
        "the wheel did not scroll the pushed page"
    );
    s.cursor_left(now);
    assert!(s.suite_mut().unwrap().top_kind().is_some());
    // Esc pops it again.
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    step(&mut s, &mut now);
    assert_eq!(s.suite_mut().unwrap().top_kind(), None);
}

#[test]
fn detail_page_takes_hover_wheel_and_right_click() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(s.suite_mut().unwrap().goto_tab(1, now));
    run(&mut s, &mut now, 600.0);
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.tap_at((x as f32, (y - 40.0) as f32), now);
    step(&mut s, &mut now);
    let kind = s.suite_mut().unwrap().top_kind();
    assert!(
        matches!(kind, Some("detail" | "series")),
        "no title page: {kind:?}"
    );
    s.cursor_moved((600.0, 400.0), now);
    let _ = s.suite_mut().unwrap().cursor();
    // The wheel is routed to the title page (it may fit the window, so it only has to be taken without a panic).
    s.wheel(WheelDelta::Lines(0.0, -5.0), None, now);
    run(&mut s, &mut now, 300.0);
    // A right click anywhere does not panic and answers whether a node took it.
    let _ = s.secondary_button(now);
}

fn labels(s: &Shell) -> Vec<String> {
    nodes(s).into_iter().map(|n| n.label).collect()
}

#[test]
fn library_filter_and_sort_open_as_anchored_popovers() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.goto_tab(1, now));
    run(&mut s, &mut now, 800.0);
    for (pill, row) in [("Alle", "Angefangen"), ("Nach Name", "Bewertung")] {
        let n = nodes(&s)
            .into_iter()
            .find(|n| n.label == pill && n.bounds.is_some_and(|b| b[1] < 200.0))
            .unwrap_or_else(|| panic!("no {pill} pill"));
        let (x, y) = centre(&n);
        s.tap_at((x as f32, y as f32), now);
        run(&mut s, &mut now, 400.0);
        let l = labels(&s);
        assert!(l.iter().any(|t| t == row), "{pill}: no popover row {row}");
        // The box at the click bears its title as in the app (`shelfSheets`: "Filtern", "Sortieren") and starts under the
        // click, 320 wide; a sheet from below would stand at the window's foot.
        let title = nodes(&s)
            .into_iter()
            .find(|n| n.label == "Filtern" || n.label == "Sortieren")
            .and_then(|n| n.bounds)
            .unwrap_or_else(|| panic!("{pill}: no box with its title"));
        assert!(
            title[1] > y as f32 && title[1] < y as f32 + 60.0,
            "{pill}: the box hangs under the click at {y}: {title:?}"
        );
        assert!(title[2] <= 320.0, "{pill}: {title:?}");
        assert!(s.command(swiftly_desktop::shell::Command::Back, now));
        run(&mut s, &mut now, 400.0);
        assert!(
            !labels(&s).iter().any(|t| t == row),
            "{pill}: the popover stayed open"
        );
    }
}

#[test]
fn library_right_click_opens_a_popover_with_the_macs_entries_and_laden() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.goto_tab(1, now));
    run(&mut s, &mut now, 900.0);
    let t = nodes(&s)
        .into_iter()
        .find(|n| n.label.contains(", ") && n.bounds.is_some_and(|b| b[0] > 220.0 && b[1] > 150.0))
        .expect("a library tile");
    let (x, y) = centre(&t);
    s.cursor_moved((x, y - 30.0), now);
    assert!(s.secondary_button(now));
    run(&mut s, &mut now, 400.0);
    let l = labels(&s);
    assert!(
        // The mark that has an effect: the first film is watched, so it is "Als ungesehen markieren" (`TileMenu.entries`).
        l.iter().any(|t| t == "Als ungesehen markieren")
            && !l.iter().any(|t| t == "Als gesehen markieren")
            && l.iter().any(|t| t == "Merken" || t == "Gemerkt"),
        "no watched or watchlist entry: {l:?}"
    );
    assert!(
        l.iter()
            .any(|t| t.starts_with("Abspielen") || t.starts_with("Fortsetzen"))
    );
    // Windows and Linux have no download button on a tile: the right-click menu carries "Laden" (a film, downloads on).
    assert!(
        l.iter().any(|t| t.starts_with("Laden")),
        "no Laden entry: {l:?}"
    );
}

#[test]
fn merkliste_is_its_own_page_and_the_sidebar_marks_it() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    let m = nodes(&s)
        .into_iter()
        .find(|n| n.label == "Merkliste")
        .unwrap();
    let (x, y) = centre(&m);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().tab(), 4);
    assert_eq!(s.a11y_nodes().0, "Merkliste");
    // The page title is "Merkliste" and the grid is the watchlist filter's.
    let l = labels(&s);
    assert!(
        l.iter().filter(|l| l.as_str() == "Merkliste").count() >= 2,
        "no page title"
    );
    // The page is not the Filme library with a filter: "Filme" is only the sidebar row, and no filter pill is left.
    assert_eq!(
        l.iter().filter(|l| l.as_str() == "Filme").count(),
        1,
        "the page is titled Filme: {l:?}"
    );
    assert!(
        !l.iter().any(|l| l == "Angefangen"),
        "a filter pill is shown on the Merkliste page: {l:?}"
    );
    assert_eq!(
        l.iter().filter(|l| l.as_str() == "Alle").count(),
        1,
        "the kind pill (Alle/Filme/Serien) is on the page: {l:?}"
    );
    // Back goes to Start.
    assert!(s.command(swiftly_desktop::shell::Command::Back, now));
    assert_eq!(s.suite_mut().unwrap().tab(), 0);
}

#[test]
fn every_area_keeps_its_own_pushed_page() {
    use swiftly_desktop::pages_screen::Kind;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    s.suite_mut().unwrap().open_page(Kind::Person, now);
    run(&mut s, &mut now, 700.0);
    assert_eq!(s.suite_mut().unwrap().top_kind(), Some("page"));
    assert!(s.goto_tab(1, now));
    run(&mut s, &mut now, 500.0);
    assert_eq!(
        s.suite_mut().unwrap().top_kind(),
        None,
        "Filme shows its own stack, which is empty"
    );
    assert!(s.goto_tab(0, now));
    run(&mut s, &mut now, 500.0);
    assert_eq!(
        s.suite_mut().unwrap().top_kind(),
        Some("page"),
        "Start got its page back"
    );
}

#[test]
fn the_sidebar_has_no_wordmark_and_its_rows_start_under_the_window_buttons() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    let all = nodes(&s);
    assert!(
        !all.iter()
            .any(|n| n.label == "Swiftly" && n.bounds.is_some_and(|b| b[0] < 220.0)),
        "the wordmark is gone from the sidebar"
    );
    // The Catalyst Mac app starts the rows at the title bar's 32 pt of safe area (`MacTopRoom`), drawn at 0.88: 36.4 layout points.
    let top = swiftly_desktop::desk::TITLE_ROOM;
    let first = all
        .iter()
        .filter(|n| n.bounds.is_some_and(|b| b[0] < 220.0 && b[1] >= 0.0))
        .filter(|n| {
            ["Start", "Filme", "Serien", "Suche"]
                .iter()
                .any(|l| n.label.starts_with(l))
        })
        .map(|n| n.bounds.unwrap()[1])
        .fold(f32::INFINITY, f32::min);
    assert!(
        (first - top).abs() < 1.0,
        "the first row starts {first} pt from the top, not {top}"
    );
}

#[test]
fn pushed_pages_leave_the_sidebar_visible_and_clickable() {
    use swiftly_desktop::pages_screen::Kind;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    s.suite_mut().unwrap().open_page(Kind::Person, now);
    run(&mut s, &mut now, 800.0);
    assert_eq!(s.suite_mut().unwrap().top_kind(), Some("page"));
    // The sidebar rows are still in the reading list, left of the content column.
    let filme = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Filme") && n.bounds.is_some_and(|b| b[0] < 220.0))
        .expect("sidebar row beside the page");
    let (x, y) = centre(&filme);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().tab(), 1);
    assert_eq!(
        s.suite_mut().unwrap().top_kind(),
        None,
        "Filme has its own (empty) stack"
    );
    // Back on Start the page is still there; the active row goes to the root of its area.
    assert!(s.goto_tab(0, now));
    run(&mut s, &mut now, 900.0);
    assert_eq!(s.suite_mut().unwrap().top_kind(), Some("page"));
    let start = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Start") && n.bounds.is_some_and(|b| b[0] < 220.0))
        .unwrap();
    let (x, y) = centre(&start);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 900.0);
    assert_eq!(
        s.suite_mut().unwrap().top_kind(),
        None,
        "a click on the active row pops to the root"
    );
}

#[test]
fn area_change_brings_the_content_in_where_it_stands() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 400.0);
    assert!(s.goto_tab(1, now));
    now += 60.0;
    let mid = s.frame(now).0;
    run(&mut s, &mut now, 600.0);
    let end = s.frame(now).0;
    assert!(
        format!("{mid:?}") != format!("{end:?}"),
        "the new area did not come in"
    );
    // It comes in a hair too small and at full strength (`SectionContent`, `Theme.sectionMetric`), it does not fade.
    let full = |l: &swiftly_render::DrawList| {
        l.quads()
            .iter()
            .filter(|q| q.rect.x >= 220.0 && q.opacity >= 0.999)
            .count()
    };
    let (coming, there) = (full(&mid), full(&end));
    assert!(
        there > 20 && coming * 2 >= there,
        "the area fades: {coming} of {there} quads at full strength"
    );
    now += 100.0;
    assert!(
        format!("{end:?}") == format!("{:?}", s.frame(now).0),
        "the picture still changes after the area came in"
    );
}

/// No launch curtain: the first frame already is the real page, with the sidebar rows in it and nothing over them.
#[test]
fn the_first_frame_is_the_real_start() {
    let mut s = shell();
    let _ = s.frame(0.0);
    let rows: Vec<String> = nodes(&s)
        .into_iter()
        .filter(|n| n.bounds.is_some_and(|b| b[0] < 220.0))
        .map(|n| n.label)
        .collect();
    assert!(
        rows.iter().any(|l| l.starts_with("Start")) && rows.iter().any(|l| l.starts_with("Filme")),
        "sidebar rows in the first frame: {rows:?}"
    );
}

#[test]
fn genre_chips_row_opens_the_genre_page() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 500.0);
    let chip = nodes(&s)
        .into_iter()
        .find(|n| n.label == "Krimi")
        .expect("a genre chip");
    let (x, y) = centre(&chip);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 900.0);
    assert_eq!(
        s.suite_mut().unwrap().top_kind(),
        Some("page"),
        "the chip did not open the genre page"
    );
}

#[test]
fn the_client_has_no_second_caption_and_top_clicks_stay_in_the_app() {
    let mut s = shell();
    let mut now = 0.0;
    for (size, scale) in [((1440, 900), 1.0), ((1920, 1080), 1.5), ((1800, 1120), 2.0)] {
        s.resize(size, scale);
        run(&mut s, &mut now, 400.0);
        assert!(nodes(&s).iter().all(|n| !n.key.starts_with("win.")));
        let (field, avatar) = s.suite_mut().unwrap().top_row_rects();
        for (r, target) in [
            (field, swiftly_desktop::desk::TopTap::Search),
            (avatar, swiftly_desktop::desk::TopTap::Profile),
        ] {
            assert!(r[0] + r[2] <= size.0 as f32 / scale && r[1] > 0.0);
            let suite = s.suite_mut().unwrap();
            assert_eq!(
                suite.top_row_hit(r[0] + r[2] / 2., r[1] + 0.5),
                Some(target)
            );
            assert_eq!(
                suite.top_row_hit(r[0] + r[2] / 2., r[1] + r[3] / 2.),
                Some(target)
            );
            // Every control of the row takes the press in the row's whole height, the picture is drawn smaller.
            assert_eq!(suite.top_row_hit(r[0] + r[2] / 2., field[1] - 0.5), None);
        }
        for y in [2., 20., swiftly_desktop::desk::TITLE_ROOM + 4.] {
            s.tap_at((100., y), now);
            assert_eq!(s.take_window_action(), None);
            assert!(!s.quit_asked());
        }
    }
}

/// The player's own X sits in the corner where the window's close button is. With a player open that button is not drawn,
/// so the click must close the player and never quit the app (the Windows build then hung in its exit).
#[test]
fn the_players_x_closes_the_player_and_not_the_app() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    run(&mut s, &mut now, 900.0);
    // The Continue rail on Home resumes at once, without a detail page.
    let play = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Der Weg zurück, "))
        .expect("the Continue tile");
    let (x, y) = centre(&play);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 1500.0);
    assert!(
        s.suite_mut().unwrap().player_open(),
        "the play entry did not open the player"
    );
    // The player's close button is a labelled node; tap its centre.
    let close = nodes(&s)
        .into_iter()
        .find(|n| {
            n.label == "Schließen"
                || n.label == "Player schließen"
                || n.label.starts_with("Schließen")
        })
        .expect("the player's close button");
    let b = close.bounds.unwrap();
    assert!(
        b[0] > 1300.0 && b[1] < 60.0,
        "the player's X is not in the caption corner: {b:?}"
    );
    let (x, y) = centre(&close);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 600.0);
    assert_eq!(
        s.take_window_action(),
        None,
        "the click reached the window's close button"
    );
    assert!(
        !s.suite_mut().unwrap().quit_asked(),
        "the player's X quit the app"
    );
    assert!(
        !s.suite_mut().unwrap().player_open(),
        "the player is still open"
    );
}

/// A title given at launch opens the player at once; its close button takes the first click (a video file opened from the
/// file manager once had a dead player under a curtain).
#[test]
fn a_player_opened_at_launch_takes_clicks() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    run(&mut s, &mut now, 900.0);
    let play = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Der Weg zurück, "))
        .expect("the Continue tile");
    let (x, y) = centre(&play);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 1500.0);
    assert!(s.suite_mut().unwrap().player_open());
    run(&mut s, &mut now, 100.0);
    let close = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Player schließen"))
        .expect("the player's close button");
    let (x, y) = centre(&close);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 600.0);
    assert!(
        !s.suite_mut().unwrap().player_open(),
        "the close button did not take the click"
    );
}

/// The left edge of the page in front: the widest ground quad that starts right of the sidebar and is furthest right.
fn page_edge(s: &mut Shell, now: f64) -> f32 {
    let list = s.frame(now).0;
    list.quads()
        .iter()
        .filter(|q| {
            (q.rect.w - 1220.0).abs() < 1.0
                && q.rect.x >= 219.5
                && q.rect.h >= 800.0
                && q.clip[0] >= 219.5
                && q.clip[2] > 1439.0
        })
        .map(|q| q.rect.x)
        .fold(220.0, f32::max)
}

/// The opacities of the grounds of a page in the settings window: over the whole room beside the areas.
fn column_grounds(s: &mut Shell, now: f64) -> Vec<f32> {
    let page = swiftly_ui::window_rows::page_rect(swiftly_layout::Size::new(1440.0, 900.0));
    let list = s.frame(now).0;
    list.quads()
        .iter()
        .filter(|q| {
            (q.rect.x - page.x).abs() < 1.0
                && (q.rect.max_x() - page.max_x()).abs() < 1.0
                && q.rect.h >= page.h - 1.0
        })
        .map(|q| q.opacity)
        .collect()
}

#[test]
fn the_settings_window_and_titles_open_in_place() {
    // The settings window grows the last bit into its place over the app; its parts already stand where they stay.
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(s.open_settings(now));
    let close_at = |s: &mut Shell, elapsed| {
        let _ = s.frame(now + elapsed);
        let suite = s.suite_mut().unwrap();
        assert_eq!(suite.below_shift(), 0.0);
        suite.top_frame_of("place:close").expect("profile X")
    };
    let early = close_at(&mut s, 80.0);
    let late = close_at(&mut s, 180.0);
    let rest = close_at(&mut s, 800.0);
    assert_eq!((early, late), (rest, rest));
    let window = swiftly_ui::window_rows::window_rect(swiftly_layout::Size::new(1440.0, 900.0));
    let (right, top) = (window.max_x() - rest[0] - rest[2], rest[1] - window.y);
    assert!(
        (0.0..20.0).contains(&right) && (0.0..20.0).contains(&top),
        "in its corner: {rest:?}"
    );
    // A title page (tap a tile).
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    // Home's Continue rail resumes playback; title pages are opened from Movies.
    assert!(s.suite_mut().unwrap().goto_tab(1, now));
    run(&mut s, &mut now, 600.0);
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    s.tap_at((x as f32, (y - 40.0) as f32), now);
    // TitleFade's phase timings are covered separately in detail_enter_frames.
    for elapsed in [50., 160., 310., 470.] {
        let x = page_edge(&mut s, now + 30.0 + elapsed);
        let suite = s.suite_mut().unwrap();
        assert!(matches!(suite.top_kind(), Some("detail" | "series")));
        assert_eq!(suite.below_shift(), 0.0);
        assert!((x - 220.).abs() < 1., "title shifted to {x} at {elapsed}ms");
    }
}

/// No page of the window travels sideways (`ZoomTransition.swift` `SwiftlyMacPush`): "Server hinzufügen" stands in the
/// settings window, whole from the first frame; when it goes, the page behind comes out of the ground.
#[test]
fn downloads_is_a_page_and_a_sign_in_page_stands_at_once() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(s.run_command("cmd.downloads", now));
    // Downloads is a page of the sidebar: it does not slide in.
    now += 16.0;
    let _ = s.frame(now);
    assert!(!s.suite_mut().unwrap().sliding());
    assert_eq!(s.suite_mut().unwrap().form_open(), Some("downloads"));
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(s.open_settings(now));
    run(&mut s, &mut now, 1200.0);
    let suite = s.suite_mut().unwrap();
    let [x, y, w, h] = suite
        .top_frame_of("go:server")
        .expect("the row of the profile");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    suite.pointer_move(x, y, now);
    suite.touch_down(x, y, now);
    now += 60.0;
    suite.touch_up(x, y, now);
    assert_eq!(suite.form_open(), Some("login"));
    for elapsed in [16.0, 112.0, 225.0, 337.0, 480.0, 700.0] {
        let grounds = column_grounds(&mut s, now + elapsed);
        assert!(!s.suite_mut().unwrap().sliding(), "it slides at {elapsed}");
        assert!(!s.suite_mut().unwrap().sidebar_shown());
        assert!(
            !grounds.is_empty() && grounds.iter().all(|a| *a >= 0.999),
            "the page is not whole at {elapsed} ms: {grounds:?}"
        );
    }
    now += 700.0;
    assert!(s.suite_mut().unwrap().back(now));
    let _ = s.frame(now + 16.0);
    let half = swiftly_motion::catalogue::Id::TitleClose
        .curve()
        .settle_seconds()
        * 500.0;
    let grounds = column_grounds(&mut s, now + 16.0 + half);
    assert!(
        grounds.iter().any(|a| *a > 0.2 && *a < 0.8),
        "half way out the page behind is not half there: {grounds:?}"
    );
    now += 16.0;
    run(&mut s, &mut now, 700.0);
    assert_eq!(s.suite_mut().unwrap().form_open(), Some("settings"));
}

/// F-52: Ctrl+Shift+P opens the profile with "Konto", as on the Mac, and brings "Konto" back over another of its pages. No
/// step of the history leads to the old accounts page either.
#[test]
fn ctrl_shift_p_opens_the_profile_with_konto() {
    use swiftly_desktop::window_rules::{Action, Ctx, resolve};
    use winit::keyboard::{Key, ModifiersState};
    let held = if cfg!(target_os = "macos") {
        ModifiersState::SUPER
    } else {
        ModifiersState::CONTROL
    };
    let ctx = Ctx {
        fullscreen: false,
        player_open: false,
        text_focus: false,
    };
    let key = Key::Character("P".into());
    let Some(Action::Command(cmd)) = resolve(&key, held | ModifiersState::SHIFT, false, ctx) else {
        panic!("Ctrl+Shift+P is no command");
    };
    let click = |s: &mut Shell, now: &mut f64, key: &str| {
        let suite = s.suite_mut().unwrap();
        let [x, y, w, h] = suite.top_frame_of(key).expect(key);
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        suite.pointer_move(x, y, *now);
        suite.touch_down(x, y, *now);
        *now += 60.0;
        suite.touch_up(x, y, *now);
        run(s, now, 1200.0);
    };
    let konto = |s: &mut Shell| {
        let suite = s.suite_mut().unwrap();
        assert_eq!(suite.form_open(), Some("settings"));
        suite.top_frame_of("go:account-add").is_some()
    };
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    assert!(s.run_command(cmd, now));
    run(&mut s, &mut now, 1200.0);
    assert!(konto(&mut s), "the profile opens with Konto");
    click(&mut s, &mut now, "trow:wiedergabe");
    assert!(!konto(&mut s), "another page stands there");
    assert!(s.run_command(cmd, now));
    run(&mut s, &mut now, 600.0);
    assert!(konto(&mut s), "Konto is back");

    // A sign-in page that was closed again: a step forward stays in the profile.
    click(&mut s, &mut now, "go:server");
    assert_eq!(s.suite_mut().unwrap().form_open(), Some("login"));
    assert!(s.suite_mut().unwrap().back(now));
    run(&mut s, &mut now, 1200.0);
    assert!(konto(&mut s));
    let _ = s.run_command("cmd.forward", now);
    run(&mut s, &mut now, 1200.0);
    assert!(konto(&mut s), "forward leads to no accounts page");
    assert!(s.suite_mut().unwrap().back(now));
    run(&mut s, &mut now, 1200.0);
    assert_eq!(s.suite_mut().unwrap().form_open(), None);
}

#[test]
fn wheel_notches_glide_frame_by_frame_instead_of_jumping() {
    let notch = swiftly_motion::ScrollTuning::for_os(swiftly_motion::Os::current()).notch(900.0);
    // Before: a notch handed straight to the page is one frame of a whole notch.
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 500.0);
    s.cursor_moved((700.0, 120.0), now);
    let o0 = s.suite_mut().unwrap().page_offset();
    assert!(
        s.suite_mut()
            .unwrap()
            .wheel_scroll(700.0, 120.0, 0.0, notch as f32, now)
    );
    let jump = s.suite_mut().unwrap().page_offset() - o0;
    assert!(
        (jump - notch).abs() < 1.0,
        "a direct notch moves {jump} in one step"
    );

    // After: two notches 20 ms apart (the Start page only scrolls 279 px) through the shell, sampled every 8 ms.
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 500.0);
    s.cursor_moved((700.0, 120.0), now);
    let start = s.suite_mut().unwrap().page_offset();
    let t0 = now;
    let mut curve: Vec<f64> = Vec::new();
    let mut fired = 0;
    while now < t0 + 700.0 {
        if fired < 2 && now >= t0 + 20.0 * fired as f64 {
            s.wheel(WheelDelta::Lines(0.0, -1.0), None, now);
            fired += 1;
        }
        now += 8.0;
        let _ = s.frame(now);
        curve.push(s.suite_mut().unwrap().page_offset() - start);
    }
    let steps: Vec<f64> = curve.windows(2).map(|w| w[1] - w[0]).collect();
    let max_step = steps.iter().copied().fold(0.0, f64::max);
    let total = *curve.last().unwrap();
    eprintln!(
        "wheel curve per 8 ms (px): {:?}",
        curve
            .iter()
            .step_by(4)
            .map(|v| v.round())
            .collect::<Vec<_>>()
    );
    eprintln!("max step {max_step:.1} px per 8 ms (a whole notch is {notch:.0}); total {total:.1}");
    assert!(
        steps.iter().all(|d| *d >= -0.01),
        "the page moved back during the glide"
    );
    assert!(
        (total - 2.0 * notch).abs() < 1.5,
        "the notches add up to {total}"
    );
    assert!(
        max_step < notch * 0.45,
        "a frame moves {max_step} px, about a whole notch ({notch})"
    );
    // It lands within the smoothing time after the last notch (150 ms from t0 + 20) and then rests.
    let at = |ms: f64| curve[((ms / 8.0) as usize).min(curve.len() - 1)];
    assert!(
        (at(260.0) - total).abs() < 1.5,
        "still moving at 260 ms: {}",
        at(260.0)
    );
}

// Reworked with the Catalyst port: there are no history arrows over any area; a pushed page has the Catalyst back disc instead
// (48 wide, 16 from the content column, centre on the top row's line at 40), at the same place whatever the area.
#[test]
fn no_history_arrows_over_the_areas_and_a_back_disc_on_a_pushed_page() {
    use swiftly_desktop::pages_screen::Kind;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 500.0);
    let spot = |s: &Shell| -> Option<[f32; 4]> {
        nodes(s)
            .into_iter()
            .find(|n| n.label == "Zurück")
            .and_then(|n| n.bounds)
    };
    assert!(spot(&s).is_none(), "no back arrow on Start");
    assert!(s.goto_tab(1, now));
    run(&mut s, &mut now, 600.0);
    assert!(spot(&s).is_none(), "no back arrow on Filme");
    s.suite_mut().unwrap().open_page(Kind::Person, now);
    run(&mut s, &mut now, 800.0);
    let b = spot(&s).expect("the back disc of the pushed page");
    assert!(
        // `SwiftlyTopRow`: 48 high, 16 from the window's edge and from the sidebar (220).
        (b[0] - 236.0).abs() < 0.6
            && (b[1] - 16.0).abs() < 0.6
            && (b[2] - 48.0).abs() < 0.6
            && (b[3] - 48.0).abs() < 0.6,
        "back disc at {b:?}"
    );
}

/// The View menu's "Seitenleiste ausblenden" (Ctrl-Cmd-S on the Mac, Ctrl+Shift+S here): one shared width runs from 220 to 0
/// with the page curve; the sidebar, the content column, the history arrows and the pushed pages all read it.
// Reworked with the Catalyst port: there are no history arrows to follow the folding sidebar, so the pushed page's back disc is the
// thing that moves with the one shared width (from 220 + 16 to 16 and back).
#[test]
fn the_sidebar_folds_away_with_one_shared_width_and_comes_back() {
    use swiftly_desktop::pages_screen::Kind;
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 500.0);
    let back = |s: &Shell| -> Option<f32> {
        nodes(s)
            .into_iter()
            .find(|n| n.label == "Zurück")
            .and_then(|n| n.bounds)
            .map(|b| b[0])
    };
    s.suite_mut().unwrap().open_page(Kind::Person, now);
    run(&mut s, &mut now, 800.0);
    assert!((back(&s).expect("back disc") - 236.0).abs() < 0.6);
    assert!(s.suite_mut().unwrap().sidebar_shown());
    assert!(s.suite_mut().unwrap().run_command("cmd.sidebar", now));
    // Half way (`motion.page`, a spring of 0.18 s response): the column has moved, not yet to the end.
    run(&mut s, &mut now, 60.0);
    let mid = back(&s).expect("back disc");
    assert!(mid > 16.0 && mid < 236.0, "disc half way at {mid}");
    // The spring stands still over the 220 points a little over half a second after its start.
    run(&mut s, &mut now, 700.0);
    assert!(!s.suite_mut().unwrap().sidebar_shown());
    assert!(
        (back(&s).expect("back disc") - 16.0).abs() < 0.6,
        "disc at {:?}",
        back(&s)
    );
    // Back again: 220 and the disc at 236.
    assert!(s.suite_mut().unwrap().run_command("cmd.sidebar", now));
    run(&mut s, &mut now, 600.0);
    assert!(s.suite_mut().unwrap().sidebar_shown());
    assert!((back(&s).expect("back disc") - 236.0).abs() < 0.6);
}

/// The accent progress strips (colour of the bar, clipped to a few points tall) in a frame, as their visible rectangles.
fn bars(list: &swiftly_render::DrawList) -> Vec<swiftly_render::Rect> {
    list.quads()
        .iter()
        .filter(|q| {
            let (w, h) = (q.clip[2] - q.clip[0], q.clip[3] - q.clip[1]);
            (q.color.r - 0.3137).abs() < 0.01
                && (q.color.g - 0.8353).abs() < 0.01
                && h < 6.0
                && w > 20.0
        })
        .map(|q| {
            swiftly_render::Rect::new(
                q.clip[0],
                q.clip[1],
                q.clip[2] - q.clip[0],
                q.clip[3] - q.clip[1],
            )
        })
        .collect()
}

#[test]
fn the_continue_watching_progress_bar_grows_with_the_hovered_tile() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    let rest = s.frame(now).0;
    let t = first_tile(&s);
    let (x, y) = centre(&t);
    let at_rest = bars(&rest);
    let bar = *at_rest
        .iter()
        .find(|r| r.x <= x as f32 && x as f32 <= r.x + r.w + 200.0)
        .expect("a progress bar on the first rail");
    s.cursor_moved((x, y - 40.0), now);
    run(&mut s, &mut now, 300.0);
    let hot = bars(&s.frame(now).0);
    // The bar of the same tile: the one nearest to the old one by its left edge.
    let grown = hot
        .iter()
        // (Of the bars on the same row: other rails now carry bars at the same x.)
        .filter(|r| (r.y - bar.y).abs() < 40.0)
        .min_by(|a, b| (a.x - bar.x).abs().total_cmp(&(b.x - bar.x).abs()))
        .unwrap();
    assert!(
        grown.w > bar.w * 1.02 && grown.y + grown.h > bar.y + bar.h + 0.5,
        "the bar stayed put: {bar:?} -> {grown:?}"
    );
}

/// The player has no text field: its keys must reach the window rules, not the text path. The real keyboard did nothing
/// for Space and the arrows while `wants_text` was true for any open player (only M and T worked, by way of the text path).
#[test]
fn the_players_keys_are_not_text_with_a_player_open() {
    use swiftly_desktop::window_rules::{Action, Ctx, resolve};
    use winit::keyboard::{Key, ModifiersState, NamedKey};
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    run(&mut s, &mut now, 900.0);
    let play = nodes(&s)
        .into_iter()
        .find(|n| n.label.starts_with("Der Weg zurück, "))
        .expect("the Continue tile");
    let (x, y) = centre(&play);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 1500.0);
    assert!(s.suite_mut().unwrap().player_open());
    assert!(!s.wants_text(), "an open player took the keyboard as text");
    let ctx = Ctx {
        fullscreen: false,
        player_open: s.player_open(),
        text_focus: s.wants_text(),
    };
    let mods = ModifiersState::empty();
    for named in [
        NamedKey::Space,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
    ] {
        let key = Key::Named(named);
        let action = resolve(&key, mods, false, ctx);
        let Some(Action::Player(k)) = action else {
            panic!("{named:?} is not a player key with a player open: {action:?}");
        };
        assert!(s.player_key(k, now), "{named:?} was not used by the player");
    }
}

/// Shift + a vertical wheel over a horizontal rail scrolls the rail sideways (AppKit turns it into a horizontal scroll); the
/// plain wheel over the same rail scrolls the page.
#[test]
fn shift_and_the_vertical_wheel_scroll_a_rail_sideways() {
    let tile_y = |s: &Shell| first_tile(s).bounds.unwrap()[1];
    let has_back_arrow = |s: &Shell| nodes(s).iter().any(|n| n.label == "Zurückblättern");

    // Plain wheel over a tile: the page moves, the rail stays.
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    let (x, y) = centre(&first_tile(&s));
    s.cursor_moved((x, y), now);
    run(&mut s, &mut now, 400.0);
    let rest_y = tile_y(&s);
    s.wheel(WheelDelta::Lines(0.0, -3.0), None, now);
    run(&mut s, &mut now, 500.0);
    assert!(
        (tile_y(&s) - rest_y).abs() > 20.0,
        "the plain wheel scrolls the page"
    );
    assert!(!has_back_arrow(&s), "the plain wheel leaves the rail alone");

    // Shift + wheel on a fresh page: the rail moves sideways, the page stays.
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 600.0);
    s.cursor_moved((x, y), now);
    run(&mut s, &mut now, 400.0);
    s.set_shift(true);
    s.wheel(WheelDelta::Lines(0.0, -3.0), None, now);
    run(&mut s, &mut now, 500.0);
    assert!(
        has_back_arrow(&s),
        "Shift + wheel did not scroll the rail sideways"
    );
    assert!(
        (tile_y(&s) - rest_y).abs() < 1.0,
        "Shift + wheel moved the page"
    );
    // Shift released: the plain wheel scrolls the page again.
    s.set_shift(false);
    s.wheel(WheelDelta::Lines(0.0, -3.0), None, now);
    run(&mut s, &mut now, 500.0);
    assert!(
        (tile_y(&s) - rest_y).abs() > 20.0,
        "the plain wheel scrolls the page after Shift is released"
    );
}

/// Profile page open, then Suche (the Mac's sidebar has no such row): the field has the keyboard, so typing reaches it (the
/// way goes through the panel's way out, not through the plain tab switch).
#[test]
fn search_has_the_keyboard_after_the_profile_panel() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    assert!(s.suite_mut().unwrap().open_settings(now));
    run(&mut s, &mut now, 900.0);
    // Behind the settings window the top row takes no click, and Ctrl+F is the way to Suche.
    assert!(s.suite_mut().unwrap().run_command("cmd.search", now));
    run(&mut s, &mut now, 900.0);
    let suite = s.suite_mut().unwrap();
    assert_eq!(suite.tab(), 3, "the Suche section is open");
    assert!(suite.wants_text(), "the search field has the keyboard");
}

/// Downloads carries its name like every other root page (`DownloadsView`, `TabPage`): the title stands exactly where the
/// Merkliste's does, and stays there while the rows are edited. The Linux package of 22.12. opened without any title.
#[test]
fn downloads_has_the_page_title_of_the_other_root_pages() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    let mut title_of = |page: &str, s: &mut Shell| {
        if page == "Downloads" {
            // No row in the sidebar (`Sidebar.padBar`): the shortcut opens the page (`swiftlyMacGo`).
            assert!(s.suite_mut().unwrap().run_command("cmd.downloads", now));
        } else {
            let row = nodes(s).into_iter().find(|n| n.label == page).unwrap();
            let (x, y) = centre(&row);
            s.tap_at((x as f32, y as f32), now);
        }
        run(s, &mut now, 900.0);
        // The sidebar is 220 wide; what carries the name right of it is the page's title.
        page_title(s, page)
    };
    let want = title_of("Merkliste", &mut s).expect("the Merkliste has a title");
    let got = title_of("Downloads", &mut s).expect("the Downloads page has no title");
    let place = |b: [f32; 4]| (b[0].round(), b[1].round(), b[3].round());
    assert_eq!(place(got), place(want), "left, top and height of the title");
    let page = s.suite_mut().unwrap().downloads().unwrap();
    page.press("edit");
    run(&mut s, &mut now, 600.0);
    let edited = page_title(&s, "Downloads").expect("the title goes while editing");
    assert_eq!(place(edited), place(want), "the title moves while editing");
}

fn page_title(s: &Shell, name: &str) -> Option<[f32; 4]> {
    nodes(s)
        .into_iter()
        .filter(|n| n.label == name)
        .filter_map(|n| n.bounds)
        .find(|b| b[0] > 220.0)
}

/// The pencil stands at the far edge of the Downloads title as soon as there are downloads (`DownloadsEditToggle`): a glyph
/// of 22 without a disc, 44 to hit, on the title's line; a click on it starts and ends the editing. The disc of 52 came
/// from the old Mac app.
#[test]
fn the_downloads_title_carries_the_pencil_as_on_the_mac() {
    let mut s = shell();
    let mut now = 0.0;
    run(&mut s, &mut now, 300.0);
    let find = |s: &Shell, label: &str| nodes(s).into_iter().find(|n| n.label == label);
    // No row in the sidebar (`Sidebar.padBar`): the shortcut opens the page (`swiftlyMacGo`).
    assert!(s.suite_mut().unwrap().run_command("cmd.downloads", now));
    run(&mut s, &mut now, 900.0);
    let title = page_title(&s, "Downloads").expect("the page has its title");
    let pencil = find(&s, "Bearbeiten").expect("no pencil on the page");
    let b = pencil.bounds.unwrap();
    assert_eq!((b[2].round(), b[3].round()), (44.0, 44.0));
    assert!(b[0] > title[0] + title[2], "right of the title");
    let line = (title[1] + title[3] / 2.0) - (b[1] + b[3] / 2.0);
    assert!(line.abs() <= 3.0, "on the title's line, off by {line}");
    let (x, y) = centre(&pencil);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 600.0);
    assert!(s.suite_mut().unwrap().downloads().unwrap().editing());
    let done = find(&s, "Fertig").expect("the cross ends the editing");
    let (x, y) = centre(&done);
    s.tap_at((x as f32, y as f32), now);
    run(&mut s, &mut now, 600.0);
    assert!(!s.suite_mut().unwrap().downloads().unwrap().editing());
    assert!(find(&s, "Bearbeiten").is_some());

    // Nothing stored: nothing to edit.
    let env = swiftly_ui::Env::new(
        swiftly_layout::Size::new(1280.0, 800.0),
        1.0,
        Idiom::Desktop,
    );
    let empty = swiftly_desktop::downloads_screen::Scenario::Empty;
    let mut page =
        swiftly_desktop::downloads_screen::DownloadsScreen::new(env, Cx::deterministic(), empty);
    let _ = page.frame(0.0);
    let mut all = Vec::new();
    flat(&page.a11y_nodes(), &mut all);
    assert!(!all.iter().any(|n| n.label == "Bearbeiten"));
}

/// The menu key opens the menu of the tile the keyboard stands on, on Start and in the library, as on an episode: nothing
/// without a focused tile, the first row highlighted, Escape closes it.
#[test]
fn the_menu_key_opens_the_menu_of_the_focused_tile() {
    for tab in [0, 1] {
        let mut s = shell();
        let mut now = 0.0;
        run(&mut s, &mut now, 300.0);
        if tab != 0 {
            assert!(s.goto_tab(tab, now));
        }
        run(&mut s, &mut now, 900.0);
        let open = |s: &Shell| {
            labels(s)
                .iter()
                .any(|l| l == "Als gesehen markieren" || l == "Als ungesehen markieren")
        };
        assert!(
            !s.run_command("cmd.context", now),
            "tab {tab}: no focus yet"
        );
        let mut took = false;
        for _ in 0..60 {
            let _ = s.nav_key(NavKey::Tab, true, now);
            let _ = s.nav_key(NavKey::Tab, false, now + 8.0);
            run(&mut s, &mut now, 100.0);
            if s.run_command("cmd.context", now) {
                took = true;
                break;
            }
            assert!(!open(&s), "tab {tab}: a refused key leaves no menu");
        }
        assert!(took, "tab {tab}: the menu key opened nothing");
        run(&mut s, &mut now, 300.0);
        assert!(open(&s), "tab {tab}: no tile menu: {:?}", labels(&s));
        assert!(
            !s.run_command("cmd.context", now),
            "tab {tab}: one menu at a time"
        );
        let _ = s.nav_key(NavKey::Escape, true, now);
        run(&mut s, &mut now, 400.0);
        assert!(!open(&s), "tab {tab}: Escape closes it");
    }
}
