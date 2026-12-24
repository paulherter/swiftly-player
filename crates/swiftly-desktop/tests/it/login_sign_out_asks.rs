//! F-338: "… abmelden" on the accounts page asks first, as the profile does; only the answer in the box signs out.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::login_screen::LoginScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom, NavKey};

fn settle(s: &mut LoginScreen, now: &mut f64) {
    for _ in 0..40 {
        *now += 1000.0 / 60.0;
        let _ = s.frame(*now);
    }
}

fn click(s: &mut LoginScreen, (x, y): (f32, f32), now: &mut f64) {
    s.pointer_press(x, y, false);
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 40.0;
    settle(s, now);
}

fn middle(s: &LoginScreen, key: &str) -> (f32, f32) {
    let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("no {key}"));
    (x + w / 2.0, y + h / 2.0)
}

#[test]
fn signing_out_on_the_accounts_page_asks_first() {
    let mut s = LoginScreen::with_accounts(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        vec![
            ("Anna".into(), "Jellyfin · zuhause".into()),
            ("Ben".into(), "Jellyfin · zuhause".into()),
        ],
        0,
    );
    let mut now = 0.0;
    settle(&mut s, &mut now);
    for no in ["Esc", "beside"] {
        let row = middle(&s, "out:1");
        click(&mut s, row, &mut now);
        assert_eq!(s.take_sign_out(), None, "{no}: it only asks");
        assert!(s.frame_of("pick.o.0").is_some(), "{no}: the box is drawn");
        if no == "Esc" {
            s.nav_key(NavKey::Escape, true, now);
            settle(&mut s, &mut now);
        } else {
            click(&mut s, (4.0, 4.0), &mut now);
        }
        assert!(s.frame_of("pick.o.0").is_none(), "{no}: the box is gone");
        assert!(s.is_open(), "{no}: the page stays");
        assert_eq!(s.take_sign_out(), None, "{no}: still signed in");
    }
    let row = middle(&s, "out:1");
    click(&mut s, row, &mut now);
    let yes = middle(&s, "pick.o.0");
    click(&mut s, yes, &mut now);
    assert_eq!(
        s.take_sign_out(),
        Some(1),
        "the account that was asked about"
    );
    assert!(s.frame_of("pick.o.0").is_none());
}
