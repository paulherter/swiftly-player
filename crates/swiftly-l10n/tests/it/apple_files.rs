//! The generated Apple text files on disk are what `l10n generate` would write.

use std::path::PathBuf;
use swiftly_l10n::apple;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn apple_files_match_translations() {
    let root = root();
    let outputs = apple::plan(&root).expect("plan");
    let stale = apple::differences(&root, &outputs);
    assert!(
        stale.is_empty(),
        "run `l10n generate` (or `sync` first): {stale:?}"
    );
}

#[test]
fn every_xcode_key_is_known_to_translations() {
    let report = apple::sync(&root(), true).expect("sync");
    assert!(report.is_empty(), "run `l10n sync`: {report:?}");
}
