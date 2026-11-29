//! u8-4: AirPlay to the TV, phone locked, the TV goes away (switched off, out of Wi-Fi). The film must not start
//! playing on the locked phone by itself.
//!
//! Core-level replay (the Swift bench was locked). What the iOS shell sends when the route is lost is read from
//! `Sources/iOS/PlayerScreen.swift` (`airplayToggle(false)`): `coreSurfaceEvent(.airPlayBack)`, `seek(toSeconds:)`,
//! `resume()`; `resume()` reaches the core as `.enginePlay` (`CorePlaybackBackend.resume`). The replay sends the play
//! only while that branch does not ask where the app is. A fix that decides in the core instead must update the replay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_vm::{PlayerIntent, SurfaceEvent};

/// Whether the shell resumes on the device whatever the app's state is (read from the Swift file).
fn shell_resumes_without_asking_where_the_app_is() -> bool {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../Sources/iOS/PlayerScreen.swift"
    );
    let text = std::fs::read_to_string(path).expect("the iOS player screen is in the tree");
    let from = text
        .find("surface?.coreSurfaceEvent(.airPlayBack)")
        .expect("the way back from AirPlay");
    let to = from
        + text[from..]
            .find("hubAdopt()")
            .expect("end of the way back");
    let back = &text[from..to];
    let asks = [
        "applicationState",
        "AirPlayReturn",
        "appActive",
        "isActive",
        "scenePhase",
    ]
    .iter()
    .any(|word| back.contains(word));
    back.contains("surface?.resume()") && !asks
}

#[test]
fn a_route_lost_while_the_phone_is_locked_leaves_the_film_paused() {
    let r = rig();
    r.picture(101.0, 1870.0, 3600.0);
    r.vm.tick(101.5);
    // AirPlay takes over: the local engine is paused (`airPlayTaken`, `surface?.pause()`).
    let _ = r.vm.surface_event(SurfaceEvent::AirPlayTaken);
    r.vm.send(PlayerIntent::EnginePause, 110.0);
    r.vm.engine_event(EngineEvent::State(EngineState::Paused), 110.0);
    assert!(
        !r.vm.transport().running,
        "premise: the phone's own player is paused under AirPlay"
    );
    // The phone is locked; 20 minutes later the TV is switched off: `RemoteTarget.switched(false)`.
    let lost = 110.0 + 1200.0;
    let _ = r.vm.surface_event(SurfaceEvent::AirPlayBack);
    r.vm.send(PlayerIntent::EngineSeek(3070.0), lost);
    if shell_resumes_without_asking_where_the_app_is() {
        r.vm.send(PlayerIntent::EnginePlay, lost);
        r.vm.engine_event(EngineEvent::State(EngineState::Playing), lost + 0.1);
    }
    assert!(
        !r.vm.transport().running,
        "the phone is locked and nobody pressed Play: the film must wait paused, not play from the phone"
    );
}
