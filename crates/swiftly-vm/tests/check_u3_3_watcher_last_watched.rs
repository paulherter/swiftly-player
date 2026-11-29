//! u3-3: "Gesehen von" under an avatar: the core hands `LastWatched` through as the server's text
//! ("2026-09-03T14:10:09.2201736Z", seven fraction digits). A plain `ISO8601DateFormatter()` returns nil for it
//! (measured on this Mac), so "2 x . gestern" shrinks to "2 x". `Watcher(core:)` must read fractions.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn watcher_core_init_reads_dates_with_fractions() {
    let t = std::fs::read_to_string(root().join("Sources/Shared/DetailCore.swift")).unwrap();
    let start = t.find("extension Watcher {").expect("extension Watcher");
    let block = &t[start..];
    let block = &block[..block.find("\n}\n").unwrap_or(block.len())];
    assert!(
        block.contains("lastWatched"),
        "Watcher(core:) maps lastWatched"
    );
    let reads_fractions =
        block.contains("TimestampFormat") || block.contains("withFractionalSeconds");
    assert!(
        reads_fractions,
        "Watcher(core:) parses lastWatched with a plain ISO8601DateFormatter(): dates with fractional seconds become nil"
    );
}
