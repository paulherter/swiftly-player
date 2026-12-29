//! A page opened while the profile lies over the window is as wide as the same page opened from Start.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::suite::Suite;
use swiftly_desktop::{desk, sidebar_width};
use swiftly_layout::Size;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};

const WIDE: (f32, f32) = (1280.0, 800.0);
/// The smallest window (`window_rules::MIN_SIZE`).
const NARROW: (f32, f32) = (900.0, 560.0);
/// Ctrl+1 to Ctrl+5.
const SHORTCUTS: [&str; 5] = [
    "cmd.start",
    "cmd.movies",
    "cmd.series",
    "cmd.watchlist",
    "cmd.downloads",
];

struct App {
    s: Suite,
    now: f64,
    size: (f32, f32),
}

/// What lies over the window when the page is opened.
#[derive(Clone, Copy, Debug)]
enum From {
    Start,
    Profile,
    /// "Server hinzufügen" in the profile's right column.
    SignIn,
}

impl App {
    fn new(size: (f32, f32), folded: bool) -> App {
        sidebar_width::restore(folded);
        desk::set_mine(true, true);
        let mut app = App {
            s: Suite::new(env(size), Cx::deterministic()),
            now: 0.0,
            size,
        };
        app.run(600.0);
        app
    }

    fn over(size: (f32, f32), folded: bool, from: From) -> App {
        let mut app = App::new(size, folded);
        app.cover(from);
        app
    }

