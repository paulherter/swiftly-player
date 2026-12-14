//! The JSON-lines wire between the Rust UI and a native engine that lives in another language (Media3 in Kotlin).
//!
//! No Rust-to-Java calls are needed: the Rust side queues commands, the Kotlin shell drains them once per frame
//! (`Native.engineCommands()`), and Kotlin pushes events with `Native.engineEvent(json)`. [`QueueEngine`] is the
//! Rust half; it is a [`SurfaceEngine`] with [`FrameDelivery::NativeOverlay`] (the video is a `SurfaceView` below the UI).

use crate::translate::text_cue;
use crate::{
    AudioDevice, Capabilities, DisplayHints, DynamicRange, FrameBuffer, FrameDelivery, FrameStatus,
    SurfaceEngine, VideoStats, VideoSurface,
};
use serde_json::{Value, json};
use std::sync::{Mutex, MutexGuard, PoisonError};
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, EngineTrack, LiveKind, PipCmd, PlaybackEngine, Rect,
    SubtitleRoute, ZapProfile,
};

/// The command names Rust queues (the `c` key) and the values of the `pip` command, in one place.
///
/// A native shell (Media3 in Kotlin, AVPlayer in Swift) matches on these. `swiftly-uniffi`'s contract test writes the
/// lists to `crates/swiftly-uniffi/data/core-words.json`, and the Kotlin and Swift tests fail for a command name a shell handles
/// that is not in it. The test below drives every [`PlaybackEngine`] method and checks that the list is what is sent.
pub mod command {
    /// Open a title.
    pub const LOAD: &str = "load";
    /// Play.
    pub const PLAY: &str = "play";
    /// Pause.
    pub const PAUSE: &str = "pause";
    /// Seek to a second.
    pub const SEEK: &str = "seek";
    /// Playback speed.
    pub const RATE: &str = "rate";
    /// Volume in percent.
    pub const VOLUME: &str = "volume";
    /// Audio delay in milliseconds.
    pub const DELAY: &str = "delay";
    /// Subtitle delay in milliseconds (positive: the text comes later).
    pub const SUBDELAY: &str = "subdelay";
    /// Select an audio track.
    pub const AUDIO: &str = "audio";
    /// Select a subtitle track (`-1` none).
    pub const SUB: &str = "sub";
    /// Fill the surface (crop) or fit it.
    pub const FILL: &str = "fill";
    /// Place the video rectangle.
    pub const PLACE: &str = "place";
    /// Stop.
    pub const STOP: &str = "stop";
    /// Picture-in-picture; the `v` value is one of [`PIP_VALUES`].
    pub const PIP: &str = "pip";
    /// Jump to the live edge.
    pub const LIVEEDGE: &str = "liveedge";
    /// Every command name, in the order of the engine trait.
    pub const ALL: [&str; 15] = [
        LOAD, PLAY, PAUSE, SEEK, RATE, VOLUME, DELAY, SUBDELAY, AUDIO, SUB, FILL, PLACE, STOP, PIP,
        LIVEEDGE,
    ];

    /// `v` of the `pip` command: start.
    pub const PIP_START: &str = "start";
    /// `v` of the `pip` command: stop.
    pub const PIP_STOP: &str = "stop";
    /// `v` of the `pip` command: rebuild or refresh the controller.
    pub const PIP_REFRESH: &str = "refresh";
    /// Every `pip` value.
    pub const PIP_VALUES: [&str; 3] = [PIP_START, PIP_STOP, PIP_REFRESH];
}

/// The live event names (the `e` key) a shell sends for a live load, in one place (`engine.liveEvent` of the core words).
pub mod live_event {
    /// The live window: `start`, `end`, `p` (position), `behind`, all in seconds.
    pub const LIVE: &str = "live";
    /// The source stopped delivering.
    pub const LIVELOST: &str = "livelost";
    /// The playlist ended.
    pub const LIVEENDED: &str = "liveended";
    /// Every live event name.
    pub const ALL: [&str; 3] = [LIVE, LIVELOST, LIVEENDED];
}

