//! u5-9: a title with a subtitle offset, then another film: the model shows 0, and the engine (which keeps its
//! offset across files) must be told so. The rig below is the one of `player_vm.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::clone_on_ref_ptr,
    dead_code,
    unused_imports
)]

use std::sync::{Arc, Mutex};

use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_model::MediaStream;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, PipCmd, PlaybackEngine, Rect, SubtitleRoute,
};
use swiftly_playback::player_state::EngineRequest;
use swiftly_playback::sections::{Art, Segment};
use swiftly_playback::track_label::LabelText;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_rules::delay::Delay;
use swiftly_vm::{
    AfterPlay, CloseStep, Failure, GroupHook, MemoryTrackStore, NextEpisode, Nudge,
    ORIGINAL_QUALITY_HINT, OfferView, Phase, PlayerEffect, PlayerIntent, PlayerLayer, PlayerPrefs,
    PlayerSpec, PlayerVm, Quality, RemoteOrders, ReplaceRunning, ReportKind, ReportMessage,
    Reporter, SMALL_WINDOW_TEXT, SWITCH_FAILED_HINT, StreamReading, TrackMemoryStore,
};

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<String>>,
}

impl Fake {
    fn log(&self, s: String) {
        self.calls.lock().unwrap().push(s);
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn has(&self, s: &str) -> bool {
        self.calls().iter().any(|c| c == s)
    }
}

impl PlaybackEngine for Fake {
    fn live_edge(&self) {}
    fn load(&self, request: EngineLoad) {
        self.log(format!("load {:?}", request.start));
    }
    fn play(&self) {
        self.log("play".into());
    }
    fn pause(&self) {
        self.log("pause".into());
    }
    fn seek(&self, seconds: f64) {
        self.log(format!("seek {seconds}"));
    }
    fn set_rate(&self, tempo: f32) {
        self.log(format!("rate {tempo}"));
    }
    fn set_volume(&self, percent: u8) {
        self.log(format!("volume {percent}"));
    }
    fn set_audio_delay(&self, milliseconds: i32) {
        self.log(format!("audio-delay {milliseconds}"));
    }
    fn set_subtitle_delay(&self, milliseconds: i32) {
        self.log(format!("subtitle-delay {milliseconds}"));
    }
    fn select_audio(&self, server_index: i32) -> bool {
        self.log(format!("audio {server_index}"));
        true
    }
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        self.log(format!("subtitle {server_index}"));
        SubtitleRoute::Cues
    }
    fn set_fill(&self, on: bool) {
        self.log(format!("fill {on}"));
    }
    fn place(&self, _rect: Rect) {}
    fn stop(&self, reset_display: bool) {
        self.log(format!("stop {reset_display}"));
    }
    fn pip(&self, command: PipCmd) {
        self.log(format!("pip {command:?}"));
    }
    fn set_audio_output(&self, mode: &swiftly_playback::decoder_choice::AudioOutputMode) {
        self.log(format!(
            "audio-output {:?} {}",
            mode.spdif_codecs, mode.exclusive
        ));
    }
}

#[derive(Default)]
struct Reports(Mutex<Vec<ReportMessage>>);

impl Reporter for Reports {
    fn report(&self, message: ReportMessage) {
        self.0.lock().unwrap().push(message);
    }
}

impl Reports {
    fn kinds(&self) -> Vec<ReportKind> {
        self.0.lock().unwrap().iter().map(|m| m.kind).collect()
    }
    fn last(&self) -> ReportMessage {
        self.0.lock().unwrap().last().unwrap().clone()
    }
}

struct Words;
impl LabelText for Words {
    fn language_name(&self, code: &str) -> Option<String> {
        match code {
            "eng" => Some("English".into()),
            "deu" => Some("German".into()),
            _ => None,
        }
    }
    fn knows_code(&self, code: &str) -> bool {
        matches!(code, "eng" | "deu")
    }
    fn unknown(&self) -> String {
        "unbekannt".into()
    }
    fn forced(&self) -> String {
        "Erzwungen".into()
    }
    fn hearing_impaired(&self) -> String {
        "Hörgeschädigt".into()
    }
    fn file(&self) -> String {
        "Datei".into()
    }
}

