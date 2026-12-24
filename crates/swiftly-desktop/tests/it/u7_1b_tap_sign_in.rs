//! u7-1b: on the accounts page, tapping the greyed "Emby · Neu anmelden nötig" row asks the host for the sign-in of
//! that server (taken once), and that sign-in opens on the address step of that kind with the keyboard in the field.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_desktop::login_mac::Kind;
use swiftly_desktop::login_screen::{LoginScreen, SignInLine, Start, Step};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop)
}

#[test]
fn tapping_the_needs_sign_in_row_asks_for_that_servers_sign_in_once() {
    let mut page = LoginScreen::with_accounts(
        env(),
        Cx::deterministic(),
        vec![("anna".into(), "Jellyfin · http://127.0.0.1:1".into())],
        0,
    )
    .with_unreadable(
        vec![SignInLine {
            key: "emby".into(),
            name: "Emby".into(),
            under: "Neu anmelden nötig".into(),
        }],
        Some("Dein Konto bei Emby konnte nicht gelesen werden.".into()),
    );
    assert_eq!(
        page.take_sign_in_again(),
        None,
        "nothing asked before a tap"
    );
    page.press("needs:emby");
    assert_eq!(page.take_sign_in_again(), Some(Kind::Emby));
    assert_eq!(page.take_sign_in_again(), None, "taken once");
    // The row is tappable although it is drawn dimmed: it has a frame the pointer can hit.
    let mut now = 0.0;
    for _ in 0..10 {
        now += 16.0;
        let _ = page.frame(now);
    }
    assert!(page.frame_of("needs:emby").is_some());
}

#[test]
fn the_sign_in_again_flow_opens_on_the_address_of_that_kind() {
    let mut l = LoginScreen::new(env(), Cx::deterministic(), Start::AddKind).into_add();
    l.start_kind(Kind::Emby);
    assert_eq!(l.step(), Step::EmbyAddress);
    assert!(l.wants_text(), "the address field has the keyboard");
    let mut j = LoginScreen::new(env(), Cx::deterministic(), Start::AddKind).into_add();
    j.start_kind(Kind::Jellyfin);
    assert_eq!(j.step(), Step::Address);
}
