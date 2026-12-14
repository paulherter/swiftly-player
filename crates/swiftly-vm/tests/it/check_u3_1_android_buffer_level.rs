//! u3-1: Android Profile > Wiedergabe > "Puffer" is stored as `pufferstufe`; the shipped Media3 player must read it
//! (a LoadControl built from the level). Today only the settings rows touch the value, so a slow connection stalls
//! exactly as with "Normal". Source scan: the Android player needs a device, no JVM test can build it here.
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
fn the_android_player_reads_the_stored_buffer_level() {
    let main = root().join("Android/phone/src/main");
    // Files that only show or store the value.
    let setting_only = [
        "Settings.kt",
        "ProfilePage.kt",
        "TvProfile.kt",
        "KernRules.kt",
    ];
    let readers: Vec<String> = files(&main, "kt")
        .into_iter()
        .filter(|(p, _)| !setting_only.contains(&file_name(p).as_str()))
        .filter(|(_, t)| {
            t.contains("bufferLevel") || t.contains("pufferstufe") || t.contains("LoadControl")
        })
        .map(|(p, _)| file_name(&p))
        .collect();
    assert!(
        !readers.is_empty(),
        "no Android player code reads `bufferLevel` / builds a LoadControl: the Puffer row changes nothing (PlayerEngine.kt builds ExoPlayer with the default buffer)"
    );
}