/// The wire word of a [`PipCmd`] (explicit, no `Debug` name: renaming a variant must not change the wire).
fn pip_word(c: PipCmd) -> &'static str {
    match c {
        PipCmd::Start => command::PIP_START,
        PipCmd::Stop => command::PIP_STOP,
        PipCmd::Refresh => command::PIP_REFRESH,
    }
}

/// The wire word of a [`ZapProfile`] (explicit, no `Debug` name).
fn zap_word(z: ZapProfile) -> &'static str {
    match z {
        ZapProfile::Fast => "fast",
    }
}

/// The wire word of a [`LiveKind`].
fn live_kind_word(k: LiveKind) -> &'static str {
    match k {
        LiveKind::Hls => "hls",
        LiveKind::Ts => "ts",
    }
}

#[derive(Default)]
struct Inner {
    commands: Vec<String>,
    events: Vec<EngineEvent>,
    hints: DisplayHints,
    stats: VideoStats,
    audio_ids: Vec<i64>,
    subtitle_ids: Vec<i64>,
    position: f64,
}

/// The Rust half of a native engine: queues commands out, parses events in.
#[derive(Default)]
pub struct QueueEngine {
    inner: Mutex<Inner>,
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tracks(v: Option<&Value>) -> Vec<EngineTrack> {
    let Some(Value::Array(list)) = v else {
        return Vec::new();
    };
    list.iter()
        .map(|t| EngineTrack {
            id: t["id"].as_i64().unwrap_or(-1),
            codec: t["codec"].as_str().unwrap_or("").to_owned(),
            language: t["lang"].as_str().map(str::to_owned),
            name: t["name"].as_str().unwrap_or("").to_owned(),
            channels: t["ch"].as_i64().unwrap_or(0),
            is_default: t["def"].as_bool().unwrap_or(false),
            is_forced: t["forced"].as_bool().unwrap_or(false),
        })
        .collect()
}

impl QueueEngine {
    /// A new, empty engine.
    pub fn new() -> QueueEngine {
        QueueEngine::default()
    }

    fn push(&self, v: Value) {
        lock(&self.inner).commands.push(v.to_string());
    }

    /// Takes the queued commands as JSON lines (one per line).
    pub fn take_commands(&self) -> String {
        std::mem::take(&mut lock(&self.inner).commands).join("\n")
    }

