//! sB-4: `bibliothekenAus` is synced into Android's `librariesOff`, but nothing hands it to the core
//! (`setLibrariesOff` of home, search, legacy_library), so a library switched off on the iPhone stays in Android's
//! home and search. Source scan: some Android main file other than the store must read the list.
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
fn android_hands_the_synced_off_list_to_home_and_search() {
    let main = root().join("Android/phone/src/main");
    let readers: Vec<String> = files(&main, "kt")
        .into_iter()
        .filter(|(p, _)| file_name(p) != "Settings.kt")
        .filter(|(_, t)| {
            t.contains("librariesOff")
                || t.contains("setLibrariesOff")
                || t.contains("LibrariesOff")
        })
        .map(|(p, _)| file_name(&p))
        .collect();
    assert!(
        !readers.is_empty(),
        "no Android code reads librariesOff or calls setLibrariesOff: switched-off libraries stay visible"
    );
}
