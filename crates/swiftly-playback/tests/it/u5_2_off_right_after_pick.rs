//! u5-2: "Aus" pressed right after a subtitle pick, before the engine echoed the pick in its track list.
//! The engine was told to draw track 3; the state says "off". The engine must be told to clear, at the press or at
//! the echo, or the text stays on screen while the menu shows "Aus".
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_model::MediaStream;
use swiftly_playback::engine::{EngineEvent, EngineTrack};
use swiftly_playback::player_state::{Command, EngineRequest, Intent, PlayerState};
use swiftly_playback::track_mapping::SubtitleFile;
use swiftly_rules::buffer_level::BufferLevel;

fn stream(index: i64, ty: &str, lang: &str, external: bool) -> MediaStream {
    MediaStream {
        index: Some(index),
        type_: Some(ty.into()),
        language: Some(lang.into()),
        codec: Some(if ty == "Audio" { "eac3" } else { "subrip" }.into()),
        is_external: Some(external),
        ..MediaStream::default()
    }
}

fn track(id: i64) -> EngineTrack {
    EngineTrack {
        id,
        codec: "x".into(),
        language: None,
        name: String::new(),
        channels: 2,
        is_default: false,
        is_forced: false,
    }
}

fn state() -> PlayerState {
    PlayerState::new(
        EngineRequest {
            item_id: "i".into(),
            streams: vec![
                stream(1, "Audio", "ger", false),
                stream(2, "Audio", "eng", false),
                stream(3, "Subtitle", "ger", false),
                stream(5, "Subtitle", "eng", true),
            ],
            runtime: 100.0,
            subtitle_files: vec![SubtitleFile {
                index: 5,
                address: "https://s/s/5".into(),
                attribute: None,
            }],
            url: "https://s/v".into(),
            headers: vec![],
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: true,
            external_track_id_base: 1000,
        },
        Some(2),
        -1,
    )
}

fn tracks(active_sub: Option<i64>) -> EngineEvent {
    EngineEvent::Tracks {
        audio: vec![track(1), track(2)],
        subtitles: vec![track(3), track(1000)],
        active_audio: Some(2),
        active_subtitle: active_sub,
    }
}

#[test]
fn off_right_after_a_pick_clears_the_engine_track() {
    let mut s = state();
    s.intent(Intent::Start(0.0));
    // The engine lists its tracks, no subtitle active.
    s.apply(tracks(None));
    // The user picks track 3: the engine is told to draw it.
    let picked = s.intent(Intent::SelectSubtitle(3));
    assert_eq!(picked, vec![Command::SelectSubtitle(3)]);
    // "Aus" before the engine's echo.
    let off = s.intent(Intent::SelectSubtitle(-1));
    assert_eq!(s.subtitle_index(), -1, "the menu shows Aus");
    // The echo of the pick arrives, and one more list after it.
    let echo = s.apply(tracks(Some(3)));
    let later = s.apply(tracks(Some(3)));
    let cleared = [&off, &echo, &later]
        .iter()
        .any(|c| c.contains(&Command::ClearSubtitle) || c.contains(&Command::SelectSubtitle(-1)));
    assert!(
        cleared,
        "the engine still draws track 3 while the menu shows Aus: off={off:?} echo={echo:?} later={later:?}"
    );
}
