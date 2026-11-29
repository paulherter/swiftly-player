//! u8-2: someone who pauses, resumes and skips on the iPhone, iPad or Mac in every episode is there, so the
//! player must not ask "still watching?" and must not stop the third automatic episode.
//!
//! The sequence is recorded from the Swift shell: the play button and the 10 s buttons end in
//! `CorePlaybackBackend.pause()/resume()/move(to:)` (`.enginePause`, `.enginePlay`, `.engineSeek`); `present()` is
//! sent only when the phone/Mac screens or these three functions call it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{Rig, rig_with};
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

fn source(path: &str) -> String {
    let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{full}: {e}"))
}

/// Whether a touch on the phone or Mac player reaches the core as "someone is there".
fn shell_says_present(screen: &str) -> bool {
    let backend = source("Sources/Shared/CorePlaybackBackend.swift");
    let transport_says_it = [
        "func pause() {",
        "func resume() {",
        "func move(to seconds: Double) {",
    ]
    .iter()
    .all(|head| {
        backend
            .lines()
            .find(|l| l.trim_start().starts_with(head))
            .is_some_and(|l| l.contains("present()") || !l.contains(".engine"))
    });
    transport_says_it || source(screen).contains("corePresent()")
}

/// Episodes that start by themselves in a row, a fresh player per episode (`CorePlaybackBackend.init`).
fn automatic_switches(during: impl Fn(&Rig)) -> u32 {
    let mut run = 0;
    let mut automatic = 0;
    for _ in 0..6 {
        let r = rig_with(0.0, true, PlayerPrefs::default());
        r.vm.set_autoplay_run(run);
        r.picture(101.0, 1700.0, 1800.0);
        during(&r);
        r.picture(104.0, 1775.0, 1800.0);
        r.run(104.0, 164.0, 1775.0);
        let started =
            r.vm.take_effects()
                .iter()
                .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
        if !started {
            break;
        }
        automatic += 1;
        run = r.vm.autoplay_run();
    }
    automatic
}

fn touches(screen: &'static str) -> u32 {
    let present = shell_says_present(screen);
    automatic_switches(|r| {
        if present {
            r.vm.present();
        }
        r.vm.send(PlayerIntent::EnginePause, 102.0); // tap on pause
        r.vm.send(PlayerIntent::EnginePlay, 103.0); // tap on play
        r.vm.send(PlayerIntent::EngineSeek(1775.0), 103.5); // skip forward
    })
}

#[test]
fn premise_nobody_there_stops_after_three() {
    assert_eq!(automatic_switches(|_| {}), 3);
}

#[test]
fn iphone_and_ipad_pausing_and_skipping_in_every_episode_is_never_asked_still_watching() {
    assert_eq!(
        touches("Sources/iOS/PlayerScreen.swift"),
        6,
        "all six episodes play on: the viewer touched the player in each of them"
    );
}

#[test]
fn mac_pausing_and_skipping_in_every_episode_is_never_asked_still_watching() {
    assert_eq!(
        touches("Sources/macOS/PlayerScreen.swift"),
        6,
        "all six episodes play on: the viewer touched the player in each of them"
    );
}
