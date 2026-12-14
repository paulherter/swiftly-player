//! Test hooks must not exist in release builds: the plex.tv redirect (`SWIFTLY_PLEX_FIXTURE`) is read in one place only,
//! `swiftly-plex/src/fixture.rs`, which ignores it unless `debug_assertions` is on.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use crate::common;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn only_the_debug_gated_reader_names_the_plex_fixture_variable() {
    let crates = common::manifest_dir().join("..");
    let mut files = Vec::new();
    for c in std::fs::read_dir(&crates).unwrap().flatten() {
        let src = c.path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    let gate = std::fs::read_to_string(crates.join("swiftly-plex/src/fixture.rs")).unwrap();
    assert!(
        gate.contains("#[cfg(debug_assertions)]") && gate.contains("SWIFTLY_PLEX_FIXTURE"),
        "the reader lost its debug_assertions gate"
    );
    for f in files {
        if f.ends_with("swiftly-plex/src/fixture.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            assert!(
                !code.contains("SWIFTLY_PLEX_FIXTURE"),
                "{}:{} reads the test hook outside the debug-only reader",
                f.display(),
                n + 1
            );
        }
    }
}