    /// Feeds one event line from the native side. Returns `false` when the line is not understood.
    pub fn feed(&self, line: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        let mut s = lock(&self.inner);
        let event = match v["e"].as_str().unwrap_or("") {
            "state" => EngineEvent::State(match v["s"].as_str().unwrap_or("") {
                "idle" => EngineState::Idle,
                "loading" => EngineState::Loading,
                "playing" => EngineState::Playing,
                "paused" => EngineState::Paused,
                "seeking" => EngineState::Seeking,
                "ended" => EngineState::Ended,
                "error" => EngineState::Error {
                    message: v["msg"].as_str().unwrap_or("").to_owned(),
                    kind: v["kind"].as_str().map(str::to_owned),
                },
                _ => return false,
            }),
            "first" => EngineEvent::FirstFrame,
            "clock" => {
                let p = v["p"].as_f64().unwrap_or(0.0);
                s.position = p;
                EngineEvent::Clock {
                    position: p,
                    source_time: p,
                }
            }
            "duration" => EngineEvent::Duration(v["d"].as_f64().unwrap_or(0.0)),
            live_event::LIVE => EngineEvent::Live {
                start: v["start"].as_f64().unwrap_or(0.0),
                end: v["end"].as_f64().unwrap_or(0.0),
                position: v["p"].as_f64().unwrap_or(0.0),
                behind: v["behind"].as_f64().unwrap_or(0.0),
            },
            live_event::LIVELOST => EngineEvent::LiveLost,
            live_event::LIVEENDED => EngineEvent::LiveEnded,
            "size" => {
                let (w, h) = (
                    v["w"].as_f64().unwrap_or(0.0),
                    v["h"].as_f64().unwrap_or(0.0),
                );
                s.hints.size = Some((w as u32, h as u32));
                EngineEvent::VideoSize {
                    width: w,
                    height: h,
                }
            }
            "tracks" => {
                let (audio, subtitles) = (tracks(v.get("audio")), tracks(v.get("sub")));
                s.audio_ids = audio.iter().map(|t| t.id).collect();
                s.subtitle_ids = subtitles.iter().map(|t| t.id).collect();
                EngineEvent::Tracks {
                    audio,
                    subtitles,
                    active_audio: v["aa"].as_i64(),
                    active_subtitle: v["as"].as_i64(),
                }
            }
            "cue" => EngineEvent::Cues(text_cue(v["text"].as_str().unwrap_or(""), s.position)),
            "hints" => {
                s.hints.range = match v["hdr"].as_str().unwrap_or("") {
                    "hdr10" => DynamicRange::Hdr10,
                    "hlg" => DynamicRange::Hlg,
                    "dv" => DynamicRange::DolbyVision,
                    _ => DynamicRange::Sdr,
                };
                s.hints.frame_rate = v["fps"].as_f64().filter(|f| *f > 0.0);
                return true;
            }
            "stats" => {
                s.stats.frames_rendered = v["rendered"].as_u64().unwrap_or(0);
                s.stats.decoder_drops = v["dropped"].as_u64().unwrap_or(0);
                s.stats.hwdec = v["codec"].as_str().unwrap_or("").to_owned();
                return true;
            }
            _ => return false,
        };
        s.events.push(event);
        true
    }
}

impl PlaybackEngine for QueueEngine {
    fn load(&self, r: EngineLoad) {
        let mut line = json!({"c":command::LOAD,"url":r.url,"headers":r.headers,"start":r.start,"audio":r.audio_server_index,
            "sub":r.subtitle_server_index,"software":r.software_decode,"fps_match":r.frame_rate_match,
            "external":r.external_subtitles.iter().map(|e| json!({"url":e.url,"name":e.name,"lang":e.language,"forced":e.is_forced})).collect::<Vec<_>>()});
        // The live fields are additive: a VOD load is byte-identical to before.
        if let (Some(l), Some(map)) = (r.live, line.as_object_mut()) {
            map.insert("live".to_owned(), json!(true));
            map.insert("dvr".to_owned(), json!(l.dvr_seconds));
            map.insert("zap".to_owned(), json!(zap_word(l.zap)));
            map.insert("kind".to_owned(), json!(live_kind_word(l.kind)));
        }
        self.push(line);
    }
    fn play(&self) {
        self.push(json!({"c":command::PLAY}));
    }
    fn pause(&self) {
        self.push(json!({"c":command::PAUSE}));
    }
    fn seek(&self, seconds: f64) {
        self.push(json!({"c":command::SEEK,"s":seconds}));
    }
    fn set_rate(&self, tempo: f32) {
        self.push(json!({"c":command::RATE,"v":tempo}));
    }
    fn set_volume(&self, percent: u8) {
        self.push(json!({"c":command::VOLUME,"v":percent}));
    }
    fn set_audio_delay(&self, milliseconds: i32) {
        self.push(json!({"c":command::DELAY,"ms":milliseconds}));
    }
    fn set_subtitle_delay(&self, milliseconds: i32) {
        self.push(json!({"c":command::SUBDELAY,"ms":milliseconds}));
    }
    fn select_audio(&self, server_index: i32) -> bool {
        let known = lock(&self.inner)
            .audio_ids
            .contains(&i64::from(server_index));
        if known {
            self.push(json!({"c":command::AUDIO,"i":server_index}));
        }
        known
    }
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        if server_index >= 0
            && !lock(&self.inner)
                .subtitle_ids
                .contains(&i64::from(server_index))
        {
            return SubtitleRoute::Unsupported;
        }
        self.push(json!({"c":command::SUB,"i":server_index}));
        SubtitleRoute::Cues
    }
    fn set_fill(&self, on: bool) {
        self.push(json!({"c":command::FILL,"on":on}));
    }
    fn place(&self, rect: Rect) {
        self.push(json!({"c":command::PLACE,"x":rect.x,"y":rect.y,"w":rect.width,"h":rect.height}));
    }
    fn live_edge(&self) {
        self.push(json!({"c":command::LIVEEDGE}));
    }
    fn stop(&self, reset_display: bool) {
        self.push(json!({"c":command::STOP,"reset":reset_display}));
    }
    fn pip(&self, cmd: PipCmd) {
        self.push(json!({"c":command::PIP,"v":pip_word(cmd)}));
    }
}

