//! u5-11 class guard: after any sequence of subtitle picks (including a track the engine never got, because its
//! file did not load), what the engine draws equals what the menu ticks: the picked track's engine id, or nothing
//! when the pick has no track in the engine (and for "Aus"). The previous track's text must never stay on screen.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use proptest::prelude::*;
use swiftly_model::MediaStream;
use swiftly_playback::engine::{EngineEvent, EngineTrack};
use swiftly_playback::player_state::{Command, EngineRequest, Intent, PlayerState};
use swiftly_playback::track_mapping::SubtitleFile;
use swiftly_rules::buffer_level::BufferLevel;

const BASE: i64 = 1000;
/// Server index -> the engine id the file has (None: its file did not load, the engine never lists it).
const PICKS: [(i64, Option<i64>); 4] = [(-1, None), (3, Some(3)), (5, Some(BASE)), (6, None)];

fn stream(index: i64, ty: &str, external: bool) -> MediaStream {
    MediaStream {
        index: Some(index),
        type_: Some(ty.into()),
        language: Some("deu".into()),
        codec: Some("subrip".into()),
        is_external: Some(external),
        ..MediaStream::default()
    }
}

fn track(id: i64) -> EngineTrack {
    EngineTrack {
        id,
        codec: "subrip".into(),
        language: None,
        name: String::new(),
        channels: 2,
        is_default: false,
        is_forced: false,
    }
}

fn state() -> PlayerState {
    let file = |index: i64| SubtitleFile {
        index,
        address: format!("https://s/s/{index}"),
        attribute: None,
    };
    PlayerState::new(
        EngineRequest {
            item_id: "i".into(),
            streams: vec![
                stream(1, "Audio", false),
                stream(3, "Subtitle", false),
                stream(5, "Subtitle", true),
                stream(6, "Subtitle", true),
            ],
            runtime: 100.0,
            subtitle_files: vec![file(5), file(6)],
            url: "https://s/v".into(),
            headers: vec![],
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: true,
            external_track_id_base: BASE,
        },
        Some(1),
        -1,
    )
}

/// The engine as libmpv behaves: lists tracks 3 and BASE only; a pick of an id it does not list leaves nothing drawn.
struct Engine {
    active: Option<i64>,
}

impl Engine {
    fn run(&mut self, cmds: &[Command]) {
        for c in cmds {
            match c {
                Command::SelectSubtitle(id) => self.active = [3, BASE].contains(id).then_some(*id),
                Command::ClearSubtitle => self.active = None,
                _ => {}
            }
        }
    }
    fn listing(&self) -> EngineEvent {
        EngineEvent::Tracks {
            audio: vec![track(1)],
            subtitles: vec![track(3), track(BASE)],
            active_audio: Some(1),
            active_subtitle: self.active,
        }
    }
}

proptest! {
    #[test]
    fn the_menu_tick_equals_the_engine_track_after_any_picks(seq in proptest::collection::vec(0usize..4, 1..12)) {
        let mut s = state();
        let mut e = Engine { active: None };
        e.run(&s.intent(Intent::Start(0.0)));
        e.run(&s.apply(e.listing()));
        e.run(&s.apply(EngineEvent::FirstFrame));
        for pick in seq {
            let (server, engine_id) = PICKS[pick];
            e.run(&s.intent(Intent::SelectSubtitle(server)));
            // The engine echoes its list (twice: a pick may be consumed by the grace of the first echo).
            for _ in 0..2 {
                e.run(&s.apply(e.listing()));
            }
            prop_assert_eq!(s.subtitle_index(), server, "menu tick");
            prop_assert_eq!(e.active, engine_id, "engine draws {:?} while the menu ticks {}", e.active, server);
        }
    }
}
