//! u1-9: the real desktop popover (the Schlafzeit level of the player's menu box) shows the core's "noch N Min." while a
//! sleep timer runs. A fix once landed in the old column layouts only; this drives the box that is actually on screen.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{PlayerIntent, PlayerLayer};

fn settle(s: &mut PlayerScreen, from: f64) -> f64 {
    let mut now = from;
    for _ in 0..40 {
        now += 16.0;
        let _ = s.frame(now);
    }
    now
}

fn labels(s: &PlayerScreen) -> Vec<String> {
    s.a11y_nodes().into_iter().map(|n| n.label).collect()
}

/// A player with the Settings box open and a 15 minute timer, the arrows walked `downs` rows and Return pressed.
fn opened(downs: usize) -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let mut now = settle(&mut s, 0.0);
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Settings)), now);
    now = settle(&mut s, now);
    s.send_intent(PlayerIntent::Sleep(Some(15)), now);
    now = settle(&mut s, now);
    for _ in 0..downs {
        assert!(s.key(PlayerKey::Down, now));
    }
    assert!(s.key(PlayerKey::Enter, now));
    now = settle(&mut s, now);
    (s, now)
}

#[test]
fn the_sleep_level_of_the_menu_box_says_how_long_is_left() {
    // The row of Schlafzeit has no fixed place in Optionen: walk down until the Sleep level shows; only there
    // stands a row of 30 minutes (`PlayerSettingsContent.choices` has no caption over them).
    let (mut s, now) = (1..12)
        .map(opened)
        .find(|(s, _)| labels(s).iter().any(|l| l == "30 Min."))
        .unwrap_or_else(|| {
            panic!(
                "the Schlafzeit level opens from Optionen: {:?}",
                (0..12).map(|d| labels(&opened(d).0)).collect::<Vec<_>>()
            )
        });
    let all = labels(&s);
    assert!(
        all.iter()
            .any(|l| l.starts_with("noch ") && l.ends_with(" Min.")),
        "no countdown in the Schlafzeit box: {all:?}"
    );
    s.send_intent(PlayerIntent::Sleep(None), now);
    let _ = settle(&mut s, now);
    assert!(
        !labels(&s).iter().any(|l| l.starts_with("noch ")),
        "the countdown stays after the timer is off"
    );
}
