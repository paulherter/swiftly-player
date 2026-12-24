//! The toast at the top of the content (`SwiftlyDesign` `Parts/Toast.swift`): a refused plan says itself there, its time
//! (three seconds for a short text) withdraws it and a click goes through it. No window, software renderer, fixed clock.

use crate::common;
use swiftly_desktop::desk::BASE_FACTOR;
use swiftly_desktop::suite::{Suite, plan_refused_text};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn suite() -> Suite {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    for i in 1..=20 {
        let _ = s.frame(f64::from(i) * 16.0);
    }
    s
}

/// The refusal's sentence in the language of this thread: whole, with the server's name in it and no place left open.
fn check_refusal(language: &str) {
    let sentence = swiftly_l10n::t(
        "Die Wiedergabe hat nicht geklappt. Von %@ kamen keine Daten zum Abspielen.",
    );
    assert!(sentence.contains("%@"), "{language}: {sentence}");
    for (server, name) in [
        (Some("jf.example:8096"), "jf.example:8096"),
        (None, swiftly_l10n::tr("dem Server")),
    ] {
        let text = plan_refused_text(server);
        assert_eq!(text, sentence.replace("%@", name), "{language}");
        assert!(
            text.contains(name) && !text.contains('%'),
            "{language}: {text}"
        );
    }
}

#[test]
fn the_refusal_names_the_server_like_the_mac() {
    // In the language the run has, and in each of ours: a sentence that stays German is a fault too.
    check_refusal("the language of the run");
    let mut seen = std::collections::HashSet::new();
    for language in ["de", "en", "ru"] {
        let _language = common::ThreadLanguage::set(language);
        check_refusal(language);
        assert!(
            seen.insert(plan_refused_text(Some("jf.example:8096"))),
            "{language}: the sentence of another language"
        );
        if language == "de" {
            assert_eq!(
                plan_refused_text(Some("jf.example:8096")),
                "Die Wiedergabe hat nicht geklappt. Von jf.example:8096 kamen keine Daten zum Abspielen."
            );
            assert_eq!(
                plan_refused_text(None),
                "Die Wiedergabe hat nicht geklappt. Von dem Server kamen keine Daten zum Abspielen."
            );
        }
    }
}

#[test]
fn the_toast_shows_in_the_main_view_and_goes_after_three_seconds() {
    let mut s = suite();
    let plain = s.frame(400.0).0;
    s.show_hint("Die Wiedergabe hat nicht geklappt.", 500.0);
    assert!(s.hint_text().is_some());
    assert!(!s.player_open(), "no player opens for a refused plan");
    let shown = s.frame(900.0).0;
    assert!(
        shown.quads().len() > plain.quads().len(),
        "the toast is drawn over the page"
    );
    // 34 letters: `SwiftlyToastRules.seconds` is at least three seconds.
    let _ = s.frame(3400.0);
    assert!(s.hint_text().is_some(), "still there before three seconds");
    let _ = s.frame(3600.0);
    assert!(s.hint_text().is_none(), "withdrawn after three seconds");
}

/// A toast without a button takes no touches (`Parts/Toast.swift:117`): the click reaches what stands under it, and only its
/// time takes the message away. On a root page that is the search field of the header row, which is as high as the toast and
/// runs across the page.
#[test]
fn a_click_on_the_toast_reaches_what_lies_under_it() {
    let mut s = suite();
    assert!(s.goto_tab(1, 400.0));
    let _ = s.frame(1100.0);
    s.show_hint("Die Wiedergabe hat nicht geklappt.", 1100.0);
    let _ = s.frame(1500.0);
    let ([x, y, w, h], _) = s.top_row_rects();
    let at = (750.0, 54.0);
    assert!(
        (x..x + w).contains(&at.0) && (y..y + h).contains(&at.1),
        "the field is not under the toast"
    );
    assert!(!s.wants_text(), "the field has the keyboard already");
    s.touch_down(at.0, at.1, 1500.0);
    s.touch_up(at.0, at.1, 1540.0);
    let _ = s.frame(1700.0);
    assert!(s.wants_text(), "the click did not reach the field");
    assert!(s.hint_text().is_some(), "the click took the message away");
}

