//! u3-5: the "device language" for the default audio/subtitle and the download sheet is `Locale.preferredLanguages.first`,
//! which follows the app's own language (per-app language, `-AppleLanguages`; measured: `-AppleLanguages (en)` prints
//! ["en"] on a German Mac). StartTracks' own doc says "not the language of the app". It must read the system's list.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn device_language_is_not_the_app_language() {
    let t = std::fs::read_to_string(root().join("Sources/Shared/StartTracks.swift")).unwrap();
    let line = t
        .lines()
        .find(|l| l.contains("static var deviceLanguage"))
        .expect("deviceLanguage");
    assert!(
        !line.contains("Locale.preferredLanguages"),
        "deviceLanguage = {line:?}: the per-app language wins, a German device with the app on English plays English audio"
    );
}
