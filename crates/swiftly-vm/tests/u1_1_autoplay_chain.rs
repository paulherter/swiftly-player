//! u1-1: nobody is there, the player must not start the 4th episode in a row by itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{rig_with, spec};
use swiftly_vm::{PlayerEffect, PlayerPrefs};

#[test]
fn the_fourth_episode_in_a_row_without_any_input_does_not_start_by_itself() {
    let r = rig_with(0.0, true, PlayerPrefs::default()); // next_automatic is on
    let mut t = 100.0;
    let mut automatic = 0;
    for n in 0..6 {
        // Last seconds of a 1800 s episode, nobody touches anything: the card counts down, then the end advances.
        r.picture(t + 1.0, 1775.0, 1800.0);
        t = r.run(t + 1.0, t + 60.0, 1775.0);
        let started =
            r.vm.take_effects()
                .iter()
                .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
        if !started {
            break;
        }
        automatic += 1;
        let mut next = spec(0.0, true);
        next.item_id = format!("ep{}", n + 2);
        r.vm.load_title(next, t);
    }
    assert_eq!(
        automatic, 3,
        "after three automatic switches the chain waits for a press"
    );
}
