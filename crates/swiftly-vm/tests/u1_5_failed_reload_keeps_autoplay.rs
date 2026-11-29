//! u1-5: after a failed quality reload the next episode must still start by itself at the end.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig_with;
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

#[test]
fn a_failed_quality_reload_does_not_switch_autoplay_off_for_the_episode() {
    let r = rig_with(
        0.0,
        true,
        PlayerPrefs {
            convert_allowed: true,
            ..PlayerPrefs::default()
        },
    );
    r.picture(101.0, 600.0, 1800.0);
    r.run(101.0, 103.0, 600.0);
    r.vm.send(PlayerIntent::Quality(Some(8)), 103.0);
    assert!(
        r.vm.take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { id, since, .. } if id == "ep1" && *since > 0.0)),
        "the premise: a reload of the same title was asked for"
    );
    r.vm.switch_failed(104.0); // no plan: the old title comes back
    r.picture(104.5, 1775.0, 1800.0); // ...and later reaches its last seconds
    r.run(104.5, 150.0, 1775.0);
    let effects = r.vm.take_effects();
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { id, .. } if id == "ep2")),
        "the next episode still starts by itself: {effects:?}"
    );
}

/// Control for the rig: the same sequence with a reload that WORKS (the plan arrives) ends with the next episode.
#[test]
fn control_a_working_quality_reload_still_advances_at_the_end() {
    let r = rig_with(
        0.0,
        true,
        PlayerPrefs {
            convert_allowed: true,
            ..PlayerPrefs::default()
        },
    );
    r.picture(101.0, 600.0, 1800.0);
    r.run(101.0, 103.0, 600.0);
    r.vm.send(PlayerIntent::Quality(Some(8)), 103.0);
    let since =
        r.vm.take_effects()
            .iter()
            .find_map(|e| match e {
                PlayerEffect::StartEpisode { id, since, .. } if id == "ep1" => Some(*since),
                _ => None,
            })
            .expect("reload asked");
    r.vm.load_title(rig::spec(since, true), 104.0);
    r.picture(104.5, 1775.0, 1800.0);
    r.run(104.5, 150.0, 1775.0);
    let effects = r.vm.take_effects();
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { id, .. } if id == "ep2")),
        "{effects:?}"
    );
}
