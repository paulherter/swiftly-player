//! u3-4: the Seerr setup screen takes `is_admin` from the shell. Apple passes the media server's admin state
//! (`isMediaServerAdmin`), Android must not pass the literal `true` for every profile (a non-admin would get the
//! address field instead of "only the admin can set this up"). Source scan of the Android call sites.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn android_seerr_setup_does_not_hard_code_admin() {
    let t = std::fs::read_to_string(
        root().join("Android/phone/src/main/java/de/paulherter/swiftly/SeerrPages.kt"),
    )
    .unwrap();
    let bad: Vec<usize> = t
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("s.start(true,"))
        .map(|(i, _)| i + 1)
        .collect();
    assert!(
        bad.is_empty(),
        "SeerrPages.kt passes is_admin = true at lines {bad:?}: every profile is treated as the Seerr admin"
    );
}
