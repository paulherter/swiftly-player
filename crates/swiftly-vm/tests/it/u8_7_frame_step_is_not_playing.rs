//! u8-7 (source-level check, the Swift bench was locked and the glue has no seam): a film the user paused must stay
//! paused when the app comes back. After a seek while paused the software route plays muted for one frame
//! (`showFrameWhilePaused`, up to 1.5 s). If the app leaves in that moment, `enteredBackground()` must not take the
//! frame step for a playing title: it would pause it "for the app" and play it on the return.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[test]
fn leaving_the_app_during_a_paused_seek_frame_step_does_not_count_as_playing() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../Sources/Shared/AetherPlayerEngine.swift"
    );
    let text = std::fs::read_to_string(path).expect("the engine glue is in the tree");
    let from = text
        .find("private func enteredBackground()")
        .expect("the glue hears the background");
    let to = from + text[from..].find("\n    }\n").expect("end of the function");
    let body = &text[from..to];
    assert!(
        body.contains("lifecycle.enteredBackground(playing:"),
        "the function tells the lifecycle whether a title plays: {body}"
    );
    let raw_engine_state =
        body.contains("lifecycle.enteredBackground(playing: engine.state == .playing");
    let knows_the_step = body.contains("nudge") || body.contains("running");
    assert!(
        !raw_engine_state || knows_the_step,
        "the muted frame step of a paused seek sets engine.state to playing; the lifecycle reads it raw, so a film the user paused is played on the return:\n{body}"
    );
}
