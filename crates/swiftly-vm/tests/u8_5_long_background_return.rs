//! u8-5: the device is locked while a film plays (the app pauses it itself) and unlocked hours later. The player
//! must stand paused (journey J10 step 2), not start with sound by itself.
//!
//! Core-level replay (the Swift bench was locked). What the Apple shell does on the return is read from the Swift
//! files: `LifecyclePause.becameActive()` knows no time and `AetherPlayerEngine.becameActive()` plays on `.resume`.
//! The engine then reports `playing`, which is all the core hears: no press, so no 5 s jump-back either
//! (`pause_jump_back` is only reached by `.togglePlay`). A fix that decides in the core must update the replay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig;
use swiftly_playback::engine::{EngineEvent, EngineState};

fn read(relative: &str) -> String {
    let path = format!("{}/../../{relative}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path} is in the tree"))
}

/// Whether the shell plays on the return however long the app was away (read from the Swift files).
fn shell_plays_on_return_whatever_the_time() -> bool {
    let pause = read("Packages/SwiftlyAether/Sources/SwiftlyAether/LifecyclePause.swift");
    let knows_no_time = pause.contains("func becameActive() -> Action");
    let engine = read("Sources/Shared/AetherPlayerEngine.swift");
    let from = engine
        .find("private func becameActive()")
        .expect("the engine glue hears the return");
    let to = from
        + engine[from..]
            .find("\n    }\n")
            .expect("end of the function");
    let body = &engine[from..to];
    let asks = ["away", "since", "longerThan", "elapsed"]
        .iter()
        .any(|word| body.contains(word));
    knows_no_time && body.contains("if action == .resume { resume() }") && !asks
}

#[test]
fn a_film_locked_while_playing_stands_paused_after_nine_hours() {
    let r = rig();
    r.picture(101.0, 1870.0, 3600.0);
    r.vm.tick(101.5);
    // Lock button: `enteredBackground()` pauses the engine itself; the engine reports it.
    r.vm.engine_event(EngineEvent::State(EngineState::Paused), 110.0);
    assert!(!r.vm.transport().running, "premise: paused while locked");
    // Unlocked nine hours later.
    let back = 110.0 + 9.0 * 3600.0;
    if shell_plays_on_return_whatever_the_time() {
        r.vm.engine_event(EngineEvent::State(EngineState::Playing), back);
    }
    let t = r.vm.transport();
    assert!(
        !t.running,
        "nine hours away and nobody pressed Play: the film must stand paused; it plays from {} s (no 5 s jump-back either)",
        t.position
    );
}
