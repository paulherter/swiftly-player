//! The avatar at the right end of the top row leads to the settings again after any earlier click, through the menu under it: it
//! could be opened once, pressed somewhere else, and the avatar did nothing any more.
#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use swiftly_desktop::pages_screen::Kind;
use swiftly_desktop::shell::Shell;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Idiom};

const STEP: f64 = 1000.0 / 60.0;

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

fn avatar(s: &Shell) -> Option<[f32; 4]> {
    named(s, "Profil")
}

fn named(s: &Shell, label: &str) -> Option<[f32; 4]> {
    let mut v = Vec::new();
    flat(&s.a11y_nodes().1, &mut v);
    v.into_iter()
        .find(|n| n.label == label)
        .and_then(|n| n.bounds)
}

#[derive(Clone, Copy, Debug)]
enum Op {
    /// The avatar alone: its menu stands open.
    Menu,
    /// The avatar, then "Einstellungen" in its menu.
    Avatar,
    Back,
    Tab(usize),
    Page,
}

fn apply(s: &mut Shell, now: &mut f64, op: Op) {
    match op {
        Op::Menu | Op::Avatar => {
            if let Some(b) = avatar(s) {
                s.tap_at((b[0] + b[2] / 2.0, b[1] + b[3] / 2.0), *now + 50.0);
                *now += 200.0;
                run(s, now, 400.0);
                let row = named(s, "Einstellungen").expect("the menu under the avatar");
                if matches!(op, Op::Avatar) {
                    s.tap_at((row[0] + row[2] / 2.0, row[1] + row[3] / 2.0), *now);
                }
            }
        }
        Op::Back => {
            let t = *now;
            let _ = s.suite_mut().unwrap().back(t);
        }
        Op::Tab(i) => {
            let t = *now;
            let _ = s.suite_mut().unwrap().goto_tab(i, t);
        }
        Op::Page => {
            let t = *now;
            s.suite_mut().unwrap().open_page(Kind::Genre, t);
        }
    }
    *now += 200.0;
    run(s, now, 800.0);
}

#[test]
fn the_avatar_opens_the_profile_after_any_two_earlier_steps() {
    let ops = [
        Op::Menu,
        Op::Avatar,
        Op::Back,
        Op::Tab(0),
        Op::Tab(1),
        Op::Tab(2),
        Op::Tab(4),
        Op::Page,
    ];
    for a in ops {
        for b in ops {
            {
                let mut s = Shell::new_suite((1440, 900), 1.0, Cx::deterministic(), Idiom::Desktop);
                let mut now = 0.0;
                run(&mut s, &mut now, 600.0);
                for op in [a, b] {
                    apply(&mut s, &mut now, op);
                }
                // A page that is open covers the avatar by design: close down to a root page first.
                for _ in 0..4 {
                    if avatar(&s).is_none()
                        || s.suite_mut().unwrap().top_kind().is_some()
                        || s.suite_mut().unwrap().form_open().is_some()
                    {
                        let t = now;
                        let _ = s.suite_mut().unwrap().back(t);
                        now += 200.0;
                        run(&mut s, &mut now, 800.0);
                    }
                }
                if s.suite_mut().unwrap().form_open().is_some() || avatar(&s).is_none() {
                    continue;
                }
                apply(&mut s, &mut now, Op::Avatar);
                assert_eq!(
                    s.suite_mut().unwrap().form_open(),
                    Some("settings"),
                    "after {a:?}, {b:?} the avatar opens the profile"
                );
            }
        }
    }
}
