//! u1-3: "sleep at the end of the episode" must hold the automatic next episode.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig_with;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::sections::{Art, Segment};
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

#[test]
fn sleep_at_the_end_of_the_episode_holds_the_automatic_next_episode() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_sections(vec![Segment::new(Art::Credits, 3500.0, 3600.0)]);
    r.picture(101.0, 3490.0, 3600.0);
    r.vm.send(PlayerIntent::SleepEndOfEpisode, 101.0);
    r.run(101.0, 125.0, 3490.0); // credits at 3500: card + 7 s countdown fall inside this window
    let effects = r.vm.take_effects();
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { .. })),
        "the episode the user wants to end on must not hand over by itself: {effects:?}"
    );
}

/// Drives the desktop sequence of proof u1-3: no credits section, "Ende dieser Folge" chosen 16 s before the end, the
/// clock runs on at `speed` x the wall clock (the stream pays no attention to a pause), the engine reports `Ended` when
/// the picture is at the end. Whether an episode started.
fn desktop_sequence_starts_next(speed: f64) -> bool {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.picture(101.0, 104.0, 120.0);
    // The menu is opened a moment after the picture: the snapshot knows the position when the timer is set.
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    r.vm.send(PlayerIntent::SleepEndOfEpisode, 101.5);
    let mut t = 101.5;
    let mut started = false;
    while t < 125.0 {
        t += 0.5;
        let p: f64 = (104.0_f64 + (t - 101.5) * speed).min(120.0);
        r.vm.engine_event(
            EngineEvent::Clock {
                position: p,
                source_time: p,
            },
            t,
        );
        r.vm.display_tick(t - 0.25);
        r.vm.tick(t);
        if p >= 120.0 {
            r.vm.engine_event(EngineEvent::State(EngineState::Ended), t);
        }
        started |=
            r.vm.take_effects()
                .iter()
                .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
    }
    started
}

#[test]
fn sleep_at_the_end_holds_when_the_timer_runs_out_before_the_stream_ends() {
    assert!(!desktop_sequence_starts_next(0.95));
}

#[test]
fn sleep_at_the_end_holds_when_the_stream_ends_before_the_timer_runs_out() {
    assert!(!desktop_sequence_starts_next(1.05));
}
