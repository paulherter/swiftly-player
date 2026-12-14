//! u8-3 (source-level check, the Swift test bench was locked): when an episode ends under AirPlay, the next one
//! may only start by the same rule as on the device: the setting "next episode automatically" and the limit of
//! automatic episodes. Today the `ended:` closure of the AirPlay area starts it unconditionally.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[test]
fn the_airplay_end_asks_the_setting_or_the_core_before_the_next_episode() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../Sources/iOS/PlayerScreen.swift"
    );
    let text = std::fs::read_to_string(path).expect("the iOS player screen is in the tree");
    let area = text
        .find("AirPlayArea(")
        .expect("the AirPlay area is built here");
    let from = area + text[area..].find("ended: {").expect("its end closure");
    let to = from + text[from..].find("error: {").expect("the closure after it");
    let ended = &text[from..to];
    assert!(
        ended.contains("toNextEpisode") || ended.contains("close()"),
        "the closure decides what follows the end: {ended}"
    );
    let asks = ["nextAutomatic", "autoNext", "AirPlayEnd.", "core"]
        .iter()
        .any(|word| ended.contains(word));
    assert!(
        asks,
        "with \"next episode automatically\" off, or after three automatic episodes, AirPlay must not start the next one; the closure asks nobody:\n{ended}"
    );
}
