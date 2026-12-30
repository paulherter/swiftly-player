//! Text fields answer the mouse as in every PC app, with real presses through the window's shell: a click puts the caret
//! there, a double click takes the word (beside the text the nearest one), a triple click everything, a drag and Shift mark,
//! a click beside the field ends the typing. A field never shrinks, and the one with the keyboard wears the accent line.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::shell::Shell;
use swiftly_desktop::suite::Suite;
use swiftly_render::RgbaImage;
use swiftly_text::{EditKey, Mods, TextInputEvent as E};
use swiftly_ui::{Cx, Idiom};

struct Window {
    shell: Shell,
    now: f64,
}

type Spot = (f32, f32);

impl Window {
    fn new() -> Window {
        Window::of(800)
    }

    fn of(height: u32) -> Window {
        let shell = Shell::new_suite((1280, height), 1.0, Cx::deterministic(), Idiom::Desktop);
        let mut w = Window { shell, now: 0.0 };
        w.wait(900.0);
        w
    }

    fn suite(&mut self) -> &mut Suite {
        self.shell.suite_mut().unwrap()
    }

    fn wait(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += 1000.0 / 60.0;
            let _ = self.shell.frame(self.now);
        }
    }

    fn picture(&mut self) -> RgbaImage {
        self.now += 1000.0 / 60.0;
        let (list, _) = self.shell.frame(self.now);
        self.shell.render_software(&list)
    }

    fn to(&mut self, (x, y): Spot) {
        self.shell
            .cursor_moved((f64::from(x), f64::from(y)), self.now);
    }

    fn down(&mut self, at: Spot) {
        self.to(at);
        self.shell.primary_button(true, self.now);
    }

    fn up(&mut self) {
        self.shell.primary_button(false, self.now);
    }

    /// So many clicks in a row, with a hand that is never quite still, then a pause long enough to start anew.
    fn clicks(&mut self, at: Spot, count: usize) {
        for _ in 0..count {
            self.down(at);
            self.wait(40.0);
            self.to((at.0 + 1.0, at.1));
            self.up();
            self.wait(90.0);
        }
        self.wait(600.0);
    }

    fn write(&mut self, s: &str) {
        for c in s.chars() {
            assert!(self.shell.text_key(&c.to_string()), "nothing takes {c:?}");
            self.wait(20.0);
        }
        self.wait(700.0);
    }

    /// The text of the field with the keyboard and where its letter at `at` begins.
    fn field(&mut self, at: usize) -> (String, Spot) {
        let (text, [x, y]) = self.suite().front_field_text(at).expect("a field");
        (text, (x, y))
    }

    fn text(&mut self) -> String {
        self.field(0).0
    }

    fn box_of(&mut self, key: &str) -> [f32; 4] {
        self.suite()
            .top_frame_of(key)
            .unwrap_or_else(|| panic!("no control {key}"))
    }

    fn tap(&mut self, key: &str) {
        let at = middle(self.box_of(key));
        self.clicks(at, 1);
        self.wait(300.0);
    }

    /// Writes three words into the field with the keyboard and tries every click on them. `area` is the field on screen.
    fn every_click(&mut self, [x, y, w, h]: [f32; 4]) {
        let mid = y + h / 2.0;
        let words = |w: &mut Window| {
            let _ = w.shell.text_event(&E::SelectAll);
            w.write("nord big licht");
            assert_eq!(w.text(), "nord big licht");
        };
        // One click: the caret stands there, nothing is marked.
        words(self);
        let (_, big) = self.field(5);
        self.clicks(big, 1);
        self.write("X");
        assert_eq!(self.text(), "nord Xbig licht", "one click");
        // A double click on a word, and beside the text: the free room, the symbol, the very edge.
        for (what, at, left) in [
            ("on the word", None, "nord X licht"),
            ("right of the text", Some((x + w * 0.8, mid)), "nord big X"),
            ("on the symbol", Some((x + 24.0, mid)), "X big licht"),
            (
                "at the lower edge",
                Some((x + w * 0.8, y + h - 3.0)),
                "nord big X",
            ),
        ] {
            words(self);
            let at = at.unwrap_or_else(|| self.field(6).1);
            self.clicks(at, 2);
            self.write("X");
            assert_eq!(self.text(), left, "a double click {what}");
        }
        // Three clicks take everything, wherever.
        for at in [None, Some((x + w * 0.8, mid)), Some((x + 24.0, mid))] {
            words(self);
            let at = at.unwrap_or_else(|| self.field(6).1);
            self.clicks(at, 3);
            self.write("X");
            assert_eq!(self.text(), "X", "a triple click");
        }
        // A drag marks from letter to letter.
        words(self);
        let (from, to) = (self.field(5).1, self.field(9).1);
        self.down(from);
        self.wait(40.0);
        self.to((from.0 + 9.0, from.1));
        self.wait(40.0);
        self.to(to);
        self.wait(40.0);
        self.up();
        self.write("X");
        assert_eq!(self.text(), "nord Xlicht", "a drag");
        // Shift and a click mark up to there.
        words(self);
        let (from, to) = (self.field(5).1, self.field(9).1);
        self.clicks(from, 1);
        self.shell.set_shift(true);
        self.clicks(to, 1);
        self.shell.set_shift(false);
        self.write("X");
        assert_eq!(self.text(), "nord Xlicht", "Shift and a click");
        // Ctrl+Left goes a word back, Ctrl+A marks everything.
        words(self);
        let _ = self.shell.text_event(&E::Key(EditKey::Left, Mods::WORD));
        self.write("X");
        assert_eq!(self.text(), "nord big Xlicht", "Ctrl+Left");
        let _ = self.shell.text_event(&E::SelectAll);
        self.write("X");
        assert_eq!(self.text(), "X", "Ctrl+A");
    }

    /// Presses the resting field `area`: its symbol stands still while the button is down, and the accent line comes.
    fn stands_still(&mut self, area: [f32; 4]) {
        let [x, y, w, h] = area;
        let symbol = |p: &RgbaImage| {
            // As wide as the symbol: the text and its caret begin right behind it.
            let (left, top) = ((x + h * 0.32) as usize, (y + h * 0.25) as usize);
            let (wide, high) = ((h * 0.45) as usize, (h * 0.5) as usize);
            let px = |i: usize| p.pixel(left + i % wide, top + i / wide);
            (0..wide * high).map(px).collect::<Vec<_>>()
        };
        let edge = |p: &RgbaImage| p.pixel((x + w * 0.7) as usize, y as usize + 1);
        self.to((x + w * 0.7, y + h / 2.0));
        self.wait(700.0);
        let before = self.picture();
        self.down((x + w * 0.7, y + h / 2.0));
        self.wait(180.0);
        let held = self.picture();
        assert!(
            symbol(&before) == symbol(&held),
            "the field shrinks {area:?}"
        );
        self.up();
        self.wait(600.0);
        let active = self.picture();
        assert!(
            symbol(&before) == symbol(&active),
            "the active field stands"
        );
        let want = swiftly_ui::components::color(swiftly_desktop::look_glow::accent()).to_array();
        let near = |p: [u8; 4]| (0..3).all(|i| (f32::from(p[i]) / 255.0 - want[i]).abs() < 0.04);
        assert!(!near(edge(&before)), "no line at rest");
        assert!(near(edge(&active)), "{:?} for {want:?}", edge(&active));
    }
}

