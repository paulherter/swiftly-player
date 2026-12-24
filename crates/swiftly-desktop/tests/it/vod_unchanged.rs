//! Baseline for "VOD unchanged" in the desktop player screen (seek bar, remaining time, media keys). The screen's
//! drawing code is private, so these read what it exposes without a window: the accessibility tree (seek-bar value)
//! and `now_playing()` (what the media keys / system widgets get). Pixels are pinned by the existing player goldens.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_desktop::player_screen::{DURATION, PlayerScenario, PlayerScreen};
use swiftly_layout::Size;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};

fn screen() -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
    let mut now = 0.0;
    for _ in 0..90 {
        now += 16.7;
        let _ = s.frame(now);
    }
    (s, now)
}

fn find<'a>(nodes: &'a [A11yNode], key: &str) -> Option<&'a A11yNode> {
    nodes.iter().find_map(|n| {
        if n.key == key {
            Some(n)
        } else {
            find(&n.children, key)
        }
    })
}

#[test]
fn d_the_seek_bar_announces_position_of_duration_and_media_keys_get_the_length() {
    let (mut s, now) = screen();
    let _ = s.frame(now + 16.7);
    let nodes = s.a11y_nodes();
    let bar = find(&nodes, "scrubber").expect("seek bar");
    let value = bar.value.clone().expect("value");
    assert!(value.contains(" von "), "{value}");
    let np = s.now_playing().expect("now playing");
    assert_eq!(np.meta.duration_s, Some(DURATION));
    assert!(np.playing);
    assert_eq!(np.rate, 1.0);
    assert!(np.position_s >= 0.0 && np.position_s < DURATION);
}

#[test]
fn d_an_ended_title_shows_to_the_media_keys_as_paused_on_its_length() {
    let (mut s, mut now) = screen();
    // An end far before the length is a stream that broke off (F-283): the title plays to its end first.
    s.use_external_clock();
    s.jump_clock(DURATION - 1.0, now);
    s.engine_event(EngineEvent::State(EngineState::Ended), now);
    for _ in 0..10 {
        now += 16.7;
        let _ = s.frame(now);
    }
    let np = s.now_playing().expect("now playing");
    assert!(!np.playing);
    assert_eq!(np.position_s, DURATION);
}
