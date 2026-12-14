//! sB-3: Android Profile > Wiedergabe > "Mehrkanal-Ton (5.1)" writes `mehrkanalTon` (`Settings.multiChannelAudio`); since the
//! libVLC `PlayItem` (`--stereo-mode=1`) went, no Android code reads it, so the audio output is the same on or off.
//! Source scan: some Android main file other than the settings rows must read `multiChannelAudio`.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files(&p));
        } else if p.extension().and_then(|x| x.to_str()) == Some("kt")
            && let Ok(t) = std::fs::read_to_string(&p)
        {
            out.push((p, t));
        }
    }
    out
}

#[test]
fn the_android_player_reads_the_multichannel_switch() {
    let main = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Android/phone/src/main");
    let setting_only = ["Settings.kt", "ProfilePage.kt", "TvProfile.kt"];
    let readers: Vec<String> = files(&main)
        .into_iter()
        .filter(|(p, _)| {
            !setting_only.contains(&p.file_name().and_then(|n| n.to_str()).unwrap_or_default())
        })
        .filter(|(_, t)| t.contains("multiChannelAudio") || t.contains("mehrkanalTon"))
        .map(|(p, _)| p.display().to_string())
        .collect();
    assert!(
        !readers.is_empty(),
        "nothing but the settings rows touches multiChannelAudio / mehrkanalTon: the 5.1 switch changes no audio output"
    );
}
