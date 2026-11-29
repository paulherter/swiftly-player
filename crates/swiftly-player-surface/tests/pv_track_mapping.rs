//! Desktop track mapping, any subset of sidecar files failing (u5-1): every menu entry maps to its own engine
//! track, and after any sequence of picks the menu tick (`active_subtitle`) equals the entry that was picked.
//! A fake mpv numbers the loaded files in order, exactly as libmpv does when a `sub-add` fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use proptest::prelude::*;
use serde_json::json;
use swiftly_player_surface::translate::{EXTERNAL_BASE, parse_tracks_known};

/// `track-list` JSON: two embedded subtitles (ff-index 3 and 5, sids 1 and 2), then the loaded sidecars.
fn track_list(loaded: &[usize], selected_sid: Option<i64>) -> String {
    let mut list = vec![
        json!({"type":"video","id":1,"ff-index":0}),
        json!({"type":"sub","id":1,"ff-index":3,"selected":selected_sid==Some(1)}),
        json!({"type":"sub","id":2,"ff-index":5,"selected":selected_sid==Some(2)}),
    ];
    for (n, file) in loaded.iter().enumerate() {
        let sid = 3 + n as i64;
        list.push(json!({"type":"sub","id":sid,"external":true,"external-filename":format!("http://h/{file}.srt"),"selected":selected_sid==Some(sid)}));
    }
    serde_json::to_string(&list).unwrap()
}

proptest! {
    #[test]
    fn a_failed_sidecar_never_moves_the_others(
        count in 1_usize..8,
        failed in proptest::collection::vec(any::<bool>(), 8),
        picks in proptest::collection::vec(0_usize..10, 0..12),
    ) {
        let loaded: Vec<usize> = (0..count).filter(|i| !failed[*i]).collect();
        let known: Vec<(String, i64)> = (0..count).map(|i| (format!("http://h/{i}.srt"), EXTERNAL_BASE + i as i64)).collect();
        // The menu: both embedded tracks and every sidecar the core handed over, failed or not.
        let mut menu: Vec<i64> = vec![3, 5];
        menu.extend(known.iter().map(|(_, id)| *id));
        let mut selected: Option<i64> = None;
        for p in picks {
            let id = menu[p % menu.len()];
            let parsed = parse_tracks_known(&track_list(&loaded, selected), &known);
            // Same lookup as `select_subtitle`: our id -> mpv sid.
            let Some((_, sid)) = parsed.subtitle_ids.iter().find(|(ours, _)| *ours == id).copied() else {
                // Only a sidecar that failed to load has no engine track.
                prop_assert!(id >= EXTERNAL_BASE && failed[(id - EXTERNAL_BASE) as usize]);
                continue;
            };
            // The engine track is the entry's own file.
            if id >= EXTERNAL_BASE {
                let own = format!("http://h/{}.srt", id - EXTERNAL_BASE);
                let want = 3 + loaded.iter().position(|f| format!("http://h/{f}.srt") == own).unwrap() as i64;
                prop_assert_eq!(sid, want);
            }
            selected = Some(sid);
            let after = parse_tracks_known(&track_list(&loaded, selected), &known);
            prop_assert_eq!(after.active_subtitle, Some(id));
        }
    }
}
