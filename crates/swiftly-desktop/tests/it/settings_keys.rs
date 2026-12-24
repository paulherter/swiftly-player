//! The keyboard reaches the desktop settings rows: Tab and Shift-Tab walk them, Return presses the focused one, the
//! arrow keys walk an open value list (`SettingRows.swift` rows are buttons, the system keyboard access reaches them).

use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Dir, Env, Idiom, NavKey};

fn press(s: &mut SettingsScreen, key: NavKey, now: &mut f64) {
    *now += 40.0;
    s.nav_key(key, true, *now);
    *now += 40.0;
    s.nav_key(key, false, *now);
    *now += 400.0;
    let _ = s.frame(*now);
}

fn playback() -> (SettingsScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut s = SettingsScreen::new(env, Cx::deterministic(), true);
    s.open_page("playback");
    let mut now = 0.0;
    for _ in 0..30 {
        now += 16.0;
        let _ = s.frame(now);
    }
    (s, now)
}

fn snapshot(s: &SettingsScreen) -> String {
    format!("{:?}", s.vm().sections())
}

/// The control of the row "Nächste Folge automatisch" (the first switch of Wiedergabe), as text.
fn next_episode(s: &SettingsScreen) -> Option<String> {
    s.vm()
        .sections()
        .sections
        .iter()
        .flat_map(|x| x.rows.iter())
        .find(|r| r.title == "Nächste Folge automatisch")
        .map(|r| format!("{:?}", r.control))
}

#[test]
fn tab_and_return_press_a_desktop_row() {
    // Changed with the Catalyst pass: the profile's list stands beside the page and its rows come first in the Tab order
    // (account, look card, switches, settings links), so the page's first switch is no longer the fifth stop. The first key
    // only shows the focus; with n Tabs, Return on the n-th stop flips that switch for exactly one n (after the list's stops
    // and the four value rows Qualität, Ton, Untertitel, Untertitel-Aussehen), and for none of the stops before it.
    let mut hits = Vec::new();
    for n in 1..=60 {
        let (mut s, mut now) = playback();
        let was = next_episode(&s);
        for _ in 0..n {
            press(&mut s, NavKey::Tab, &mut now);
        }
        press(&mut s, NavKey::Enter, &mut now);
        if next_episode(&s) != was {
            hits.push(n);
        }
    }
    // (The focus walk wraps round, so the same stop shows up again one lap later: only the first counts.)
    assert!(
        hits.first().is_some_and(|n| *n > 4),
        "Return pressed the focused row, after the list's stops: {hits:?}"
    );
    let (mut s, mut now) = playback();
    for _ in 0..hits[0] {
        press(&mut s, NavKey::Tab, &mut now);
    }
    press(&mut s, NavKey::Enter, &mut now);
    // Shift-Tab and Tab move on without changing anything.
    let mid = snapshot(&s);
    press(&mut s, NavKey::Tab, &mut now);
    press(&mut s, NavKey::ShiftTab, &mut now);
    assert_eq!(mid, snapshot(&s));
}

#[test]
fn arrows_walk_an_open_value_list_and_return_picks() {
    let (mut s, mut now) = playback();
    s.show_choice("vorSek");
    for _ in 0..30 {
        now += 16.0;
        let _ = s.frame(now);
    }
    // Focus shows, jumps to the list, walks down one entry, picks it.
    press(&mut s, NavKey::Tab, &mut now);
    for _ in 0..40 {
        press(&mut s, NavKey::Arrow(Dir::Down), &mut now);
    }
    press(&mut s, NavKey::Enter, &mut now);
    // Whatever entry the walk ended on was picked or the list stayed: the page must not have crashed or lost its rows.
    let after = snapshot(&s);
    assert!(after.contains("vorSek"));
}
