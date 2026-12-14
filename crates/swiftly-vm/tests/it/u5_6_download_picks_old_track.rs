//! u5-6: after a subtitle download the host reloads the title with `selected_track` switched on. When the one look at
//! the title before the download fails, the first subtitle the title ever had is taken for the downloaded one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::clone_on_ref_ptr,
    dead_code
)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::account;
use common::script::{GateSleeper, Script, host, wait_for};
use swiftly_net::Method;
use swiftly_vm::{SubtitleSearchIntent, SubtitleSearchPhase, SubtitleSearchVm};

/// Subtitle tracks from index 2 on: the first is embedded, the others are external files.
fn item(subtitles: usize) -> String {
    let mut streams = vec![
        serde_json::json!({"Index": 0, "Type": "Video", "Codec": "h264"}),
        serde_json::json!({"Index": 1, "Type": "Audio", "Language": "eng", "DisplayTitle": "English"}),
    ];
    for n in 0..subtitles {
        streams.push(
            serde_json::json!({"Index": 2 + n, "Type": "Subtitle", "Language": "ger",
            "DisplayTitle": format!("Deutsch {n}"), "IsExternal": n > 0}),
        );
    }
    serde_json::json!({"Id": "m1", "Name": "Movie", "Type": "Movie",
        "MediaSources": [{"Id": "s1", "MediaStreams": streams}]})
    .to_string()
}

const HIT: &str = r#"[{"Id":"hit1","Name":"Movie.de.srt","ProviderName":"Open Subtitles","Format":"srt","ThreeLetterISOLanguageName":"ger"}]"#;

#[test]
fn a_failed_first_look_does_not_switch_on_a_track_that_was_always_there() {
    let downloaded = Arc::new(AtomicBool::new(false));
    let looks_before = Arc::new(AtomicUsize::new(0));
    let (d, l) = (downloaded.clone(), looks_before.clone());
    // The title has an embedded track (2) and one external file (3); the download adds index 4.
    let net = Script::new(move |r| {
        let path = r.url.path().to_owned();
        if path.contains("/RemoteSearch/Subtitles/") {
            if r.method == Method::Post {
                d.store(true, Ordering::SeqCst);
                return Some("{}".into());
            }
            return Some(HIT.into());
        }
        if path.ends_with("/Items/m1") {
            if d.load(Ordering::SeqCst) {
                return Some(item(3));
            }
            // The look before the download fails once (a 500 from a busy server).
            l.fetch_add(1, Ordering::SeqCst);
            return None;
        }
        Some("{}".into())
    });
    let gate = Arc::new(common::Gate::default());
    gate.open();
    let vm = SubtitleSearchVm::new(
        net.clone(),
        host(),
        Arc::new(GateSleeper(gate)),
        &account("TOKEN-A"),
        "m1",
        "Deutsch",
    )
    .unwrap();
    vm.send(SubtitleSearchIntent::Search { language: None });
    wait_for("results", || {
        vm.part().phase == SubtitleSearchPhase::Results
    });
    vm.send(SubtitleSearchIntent::Download { id: "hit1".into() });
    wait_for("end", || {
        matches!(
            vm.part().phase,
            SubtitleSearchPhase::Done | SubtitleSearchPhase::Failed
        )
    });
    let part = vm.part();
    assert_eq!(
        looks_before.load(Ordering::SeqCst),
        1,
        "the look before the download failed once"
    );
    assert!(
        !matches!(part.selected_track, Some(2) | Some(3)),
        "the host reloads with track {:?} switched on; 2 and 3 were there before the download, the new file is 4",
        part.selected_track
    );
}
