//! u8-6: the Apple TV loses the screen (sleep, app inactive) while the next episode is being fetched. The episode
//! that then starts must know nobody is there: it must not hand over to yet another episode by itself.
//!
//! Sequence recorded from the tvOS shell (update it when the hand-over changes):
//! 1. end of episode, `takeCalls()` copies the run number (`Sources/Shared/CorePlaybackBackend.swift`,
//!    `app.autoplayRun = model.autoplayRun()`),
//! 2. the plan for the next episode is fetched; the scene phase leaves `.active` now, and
//!    `area?.coreScreenLost()` (`Sources/tvOS/PlayerScreen.swift`, `.onChange(of: phase)`) reaches the OLD model,
//!    (since the u8 fix `CorePlaybackBackend.screenLost()` also re-copies the run number while `app.autoplayCarry` is
//!    set, so the copy the new backend takes is the held one: step 2b below),
//! 3. the new backend is built: `vm.setAutoplayRun(run: app.autoplayRun)` with the copy from step 1, `vm.start()`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig_with;
use swiftly_vm::{PlayerEffect, PlayerPrefs};

fn started_next(r: &rig::Rig) -> bool {
    r.picture(101.0, 1775.0, 1800.0);
    r.run(101.0, 161.0, 1775.0);
    r.vm.take_effects()
        .iter()
        .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }))
}

#[test]
fn premise_screen_lost_before_the_end_holds_the_same_model() {
    let old = rig_with(0.0, true, PlayerPrefs::default());
    old.vm.screen_lost();
    assert!(!started_next(&old));
}

#[test]
fn an_episode_started_while_the_tv_went_to_sleep_does_not_start_another_by_itself() {
    let old = rig_with(0.0, true, PlayerPrefs::default());
    assert!(started_next(&old), "the premise: the switch began");
    let _ = old.vm.autoplay_run(); // step 1
    old.vm.screen_lost(); // step 2
    let carried = old.vm.autoplay_run(); // step 2b: `app.autoplayRun = model.autoplayRun()` in `screenLost()`
    let new = rig_with(0.0, true, PlayerPrefs::default());
    new.vm.set_autoplay_run(carried); // step 3
    assert!(
        !started_next(&new),
        "nobody is there since the switch: the chain must be held, not counting on from {carried}"
    );
}
