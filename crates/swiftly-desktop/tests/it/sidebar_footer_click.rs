//! The account footer of the sidebar is one button: a click anywhere on the row (avatar, name, server line, the empty
//! middle, the gear) opens the profile, and the row's accessibility bounds are the click area.
#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use swiftly_desktop::shell::Shell;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Idiom};

const STEP: f64 = 1000.0 / 60.0;

fn shell() -> Shell {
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

fn footer(s: &Shell) -> [f32; 4] {
    let mut v = Vec::new();
    flat(&s.a11y_nodes().1, &mut v);
    v.into_iter()
        .find(|n| n.label == "Konto")
        .and_then(|n| n.bounds)
        .expect("the account footer is announced")
}

#[test]
fn a_click_anywhere_on_the_account_footer_opens_the_profile() {
    // Fractions of the row's width: avatar, name, the empty middle, right before the gear, the gear.
    for (fx, long) in [0.12_f32, 0.30, 0.55, 0.80, 0.95]
        .into_iter()
        .flat_map(|f| [(f, false), (f, true)])
    {
        // The real app shows the signed-in account (a long name and a long server address), the demo its sample.
        swiftly_desktop::desk::set_card(if long {
            swiftly_desktop::desk::Card::account(
                "A very long display name for the footer",
                "https://media.example-server-with-a-long-name.org:32400/",
            )
        } else {
            swiftly_desktop::desk::Card::Demo
        });
        let mut s = shell();
        let mut now = 0.0;
        run(&mut s, &mut now, 600.0);
        let b = footer(&s);
        assert!(
            (b[2] - 200.0).abs() < 24.0,
            "the footer is the sidebar wide: {b:?}"
        );
        let p = (b[0] + b[2] * fx, b[1] + b[3] / 2.0);
        s.tap_at(p, now + 50.0);
        now += 200.0;
        run(&mut s, &mut now, 300.0);
        assert!(
            s.suite_mut().unwrap().form_open().is_some(),
            "a click at {fx} of the footer ({p:?}, row {b:?}) opens the profile"
        );
    }
}
