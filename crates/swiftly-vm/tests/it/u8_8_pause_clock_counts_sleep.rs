//! u8-8 (source-level check: the clock has no seam, and a test cannot put the build machine to sleep): the length of
//! a pause decides the 5 s jump-back after ten minutes (`pause_jump_back`). The core's `now` for the Apple and Android
//! shells is `Instant` since the model was built. `Instant` stands still while the device sleeps (Apple:
//! CLOCK_UPTIME_RAW, Linux/Android: CLOCK_MONOTONIC), so Play from the lock screen after a night measures a pause of
//! the few seconds the device was awake, and the film starts without the jump-back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[test]
fn the_pause_length_is_measured_on_a_clock_that_counts_the_time_asleep() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../swiftly-uniffi/src/player.rs"
    );
    let text = std::fs::read_to_string(path).expect("the uniffi player is in the tree");
    let from = text
        .find("fn now(&self) -> f64 {")
        .expect("the model's clock");
    let to = from + text[from..].find("\n    }\n").expect("end of the function");
    let now = &text[from..to];
    let only_instant = now.contains("self.epoch.elapsed()") && text.contains("epoch: Instant");
    let wall = [
        "SystemTime",
        "CLOCK_BOOTTIME",
        "CLOCK_MONOTONIC",
        "wall",
        "PauseClock",
    ]
    .iter()
    .any(|word| text.contains(word));
    assert!(
        !only_instant || wall,
        "paused at 31:10, locked overnight, Play on the lock screen: the pause is measured on Instant only, which does not count the sleep, so the 5 s jump-back after a ten-minute pause does not happen:\n{now}"
    );
}