    fn cover(&mut self, from: From) {
        if matches!(from, From::Start) {
            return;
        }
        assert!(self.s.open_settings(self.now));
        self.run(1200.0);
        assert_eq!(self.s.form_open(), Some("settings"));
        if matches!(from, From::SignIn) {
            let row = self.s.top_frame_of("go:server").expect("the row");
            self.tap(row);
            assert_eq!(self.s.form_open(), Some("login"));
        }
    }

    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += 1000.0 / 60.0;
            let _ = self.s.frame(self.now);
        }
    }

    fn command(&mut self, cmd: &str) {
        let _ = self.s.run_command(cmd, self.now);
        self.run(1500.0);
    }

    fn tap(&mut self, [x, y, w, h]: [f32; 4]) {
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.s.touch_down(x, y, self.now);
        self.s.touch_up(x, y, self.now + 40.0);
        self.now += 60.0;
        self.run(1200.0);
    }

    /// Every element with its place in the window.
    fn layout(&self) -> Vec<(String, [i32; 4])> {
        fn walk(nodes: &[A11yNode], out: &mut Vec<(String, [i32; 4])>) {
            for n in nodes {
                if let Some(b) = n.bounds {
                    out.push((n.label.clone(), b.map(|v| v.round() as i32)));
                }
                walk(&n.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.s.a11y_nodes().1, &mut out);
        out
    }

    /// The button whose name is or ends with `name`: inside the window with its whole face.
    fn button(&self, name: &str) -> [f32; 4] {
        let all = self.layout();
        let [x, y, w, h] = all
            .iter()
            .find(|(l, _)| l == name || l.ends_with(name) || l.contains(&format!("{name} ")))
            .unwrap_or_else(|| panic!("no {name}: {all:?}"))
            .1;
        assert!(
            w > 0 && x >= 0 && (x + w) as f32 <= self.size.0 && (y + h) as f32 <= self.size.1,
            "{name} is not in the window: {:?}",
            [x, y, w, h]
        );
        [x, y, w, h].map(|v| v as f32)
    }

    /// The row "Downloads" of the settings' area of that name, switched on first.
    fn downloads_of_the_settings(&mut self) {
        for key in ["go:download-settings", "trow:downloadsAn"] {
            let at = self
                .s
                .top_frame_of(key)
                .unwrap_or_else(|| panic!("no {key}"));
            self.tap(at);
        }
        let page = swiftly_ui::window_rows::page_rect(Size::new(self.size.0, self.size.1));
        for _ in 0..12 {
            let row = self.s.top_frame_of("go:downloads").expect("the row");
            if row[1] + row[3] <= page.max_y() {
                break;
            }
            let _ = self
                .s
                .wheel_scroll(page.x + 40.0, page.y + page.h / 2.0, 0.0, 80.0, self.now);
            self.run(400.0);
        }
        let row = self.s.top_frame_of("go:downloads").expect("the row");
        self.tap(row);
    }

    /// The pencil, a row and "entfernen" of the Downloads list, each clicked where it is drawn.
    fn edit_and_remove(&mut self) {
        let pencil = self.button("Bearbeiten");
        self.tap(pencil);
        assert!(self.s.downloads().unwrap().editing(), "the pencil");
        let before = self.s.downloads().unwrap().selected().len();
        assert_eq!(before, 0);
        // The first row under the pencil: its value names the size, the profile's own rows stand left of it.
        let film = (self.s.a11y_nodes().1.iter())
            .filter(|n| n.value.as_ref().is_some_and(|v| v.contains("GB")))
            .filter_map(|n| n.bounds)
            .find(|b| b[0] > swiftly_desktop::sidebar_width::OPEN && b[1] > pencil[1])
            .expect("a row");
        self.tap(film);
        assert!(
            !self.s.downloads().unwrap().selected().is_empty(),
            "the row"
        );
        let remove = self.button("entfernen");
        self.tap(remove);
        assert!(self.s.form_sheet_open(), "the question of \"entfernen\"");
    }
}

fn env((w, h): (f32, f32)) -> Env {
    Env::new(Size::new(w, h), 1.0, Idiom::Desktop)
}

/// Every shortcut from `from` against the same one from Start.
fn same_as_from_start(size: (f32, f32), folded: bool, from: From) {
    let mut wrong = Vec::new();
    for cmd in SHORTCUTS {
        let mut want = App::new(size, folded);
        want.command(cmd);
        let mut got = App::over(size, folded, from);
        got.command(cmd);
        // Ctrl+1 on Start closes the profile; nothing covers the window any more.
        assert_ne!(got.s.form_open(), Some("settings"), "{cmd}");
        assert_eq!(got.s.sidebar_shown(), !folded, "{cmd}");
        if got.layout() != want.layout() {
            wrong.push(cmd);
        }
    }
    assert!(wrong.is_empty(), "{from:?} {size:?}: {wrong:?}");
}

#[test]
fn the_shortcuts_over_the_profile() {
    same_as_from_start(WIDE, false, From::Profile);
}

#[test]
fn the_shortcuts_over_the_profile_in_a_narrow_window() {
    same_as_from_start(NARROW, false, From::Profile);
}

#[test]
fn the_shortcuts_over_the_profile_with_the_sidebar_folded() {
    same_as_from_start(WIDE, true, From::Profile);
}

#[test]
fn the_shortcuts_over_a_sign_in_page() {
    same_as_from_start(WIDE, false, From::SignIn);
}

#[test]
fn downloads_from_start_can_be_edited() {
    for size in [WIDE, NARROW] {
        let mut app = App::new(size, false);
        app.command("cmd.downloads");
        app.edit_and_remove();
    }
}

#[test]
fn downloads_over_the_profile_can_be_edited() {
    for size in [WIDE, NARROW] {
        let mut app = App::over(size, false, From::Profile);
        app.command("cmd.downloads");
        app.edit_and_remove();
    }
}

/// The usual way: the row "Downloads" of the settings, the list stands in their window.
#[test]
fn downloads_in_the_profile_can_be_edited() {
    for size in [WIDE, NARROW] {
        let mut app = App::over(size, false, From::Profile);
        app.downloads_of_the_settings();
        assert_eq!(app.s.form_open(), Some("settings"), "the profile stays");
        app.edit_and_remove();
    }
}

/// A title opened from the list, in the profile's column as on the page: the title page is beside the sidebar either way.
#[test]
fn a_title_opened_from_the_downloads_in_the_profile() {
    let title = |from: From| {
        let mut app = App::over(WIDE, false, from);
        if matches!(from, From::Start) {
            app.command("cmd.downloads");
        } else {
            app.downloads_of_the_settings();
        }
        let list = app.button("Bearbeiten");
        let rows: Vec<_> = (app.s.a11y_nodes().1.iter())
            .filter(|n| n.value.as_ref().is_some_and(|v| v.contains("GB")))
            .filter_map(|n| n.bounds)
            .filter(|b| b[0] > swiftly_desktop::sidebar_width::OPEN && b[1] > list[1])
            .collect();
        for row in rows {
            app.tap(row);
            if app.s.top_kind().is_some() {
                break;
            }
        }
        assert!(app.s.top_kind().is_some(), "{from:?}: no title opened");
        assert!(app.s.sidebar_shown());
        app.layout()
    };
    assert_eq!(title(From::Profile), title(From::Start));
}

/// Back out of Downloads, and the profile once more: both as if Downloads had been opened from Start.
#[test]
fn back_and_into_the_profile_again() {
    let after = |from| {
        let mut app = App::over(WIDE, false, from);
        app.command("cmd.downloads");
        assert!(app.s.back(app.now));
        app.run(1500.0);
        let behind = (app.s.form_open(), app.layout());
        if app.s.form_open() != Some("settings") {
            app.cover(From::Profile);
        }
        (behind, app.layout())
    };
    let (want, got) = (after(From::Start), after(From::Profile));
    assert_eq!(got.0, want.0, "what Back leads to");
    assert_eq!(got.1, want.1, "the profile");
}

/// A title page waits under the profile while the window changes its size: it comes back in the new width.
#[test]
fn a_page_under_the_profile_follows_the_window() {
    let shown = |covered: bool| {
        let mut app = App::new(NARROW, false);
        app.s
            .open_page(swiftly_desktop::pages_screen::Kind::Collection, app.now);
        app.run(1200.0);
        if covered {
            app.cover(From::Profile);
        }
        app.s.set_env(env(WIDE));
        app.run(600.0);
        if covered {
            assert!(app.s.back(app.now));
            app.run(1500.0);
        }
        assert_eq!(app.s.top_kind(), Some("page"));
        app.layout()
    };
    assert_eq!(shown(true), shown(false));
}
