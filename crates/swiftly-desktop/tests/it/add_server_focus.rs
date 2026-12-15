//! Settings > "Server hinzufügen": the address field has the keyboard on arrival, through the real pointer and text
//! path of the suite (tap the row, tap the Jellyfin card, then type).

use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn settle(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += 16.0;
        let _ = s.frame(*now);
    }
}

fn tap(s: &mut Suite, now: &mut f64, key: &str) {
    let f = s
        .top_frame_of(key)
        .unwrap_or_else(|| panic!("no control {key}"));
    let (x, y) = (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5);
    s.pointer_move(x, y, *now);
    s.touch_down(x, y, *now);
    *now += 60.0;
    s.touch_up(x, y, *now);
    settle(s, now, 700.0);
}

#[test]
fn add_server_address_field_has_the_keyboard_on_arrival() {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    settle(&mut s, &mut now, 200.0);
    assert!(s.open_settings(now));
    settle(&mut s, &mut now, 1500.0);
    tap(&mut s, &mut now, "go:server");
    assert_eq!(s.form_open(), Some("login"), "the add flow opened");
    assert!(!s.wants_text(), "the kind picker has no text field");
    tap(&mut s, &mut now, "kind:0");
    assert!(s.wants_text(), "the address step takes text");
    assert!(
        s.ime_state().allowed,
        "the input method opens over the address field"
    );
    assert_eq!(
        s.login_address().map(|a| a.1),
        Some(true),
        "focused before any typing"
    );
    s.type_text("jelly.example.org");
    settle(&mut s, &mut now, 100.0);
    let (text, focused) = s.login_address().expect("sign-in page");
    assert_eq!(
        text, "jelly.example.org",
        "typed text lands in the address field"
    );
    assert!(focused, "the address field shows the keyboard");
}

/// Issue 95: under "Erweitert" the header value field must take a real pointer tap, like the name field.
#[test]
fn header_value_field_takes_a_pointer_tap_and_text() {
    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    settle(&mut s, &mut now, 200.0);
    assert!(s.open_settings(now));
    settle(&mut s, &mut now, 1500.0);
    tap(&mut s, &mut now, "go:server");
    tap(&mut s, &mut now, "kind:0");
    tap(&mut s, &mut now, "adv:toggle");
    tap(&mut s, &mut now, "adv:add");
    let name = s.top_frame_of("field:hn0").expect("name field");
    let value = s.top_frame_of("field:hv0").expect("value field");
    eprintln!("name {name:?} value {value:?}");
    assert!(
        value[2] > 40.0 && value[3] > 20.0,
        "the value field has a size: {value:?}"
    );
    assert!(
        value[0] >= name[0] + name[2] - 1.0,
        "the value field sits right of the name field: {name:?} {value:?}"
    );
    tap(&mut s, &mut now, "field:hn0");
    s.type_text("CF-Access");
    tap(&mut s, &mut now, "field:hv0");
    s.type_text("secret");
    settle(&mut s, &mut now, 100.0);
    let shown = s
        .login_shown_text()
        .expect("the value field has the keyboard");
    assert_eq!(
        shown.chars().count(),
        "secret".len(),
        "the value field has the typed text: {shown:?}"
    );
}