impl VideoSurface for QueueEngine {
    fn delivery(&self) -> FrameDelivery {
        FrameDelivery::NativeOverlay
    }
    fn place(&self, rect: Rect) {
        PlaybackEngine::place(self, rect);
    }
    fn acquire_frame(&self, _w: u32, _h: u32, _out: &mut FrameBuffer) -> FrameStatus {
        FrameStatus::NotReady
    }
    fn display_hints(&self) -> DisplayHints {
        lock(&self.inner).hints
    }
}

impl SurfaceEngine for QueueEngine {
    fn poll_events(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut lock(&self.inner).events)
    }
    fn stats(&self) -> VideoStats {
        lock(&self.inner).stats.clone()
    }
    fn audio_devices(&self) -> Vec<AudioDevice> {
        Vec::new()
    }
    fn set_audio_device(&self, _id: &str) -> bool {
        false
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            hdr_passthrough: true,
            frame_rate_match: true,
            pip: true,
            audio_devices: false,
            draws_bitmap_subtitles: false,
            audio_passthrough: false,
            exclusive_audio: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_queue_as_json_lines_and_drain() {
        let e = QueueEngine::new();
        e.play();
        e.seek(12.5);
        e.set_volume(40);
        let lines = e.take_commands();
        assert_eq!(lines.lines().count(), 3);
        assert!(lines.contains(r#""c":"seek""#) && lines.contains("12.5"));
        assert_eq!(e.take_commands(), "");
    }

    #[test]
    fn every_command_sent_is_listed_and_every_listed_one_is_sent() {
        use swiftly_rules::buffer_level::BufferLevel;
        let e = QueueEngine::new();
        e.feed(r#"{"e":"tracks","audio":[{"id":1}],"sub":[{"id":2}]}"#);
        PlaybackEngine::load(
            &e,
            EngineLoad {
                url: "u".into(),
                headers: Vec::new(),
                start: None,
                audio_server_index: None,
                subtitle_server_index: -1,
                external_subtitles: Vec::new(),
                software_decode: false,
                buffer_level: BufferLevel::Normal,
                frame_rate_match: false,
                live: None,
            },
        );
        e.play();
        e.pause();
        e.seek(1.0);
        e.set_rate(1.0);
        e.set_volume(50);
        e.set_audio_delay(100);
        e.set_subtitle_delay(-500);
        assert!(e.select_audio(1));
        assert_eq!(e.select_subtitle(2), SubtitleRoute::Cues);
        e.set_fill(true);
        PlaybackEngine::place(
            &e,
            Rect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
        );
        e.live_edge();
        e.stop(false);
        for cmd in [PipCmd::Start, PipCmd::Stop, PipCmd::Refresh] {
            e.pip(cmd);
        }
        let lines: Vec<Value> = e
            .take_commands()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap_or(Value::Null))
            .collect();
        let sent: Vec<&str> = lines.iter().filter_map(|v| v["c"].as_str()).collect();
        for name in command::ALL {
            assert!(
                sent.contains(&name),
                "command {name} is listed but never sent"
            );
        }
        for name in &sent {
            assert!(
                command::ALL.contains(name),
                "command {name} is sent but not listed"
            );
        }
        let pips: Vec<&str> = lines
            .iter()
            .filter(|v| v["c"] == command::PIP)
            .filter_map(|v| v["v"].as_str())
            .collect();
        assert_eq!(pips, command::PIP_VALUES);
    }

    #[test]
    fn events_parse_in_order() {
        let e = QueueEngine::new();
        assert!(e.feed(r#"{"e":"state","s":"loading"}"#));
        assert!(e.feed(r#"{"e":"duration","d":60.0}"#));
        assert!(e.feed(r#"{"e":"first"}"#));
        assert!(
            e.feed(r#"{"e":"tracks","audio":[{"id":1,"codec":"eac3","ch":6}],"sub":[],"aa":1}"#)
        );
        assert!(e.feed(r#"{"e":"state","s":"error","msg":"boom"}"#));
        assert!(!e.feed("garbage"));
        let ev = e.poll_events();
        assert_eq!(ev.len(), 5);
        assert_eq!(ev[0], EngineEvent::State(EngineState::Loading));
        assert!(
            matches!(&ev[3], EngineEvent::Tracks { audio, active_audio: Some(1), .. } if audio[0].channels == 6)
        );
        assert!(e.poll_events().is_empty());
    }

    fn load_of(live: Option<swiftly_playback::engine::LiveLoad>) -> EngineLoad {
        EngineLoad {
            url: "u".into(),
            headers: Vec::new(),
            start: None,
            audio_server_index: None,
            subtitle_server_index: -1,
            external_subtitles: Vec::new(),
            software_decode: false,
            buffer_level: swiftly_rules::buffer_level::BufferLevel::Normal,
            frame_rate_match: false,
            live,
        }
    }

    #[test]
    fn live_load_carries_the_live_fields_and_a_vod_load_does_not() {
        use swiftly_playback::engine::LiveLoad;
        let e = QueueEngine::new();
        PlaybackEngine::load(&e, load_of(None));
        let vod: Value = serde_json::from_str(&e.take_commands()).unwrap_or(Value::Null);
        for key in ["live", "dvr", "zap", "kind"] {
            assert!(vod.get(key).is_none(), "a VOD load must not carry {key}");
        }
        PlaybackEngine::load(
            &e,
            load_of(Some(LiveLoad {
                kind: LiveKind::Hls,
                dvr_seconds: 1800,
                zap: ZapProfile::Fast,
            })),
        );
        let live: Value = serde_json::from_str(&e.take_commands()).unwrap_or(Value::Null);
        assert_eq!(live["live"], true);
        assert_eq!(live["dvr"], 1800);
        assert_eq!(live["zap"], "fast");
        assert_eq!(live["kind"], "hls");
        assert!(live["start"].is_null(), "no start position for live");
    }

    #[test]
    fn live_events_parse_and_live_edge_is_sent() {
        let e = QueueEngine::new();
        assert!(e.feed(r#"{"e":"live","start":0.0,"end":120.0,"p":100.0,"behind":20.0}"#));
        assert!(e.feed(r#"{"e":"livelost"}"#));
        assert!(e.feed(r#"{"e":"liveended"}"#));
        assert_eq!(
            e.poll_events(),
            vec![
                EngineEvent::Live {
                    start: 0.0,
                    end: 120.0,
                    position: 100.0,
                    behind: 20.0
                },
                EngineEvent::LiveLost,
                EngineEvent::LiveEnded
            ]
        );
        e.live_edge();
        assert_eq!(e.take_commands(), r#"{"c":"liveedge"}"#);
        for w in live_event::ALL {
            assert!(e.feed(&format!(r#"{{"e":"{w}"}}"#)), "{w} must parse");
        }
    }

    #[test]
    fn track_selection_checks_the_known_lists() {
        let e = QueueEngine::new();
        assert!(!e.select_audio(3));
        assert_eq!(e.select_subtitle(7), SubtitleRoute::Unsupported);
        assert_eq!(e.select_subtitle(-1), SubtitleRoute::Cues);
        e.feed(r#"{"e":"tracks","audio":[{"id":3}],"sub":[{"id":7}]}"#);
        assert!(e.select_audio(3));
        assert_eq!(e.select_subtitle(7), SubtitleRoute::Cues);
    }

    #[test]
    fn hints_and_stats_do_not_make_events() {
        let e = QueueEngine::new();
        e.feed(r#"{"e":"hints","hdr":"dv","fps":23.976}"#);
        e.feed(r#"{"e":"stats","rendered":100,"dropped":2}"#);
        assert!(e.poll_events().is_empty());
        assert_eq!(e.display_hints().range, DynamicRange::DolbyVision);
        assert_eq!(e.stats().frames_rendered, 100);
        assert_eq!(e.delivery(), FrameDelivery::NativeOverlay);
    }
}
