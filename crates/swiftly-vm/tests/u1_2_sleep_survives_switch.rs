//! u1-2: a sleep timer the user set must still be set after the player moved on to the next episode.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{rig_with, spec};
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

#[test]
fn the_sleep_timer_survives_the_switch_to_the_next_episode() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.picture(101.0, 1775.0, 1800.0);
    r.vm.send(PlayerIntent::Sleep(Some(2)), 101.0); // due at t = 221
    let t = r.run(101.0, 140.0, 1775.0); // the tail card counts down and switches
    assert!(
        r.vm.take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { .. })),
        "the premise: the next episode started by itself"
    );
    let mut next = spec(0.0, false);
    next.item_id = "ep2".into();
    r.vm.load_title(next, t);
    r.picture(t + 0.5, 0.0, 1800.0);
    assert_eq!(
        r.vm.controls().sleep_minutes,
        Some(2),
        "the timer is still set after the switch"
    );
    r.vm.tick(222.0);
    assert_eq!(
        r.vm.transport().hint.as_deref(),
        Some("Schlafzeit abgelaufen.")
    );
}
