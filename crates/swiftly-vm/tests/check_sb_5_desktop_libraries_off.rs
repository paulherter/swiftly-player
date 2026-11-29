//! sB-5: on desktop a library switched off on another device (synced `bibliothekenAus|<server>`) must stay out of Start and
//! search. The desktop home reads its settings one by one (`home_data.rs` live_prefs, live_hidden, live_order,
//! live_libraries) and never calls `set_libraries_off`. Source scan of the desktop crate.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.{ext}` file under `dir` (no build output, no test source sets), with its text.
fn files(dir: &Path, ext: &str) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in read.flatten() {
        let p = e.path();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if p.is_dir() {
            if name != "build" && name != "test" && name != "androidTest" && name != "uniffi" {
                out.extend(files(&p, ext));
            }
        } else if p.extension().and_then(|x| x.to_str()) == Some(ext)
            && let Ok(t) = std::fs::read_to_string(&p)
        {
            out.push((p, t));
        }
    }
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn desktop_applies_the_synced_off_list() {
    let src = root().join("crates/swiftly-desktop/src");
    let readers: Vec<String> = files(&src, "rs")
        .into_iter()
        .filter(|(_, t)| {
            t.contains("set_libraries_off")
                || t.contains("bibliothekenAus")
                || t.contains("BIBLIOTHEKEN_AUS")
        })
        .map(|(p, _)| file_name(&p))
        .collect();
    assert!(
        !readers.is_empty(),
        "the desktop never reads bibliothekenAus nor calls set_libraries_off: a library off elsewhere stays in Start and search"
    );
}