fn middle(f: [f32; 4]) -> Spot {
    (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0)
}

#[test]
fn the_search_field() {
    let mut w = Window::new();
    let area = w.suite().top_row_rects().0;
    w.stands_still(area);
    assert!(w.shell.wants_text());
    w.write("n");
    assert_eq!(w.suite().tab(), 3);
    w.every_click(area);
    // The X clears and leaves the keyboard, also when it is clicked twice.
    w.write(" y");
    w.clicks((area[0] + area[2] - 26.0, area[1] + area[3] / 2.0), 2);
    assert_eq!(w.text(), "");
    w.write("ab");
    assert_eq!(w.text(), "ab");
    // A click beside it ends the typing, a click into it brings the keyboard back where the pointer is.
    w.clicks((area[0] + 300.0, 780.0), 1);
    assert!(!w.shell.wants_text(), "a click beside the field");
    w.stands_still(area);
    assert!(w.shell.wants_text());
    w.write("c");
    assert_eq!(w.text(), "abc");
}

#[test]
fn the_sign_in_and_the_fields_of_a_header() {
    let mut w = Window::new();
    let now = w.now;
    assert!(w.suite().open_settings(now));
    w.wait(1500.0);
    w.tap("go:server");
    w.tap("kind:0");
    let area = w.box_of("field:addr");
    w.every_click(area);
    // A field without the keyboard: its first double click takes the word at once.
    w.tap("adv:toggle");
    w.tap("adv:add");
    w.tap("field:hn0");
    w.write("nord big");
    let hidden = w.box_of("field:hv0");
    w.stands_still(hidden);
    assert_eq!(w.box_of("field:hv0"), hidden, "as wide as at rest");
    w.write("two words");
    let name = w.box_of("field:hn0");
    w.clicks((name[0] + name[2] - 30.0, name[1] + name[3] / 2.0), 2);
    w.write("X");
    assert_eq!(w.text(), "nord X", "the first double click");
    // A masked field tells nothing about its words. A click still puts the caret between two letters.
    let bullets = |n: usize| "\u{2022}".repeat(n);
    w.clicks(
        (hidden[0] + hidden[2] - 60.0, hidden[1] + hidden[3] / 2.0),
        2,
    );
    w.write("X");
    assert_eq!(w.text(), bullets(1), "a double click takes all of it");
    w.write("abc");
    let (_, start) = w.field(0);
    w.clicks((start.0 - 8.0, start.1), 1);
    let _ = w.shell.text_event(&E::Key(EditKey::End, Mods::SHIFT));
    w.write("Y");
    assert_eq!(w.text(), bullets(1), "the caret stood in front");
}