#[test]
fn the_discord_card_comes_after_the_delay_and_its_way_out_closes_it() {
    // `DiscordHint.swift` in the Mac's menu box (`MenuAtPointer` before the pointer was ever over the window): 320 wide, in the
    // middle of the window, "Abbrechen" 52 high over the 6 of air at its end, all in points outside `MacScale` (0.88).
    for language in ["de", "en", "ru"] {
        let _language = common::ThreadLanguage::set(language);
        for beside in [false, true] {
            let mut s = suite();
            s.queue_nudge(swiftly_vm::Nudge::Discord, 1000.0);
            let _ = s.frame(2000.0);
            assert!(!s.discord_card_open(), "{language}: not before 1.5 s");
            let _ = s.frame(2600.0);
            assert!(s.discord_card_open(), "{language}");
            let _ = s.frame(2900.0);
            let [x, y, w, h] = s.discord_card_frame("load-card").expect("the card");
            assert!((w - 320.0 / BASE_FACTOR).abs() < 0.1, "{language}: {w}");
            assert!((x - (1280.0 - w) / 2.0).abs() < 1.0, "{language}: at {x}");
            let [bx, by, bw, bh] = s.discord_card_frame("discord-x").expect("the way out");
            assert!((bx - x).abs() < 0.1 && (bw - w).abs() < 0.1, "{language}");
            assert!((bh - 52.0 / BASE_FACTOR).abs() < 0.1, "{language}: {bh}");
            assert!(
                (y + h - (by + bh) - 6.0 / BASE_FACTOR).abs() < 1.0,
                "{language}"
            );
            let (px, py) = if beside {
                (x - 20.0, y + 20.0)
            } else {
                (bx + bw / 2.0, by + bh / 2.0)
            };
            s.touch_down(px, py, 3000.0);
            s.touch_up(px, py, 3040.0);
            assert!(!s.discord_card_open(), "{language}: closed");
        }
    }
}

/// `MenuAtPointer.place`: 18 under the spot the pointer was last at, also when it has left the window since; Escape closes it.
#[test]
fn the_discord_card_hangs_under_the_pointer() {
    let mut s = suite();
    s.pointer_move(700.0, 200.0, 900.0);
    s.pointer_leave(950.0);
    s.queue_nudge(swiftly_vm::Nudge::Discord, 1000.0);
    let _ = s.frame(2600.0);
    let _ = s.frame(2900.0);
    let [x, y, w, _] = s.discord_card_frame("load-card").expect("the card");
    assert!((x - 700.0).abs() < 0.1, "at {x}");
    assert!((y - 200.0 - 18.0 / BASE_FACTOR).abs() < 0.1, "at {y}");
    assert!((w - 320.0 / BASE_FACTOR).abs() < 0.1, "{w} wide");
    assert!(s.back(3000.0));
    assert!(!s.discord_card_open());
}

#[test]
fn the_group_error_stands_with_the_tile_message_and_each_goes_on_its_own() {
    let mut s = suite();
    s.show_hint("Die Wiedergabe hat nicht geklappt.", 500.0);
    s.show_shared_error("Die Gruppe ist nicht mehr erreichbar.", 600.0);
    let one = {
        let mut t = suite();
        t.show_hint("Die Wiedergabe hat nicht geklappt.", 500.0);
        t.frame(900.0).0.quads().len()
    };
    let both = s.frame(900.0).0.quads().len();
    assert!(both > one, "two capsules are drawn: {one} < {both}");
    assert!(s.hint_text().is_some() && s.shared_error_text().is_some());
    // Each has its own three seconds: the group error came 100 ms later.
    let _ = s.frame(3550.0);
    assert!(s.hint_text().is_none(), "the tile message goes first");
    assert!(s.shared_error_text().is_some());
    let _ = s.frame(3700.0);
    assert!(s.shared_error_text().is_none());
}

/// A page that cannot start a play (a placeholder title) posts the words; the suite shows them in the toast at the top
/// of the content on its next frame, and the page itself draws nothing for it.
#[test]
fn a_hint_posted_by_a_page_shows_in_the_strip() {
    let mut s = suite();
    assert!(s.hint_text().is_none());
    swiftly_desktop::desk::post_hint(plan_refused_text(None));
    let (_, more) = s.frame(500.0);
    assert!(more, "the suite asks for another frame to draw it");
    assert_eq!(s.hint_text(), Some(plan_refused_text(None).as_str()));
}
