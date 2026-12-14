//! Check u4-5: the Android TV player must read the setting the TV settings row writes (`endzeitImPlayer`, the
//! core's key), not a key of its own that no row ever sets.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

fn kotlin(file: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Android/phone/src/main/java/de/paulherter/swiftly");
    std::fs::read_to_string(root.join(file)).unwrap_or_default()
}

#[test]
fn the_tv_player_reads_the_key_the_settings_row_writes() {
    let player = kotlin("tv/TvPlayer.kt");
    if player.is_empty() {
        swiftly_test_support::skip!("tv/TvPlayer.kt is not in this checkout");
    }
    assert!(
        kotlin("Settings.kt").contains("\"endzeitImPlayer\""),
        "the setting behind the TV row (`endTimeInPlayer`) writes `endzeitImPlayer`"
    );
    assert!(
        !player.contains("restzeitAlsEnde"),
        "TvPlayer.kt keeps its own key `restzeitAlsEnde`; no settings row writes it"
    );
    assert!(
        player.contains("endTimeInPlayer") || player.contains("\"endzeitImPlayer\""),
        "TvPlayer.kt does not read the end-time setting"
    );
}