#[test]
fn the_fields_of_the_settings() {
    let mut w = Window::of(1200);
    let now = w.now;
    assert!(w.suite().open_settings(now));
    w.wait(1500.0);
    w.tap("trow:serverUndAbgleich");
    w.tap("trow:seerr");
    let area = w.box_of("seerr.f0");
    w.stands_still(area);
    w.every_click(area);
    w.write("nord");
    w.clicks((area[0] + 40.0, area[1] - 40.0), 1);
    assert!(!w.shell.wants_text(), "a click beside the field");
    w.clicks((area[0] + area[2] - 40.0, area[1] + area[3] / 2.0), 2);
    w.write("y");
    assert_eq!(w.text(), "y", "the first double click");
}

/// The search keeps its words under the settings window, but not the accent line: only one field has the keyboard.
#[test]
fn a_field_under_the_settings_rests() {
    let mut w = Window::new();
    let area = w.suite().top_row_rects().0;
    // The colour of its top edge, which lies above the settings window.
    let line = |w: &mut Window| {
        let p = w.picture();
        let (y, x) = (area[1] as usize, (area[0] + area[2] / 2.0) as usize);
        (y..y + 3)
            .map(|y| {
                let [r, g, b, _] = p.pixel(x, y).map(i32::from);
                g.min(b) - r
            })
            .max()
            .unwrap()
    };
    w.stands_still(area);
    w.write("nord");
    let typing = line(&mut w);
    assert!(typing > 60, "the accent line while typing: {typing}");
    let now = w.now;
    assert!(w.suite().open_settings(now));
    w.wait(1500.0);
    let below = line(&mut w);
    assert!(below < 15, "no line under the settings: {below}");
    assert!(!w.shell.wants_text());
}