fn stream(index: i64, kind: &str, language: &str, codec: &str) -> MediaStream {
    MediaStream {
        index: Some(index),
        type_: Some(kind.into()),
        language: Some(language.into()),
        codec: Some(codec.into()),
        channels: (kind == "Audio").then_some(6),
        ..MediaStream::default()
    }
}

fn spec(start_at: f64, next: bool) -> PlayerSpec {
    PlayerSpec {
        item_id: "ep1".into(),
        title: "Pilot".into(),
        plan: ReportPlan {
            play_session_id: Some("s1".into()),
            media_source_id: Some("m1".into()),
            method: PlayMethod::DirectPlay,
        },
        request: EngineRequest {
            item_id: "ep1".into(),
            streams: vec![
                stream(1, "Audio", "eng", "ac3"),
                stream(2, "Audio", "deu", "eac3"),
                stream(3, "Subtitle", "eng", "subrip"),
            ],
            runtime: 3600.0,
            subtitle_files: Vec::new(),
            url: "https://tv.example.test/v".into(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at,
        audio_index: Some(1),
        subtitle_index: -1,
        next: next.then(|| NextEpisode {
            id: "ep2".into(),
            title: "Second".into(),
        }),
        series_id: Some("show".into()),
        track_title: Some("acct|show".into()),
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    }
}

struct Rig {
    vm: PlayerVm<Fake, Reports>,
    engine: Arc<Fake>,
    reports: Arc<Reports>,
}

/// A started player at `t = 100` whose first picture is up and whose clock sits at `position`.
fn rig_with(start_at: f64, next: bool, prefs: PlayerPrefs) -> Rig {
    let engine = Arc::new(Fake::default());
    let reports = Arc::new(Reports::default());
    let vm = PlayerVm::new(
        engine.clone(),
        reports.clone(),
        Arc::new(Words),
        prefs,
        spec(start_at, next),
        100.0,
    );
    vm.start(100.0);
    Rig {
        vm,
        engine,
        reports,
    }
}

fn rig() -> Rig {
    rig_with(0.0, false, PlayerPrefs::default())
}

impl Rig {
    fn picture(&self, now: f64, position: f64, duration: f64) {
        let e = |ev| self.vm.engine_event(ev, now);
        e(EngineEvent::LoadFinished { attempt: 1 });
        e(EngineEvent::Duration(duration));
        e(EngineEvent::State(EngineState::Playing));
        e(EngineEvent::FirstFrame);
        e(EngineEvent::Clock {
            position,
            source_time: position,
        });
    }
}

#[test]
fn another_film_after_a_title_with_an_offset_tells_the_engine_the_offset_is_gone() {
    let r = rig();
    r.picture(101.0, 0.0, 3600.0);
    r.vm.send(PlayerIntent::SubtitleOffsetStep(500), 102.0);
    assert!(r.engine.has("subtitle-delay 500"), "{:?}", r.engine.calls());
    let before = r.engine.calls().len();
    let mut other = spec(0.0, false);
    other.item_id = "film".into();
    other.series_id = None;
    other.track_title = Some("acct|film".into());
    r.vm.load_title(other, 110.0);
    r.picture(111.0, 0.0, 3600.0);
    assert_eq!(
        r.vm.tracks().subtitle_delay_ms,
        0,
        "the menu shows no offset"
    );
    let after = r.engine.calls()[before..].to_vec();
    assert!(
        after.iter().any(|c| c == "subtitle-delay 0"),
        "the menu shows 0 ms, the engine still runs with +500 ms: {after:?}"
    );
}

#[test]
fn another_film_after_a_title_with_an_audio_offset_tells_the_engine_the_offset_is_gone() {
    let r = rig();
    r.picture(101.0, 0.0, 3600.0);
    r.vm.send(
        PlayerIntent::AudioDelay(Delay::from_milliseconds(300)),
        102.0,
    );
    assert!(r.engine.has("audio-delay 300"), "{:?}", r.engine.calls());
    let before = r.engine.calls().len();
    let mut other = spec(0.0, false);
    other.item_id = "film".into();
    other.series_id = None;
    other.track_title = Some("acct|film".into());
    r.vm.load_title(other, 110.0);
    r.picture(111.0, 0.0, 3600.0);
    let after = r.engine.calls()[before..].to_vec();
    assert!(
        after.iter().any(|c| c == "audio-delay 0"),
        "the engine still runs with +300 ms audio offset: {after:?}"
    );
}
