//! u8-1: an audio or subtitle delay the viewer set once must not stop the "still watching?" limit from working.
//!
//! The Apple shell builds a fresh player per episode. The sequence below is read from
//! `Sources/Shared/CorePlaybackBackend.swift` (init): `setAutoplayRun` with the run number taken at the switch
//! (`takeCalls`), `start`, then, when the file still sends them, the carried delays as intents.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{Rig, rig_with};
use swiftly_rules::delay::Delay;
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

/// What the shell sends right after `vm.start()`, recorded from the Swift file itself.
fn shell_sends_carried_delays() -> (bool, bool) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../Sources/Shared/CorePlaybackBackend.swift"
    );
    let text = std::fs::read_to_string(path).expect("the shared Apple backend is in the tree");
    let from = text
        .find("vm.start()")
        .expect("the backend starts the model");
    let to = from + text[from..].find("observing = Task").expect("end of init");
    let after_start = &text[from..to];
    (
        after_start.contains("vm.send(.subtitleDelay("),
        after_start.contains("vm.send(.audioDelay("),
    )
}

/// Episodes that start by themselves in a row with nobody there, a fresh player per episode.
fn automatic_switches(after_start: impl Fn(&Rig)) -> u32 {
    let mut run = 0;
    let mut automatic = 0;
    for _ in 0..6 {
        let r = rig_with(0.0, true, PlayerPrefs::default());
        r.vm.set_autoplay_run(run); // CorePlaybackBackend.swift: vm.setAutoplayRun(run:)
        after_start(&r);
        r.picture(101.0, 1775.0, 1800.0);
        r.run(101.0, 161.0, 1775.0);
        let started =
            r.vm.take_effects()
                .iter()
                .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
        if !started {
            break;
        }
        automatic += 1;
        run = r.vm.autoplay_run(); // takeCalls: app.autoplayRun = model.autoplayRun()
    }
    automatic
}

#[test]
fn premise_without_a_delay_the_chain_stops_after_three() {
    assert_eq!(automatic_switches(|_| {}), 3);
}

#[test]
fn a_viewer_with_a_carried_delay_still_gets_the_stop_after_three_episodes() {
    let (subtitle, audio) = shell_sends_carried_delays();
    let automatic = automatic_switches(|r| {
        // subtitle delay 250 ms and audio delay 120 ms, kept inside the series (DelayCarry.forNewTitle)
        if subtitle {
            r.vm.send(
                PlayerIntent::SubtitleDelay(Delay::from_milliseconds(250)),
                100.5,
            );
        }
        if audio {
            r.vm.send(
                PlayerIntent::AudioDelay(Delay::from_milliseconds(120)),
                100.5,
            );
        }
    });
    assert_eq!(
        automatic, 3,
        "a delay carried by the host is not a person: the chain must still wait after three episodes"
    );
}
