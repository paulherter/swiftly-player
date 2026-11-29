//! u7-5 prefill on the desktop: a tap on the "Neu anmelden nötig" row opens the sign-in of that kind with the address
//! the refused account was signed in at already in the address field.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_desktop::login_mac::Kind;
use swiftly_desktop::login_screen::{LoginScreen, Start, Step};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop)
}

#[test]
fn the_sign_in_of_a_refused_server_opens_with_its_address() {
    for (kind, step) in [
        (Kind::Emby, Step::EmbyAddress),
        (Kind::Jellyfin, Step::Address),
    ] {
        let mut l = LoginScreen::new(env(), Cx::deterministic(), Start::AddKind).into_add();
        l.start_kind_at(kind, Some("https://media.example:8920"));
        assert_eq!(l.step(), step);
        let (text, keyboard) = l.address_state();
        assert_eq!(text, "https://media.example:8920");
        assert!(keyboard, "the field still has the keyboard");
    }
}

#[test]
fn without_an_address_the_field_stays_empty() {
    let mut l = LoginScreen::new(env(), Cx::deterministic(), Start::AddKind).into_add();
    l.start_kind_at(Kind::Emby, None);
    assert_eq!(l.address_state().0, "");
}
