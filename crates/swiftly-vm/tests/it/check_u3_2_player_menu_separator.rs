//! u3-2: the player menu numbers ("1,5×", "+0,5 s") must follow the UI language like every other number
//! (`decimal_separator(language)`, desktop does), not the region the shell reads from the system.
//! Source scan of the shells: they must not hand the core `Locale.current` / `DecimalFormatSymbols`.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn player_menu_separator_comes_from_the_ui_language_not_the_region() {
    let r = root();
    let swift = [
        "Sources/iOS/PlayerScreen.swift",
        "Sources/tvOS/PlayerScreen.swift",
        "Sources/macOS/PlayerScreen.swift",
        "Sources/Shared/CorePlaybackBackend.swift",
    ];
    let mut bad = Vec::new();
    for f in swift {
        let t = std::fs::read_to_string(r.join(f)).unwrap();
        if t.contains("Locale.current.decimalSeparator") {
            bad.push(f.to_owned());
        }
    }
    let pm = std::fs::read_to_string(
        r.join("Android/phone/src/main/java/de/paulherter/swiftly/PlayerMenus.kt"),
    )
    .unwrap();
    if pm.contains("DecimalFormatSymbols.getInstance()") {
        bad.push("Android PlayerMenus.kt (DecimalFormatSymbols)".into());
    }
    let pp = std::fs::read_to_string(
        r.join("Android/phone/src/main/java/de/paulherter/swiftly/PlayerPage.kt"),
    )
    .unwrap();
    if pp.contains("NumberFormat.getInstance().format(value)") {
        bad.push("Android PlayerPage.kt tempoText (NumberFormat)".into());
    }
    assert!(
        bad.is_empty(),
        "these shells pass the region's separator to the player menu, the rating text uses the UI language's: {bad:?}"
    );
}
