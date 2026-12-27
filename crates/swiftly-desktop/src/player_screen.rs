//! The Player screen of the shared Rust UI for `touch`, `desktop` and `tv`, drawn from `PlayerVm` parts over a
//! [`VideoSurface`] seam (gate G3 puts libmpv / Media3 behind it; until then [`TestPattern`] draws a test picture).
//! Numbers and behaviour come from the iOS `PlayerScreen` / `TimeRow` / `PlayerMetric`, the Mac key shortcuts and the
//! tvOS `TimeBar`; differences are noted in the code.

use crate::detail_screen::{fill_frame, ins, rgba, txt};
use crate::home::Form;
use crate::player_card::{self, CardLook, CardMotion};
use crate::player_change::{self, Change, Head};
use crate::player_glyphs::Glyphs;
use crate::player_host::{
    EpisodeCardData, EpisodeSource, PlanAsk, Planner, PlayerCalls, SearchState, SeasonRow,
    SwitchState,
};
use crate::player_scrub::{Bar, Scrub, Step};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use swiftly_design::tokens_generated::{color, desktop as dtok};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_layout::{Align, Alignment, Axis};
use swiftly_model::MediaStream;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, PictureMode, PipCmd, PlaybackEngine, Rect, SubtitleRoute,
};
use swiftly_playback::letterbox::{self, LetterboxBars, PictureZoom};
use swiftly_playback::player_state::EngineRequest;
use swiftly_playback::sections::{Art, Segment};
use swiftly_render::{Color, DrawList, LinearGradient, RgbaImage};
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_rules::chapter::Chapter;
use swiftly_rules::delay::Delay;
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::popover::{
    self, Anchor, MenuController, MenuEntry, MenuItem, MenuKey, MenuOutcome,
};
use swiftly_ui::{
    Action, Cx, Env, FadeRole, FocusLook, Motion, NavKey, Node, Paint, ScopeSpec, Ui, UiEvent,
    VideoFrame,
};
use swiftly_vm::{
    ControlsPart, NextEpisode, Nudge, OfferPart, OfferView, Phase, PlayerIntent, PlayerLayer,
    PlayerPrefs, PlayerSpec, PlayerVm, Quality, ReportMessage, Reporter, TracksPart, TransportPart,
};
use swiftly_vm::{SubtitleSearchIntent, SubtitleSearchPhase};

/// Seconds a `notify` line stays (`PlayerScreen.swift:1603-1609`): the core's one hint rule.
pub const NOTICE_SECONDS: f64 = swiftly_vm::HINT_SECONDS;
/// Seconds a line stays under the desktop header (`PlayerScreen.header`).
const HINT_STAYS: f64 = 5.0;
/// Seconds a tap waits for its second (`PlayerScreen.doubleTap`).
pub const DOUBLE_TAP: f64 = 0.26;
/// Seconds a running seek chain waits for the next tap (`PlayerScreen.chainTap`).
pub const CHAIN_TAP: f64 = 0.5;
/// Seconds the primary button stays down on the bare picture before the hold runs the engine at 2x.
pub const HOLD_AFTER: f64 = 0.45;

/// Seconds a "Früher" or "Später" button is held before it repeats, and the pause between two repeats.
const STEP_REPEAT_AFTER: f64 = 0.5;
const STEP_REPEAT_EVERY: f64 = 0.1;

/// A stepper button of "Zeit anpassen" under a pressed pointer.
struct StepHold {
    /// Its action in the box's page.
    act: usize,
    /// When it presses itself next (seconds).
    next: f64,
    /// It has repeated: the release is no press any more.
    fired: bool,
}
/// Seconds the controls stay after the pointer has left the window.
const LEAVE_SECONDS: f64 = 0.7;
/// How far (points) a press on the bare background must travel before it is a window drag and no tap.
const WINDOW_DRAG_SLOP: f32 = 4.0;
/// Pinch thresholds of the Swift `MagnifyGesture`.
pub const PINCH_IN: f64 = 1.15;
/// See [`PINCH_IN`].
pub const PINCH_OUT: f64 = 0.85;
/// Sleep timer choices in minutes (`SleepTimes.values`, from the core).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub const SLEEP_CHOICES: [u32; 5] = {
    let s = swiftly_rules::playback_levels::SLEEP_TIMES;
    [
        s[0] as u32,
        s[1] as u32,
        s[2] as u32,
        s[3] as u32,
        s[4] as u32,
    ]
};
/// Speed choices (`SpeedLevels.values`, from the core).
pub const TEMPOS: [f32; 5] = swiftly_rules::playback_levels::SPEED_VALUES;
/// Quality caps in Mbit/s after "Originalqualität".
/// `Bitrate.levels`; 0 is "Unbegrenzt".
pub const QUALITY_CAPS: [i64; 6] = swiftly_rules::playback_selection::BITRATE_LEVELS;

/// The TV the demo screen can hand a film to (`PlayOutputs.targets`); the live player asks the account's devices.
const DEMO_TARGET: &str = "Wohnzimmer";
/// Seconds the error strip of the group stays (`SharedError`).
const ERROR_SECONDS: f64 = 4.0;
/// The demo season (the made-up player): number, title, minutes, watched share, watched.
// l10n:demo-begin
const DEMO_EPISODES: [(u32, &str, u32, f32, bool); 6] = [
    (1, "Der Hafen", 46, 0.0, true),
    (2, "Die Nachricht", 44, 0.0, true),
    (3, "Nordlicht", 47, 0.3, false),
    (4, "Die Rückkehr", 45, 0.0, false),
    (5, "Schwarzes Eis", 48, 0.0, false),
    (6, "Das Ende der Nacht", 52, 0.0, false),
];
// l10n:demo-end

/// The made-up player's episodes: three seasons, the first six episodes in every one, the third running.
struct DemoEpisodes;

impl crate::player_host::EpisodeSource for DemoEpisodes {
    fn seasons(
        &self,
        _series: &str,
        _hint: Option<&str>,
    ) -> crate::login_screen::Pending<Option<(Vec<SeasonRow>, usize)>> {
        let (tx, rx) = crate::login_screen::Pending::channel();
        let rows = (1..=3)
            .map(|n| SeasonRow {
                id: format!("demo-s{n}"),
                name: swiftly_l10n::t_args("Staffel %lld", &[swiftly_l10n::Arg::Int(i64::from(n))]),
                number: Some(i64::from(n)),
            })
            .collect();
        let _ = tx.send(Some((rows, 0)));
        rx
    }

    fn episodes(
        &self,
        _series: &str,
        _season: &str,
    ) -> crate::login_screen::Pending<Option<Vec<EpisodeCardData>>> {
        let (tx, rx) = crate::login_screen::Pending::channel();
        let cards = DEMO_EPISODES
            .iter()
            .map(|(n, title, minutes, share, watched)| EpisodeCardData {
                // The running one has the demo player's own id.
                id: if *n == 3 {
                    "demo-ep".to_owned()
                } else {
                    format!("demo-e{n}")
                },
                title: (*title).to_owned(),
                number: Some(i64::from(*n)),
                overview: None,
                header: format!("F{n} · {title}"),
                runtime_seconds: Some(f64::from(*minutes) * 60.0),
                stored_seconds: Some(f64::from(*minutes) * 60.0 * f64::from(*share)),
                sub: Some(swiftly_l10n::t_args(
                    "%lld Min.",
                    &[i64::from(*minutes).into()],
                )),
                progress: (*share > 0.0).then_some(*share),
                watched: *watched,
                image: None,
            })
            .collect();
        let _ = tx.send(Some(cards));
        rx
    }

    fn still(&self, _id: &str, _address: Option<&str>) -> player_card::StillSource {
        Arc::new(|| None)
    }
}

/// The seasons on their way: the rows and the index to open on.
type SeasonsWait = crate::login_screen::Pending<Option<(Vec<SeasonRow>, usize)>>;

/// An episode list on its way: the season index it was asked for and the answer.
type CardsWait = (
    usize,
    crate::login_screen::Pending<Option<Vec<EpisodeCardData>>>,
);

/// What the made-up player's overlay says about its made-up file.
fn demo_tech() -> crate::player_host::TechFacts {
    let mut video = stream(0, crate::player_host::STREAM_VIDEO, "", "h264");
    video.width = Some(1920);
    video.height = Some(1080);
    let mut audio = stream(1, crate::player_host::STREAM_AUDIO, "ger", "eac3");
    audio.channels = Some(6);
    crate::player_host::TechFacts {
        delivery: swiftly_l10n::tr("Direct Play").to_owned(),
        good: true,
        video: Some(video),
        audios: vec![audio],
        subtitles: Vec::new(),
        container: Some("mkv".to_owned()),
        size: Some(2_100_000_000),
        reason: None,
    }
}

/// A shared frame surface as the seam type.
struct RcSurface(Rc<crate::frame_surface::FrameSurface>);

impl VideoSurface for RcSurface {
    fn node(&self, w: f32, h: f32, fill: bool, position: f64) -> Node {
        self.0.node(w, h, fill, position)
    }
}

// ---- the seam ----------------------------------------------------------------------------------------------------

/// Where the picture comes from. The real one hands the rect to libmpv / Media3 (`PlaybackEngine::place`) and draws
/// nothing; the placeholder draws a test picture so frames can be compared.
pub trait VideoSurface {
    /// The node that fills the screen under the UI; `fill` crops instead of fitting.
    fn node(&self, w: f32, h: f32, fill: bool, position: f64) -> Node;
}

/// A colour-bar test picture with a slow gradient so a seek is visible.
pub struct TestPattern;

impl VideoSurface for TestPattern {
    fn node(&self, w: f32, h: f32, _fill: bool, position: f64) -> Node {
        let shift = ((position / 600.0).fract() as f32).clamp(0.0, 1.0);
        let a = Color::new(0.10 + 0.2 * shift, 0.18, 0.34, 1.0);
        let b = Color::new(0.04, 0.30 - 0.1 * shift, 0.30, 1.0);
        let base = Node::rect(a, 0.0).paint(Paint::Linear {
            gradient: LinearGradient {
                start: a,
                end: b,
                from: [0.0, 0.0],
                to: [1.0, 1.0],
            },
            radius: 0.0,
        });
        let bars: Vec<Node> = [
            (0.9, 0.9, 0.9),
            (0.9, 0.9, 0.1),
            (0.1, 0.8, 0.8),
            (0.1, 0.8, 0.1),
            (0.8, 0.1, 0.8),
            (0.8, 0.1, 0.1),
            (0.1, 0.1, 0.8),
        ]
        .iter()
        .map(|&(r, g, bl)| {
            Node::rect(Color::new(r, g, bl, 1.0), 0.0).frame(
                Some(w / 7.0),
                Some(h * 0.18),
                Alignment::CENTER,
            )
        })
        .collect();
        let band = Node::hstack(Align::Start, Some(0.0), bars);
        Node::zstack(
            Alignment::TOP_LEADING,
            vec![
                base.frame(Some(w), Some(h), Alignment::CENTER),
                band.padding(ins(h * 0.3, 0.0, 0.0, 0.0)),
            ],
        )
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
    }
}

// ---- the fake engine ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct Sim {
    playing: bool,
    position: f64,
    rate: f32,
    changed: Option<bool>,
    sought: bool,
    calls: Vec<String>,
}

/// Any engine behind the player view model (the made-up one or libmpv).
pub struct DynEngine(pub Arc<dyn PlaybackEngine>);

impl PlaybackEngine for DynEngine {
    fn live_edge(&self) {
        self.0.live_edge();
    }
    fn load(&self, request: EngineLoad) {
        self.0.load(request);
    }
    fn play(&self) {
        self.0.play();
    }
    fn pause(&self) {
        self.0.pause();
    }
    fn seek(&self, seconds: f64) {
        self.0.seek(seconds);
    }
    fn set_rate(&self, tempo: f32) {
        crate::script::trace(&format!("engine-rate {tempo}"));
        self.0.set_rate(tempo);
    }
    fn set_volume(&self, percent: u8) {
        self.0.set_volume(percent);
    }
    fn set_audio_delay(&self, milliseconds: i32) {
        self.0.set_audio_delay(milliseconds);
    }
    fn select_audio(&self, server_index: i32) -> bool {
        self.0.select_audio(server_index)
    }
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        self.0.select_subtitle(server_index)
    }
    fn set_subtitle_delay(&self, milliseconds: i32) {
        self.0.set_subtitle_delay(milliseconds);
    }
    fn set_subtitle_style(&self, style: &swiftly_playback::engine::SubtitleTextStyle) {
        self.0.set_subtitle_style(style);
    }
    fn set_audio_output(&self, mode: &swiftly_playback::decoder_choice::AudioOutputMode) {
        self.0.set_audio_output(mode);
    }
    fn set_fill(&self, on: bool) {
        self.0.set_fill(on);
    }
    fn set_picture(&self, mode: PictureMode) {
        self.0.set_picture(mode);
    }
    fn place(&self, rect: Rect) {
        self.0.place(rect);
    }
    fn stop(&self, reset_display: bool) {
        self.0.stop(reset_display);
    }
    fn pip(&self, command: PipCmd) {
        self.0.pip(command);
    }
}

/// Any reporter behind the player view model.
pub struct DynReporter(pub Arc<dyn Reporter>);

impl Reporter for DynReporter {
    fn report(&self, message: ReportMessage) {
        self.0.report(message);
    }
    fn report_acked(&self, message: ReportMessage, on_outcome: swiftly_vm::OutcomeFn) {
        self.0.report_acked(message, on_outcome);
    }
}

/// Answer of [`LiveEngine::shared_frame`].
pub enum SharedPoll {
    /// This engine hands out CPU frames ([`LiveEngine::frame_swap`]).
    Unsupported,
    /// No new frame since the last call.
    Nothing,
    /// A new frame; the host knows the type inside.
    Frame(Box<dyn std::any::Any>),
}

/// What a real engine adds to the screen: events to pull and frames to draw.
pub trait LiveEngine: Send + Sync {
    /// Engine events since the last call.
    fn events(&self) -> Vec<EngineEvent>;
    /// Hands the newest frame (scaled to fit the box) to `sink` when a new one is there.
    fn frame(&self, max_w: u32, max_h: u32, sink: &mut dyn FnMut(u32, u32, &[u8]));
    /// The size of the picture in the file, when the engine knows it (the GPU path never asks for more).
    fn source_size(&self) -> Option<(u32, u32)> {
        None
    }
    /// The black bars burnt into the title that "Zoomen" cuts away; `None` in the other formats and while none are known.
    fn letterbox(&self) -> Option<LetterboxBars> {
        None
    }
    /// One line about the video path for the live traces (path, decoder, drops, draw times); `None` = nothing to say.
    fn stats_line(&self) -> Option<String> {
        None
    }
    /// Whether the engine wakes the host when a frame or an event is ready. The host then redraws on wake-ups instead of
    /// at every vsync while the picture runs (a 24 fps film does not need 144 redraws a second).
    fn wake_driven(&self) -> bool {
        false
    }
    /// The GPU way: the newest frame as a buffer that lives on the GPU (what the host's renderer samples), scaled to fit
    /// the box. Never waits for a frame. An engine that draws into CPU buffers answers [`SharedPoll::Unsupported`].
    fn shared_frame(&self, _max_w: u32, _max_h: u32) -> SharedPoll {
        SharedPoll::Unsupported
    }
    /// Like [`LiveEngine::frame`], but swaps the finished frame into `out` (`true` when a new one is there), so a
    /// 4K frame is never copied. The default copies.
    fn frame_swap(&self, max_w: u32, max_h: u32, out: &mut swiftly_ui::VideoFrame) -> bool {
        let mut got = false;
        self.frame(max_w, max_h, &mut |w, h, rgba| {
            out.w = w;
            out.h = h;
            out.rgba.clear();
            out.rgba.extend_from_slice(rgba);
            got = true;
        });
        got
    }
}

/// How far "Zoomen" enlarges the title in a window of this size; [`PictureZoom::NONE`] in the other formats.
fn picture_zoom(engine: &dyn LiveEngine, window: (f32, f32)) -> PictureZoom {
    match (engine.letterbox(), engine.source_size()) {
        (Some(bars), Some((w, h))) => letterbox::zoom(
            (f64::from(w), f64::from(h)),
            (f64::from(window.0), f64::from(window.1)),
            bars,
        ),
        _ => PictureZoom::NONE,
    }
}

/// The biggest frame worth asking the engine for when the host draws the video on the GPU: the source resolution, or
/// the window when that is smaller (the layer scales a frame that is smaller than the window; one that is bigger
/// would be thrown away). Fit asks for a box the picture fits into; fill asks for the part of the source the window
/// shows, at source scale. Never above the GPU's texture limit.
pub fn gpu_frame_box(
    window: (u32, u32),
    source: Option<(u32, u32)>,
    fill: bool,
    max_side: u32,
) -> (u32, u32) {
    let (ww, wh) = (window.0.max(2), window.1.max(2));
    let (bw, bh) = match source {
        None => (ww, wh),
        Some((sw, sh)) if fill => {
            // The window's aspect, as large as the source allows (but not above the window).
            let k = (sw as f32 / ww as f32).min(sh as f32 / wh as f32).min(1.0);
            (
                (ww as f32 * k).round() as u32,
                (wh as f32 * k).round() as u32,
            )
        }
        Some((sw, sh)) => (ww.min(sw), wh.min(sh)),
    };
    let k = (max_side as f32 / bw.max(bh) as f32).min(1.0);
    (
        ((bw as f32 * k) as u32).max(2),
        ((bh as f32 * k) as u32).max(2),
    )
}

/// An engine that plays a made-up file: it keeps a clock and answers commands, so the UI can run without libmpv.
#[derive(Default)]
pub struct SimEngine {
    sim: Mutex<Sim>,
}

impl SimEngine {
    fn with<R>(&self, f: impl FnOnce(&mut Sim) -> R) -> R {
        f(&mut self.sim.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// The commands the UI sent, as readable lines (tests).
    pub fn calls(&self) -> Vec<String> {
        self.with(|s| s.calls.clone())
    }
}

impl PlaybackEngine for SimEngine {
    fn live_edge(&self) {
        self.with(|s| s.calls.push("live-edge".into()));
    }
    fn load(&self, request: EngineLoad) {
        self.with(|s| s.calls.push(format!("load {:?}", request.start)));
    }
    fn play(&self) {
        self.with(|s| {
            s.playing = true;
            s.changed = Some(true);
            s.calls.push("play".into());
        });
    }
    fn pause(&self) {
        self.with(|s| {
            s.playing = false;
            s.changed = Some(false);
            s.calls.push("pause".into());
        });
    }
    fn seek(&self, seconds: f64) {
        self.with(|s| {
            s.position = seconds;
            s.sought = true;
            s.calls.push(format!("seek {seconds:.0}"));
        });
    }
    fn set_rate(&self, tempo: f32) {
        self.with(|s| {
            s.rate = tempo;
            s.calls.push(format!("rate {tempo}"));
        });
    }
    fn set_volume(&self, percent: u8) {
        self.with(|s| s.calls.push(format!("volume {percent}")));
    }
    fn set_audio_delay(&self, milliseconds: i32) {
        self.with(|s| s.calls.push(format!("audio-delay {milliseconds}")));
    }
    fn select_audio(&self, server_index: i32) -> bool {
        self.with(|s| s.calls.push(format!("audio {server_index}")));
        true
    }
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute {
        self.with(|s| s.calls.push(format!("subtitle {server_index}")));
        SubtitleRoute::Cues
    }
    fn set_fill(&self, on: bool) {
        self.with(|s| s.calls.push(format!("fill {on}")));
    }
    fn set_picture(&self, mode: PictureMode) {
        self.set_fill(mode == PictureMode::Fill);
        if mode == PictureMode::Zoom {
            self.with(|s| s.calls.push("picture zoom".into()));
        }
    }
    fn place(&self, _rect: Rect) {}
    fn stop(&self, _reset_display: bool) {
        self.with(|s| s.calls.push("stop".into()));
    }
    fn pip(&self, command: PipCmd) {
        self.with(|s| s.calls.push(format!("pip {command:?}")));
    }
}

/// Drops every report (the demo has no server).
pub struct NoReports;
impl Reporter for NoReports {
    fn report(&self, _message: ReportMessage) {}
}

/// The words of the track labels: the core's built-in language table in the interface language (the desktop has
/// no system call for language names; the table holds the ISO 639 names of the app languages).
fn words() -> swiftly_vm::LabelWords {
    swiftly_vm::LabelWords::new(swiftly_l10n::current_locale())
}

/// The interface language for the core's menu rows ("0,75×" or "0.75×", "+0,5 s" or "+0,5 с").
fn menu_language() -> String {
    swiftly_l10n::current_locale().language().to_owned()
}

fn stream(index: i64, kind: &str, language: &str, codec: &str) -> MediaStream {
    MediaStream {
        index: Some(index),
        type_: Some(kind.into()),
        language: Some(language.into()),
        codec: Some(codec.into()),
        channels: (kind == crate::player_host::STREAM_AUDIO).then_some(6),
        ..MediaStream::default()
    }
}

/// What the demo plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerScenario {
    /// A running episode with intro, chapters, trickplay and a next episode.
    Playing,
    /// The start fails (the screen with its two buttons).
    Failed,
    /// Like `Playing`, with a file that carries many audio and subtitle tracks (the menu box scrolls).
    ManyTracks,
    /// A live channel: no length, a seekable window instead, no next title.
    LiveChannel,
}

/// Total length of the made-up episode in seconds.
pub const DURATION: f64 = 2700.0;

fn spec() -> PlayerSpec {
    PlayerSpec {
        item_id: "demo-ep".into(),
        title: "Nordlicht".into(),
        plan: ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: PlayMethod::DirectPlay,
        },
        request: EngineRequest {
            item_id: "demo-ep".into(),
            streams: vec![
                stream(1, crate::player_host::STREAM_AUDIO, "deu", "eac3"),
                stream(2, crate::player_host::STREAM_AUDIO, "eng", "ac3"),
                stream(3, "Subtitle", "deu", "subrip"),
                stream(4, "Subtitle", "eng", "subrip"),
            ],
            runtime: DURATION,
            subtitle_files: Vec::new(),
            url: "demo://nordlicht".into(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: 0.0,
        audio_index: Some(1),
        subtitle_index: -1,
        next: Some(NextEpisode {
            id: "demo-ep2".into(),
            // l10n:demo (made-up episode of the `--demo` player)
            title: "Die Rückkehr".into(),
        }),
        series_id: Some("demo-series".into()),
        track_title: None,
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    }
}

// ---- parts for the view ------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
struct Params {
    scene_cast: Vec<(String, Option<String>, Option<swiftly_ui::ImageId>, Option<String>, Option<String>)>,
    xray_placeholder_alpha: f32,
    xray_available: bool,
    xray_open: bool,
    xray_fraction: f32,
    xray_preparing: bool,
    xray_refreshing: bool,
    xray_has_scene: bool,
    xray_has_ready: bool,
    xray_has_full: bool,
    xray_full_mode: bool,
    xray_quality_preview: Option<bool>,
    xray_scan_available: bool,
    xray_scan_confirm: Option<swiftly_playback::xray::FullScanLimits>,
    xray_scan_busy: bool,
    xray_scan_feedback: Option<swiftly_playback::xray::FullScanOutcome>,
    preview_img: Option<swiftly_ui::ImageId>,
    chapter_images: Vec<(usize, swiftly_ui::ImageId)>,
    /// The title's blurred picture under the start veil's ring, and its opacity (desktop).
    backdrop: Option<(swiftly_ui::ImageId, f32)>,
    t: TransportPart,
    c: ControlsPart,
    tracks: TracksPart,
    /// The speed and subtitle-offset rows, as the core builds them (`PlayerVm::menu`).
    player_menu: swiftly_vm::PlayerMenu,
    offer: OfferPart,
    /// What the offer pill of the desktop says and how far its countdown has run; it stays while the pill fades out.
    offer_last: Option<(String, Option<f64>)>,
    /// Another title is on its way (`switches`).
    switching: bool,
    /// Its ring turns in the middle: nothing else covers the change.
    switch_ring: bool,
    /// The change of titles: scale of the picture, black over it, and whether the header names the new title by itself.
    change: (f32, f32),
    head_flash: Head,
    title: String,
    meta: String,
    /// The episodes layer and its button exist.
    episodes: bool,
    /// The delivery is a transcode: a warning line under the meta.
    transcode: bool,
    chapters: Vec<(f64, String)>,
    /// The chapter list as the core builds it (`PlayerVm::chapters`): the rail button and the panel come from it.
    chapter_list: swiftly_vm::ChaptersPart,
    marks: Vec<f64>,
    spin: u8,
    /// Turns of the Mac loader (`loader_turn`).
    turn: f32,
    focus: u64,
    fill: bool,
    muted: bool,
    volume: i32,
    tech: bool,
    /// Where the picture is on screen (x, y, width, height in points, `subtitle_style::visible_picture`); `None` = it
    /// fills the window. The lines the app draws are measured from it.
    picture: Option<(f32, f32, f32, f32)>,
    /// The stored subtitle look for the lines the app draws itself.
    sub_style: Option<swiftly_playback::engine::SubtitleTextStyle>,
    /// The look itself, for the example beside the Aussehen page of the sheet.
    sub_look: swiftly_support::subtitle::SubtitleLook,
    /// The server can search subtitles: the Subtitles column offers "Untertitel suchen …".
    search_offered: bool,
    /// The search panel of the open Tracks layer, as the core made it (`None`: the layer shows its columns).
    search: Option<Arc<swiftly_vm::SubtitleSearchPart>>,
    /// The overlay's delivery word (accent when good) and its file lines.
    tech_head: Option<(String, bool)>,
    /// The first transcode reason in words, under the delivery word (`TechBadge`).
    tech_reason: Option<String>,
    tech_rows: Vec<(String, String)>,
    /// The handover menu is open (desktop).
    menu: bool,
    /// The open menu box under the capsule (desktop) and its rows from the core's menus.
    pm: Option<(crate::player_menu_box::Pm, crate::player_menu_box::Page)>,
    /// The film runs in the small window: the big picture shows the hint (`smallerHint`).
    small: bool,
    /// The season names of the picker, the cards of the chosen season, the running one among them and their pictures.
    season_names: Vec<String>,
    cards: Vec<EpisodeCardData>,
    current_card: Option<usize>,
    card_imgs: Vec<Option<(swiftly_ui::ImageId, f32)>>,
    /// Scroll offset of the episode strip (the arrows show from it).
    strip_x: f32,
    /// The window is in real fullscreen (the rail button swaps its glyph).
    fullscreen: bool,
    /// The volume compartment is out (hover, drag or a key press, desktop).
    vol_open: bool,
    /// The pointer rests on the scrubber at this position in seconds (hover preview, desktop).
    hover_pos: Option<f64>,
    /// "Endet um HH:mm" instead of the remaining time (setting), desktop.
    ends: Option<String>,
    /// A channel's remaining time as the core words it ("Noch 12 Min."); a channel has no timeline.
    live_note: Option<String>,
    /// The programme on air: its start and end as clock times, and how far it is (0 to 1).
    live_span: Option<(String, String, f32)>,
    /// The in-player channel list while it is out, and the digits being typed (Live TV).
    channels: Option<crate::live_tv::LiveShell>,
    typing: Option<String>,
    /// The row of the channel list the arrow keys are on.
    channel_lit: Option<usize>,
    /// Where each row of the channel sheet begins and the last one ends (desktop), and the rows that are built: from, to.
    channel_tops: std::sync::Arc<Vec<f32>>,
    channel_built: (usize, usize),
    /// Why the channel does not start (Live TV).
    live_failure: Option<crate::live_tv::LiveFailure>,
    /// The open anchored menu (handover, season list); the overlay is drawn from it.
    menu_c: MenuController,
    /// The next-episode card: its look now, and what it says (title, share, seconds left, episode code).
    card: CardLook,
    card_data: Option<(String, f64, i64, String)>,
    /// The episode picture of the card and its opacity (None: the gradient stays).
    card_img: Option<(swiftly_ui::ImageId, f32)>,
    /// Scale of the back and forward glyphs (bounce after a seek).
    bounce: (f32, f32),
    /// The group the player sits in: its name and "mit A und B" (`SharedModel.group`, `withWhom`).
    group: Option<(String, String)>,
    /// Everyone in the group, as the server names them.
    participants: Vec<String>,
    /// The latest event of the group, shown at the top for a moment.
    event: Option<crate::together::EventLine>,
    /// What went wrong with the group, shown above the scrubber.
    group_error: Option<String>,
    /// The devices the film can be handed to: id and name (`PlayOutputs.targets`).
    targets: Vec<(String, String)>,
}

struct Metrics {
    form: Form,
    edge: f32,
    top: f32,
    bottom: f32,
    title: f32,
    meta: f32,
    time: f32,
    button: f32,
    glyph: f32,
    bar_h: f32,
    slider_top: f32,
    huge: f32,
    large: f32,
    gap: f32,
    left_w: f32,
    right_w: f32,
    pill_h: f32,
    pill_text: f32,
    over_bar: f32,
    preview_w: f32,
    row_h: f32,
    sub: f32,
    /// Top of the rail buttons (desktop: the circles, 32).
    rail_top: f32,
    /// Hit boxes of the skip and play buttons (desktop 48 and 60).
    skip_box: f32,
    play_box: f32,
    /// Space between the time labels and the slider.
    bar_gap: f32,
}

fn metrics(env: &Env) -> Metrics {
    let pad = env.idiom == swiftly_ui::Idiom::Pad;
    match Form::of(env.idiom) {
        Form::Tv => Metrics {
            form: Form::Tv,
            edge: 80.0,
            top: 60.0,
            bottom: 90.0,
            title: 56.0,
            meta: 24.0,
            time: 26.0,
            button: 88.0,
            glyph: 44.0,
            bar_h: 32.0,
            slider_top: 0.0,
            huge: 0.0,
            large: 0.0,
            gap: dtok::SPACE_SM,
            left_w: 110.0,
            right_w: 130.0,
            pill_h: 76.0,
            pill_text: 28.0,
            over_bar: 28.0,
            preview_w: 360.0,
            row_h: 72.0,
            sub: 40.0,
            rail_top: 60.0,
            skip_box: 96.0,
            play_box: 116.0,
            bar_gap: 14.0,
        },
        // Reference is now Catalyst build 61 (`PlayerScreen.swift`, `PlayerBar.swift`; the player cover is outside `MacScale`, so it
        // is drawn 1:1): page 20 (`PlayerMetric.page`), the circles 40 at top 32, the time row's centre 96 over the bottom edge,
        // the pills 40 high with 30 under them, the transport of `SwiftlyPlayerTheme.transport(.pad)` (skip 30 in a 46 box,
        // play 48 in a 78 box, gap 52).
        Form::Desktop => Metrics {
            form: Form::Desktop,
            edge: 20.0,
            top: 32.0,
            bottom: 74.0,
            title: 24.0,
            meta: 15.0,
            time: 13.0,
            button: 40.0,
            glyph: 20.0,
            bar_h: 44.0,
            slider_top: 16.0,
            huge: 48.0,
            large: 30.0,
            gap: 52.0,
            left_w: 56.0,
            right_w: 64.0,
            pill_h: 40.0,
            pill_text: 15.0,
            over_bar: 12.0,
            preview_w: 160.0,
            row_h: 34.0,
            sub: 22.0,
            rail_top: 32.0,
            skip_box: 46.0,
            play_box: 78.0,
            bar_gap: 14.0,
        },
        form => {
            let narrow = env.idiom == swiftly_ui::Idiom::Phone;
            let wide = pad || form == Form::Desktop;
            Metrics {
                form,
                edge: if wide { 28.0 } else { 18.0 },
                top: (if wide { 24.0 } else { 16.0 }) + env.safe.top,
                bottom: (if wide { 22.0 } else { 0.0 }) + env.safe.bottom,
                title: 20.0,
                meta: 12.0,
                time: 13.0,
                button: 44.0,
                glyph: if wide { 21.0 } else { 19.0 },
                bar_h: 44.0,
                slider_top: 16.0,
                huge: if narrow { 36.0 } else { 48.0 },
                large: if narrow { 24.0 } else { 30.0 },
                gap: if narrow { 34.0 } else { 52.0 },
                left_w: 48.0,
                right_w: 62.0,
                pill_h: 40.0,
                pill_text: 15.0,
                over_bar: 20.0,
                preview_w: if wide { 200.0 } else { 160.0 },
                row_h: 48.0,
                sub: 17.0,
                rail_top: (if wide { 24.0 } else { 16.0 }) + env.safe.top,
                skip_box: 52.0,
                play_box: if narrow { 64.0 } else { 76.0 },
                bar_gap: 14.0,
            }
        }
    }
}

/// Widths of the elapsed and the remaining label. The Catalyst `TimeStrip` passes a reserve to `SwiftlyPlayerTimeRow` (the widest
/// text, every digit an 8), 13 semibold tabular; the other forms keep their fixed columns.
fn time_widths(cx: &Cx, env: &Env, t: &TransportPart, ends: Option<&str>) -> (f32, f32) {
    let m = metrics(env);
    if m.form != Form::Desktop {
        return (
            m.left_w,
            m.right_w + if ends.is_some() { 40.0 } else { 0.0 },
        );
    }
    // Catalyst (`TimeStrip`): one fixed room per label, the widest text with every digit as 8 (`PlayerTimeReserve`), so the bar
    // ends sit at the same place whatever the time says; the end time keeps its natural width.
    let _ = t;
    let style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: m.time,
        weight: 600,
        tracking: 0.11,
        ..base()
    })
    .onest()
    .with_tabular();
    let w = |s: &str| {
        cx.measure_text(s, &style, Some(1), swiftly_layout::Proposal::NIL)
            .w
    };
    let right = match ends {
        Some(at) => w(&swiftly_l10n::t_args(
            "Endet um %@",
            &[at.to_string().into()],
        )),
        None => w("\u{2212}88:88:88"),
    };
    (w("88:88:88"), right)
}

/// Left edge and width of the bar in window points, for the label widths of [`time_widths`].
fn bar_span(env: &Env, labels: (f32, f32)) -> (f32, f32) {
    let m = metrics(env);
    let x = m.edge + labels.0 + m.bar_gap;
    (
        x,
        (env.size.w - 2.0 * m.edge - labels.0 - labels.1 - 2.0 * m.bar_gap).max(40.0),
    )
}

/// Top and height of the scrubber hit area in window points.
fn bar_hit(env: &Env) -> (f32, f32) {
    let m = metrics(env);
    let bottom = env.size.h - m.bottom;
    (bottom - m.bar_h - m.slider_top, m.bar_h + m.slider_top)
}

/// "m:ss" or "h:mm:ss" (`PlayTime.text`).
pub fn play_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The seek bar's `(position, length)` in seconds: a film's own, a channel's place inside its seekable window.
fn bar_range(t: &TransportPart) -> (f64, f64) {
    match &t.live {
        Some(l) => (
            (l.window_secs - l.behind).clamp(0.0, l.window_secs),
            l.window_secs,
        ),
        None => (t.position, t.duration),
    }
}

/// The text on the right of the seek bar: the time left of a film; for a channel "Live" at the edge, else how far
/// behind it the viewer is.
fn right_label(t: &TransportPart) -> String {
    match &t.live {
        Some(l) if l.behind < 1.0 => swiftly_l10n::tr("Live").to_owned(),
        Some(l) => format!("−{}", play_time(l.behind)),
        None => format!("−{}", play_time((t.duration - t.position).max(0.0))),
    }
}

// ---- the view ----------------------------------------------------------------------------------------------------

struct Ctx<'a> {
    m: Metrics,
    env: &'a Env,
    cx: &'a Cx,
    g: &'a Glyphs,
    p: &'a Params,
    tv: bool,
    live: bool,
    surface: &'a dyn VideoSurface,
}

fn white() -> Color {
    color(color::TEXT_PRIMARY)
}

/// Text and symbols on glass (`textOnGlass`): pure white.
const ON_GLASS: Color = Color::WHITE;

/// A control: tappable (and focusable on tv) only while the controls are up, so a faded-out button catches nothing.
fn act(c: &Ctx<'_>, n: Node, on: bool, key: &str, action: &str) -> Node {
    let n = n.key(key);
    if !on {
        return n;
    }
    let name = match action {
        "toggle" if matches!(c.p.t.phase, Phase::Playing) => swiftly_l10n::tr("Pause").to_owned(),
        "toggle" => swiftly_l10n::tr("Wiedergabe").to_owned(),
        "back" => swiftly_l10n::plural("%lld Sekunden zurück", c.p.c.jump_seconds.0, &[]),
        "fwd" => swiftly_l10n::plural("%lld Sekunden vor", c.p.c.jump_seconds.1, &[]),
        "tracks" => swiftly_l10n::tr("Untertitel & Ton").to_owned(),
        "fullscreen" if c.p.fullscreen => swiftly_l10n::tr("Vollbild verlassen").to_owned(),
        "fullscreen" => swiftly_l10n::tr("Vollbild").to_owned(),
        "mute" if c.p.muted || c.p.volume <= 0 => swiftly_l10n::tr("Ton an").to_owned(),
        "mute" => swiftly_l10n::tr("Ton aus").to_owned(),
        "folgen" if !c.p.episodes => swiftly_l10n::t("Kapitel"),
        "episodes" | "folgen" => swiftly_l10n::tr("Folgen").to_owned(),
        "channels" => swiftly_l10n::tr("Sender").to_owned(),
        "chapters" => swiftly_l10n::t("Kapitel"),
        "settings" => swiftly_l10n::tr("Einstellungen").to_owned(),
        "xray" => "X-Ray".to_owned(), // l10n:keep (plugin name)
        "xray-mode-full" => swiftly_l10n::tr("Gesamte Besetzung").to_owned(),
        "xray-mode-scene" => swiftly_l10n::tr("Diese Szene").to_owned(),
        "xray-scan" => swiftly_l10n::tr("Scan in voller Qualität").to_owned(),
        "xray-scan-confirm" => swiftly_l10n::tr("Scan starten").to_owned(),
        "xray-scan-cancel" => swiftly_l10n::tr("Abbrechen").to_owned(),
        "handover" => swiftly_l10n::tr("Auf anderem Gerät fortsetzen").to_owned(),
        "close" => swiftly_l10n::tr("Player schließen").to_owned(),
        "layer-close" | "fail-close" => swiftly_l10n::tr("Schließen").to_owned(),
        other => other.to_owned(),
    };
    let n = n
        .a11y_label(swiftly_ui::a11y::Role::Button, name)
        .on_tap(Action::from(action));
    if c.tv {
        n.focusable(focus_id(key), Some(FocusLook::tile(12.0)))
    } else {
        n
    }
}

fn label(c: &Ctx<'_>, s: &str, size: f32, w: u16, col: swiftly_design::Colour) -> Node {
    let base = swiftly_design::TextStyle {
        size,
        weight: w,
        ..base()
    };
    txt(c.cx, s, base, col, Some(1))
}

/// The width a one-line label takes at its natural size (what the Mac reads from its layout).
fn label_width(c: &Ctx<'_>, s: &str, size: f32, w: u16) -> f32 {
    text_width(c.cx, s, size, w)
}

fn text_width(cx: &Cx, s: &str, size: f32, w: u16) -> f32 {
    let style = swiftly_design::TextStyle {
        size,
        weight: w,
        ..base()
    };
    cx.measure_text(
        s,
        &swiftly_text::TextStyle::from(style),
        Some(1),
        swiftly_layout::Proposal::NIL,
    )
    .w
}

/// A time or clock label: tabular figures, so the digits stay put while the time runs.
fn time_label(c: &Ctx<'_>, s: &str, size: f32, w: u16, col: swiftly_design::Colour) -> Node {
    let base = swiftly_design::TextStyle {
        size,
        weight: w,
        ..base()
    };
    crate::home::tabular_text(c.cx, s, base, col, Some(1), swiftly_text::Align::Start)
}

fn icon_button(c: &Ctx<'_>, glyph: &'static str, key: &str, action: &str, on: bool) -> Node {
    let m = &c.m;
    let g = c.g.node(glyph, m.glyph, white());
    let n = g.frame(Some(m.button), Some(m.button), Alignment::CENTER);
    let n = if c.tv {
        n.background(
            Node::rect(color(color::BORDER_HAIRLINE), m.button / 2.0),
            Alignment::CENTER,
        )
    } else {
        n
    };
    act(c, n, on, key, action)
}

/// The volume drop-down hangs under the speaker half of the menu capsule: a glass pill as wide as the half.
const VOL_TRACK: f32 = 88.0;
const VOL_INSET: f32 = 6.0;
const VOL_PAD_TOP: f32 = 10.0;
const VOL_LABEL_GAP: f32 = 6.0;
const VOL_LABEL_H: f32 = 14.0;
const VOL_PAD_BOTTOM: f32 = 8.0;
const VOL_PANEL_H: f32 = VOL_PAD_TOP + VOL_TRACK + VOL_LABEL_GAP + VOL_LABEL_H + VOL_PAD_BOTTOM;
/// Gap between the capsule and the drop-down.
const VOL_GAP: f32 = 4.0;

/// Which optional halves the menu capsule shows (they move the halves left of the speaker).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct RailExtras {
    /// "Kapitel": the title has chapters.
    chapters: bool,
    /// "Folgen": an episode of a series.
    episodes: bool,
    /// The handover (there are targets and no group).
    handover: bool,
}

/// Number of halves of the menu capsule without the speaker: Folgen (episodes or chapters), Ton und Untertitel,
/// Einstellungen, and Übergeben when offered.
fn capsule_halves(extras: RailExtras) -> usize {
    2 + usize::from(extras.chapters || extras.episodes) + usize::from(extras.handover)
}

/// The speaker half: the last half of the desktop menu capsule.
fn vol_half(env: &Env, extras: RailExtras) -> swiftly_layout::Rect {
    let s = capsule_slots(env, extras, false);
    s.halves[s.halves.len() - 1]
}

/// The drop-down under the speaker half (window points).
fn vol_panel(env: &Env, extras: RailExtras) -> swiftly_layout::Rect {
    if metrics(env).form == Form::Desktop {
        // Catalyst has no volume compartment (the system sets the volume): a panel nobody can hit.
        return swiftly_layout::Rect::new(-10.0, -10.0, 0.0, 0.0);
    }
    let h = vol_half(env, extras);
    swiftly_layout::Rect::new(h.x, h.y + h.h + VOL_GAP, h.w, VOL_PANEL_H)
}

/// The rectangle (x0, y0, x1, y1) in which the pointer keeps the drop-down out: the speaker half, and while it is out
/// the gap and the drop-down below it (so the pointer can travel down to the slider).
fn vol_zone(env: &Env, extras: RailExtras, open: bool) -> (f32, f32, f32, f32) {
    if metrics(env).form == Form::Desktop {
        return (-10.0, -10.0, -10.0, -10.0);
    }
    let h = vol_half(env, extras);
    let bottom = if open {
        vol_panel(env, extras).y + VOL_PANEL_H
    } else {
        h.y + h.h
    };
    (h.x, h.y, h.x + h.w, bottom)
}

/// The Mac player's tooltip text with a key (`TipIconEntry(key:)`): label, then the key in grey (`draw_key_tooltip`).
pub(crate) fn keyed(label: &str, key: &str) -> String {
    format!("{label}{}{key}", swiftly_ui::feel::TOOLTIP_KEY_SEP)
}

/// A capsule half is 40 wide and 36 high (desktop frame of the bar SPEC); the X circle is 36, the gap between them 8.
const CAP_H: f32 = 36.0;
const CAP_HALF_W: f32 = 40.0;
const CAP_GAP: f32 = 8.0;
const CAP_GLYPH: f32 = 18.0;

/// The capsule's measures for a form: (half width, height, glyph size). The tv capsule is the same shape, larger.
fn cap_dims(tv: bool) -> (f32, f32, f32) {
    if tv {
        (72.0, 56.0, 28.0)
    } else {
        (CAP_HALF_W, CAP_H, CAP_GLYPH)
    }
}

/// The corner of a glass menu (`Radius.menu`).
const LIST_RADIUS: f32 = 20.0;

/// The glass of the lists over the picture (`swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: menu))` over a film).
fn list_glass(height: f32, radius: f32) -> Node {
    swiftly_ui::components::video_glass_surface(
        &swiftly_design::look_generated::glass::MENUE,
        height,
        radius,
    )
}

/// One half of the capsule: 40 x 36, the open one filled white 18 %, hover white 6 %, a tooltip after 0.5 s.
fn capsule_half(
    c: &Ctx<'_>,
    glyph: &'static str,
    key: &str,
    tip: &str,
    open: bool,
    on: bool,
) -> Node {
    let (hw, hh, gl) = cap_dims(c.tv);
    let mut n =
        c.g.node(glyph, gl, ON_GLASS)
            .frame(Some(hw), Some(hh), Alignment::CENTER);
    if open {
        n = n.background(
            Node::rect(color(color::RING_PROGRESS), hh / 2.0 - 2.0)
                .frame(Some(hw - 4.0), Some(hh - 4.0), Alignment::CENTER)
                .opacity(1.0, swiftly_ui::feel::player_layer()),
            Alignment::CENTER,
        );
    }
    if on {
        n = n.hover_surface(color(color::SURFACE_HOVER), hh / 2.0 - 2.0);
        // An empty tip: none (the speaker's tooltip would cover the volume drop-down under it).
        if !tip.is_empty() {
            n = n.tooltip(tip);
        }
    }
    act(c, n, on, key, key)
}

/// The ONE glass capsule every form shows (Folgen, Untertitel, Einstellungen, Übergeben), like the iPhone's. "Folgen"
/// stands for the episodes and chapters box (a film: chapters only). The tv has no Übergeben.
fn bar_capsule(c: &Ctx<'_>, ok: bool) -> Node {
    use crate::player_menu_box::Half;
    let (_, hh, _) = cap_dims(c.tv);
    let open = c.p.pm.as_ref().map(|(pm, _)| pm.from);
    let mut halves: Vec<Node> = Vec::new();
    if c.p.t.live.is_some() {
        // A channel has no episodes: the same half is the channel list ("Sender").
        halves.push(capsule_half(
            c,
            "list",
            "channels",
            swiftly_l10n::tr("Sender"),
            false,
            ok,
        ));
    } else if c.p.episodes || !c.p.chapter_list.rows.is_empty() {
        halves.push(capsule_half(
            c,
            "stack",
            "folgen",
            swiftly_l10n::tr("Folgen"),
            open == Some(Half::Folgen),
            ok,
        ));
    }
    halves.push(capsule_half(
        c,
        "captions",
        "tracks",
        &keyed(swiftly_l10n::tr("Ton und Untertitel"), "T"),
        open == Some(Half::Tracks),
        ok,
    ));
    halves.push(capsule_half(
        c,
        "sliders",
        "settings",
        swiftly_l10n::tr("Einstellungen"),
        open == Some(Half::Settings),
        ok,
    ));
    if !c.tv && c.p.group.is_none() && !c.p.targets.is_empty() {
        halves.push(capsule_half(
            c,
            "television",
            "handover",
            swiftly_l10n::tr("Übergeben an …"),
            open == Some(Half::Handoff),
            ok,
        ));
    }
    if c.m.form == Form::Desktop {
        // The speaker is the last half of the desktop capsule (the drop-down hangs under it).
        let level = c.p.volume.clamp(0, 100);
        let (glyph, tip) = if level == 0 {
            ("speaker-slash", swiftly_l10n::tr("Ton an"))
        } else {
            ("speaker", swiftly_l10n::tr("Ton aus"))
        };
        halves.push(capsule_half(
            c,
            glyph,
            "mute",
            if c.p.vol_open { "" } else { tip },
            false,
            ok,
        ));
    }
    Node::hstack(Align::Center, Some(0.0), halves).background(knob_glass(hh), Alignment::CENTER)
}

/// The X on its own glass circle, right of the capsule (not on the tv).
fn bar_x(c: &Ctx<'_>, ok: bool) -> Node {
    let (_, hh, gl) = cap_dims(c.tv);
    let x = Node::hstack(Align::Center, Some(0.0), vec![c.g.node("x", gl, ON_GLASS)])
        .frame(Some(hh), Some(hh), Alignment::CENTER)
        .background(knob_glass(hh), Alignment::CENTER);
    let x = if ok {
        x.hover_surface(color(color::SURFACE_HOVER), hh / 2.0)
            .tooltip(keyed(swiftly_l10n::tr("Player schließen"), "esc"))
    } else {
        x
    };
    act(c, x, ok, "close", "close")
}

/// The glass of the player's buttons and pills: the glass over a film and its rim.
fn knob_glass(height: f32) -> Node {
    swiftly_ui::components::video_glass_surface(
        &swiftly_design::look_generated::glass::KNOPF,
        height,
        height / 2.0,
    )
}

/// [`knob_glass`] of a round control or a pill (`PlayerGlassPress`): it lights up while held.
fn button_glass(height: f32) -> Node {
    swiftly_ui::components::video_glass_button(
        &swiftly_design::look_generated::glass::KNOPF,
        height,
        height / 2.0,
    )
}

/// One round glass control of the top right (`SwiftlyPlayerCircle`): 40 across, the symbol 20 and, as every desktop
/// button, a tooltip with the key.
fn glass_circle(
    c: &Ctx<'_>,
    glyph: &'static str,
    key: &str,
    action: &str,
    tip: &str,
    ok: bool,
) -> Node {
    let m = &c.m;
    // The X is drawn 1.16 larger (`SwiftlyCloseButton`: `optical: 1.16`).
    let optical = if glyph == "x" { 1.16 } else { 1.0 };
    let mut n =
        c.g.node(glyph, m.glyph * optical, ON_GLASS)
            .frame(Some(m.button), Some(m.button), Alignment::CENTER)
            .background(button_glass(m.button), Alignment::CENTER);
    if ok {
        n = n.tooltip(tip);
    }
    act(c, n, ok, key, action)
}

/// The name on a pill in the ink `tone`, held at its own width; the second value is that width.
fn pill_word(c: &Ctx<'_>, text: &str, tone: Color) -> (Node, f32) {
    // Measured on the picture: "Untertitel & Ton" is 137.5 pt wide, i.e. without the token's tracking.
    let st = swiftly_text::TextStyle {
        line_height: swiftly_text::LineHeight::Points(18.0),
        ..swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size: c.m.pill_text,
            weight: 400,
            tracking: 0.0,
            uppercase: false,
        })
        .onest()
    };
    let width =
        c.cx.measure_text(text, &st, Some(1), swiftly_layout::Proposal::NIL)
            .w
            .ceil()
            + 1.0;
    let word = Node::text(c.cx, text, &st, tone, Some(1), swiftly_text::Align::Start).frame(
        Some(width),
        None,
        Alignment::LEADING,
    );
    (word, width)
}

/// One glass pill of the row above the bottom edge (`SwiftlyPlayerPill`): symbol 20 and the name (Onest 15, `labelChip`) in
/// pure white (`textOnGlass`), padding 14 / 16, 40 high, 8 between symbol and name.
fn glass_pill(
    c: &Ctx<'_>,
    glyph: &'static str,
    text: &str,
    key: &str,
    tip: &str,
    open: bool,
    ok: bool,
) -> Node {
    let m = &c.m;
    let tone = ON_GLASS;
    let (word, _) = pill_word(c, text, tone);
    let g = c.g.node(glyph, m.glyph, tone);
    let mut n = Node::hstack(Align::Center, Some(8.0), vec![g, word])
        .padding(ins(0.0, 14.0, 0.0, 16.0))
        .frame(None, Some(m.pill_h), Alignment::CENTER);
    n = n.background(button_glass(m.pill_h), Alignment::CENTER);
    if open {
        n = n.background(
            Node::rect(color(color::RING_PROGRESS), m.pill_h / 2.0),
            Alignment::CENTER,
        );
    }
    if ok {
        n = n.tooltip(tip);
    }
    act(c, n, ok, key, key)
}

/// The row of glass pills above the bottom edge (`BarRow`): Folgen (or Sender, an episode or a title with chapters), Untertitel
/// & Ton, Einstellungen, 8 apart, from the page margin; the offers sit at the right end of the same row.
fn bar_pills(c: &Ctx<'_>, ok: bool) -> Node {
    use crate::player_menu_box::Half;
    let open = c.p.pm.as_ref().map(|(pm, _)| pm.from);
    let mut pills: Vec<Node> = Vec::new();
    if c.p.xray_available {
        // l10n:keep (plugin name)
        pills.push(glass_pill(
            c, "magnifying-glass", "X-Ray", "xray", "X-Ray", c.p.xray_open, ok,
        ));
    }
    if c.p.t.live.is_some() {
        pills.push(glass_pill(
            c,
            "list",
            swiftly_l10n::tr("Sender"),
            "channels",
            swiftly_l10n::tr("Sender"),
            false,
            ok,
        ));
    } else if c.p.episodes || !c.p.chapter_list.rows.is_empty() {
        let name = if c.p.episodes {
            swiftly_l10n::tr("Folgen")
        } else {
            swiftly_l10n::tr("Kapitel")
        };
        pills.push(glass_pill(
            c,
            "stack-fill",
            name,
            "folgen",
            name,
            open == Some(Half::Folgen),
            ok,
        ));
    }
    pills.push(glass_pill(
        c,
        "captions-fill",
        swiftly_l10n::tr("Untertitel & Ton"),
        "tracks",
        &keyed(swiftly_l10n::tr("Untertitel & Ton"), "T"),
        open == Some(Half::Tracks),
        ok,
    ));
    pills.push(glass_pill(
        c,
        "sliders",
        swiftly_l10n::tr("Einstellungen"),
        "settings",
        swiftly_l10n::tr("Einstellungen"),
        open == Some(Half::Settings),
        ok,
    ));
    let row = Node::hstack(Align::Center, Some(CAP_GAP), pills);
    // Under a full-screen menu the row is no scroll view: the menu's strip is then the only one that scrolls sideways.
    let row = if c.env.size.w < 500.0 && !menu_up(c) {
        Node::scroll(Axis::Horizontal, None, row).frame(
            Some((c.env.size.w - 2.0 * c.m.edge).max(0.0)),
            Some(c.m.pill_h),
            Alignment::LEADING,
        )
    } else {
        row
    };
    fill_frame(
        row.padding(ins(0.0, c.m.edge, BAR_ROW_BOTTOM + xray_lift(c.env, c.p.xray_fraction), 0.0)),
        Alignment::BOTTOM_LEADING,
    )
}

/// The pill row's distance from the window's bottom edge (`rowBottom` + `bottom`, measured: the pills end 32 over it).
const BAR_ROW_BOTTOM: f32 = 32.0;
const XRAY_GAP: f32 = 10.0;
const XRAY_CARD_RADIUS: f32 = crate::home::mac::RADIUS_LANDSCAPE;
const XRAY_CARD_WIDTH: f32 = 286.0;
const XRAY_SECONDS: f64 = 0.24;

/// A stable tray height, even in a scene without a confidently matched actor.
fn xray_dimensions(env: &Env) -> (f32, f32, f32, f32) {
    if env.size.h < 320.0 { (106.0, 4.0, 52.0, 36.0) }
    else if env.size.h < 430.0 { (126.0, 4.0, 72.0, 52.0) }
    else { (154.0, 4.0, 92.0, 68.0) }
}

fn xray_lift(env: &Env, fraction: f32) -> f32 {
    if Form::of(env.idiom) != Form::Desktop { return 0.0; }
    fraction * (xray_dimensions(env).0 + XRAY_GAP)
}

/// Rest the full countdown panel above the *hit area* of the raised seek row. As the tray
/// closes, smoothly return to the regular corner. Keep the card reachable in short windows.
fn xray_countdown_bottom(env: &Env, fraction: f32) -> f32 {
    let normal = player_card::BOTTOM;
    let raised = env.size.h - bar_hit(env).0 + xray_lift(env, 1.0) + 12.0;
    let ceiling = (env.size.h - player_card::HEIGHT - 4.0).max(normal);
    normal + fraction.clamp(0.0, 1.0) * (raised.min(ceiling).max(normal) - normal)
}

/// One clock drives the drawn controls, the tray reveal and the manual hit tests.
#[derive(Default)]
struct XrayReveal { from: f32, to: f32, value: f32, at: f64 }

impl XrayReveal {
    fn sample(&self, now: f64) -> f32 {
        let t = ((now - self.at) / XRAY_SECONDS).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * (t * t * (3.0 - 2.0 * t))
    }
    fn update(&mut self, open: bool, now: f64, reduced: bool) -> f32 {
        let wanted = if open { 1.0 } else { 0.0 };
        self.value = self.sample(now);
        if wanted != self.to {
            self.from = self.value;
            self.to = wanted;
            self.at = now;
        }
        if reduced { self.from = wanted; self.value = wanted; }
        else { self.value = self.sample(now); }
        self.value
    }
    fn moving(&self) -> bool { (self.to - self.value).abs() > 0.0001 }
}

/// The hand-over circle is in the desktop header.
fn hands_over(c: &Ctx<'_>) -> bool {
    c.p.group.is_none() && !c.p.targets.is_empty()
}

/// The title of the desktop header (`stateTitle`): a layer of its own, because it names a new episode for a moment while the
/// controls are away (`headFlash`). It is there with the controls, at their tempo; the short show has its own.
/// A title alone (a film) stands on the circles' middle one step larger (24); with a line under it (an episode, a channel,
/// a group) it is 20 with the line (Onest 15, white 72 %) in a row 18 high, 2 below it.
fn title_layer(c: &Ctx<'_>, fade: Motion) -> Node {
    let m = &c.m;
    let controls = c.p.c.visible && (c.p.c.layer.is_none() || c.p.pm.is_some());
    let up = controls || c.p.head_flash == Head::On;
    let motion = match c.p.head_flash {
        Head::On if !controls => swiftly_ui::feel::of(swiftly_motion::catalogue::Id::SlotIn),
        Head::Leaving if !controls => swiftly_ui::feel::of(swiftly_motion::catalogue::Id::SlotOut),
        _ => fade,
    };
    let circles = if hands_over(c) { 3.0 } else { 2.0 };
    let rail = Node::rect(Color::CLEAR, 0.0)
        .frame(
            Some(circles * m.button + (circles - 1.0) * CAP_GAP + m.edge),
            Some(m.button),
            Alignment::CENTER,
        )
        .layout_priority(1.0);
    let n = fill_frame(
        Node::hstack(
            Align::Start,
            Some(0.0),
            vec![title_block(c), Node::rest(), rail],
        ),
        Alignment::TOP_LEADING,
    )
    .key("title")
    .opacity(if up { 1.0 } else { 0.0 }, motion);
    if up && !menu_up(c) {
        n
    } else {
        n.a11y_hidden()
    }
}

fn title_block(c: &Ctx<'_>) -> Node {
    let m = &c.m;
    let sub_tone = Color::new(1.0, 1.0, 1.0, 0.72);
    let sub_style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: m.meta,
        weight: 400,
        tracking: 0.0,
        uppercase: false,
    })
    .onest();
    let sub_line = |s: &str| {
        Node::text(
            c.cx,
            s,
            &sub_style,
            sub_tone,
            Some(1),
            swiftly_text::Align::Start,
        )
        .frame(None, Some(18.0), Alignment::TOP_LEADING)
    };
    let group_line = c.p.group.as_ref().map(|(name, with)| {
        let people =
            c.g.node("users", 12.0 + 1.0, color(crate::look_glow::accent()));
        Node::hstack(
            Align::Center,
            Some(dtok::SPACE_XS),
            vec![
                people,
                label(c, name, 12.0, 600, crate::look_glow::accent()),
                label(
                    c,
                    &format!("\u{00B7} {with}"),
                    12.0,
                    400,
                    color::TEXT_PRIMARY,
                ),
            ],
        )
        .frame(None, Some(18.0), Alignment::TOP_LEADING)
    });
    let line = match (&group_line, c.p.meta.is_empty()) {
        (Some(g), _) => Some(g.clone()),
        (None, false) => Some(sub_line(&c.p.meta)),
        (None, true) => None,
    };
    let title = if c.p.t.live.is_some() || line.is_some() {
        label(c, &c.p.title, 20.0, 600, color::TEXT_PRIMARY)
    } else {
        label(c, &c.p.title, m.title, 600, color::TEXT_PRIMARY)
    };
    let block = match line {
        // `VStack(spacing: playerTitleGap)` = 2, the line row 18 high.
        Some(l) => Node::vstack(Align::Start, Some(2.0), vec![title, l]),
        // A title alone stands on the circles' middle (`soloTitleWide`: a frame as high as the circles).
        None => title.frame(None, Some(m.button), Alignment::LEADING),
    };
    block.padding(ins(m.top, m.edge, 0.0, 0.0))
}

/// The desktop header under the title (`PlayerScreen.swift` `header`, `BarTop`): the glass circles at the right (hand over,
/// full screen, X) on one line 32 under the top edge, 8 apart, 20 from the sides, and the hint line in the middle.
fn header_desktop(c: &Ctx<'_>) -> Node {
    let (m, on) = (
        &c.m,
        c.p.c.visible && (c.p.c.layer.is_none() || c.p.pm.is_some()) && !menu_up(c),
    );
    let scrubbing = c.p.c.scrubbing;
    let ok = on && !scrubbing && !c.p.menu;
    let mut circles: Vec<Node> = Vec::new();
    if hands_over(c) {
        circles.push(glass_circle(
            c,
            "display",
            "handover",
            "handover",
            swiftly_l10n::tr("Übergeben an …"),
            ok,
        ));
    }
    let (fs_glyph, fs_tip) = if c.p.fullscreen {
        (
            "collapse",
            keyed(swiftly_l10n::tr("Vollbild verlassen"), "F"),
        )
    } else {
        ("expand", keyed(swiftly_l10n::tr("Vollbild"), "F"))
    };
    circles.push(glass_circle(
        c,
        fs_glyph,
        "fullscreen",
        "fullscreen",
        &fs_tip,
        ok,
    ));
    circles.push(glass_circle(
        c,
        "x",
        "close",
        "close",
        &keyed(swiftly_l10n::tr("Player schließen"), "esc"),
        ok,
    ));
    let rail = Node::hstack(Align::Center, Some(CAP_GAP), circles)
        .opacity(if scrubbing { 0.0 } else { 1.0 }, Motion::Instant)
        .padding(ins(m.rail_top, 0.0, 0.0, m.edge))
        .layout_priority(1.0);
    let mut kids = vec![fill_frame(
        Node::hstack(Align::Start, Some(0.0), vec![Node::rest(), rail]),
        Alignment::TOP_LEADING,
    )];
    if let Some(h) = &c.p.t.hint {
        // `header`'s overlay: centred under the header row, 22 down, 28 of side padding (`mass.page`).
        let row_bottom = m.top
            + if c.p.group.is_some() || !c.p.meta.is_empty() {
                44.0
            } else {
                m.button
            };
        let hint = Node::text(
            c.cx,
            h,
            &swiftly_text::TextStyle::from(swiftly_design::TextStyle {
                size: 13.0,
                weight: 400,
                ..base()
            }),
            color(color::TEXT_PRIMARY),
            Some(3),
            swiftly_text::Align::Center,
        )
        .padding(ins(row_bottom - 16.0 + 22.0, m.edge, 0.0, m.edge));
        kids.push(fill_frame(hint, Alignment::TOP));
    }
    fill_frame(
        Node::zstack(Alignment::TOP_LEADING, kids),
        Alignment::TOP_LEADING,
    )
}

fn header(c: &Ctx<'_>) -> Node {
    if c.m.form == Form::Desktop {
        return header_desktop(c);
    }
    let (m, on) = (
        &c.m,
        c.p.c.visible && (c.p.c.layer.is_none() || c.p.pm.is_some()),
    );
    let tv = c.tv;
    let title = label(
        c,
        &c.p.title,
        m.title,
        if tv { 700 } else { 600 },
        color::TEXT_PRIMARY,
    );
    let mut col = vec![title];
    if let Some((name, with)) = c.p.group.as_ref() {
        // In a group the group replaces year and runtime (`GroupsRow`): people icon, name semibold, both accent.
        let people =
            c.g.node("users", m.meta + 1.0, color(crate::look_glow::accent()));
        col.push(Node::hstack(
            Align::Center,
            Some(6.0),
            vec![
                people,
                label(c, name, m.meta, 600, crate::look_glow::accent()),
                label(c, &format!("· {with}"), m.meta, 400, color::TEXT_SECONDARY),
            ],
        ));
    } else if !c.p.meta.is_empty() {
        col.push(label(c, &c.p.meta, m.meta, 400, color::TEXT_SECONDARY));
    }
    let left = Node::vstack(Align::Start, Some(if tv { 10.0 } else { 3.0 }), col);
    let scrubbing = c.p.c.scrubbing;
    // The same ONE capsule as the desktop's (Folgen, Untertitel, Einstellungen, Übergeben) and the X alone beside it;
    // the tv has neither X nor Übergeben (Back closes).
    let ok = on && !scrubbing;
    let mut rail = vec![bar_capsule(c, ok)];
    if !tv {
        rail.push(bar_x(c, ok));
    }
    let rail = Node::hstack(Align::Center, Some(CAP_GAP), rail);
    let row = Node::hstack(
        Align::Start,
        Some(12.0),
        vec![
            left,
            Node::rest(),
            rail.opacity(if scrubbing { 0.0 } else { 1.0 }, Motion::Instant),
        ],
    );
    let row = row.padding(ins(
        m.top,
        m.edge,
        0.0,
        m.edge - if tv { 0.0 } else { (m.button - m.glyph) / 2.0 },
    ));
    let mut kids = vec![fill_frame(row, Alignment::TOP_LEADING)];
    if let Some(h) = &c.p.t.hint {
        let hint =
            label(c, h, 12.0, 400, color::TEXT_PRIMARY).padding(ins(0.0, m.edge, 0.0, m.edge));
        kids.push(fill_frame(
            hint.padding(ins(m.top + m.button + 8.0, 0.0, 0.0, 0.0)),
            Alignment::TOP,
        ));
    }
    fill_frame(
        Node::zstack(Alignment::TOP_LEADING, kids),
        Alignment::TOP_LEADING,
    )
}

/// The number inside a skip arrow, as shares of the arrow's size: its font size, and how far it sits below the middle.
const SKIP_NUMBER_SHARE: f32 = 0.36;
const SKIP_NUMBER_DROP: f32 = 0.04;

fn skip_glyph_name(forward: bool) -> &'static str {
    if forward { "goforward" } else { "gobackward" }
}

/// A skip arrow `size` points large with its seconds on it. Only the arrow bounces, the number stands still.
pub(crate) fn skip_symbol(
    cx: &Cx,
    g: &Glyphs,
    forward: bool,
    secs: i64,
    size: f32,
    bounce: f32,
) -> Node {
    // The Mac's number (`SwiftlyPlayerTheme.secondsShare` and `secondsDrop`): bold, 0.36 of the arrow, a little below the
    // middle, because the arrow's tongue reaches into the ring from above.
    let style = swiftly_design::TextStyle {
        size: size * SKIP_NUMBER_SHARE,
        weight: 700,
        ..base()
    };
    let number = txt(cx, &secs.to_string(), style, color::TEXT_PRIMARY, Some(1)).padding(ins(
        2.0 * size * SKIP_NUMBER_DROP,
        0.0,
        0.0,
        0.0,
    ));
    let arrow = g
        .node(skip_glyph_name(forward), size, white())
        .scaled(bounce, Motion::Instant);
    Node::zstack(Alignment::CENTER, vec![arrow, number])
}

/// `n` in the middle of the whole window: the page starts under the window strip, so its own middle is half a strip too low.
/// In full screen there is no strip and both are the same.
fn window_middle(c: &Ctx<'_>, n: Node, side: Alignment) -> Node {
    fill_frame(n.padding(ins(0.0, 0.0, c.env.strip, 0.0)), side)
}

fn center(c: &Ctx<'_>) -> Node {
    // While the scrubber is dragged the picture is free: the row is gone at once and takes no press.
    let away = c.m.form == Form::Desktop && c.p.c.scrubbing;
    let (m, on) = (
        &c.m,
        c.p.c.visible && c.p.c.layer.is_none() && !menu_up(c) && !away,
    );
    let (back, fwd) = c.p.c.jump_seconds;
    let skip = |forward: bool, secs: i64, key: &str| {
        let bounce = if forward { c.p.bounce.1 } else { c.p.bounce.0 };
        let n = skip_symbol(c.cx, c.g, forward, secs, m.large, bounce).frame(
            Some(m.skip_box),
            Some(m.skip_box),
            Alignment::CENTER,
        );
        act(c, n, on, key, if forward { "fwd" } else { "back" })
    };
    // A stall keeps the glyph it had (`running`): only the ring over it changes, nothing swaps underneath.
    let waiting = matches!(c.p.t.phase, Phase::Waiting(_));
    let playing = matches!(c.p.t.phase, Phase::Playing) || (waiting && c.p.t.running);
    let mut mid =
        c.g.node(if playing { "pause" } else { "play" }, m.huge, white());
    if m.form == Form::Desktop {
        // Play and pause replace each other (`SymbolEffect.replace.offUp`): the new glyph grows in.
        mid = crate::glyph_swap::replace(mid, playing);
    }
    let mut mid = mid.frame(Some(m.play_box), Some(m.play_box), Alignment::CENTER);
    if m.form == Form::Desktop {
        // The ring stands on the button's place (`seeThrough`): the glyph is not drawn, the button still takes its press.
        mid = mid.opacity(if waiting { 0.0 } else { 1.0 }, Motion::Instant);
    }
    let mid = act(c, mid, on, "toggle-btn", "toggle");
    // A live channel has no length to jump in: the core's player snapshot says so (`t.live`), only play/pause stays; the
    // desktop leaves the middle empty.
    let kids = if c.p.t.live.is_some() {
        if m.form == Form::Desktop {
            Vec::new()
        } else {
            vec![mid]
        }
    } else {
        vec![skip(false, back, "back"), mid, skip(true, fwd, "fwd")]
    };
    let row = Node::hstack(Align::Center, Some(m.gap), kids);
    // Desktop (Catalyst, `centerControls`): the row stands on the middle of the screen, not of the area below the title bar, with
    // no key hints under it (`catalyst-player.png` has none).
    let row = if m.form == Form::Desktop {
        row.opacity(if away { 0.0 } else { 1.0 }, Motion::Instant)
    } else {
        row
    };
    window_middle(c, row, Alignment::CENTER)
}

/// `playerTrack`: the track of Catalyst's scrubber, white at this alpha.
pub(crate) const PLAYER_TRACK: f32 = 0.30;
/// The scrubber's thickness at rest and while it is held (`SwiftlyPending.trackTouched`: the slider is the touch one on
/// Catalyst).
pub(crate) const TRACK: f32 = 4.0;
/// See [`TRACK`].
pub(crate) const TRACK_HELD: f32 = 8.0;

fn time_slider(c: &Ctx<'_>, bar_w: f32) -> Node {
    let (p, m) = (c.p, &c.m);
    let (pos, len) = bar_range(&p.t);
    let dur = len.max(1.0);
    let share = (pos / dur).clamp(0.0, 1.0) as f32;
    let desk = m.form == Form::Desktop;
    let thick: f32 = if c.tv {
        if p.c.scrubbing { 14.0 } else { 10.0 }
    } else if desk && p.c.scrubbing {
        TRACK_HELD
    } else {
        TRACK
    };
    // `playerTrack`: white 30 %.
    let track_alpha = if desk { PLAYER_TRACK } else { 0.25 };
    let segmented = desk && !p.chapters.is_empty();
    let mut kids = if segmented {
        chapter_track(c, bar_w, share)
    } else if desk {
        vec![
            track_bar(bar_w, thick, Color::new(1.0, 1.0, 1.0, track_alpha)),
            // The Mac's capsule is exactly `width * share` wide (`PS:1996`), also at zero.
            track_bar(bar_w * share, thick, white()),
        ]
    } else {
        vec![
            Node::rect(Color::new(1.0, 1.0, 1.0, track_alpha), thick / 2.0).frame(
                Some(bar_w),
                Some(thick),
                Alignment::CENTER,
            ),
            Node::rect(white(), thick / 2.0).frame(
                Some((bar_w * share).max(thick)),
                Some(thick),
                Alignment::CENTER,
            ),
        ]
    };
    let tick = |at: f64, a: f32, key: String| {
        let x = (at / dur) as f32 * bar_w - 1.0;
        let (col, tall) = if desk {
            (color(color::SURFACE_BASE), thick)
        } else {
            (Color::new(0.04, 0.04, 0.05, a), thick + 4.0)
        };
        let notch = Node::rect(col, 0.0);
        let notch = if desk {
            notch
                .frame(Some(2.0), None, Alignment::CENTER)
                .animated_frame(
                    None,
                    Some(tall),
                    Alignment::CENTER,
                    swiftly_ui::feel::toggle(),
                )
        } else {
            notch.frame(Some(2.0), Some(tall), Alignment::CENTER)
        };
        notch
            .padding(ins(0.0, x.max(0.0), 0.0, 0.0))
            .key(key.as_str())
    };
    // Notches only strictly inside the track (above 1 %, below 99 %) on the Mac.
    let inside = |at: f64| !desk || (at / dur > 0.01 && at / dur < 0.99);
    for (i, (from, _)) in p
        .chapters
        .iter()
        .enumerate()
        .filter(|(_, (f, _))| !segmented && *f > 1.0 && inside(*f))
    {
        kids.push(tick(*from, 0.85, format!("chapter:{i}")));
    }
    for (i, at) in p.marks.iter().enumerate().filter(|(_, a)| inside(**a)) {
        kids.push(tick(*at, 0.55, format!("mark:{i}")));
    }
    // No handle on Catalyst (touch mode: the bar itself grows under the pointer).
    let knob = if desk {
        0.0
    } else if p.c.scrubbing {
        18.0
    } else if c.tv {
        0.0
    } else {
        12.0
    };
    if knob > 0.0 {
        let fillc = if p.c.scrubbing {
            color(crate::look_glow::accent())
        } else {
            white()
        };
        // The Mac's handle is `offset(x: width * share - 9)`, not held inside the track (`PS:2008`).
        let raw = bar_w * share - knob / 2.0;
        let x = if desk {
            raw.max(0.0)
        } else {
            raw.clamp(0.0, bar_w - knob)
        };
        kids.push(
            Node::rect(fillc, knob / 2.0)
                .frame(Some(knob), Some(knob), Alignment::CENTER)
                .padding(ins(0.0, x, 0.0, 0.0))
                .key("knob"),
        );
    }
    let mut s = Node::zstack(Alignment::LEADING, kids)
        .frame(Some(bar_w), Some(m.bar_h), Alignment::LEADING)
        .key("slider");
    if p.c.scrubbing {
        s = s.overlay(
            preview(c, bar_w, share, p.t.position),
            Alignment::BOTTOM_LEADING,
        );
    }
    // Catalyst's slider is the touch one: no preview follows the pointer (`mode == .pointer` only).
    s
}

/// A capsule of the desktop scrubber, `w` wide: its height follows with `motion.toggle`, its width stays on the pointer.
pub(crate) fn track_bar(w: f32, high: f32, ink: Color) -> Node {
    Node::rect(ink, TRACK_HELD / 2.0)
        .frame(Some(w), None, Alignment::LEADING)
        .animated_frame(
            None,
            Some(high),
            Alignment::LEADING,
            swiftly_ui::feel::toggle(),
        )
}

/// The track cut into one segment per chapter (`ChapterMask.swift:16`): gap 2, 4 high; only the
/// segment under the handle rises to 8 while it is dragged.
fn chapter_track(c: &Ctx<'_>, bar_w: f32, share: f32) -> Vec<Node> {
    let p = c.p;
    let dur = p.t.duration.max(1.0);
    use swiftly_rules::chapter::ChapterBar;
    let starts: Vec<f64> = p.chapters.iter().map(|(f, _)| *f).collect();
    // A cut that would leave less than 8 is dropped (`ChapterBar`).
    let pieces = ChapterBar::pieces(&starts, dur, f64::from(bar_w), 8.0);
    let handle = share * bar_w;
    let last = pieces.len() - 1;
    let mut kids = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let (from, until) = (piece.from as f32 * bar_w, piece.until as f32 * bar_w);
        let x0 = from + if i > 0 { 1.0 } else { 0.0 };
        let x1 = until - if i < last { 1.0 } else { 0.0 };
        let w = (x1 - x0).max(0.0);
        let under = p.c.scrubbing && handle >= from && (handle < until || i == last);
        let h = if under { TRACK_HELD } else { TRACK };
        let done = (handle - x0).clamp(0.0, w);
        // `playerTrack`: white 30 % (Catalyst's slider track).
        let seg = track_bar(w, h, Color::new(1.0, 1.0, 1.0, PLAYER_TRACK))
            .background(track_bar(done, h, white()), Alignment::LEADING);
        kids.push(
            fill_frame(seg.padding(ins(0.0, x0, 0.0, 0.0)), Alignment::LEADING)
                .key(format!("segment:{i}").as_str()),
        );
    }
    kids
}

/// `glassEdge`: the 1 pt edge of the still over the scrubber.
const GLASS_EDGE: Color = Color::new(1.0, 1.0, 1.0, 0.14);

/// `SwiftlyPlayerPreviewBox`: the still over a capsule with the chapter and the time, both on the capsule's own dark surface;
/// without a picture only the capsule. Its centre stays half a box inside the track, its lower edge ends just above the
/// scrubber's row.
fn preview_box(c: &Ctx<'_>, bar_w: f32, share: f32, name: &str, at: f64) -> Node {
    let (p, m) = (c.p, &c.m);
    let (w, gap, pad) = (m.preview_w, dtok::SPACE_XS + 2.0, dtok::SPACE_SM);
    let time = play_time(at);
    let style = row_time_style(m.time);
    let wide = |s: &str| {
        c.cx.measure_text(s, &style, Some(1), swiftly_layout::Proposal::NIL)
            .w
            .ceil()
    };
    // The time keeps its width, a long chapter name ends in "…".
    let time_w = wide(&time);
    let mut words = Vec::new();
    let mut cap_w = time_w + 2.0 * pad;
    if !name.is_empty() {
        let name_w = wide(name).min(w - cap_w - gap);
        cap_w += name_w + gap;
        words.push(row_time(c.cx, m.time, name).frame(Some(name_w), None, Alignment::LEADING));
    }
    words.push(row_time(c.cx, m.time, &time));
    let caption = Node::hstack(Align::Center, Some(gap), words)
        .padding(ins(3.0, pad, 3.0, pad))
        .background(
            Node::rect(rgba(color::SURFACE_BASE, 0.82), 20.0),
            Alignment::CENTER,
        );
    let mut col = Vec::new();
    if let Some(img) = p.preview_img {
        col.push(
            Node::image(img, w, w * 9.0 / 16.0, dtok::RADIUS_CONTROL).paint(Paint::Stroke {
                color: GLASS_EDGE,
                width: 1.0,
                radius: dtok::RADIUS_CONTROL,
            }),
        );
    }
    col.push(caption);
    let box_w = if p.preview_img.is_some() || p.c.preview.is_some() {
        w
    } else {
        cap_w.max(80.0)
    };
    let x = (bar_w * share - box_w / 2.0).clamp(0.0, (bar_w - box_w).max(0.0));
    Node::vstack(Align::Center, Some(gap), col)
        .frame(Some(box_w), None, Alignment::CENTER)
        .padding(ins(0.0, x, m.bar_h + 0.5, 0.0))
        .key("preview")
}

/// The box above the handle: trickplay still (or the placeholder), the chapter name and the time in a capsule.
fn preview(c: &Ctx<'_>, bar_w: f32, share: f32, at: f64) -> Node {
    let (p, m) = (c.p, &c.m);
    let w = m.preview_w;
    let h = w * 9.0 / 16.0;
    let name = p
        .chapters
        .iter()
        .rev()
        .find(|(f, _)| *f <= at)
        .map(|(_, n)| n.clone())
        .unwrap_or_default();
    if m.form == Form::Desktop {
        return preview_box(c, bar_w, share, &name, at);
    }
    let mut col = Vec::new();
    let ring = Paint::Stroke {
        color: color(color::BORDER_TILE),
        width: 1.0,
        radius: dtok::RADIUS_SMALL,
    };
    if let (Some(img), true) = (p.preview_img, p.c.scrubbing) {
        col.push(Node::image(img, w, h, 8.0).paint(ring));
    } else if p.c.preview.is_some() && p.c.scrubbing {
        let a = Color::new(0.20, 0.30, 0.45, 1.0);
        let b = Color::new(0.05, 0.12, 0.20, 1.0);
        col.push(
            Node::rect(a, 8.0)
                .paint(Paint::Linear {
                    gradient: LinearGradient {
                        start: a,
                        end: b,
                        from: [0.0, 0.0],
                        to: [1.0, 1.0],
                    },
                    radius: dtok::RADIUS_SMALL,
                })
                .paint(ring)
                .frame(Some(w), Some(h), Alignment::CENTER),
        );
    }
    let mut cap = Vec::new();
    if !name.is_empty() {
        cap.push(label(c, &name, m.time, 400, color::TEXT_PRIMARY));
    }
    cap.push(time_label(
        c,
        &play_time(at),
        m.time,
        600,
        color::TEXT_PRIMARY,
    ));
    col.push(
        Node::hstack(Align::Center, Some(6.0), cap)
            .padding(ins(3.0, 8.0, 3.0, 8.0))
            .background(
                Node::rect(rgba(color::SURFACE_BASE, 0.82), 20.0),
                Alignment::CENTER,
            ),
    );
    let x = (bar_w * share - w / 2.0).clamp(0.0, (bar_w - w).max(0.0));
    Node::vstack(Align::Center, Some(6.0), col)
        .padding(ins(0.0, x, m.bar_h / 2.0 + 10.0, 0.0))
        .key("preview")
}

/// A release portrait uses two validated identifiers, never an arbitrary URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScenePortraitKey {
    Native(String),
    Release { source: String, token: String },
    Observation { target: swiftly_playback::xray::SceneObservationTarget, token: String },
}

impl ScenePortraitKey {
    fn for_person(person: &swiftly_playback::xray::ScenePerson, source: Option<&str>) -> Option<Self> {
        let valid = |id: &str| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit());
        let source = source.map(|id| id.chars().filter(|&c| c != '-').collect::<String>());
        if let Some(source) = source.filter(|id| valid(id))
            && let Some(token) = person.portrait.as_ref().filter(|token| valid(token))
        {
            return Some(Self::Release { source: source.to_ascii_lowercase(), token: token.to_ascii_lowercase() });
        }
        person.id.as_ref().filter(|id| valid(id)).map(|id| Self::Native(id.clone()))
    }

    fn for_observation(person: &swiftly_playback::xray::ScenePerson, target: &swiftly_playback::xray::SceneObservationTarget) -> Option<Self> {
        if let Some(token) = person.portrait.as_ref().filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Some(Self::Observation { target: target.clone(), token: token.to_ascii_lowercase() });
        }
        person.id.as_deref().and_then(xray_person_id).map(Self::Native)
    }
}

fn xray_identity(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn xray_person_id(id: &str) -> Option<String> {
    if id.len() != 32 && (id.len() != 36 || ![8, 13, 18, 23].iter().all(|&i| id.as_bytes()[i] == b'-')) {
        return None;
    }
    let compact: String = id.chars().filter(|&c| c != '-').collect();
    (compact.len() == 32 && compact.bytes().all(|b| b.is_ascii_hexdigit())).then(|| compact.to_lowercase())
}

fn scene_person_key(p: &swiftly_playback::xray::ScenePerson) -> String {
    p.id.as_deref().and_then(xray_person_id).map(|id| format!("id:{id}"))
        .or_else(|| p.portrait.as_ref().map(|id| format!("portrait:{id}")))
        .unwrap_or_else(|| format!("credit:{}:{}", xray_identity(&p.name), xray_identity(p.role.as_deref().unwrap_or(""))))
}

/// A timeline's opaque release portrait is never a person id. For an identified timeline person,
/// corroborate both ID and name with this item's authenticated Actor/GuestStar metadata (and role if given).
/// For an ID-less guest, require one unambiguous native credit with the same nonempty name and role.
fn verified_actor_profile(person: &swiftly_playback::xray::ScenePerson, credits: &[swiftly_playback::xray::ScenePerson]) -> Option<String> {
    let name = xray_identity(&person.name);
    let role = xray_identity(person.role.as_deref().unwrap_or(""));
    if name.is_empty() { return None; }
    let native = match person.id.as_deref() {
        Some(id) => Some(xray_person_id(id)?),
        None if role.is_empty() => return None,
        None => None,
    };
    let mut matches = credits.iter().filter_map(|p| {
        let id = xray_person_id(p.id.as_deref()?)?;
        let candidate_role = xray_identity(p.role.as_deref().unwrap_or(""));
        if xray_identity(&p.name) != name { return None; }
        let confirmed = match &native {
            Some(expected) => expected == &id && (role.is_empty() || candidate_role.is_empty() || role == candidate_role),
            None => !candidate_role.is_empty() && role == candidate_role,
        };
        confirmed.then_some(id)
    });
    let id = matches.next()?;
    matches.all(|other| other == id).then_some(id)
}

/// A series regular may be absent from this episode's People. Use its exact verified parent
/// roster without inventing another person or allowing an episode's conflicting credit to be ignored.
fn verified_actor_profile_with_series(person: &swiftly_playback::xray::ScenePerson,
    title: &[swiftly_playback::xray::ScenePerson], series: &[swiftly_playback::xray::ScenePerson]) -> Option<String> {
    if let Some(id) = person.id.as_deref() {
        let id = xray_person_id(id)?;
        if title.iter().any(|p| p.id.as_deref().and_then(xray_person_id).as_deref() == Some(id.as_str())) {
            return verified_actor_profile(person,title);
        }
        let name = xray_identity(&person.name);
        let role = xray_identity(person.role.as_deref().unwrap_or(""));
        if title.iter().any(|p| {
            let other_role=xray_identity(p.role.as_deref().unwrap_or(""));
            xray_identity(&p.name)==name && p.id.as_deref().and_then(xray_person_id).is_some()
                && (role.is_empty() || other_role.is_empty() || role==other_role)
        }) { return None; }
        return verified_actor_profile(person,series);
    }
    // ID-less rows need a unique name+role identity across both authenticated rosters.
    let one = verified_actor_profile(person,title);
    let two = verified_actor_profile(person,series);
    if let (Some(a),Some(b))=(&one,&two) && a!=b {return None;}
    // A name+role collision within either roster is a refusal, not permission to take the other's ID.
    let name=xray_identity(&person.name);
    let role=xray_identity(person.role.as_deref().unwrap_or(""));
    if role.is_empty() {return None;}
    let all: std::collections::HashSet<_> = title.iter().chain(series).filter_map(|p| {
        (xray_identity(&p.name)==name && xray_identity(p.role.as_deref().unwrap_or(""))==role)
            .then(|| p.id.as_deref().and_then(xray_person_id)).flatten()
    }).collect();
    if all.len()!=1 { return None; }
    one.or(two)
}

fn xray_placeholder_alpha(now: f64, pending: bool, reduced: bool) -> f32 {
    if pending && !reduced { 0.75 + 0.20 * (now * std::f64::consts::TAU / 1.25).cos() as f32 }
    else { 1.0 }
}

fn xray_placeholder(w: f32, h: f32, portrait_h: f32) -> Node {
    let line = rgba(color::TEXT_SECONDARY, 0.30);
    let outline = |w: f32, h: f32, radius: f32| {
        Node::rect(Color::CLEAR, radius)
            .paint(Paint::Stroke { color: line, width: 1.0, radius })
            .frame(Some(w), Some(h), Alignment::CENTER)
    };
    let inset = if h < 60.0 { 8.0 } else { 12.0 };
    let image = portrait_h.min((w / 3.0).max(1.0));
    let text = (w - image - 12.0 - 2.0 * inset).max(1.0);
    Node::hstack(Align::Center, Some(12.0), vec![
        outline(image, portrait_h, 13.0),
        Node::vstack(Align::Start, Some(8.0), vec![
            outline(text * 0.84, 12.0, 6.0),
            outline(text * 0.56, 10.0, 5.0),
        ]),
    ])
    .padding(ins(0.0, inset, 0.0, inset))
    .frame(Some(w), Some(h), Alignment::LEADING)
    .background(outline(w, h, XRAY_CARD_RADIUS), Alignment::CENTER)
}

/// The glass panel sits at the bottom, below the lifted playback controls.
/// Its viewport grows with the same fraction as the lift and keeps stable height while seeking.
fn xray_tray(c: &Ctx<'_>) -> Node {
    let (height, pad, card_h, portrait_h) = xray_dimensions(c.env);
    let width = (c.env.size.w - 2.0 * c.m.edge).max(1.0);
    let inner = (width - 2.0 * pad).max(1.0);
    let card_w = inner.min(XRAY_CARD_WIDTH);
    let heading_text = if c.p.xray_scan_confirm.is_some() {
        swiftly_l10n::tr("Scan in voller Qualität")
    } else if c.p.xray_full_mode {
        swiftly_l10n::tr("Gesamte Besetzung")
    } else { swiftly_l10n::tr("Schauspieler") };
    let mut heading = vec![
        label(c, heading_text, c.m.meta,
            600, color::TEXT_PRIMARY).key("xray-heading"),
    ];
    if c.p.xray_scan_confirm.is_none() && c.p.xray_has_scene && c.p.xray_has_full {
        heading.push(Node::rest());
        let (word, key) = if c.p.xray_full_mode {
            (swiftly_l10n::tr("Diese Szene"), "xray-mode-scene")
        } else {
            (swiftly_l10n::tr("Gesamte Besetzung"), "xray-mode-full")
        };
        let control = label(c, word, if inner < 400.0 { 11.0 } else { c.m.time }, 500, color::TEXT_PRIMARY)
            .padding(ins(0.0, 14.0, 0.0, 16.0))
            .frame(None, Some(c.m.pill_h), Alignment::CENTER)
            .background(button_glass(c.m.pill_h), Alignment::CENTER);
        heading.push(act(c, control, !c.p.c.scrubbing, key, key));
    }
    if c.p.xray_scan_available && c.p.xray_scan_confirm.is_none() {
        let word = if inner < 400.0 { swiftly_l10n::tr("Vollscan") } else { swiftly_l10n::tr("Scan in voller Qualität") };
        let button = label(c, word, if inner < 400.0 { 11.0 } else { c.m.time }, 500, color::TEXT_PRIMARY)
            .padding(ins(0.0, 14.0, 0.0, 16.0))
            .frame(None, Some(c.m.pill_h), Alignment::CENTER)
            .background(button_glass(c.m.pill_h), Alignment::CENTER);
        heading.push(act(c, button, !c.p.c.scrubbing, "xray-scan", "xray-scan"));
    }
    // Keep actor cards fixed as the server capability arrives and adds the mode pill.
    let primary = Node::hstack(Align::Center, Some(8.0), heading)
        .frame(None, Some(c.m.pill_h), Alignment::LEADING);
    use swiftly_playback::xray::FullScanOutcome;
    // Keep attribution and quality metadata on the timeline; ordinary playback has
    // only a heading and actor cards. Show secondary text solely for an invoked scan.
    let note = if c.p.xray_scan_confirm.is_some() {
        Some(format!("{} · {}", c.p.title, c.p.meta))
    } else if c.p.xray_scan_busy {
        Some(swiftly_l10n::tr("Scan wird angefordert").to_owned())
    } else if c.p.xray_quality_preview != Some(false) {
        c.p.xray_scan_feedback.map(|outcome| swiftly_l10n::tr(match outcome {
            FullScanOutcome::Accepted => "Scan angefordert; Analyse noch nicht abgeschlossen.",
            FullScanOutcome::Busy => "Ein anderer Scan läuft.",
            FullScanOutcome::Refused => "Der Server hat den Scan abgelehnt.",
            FullScanOutcome::Unavailable => "Scan nicht verfügbar.",
            FullScanOutcome::Uncertain => "Scanstatus unbekannt; keine automatische Wiederholung.",
            FullScanOutcome::NotConfirmed => "Scan nicht bestätigt.",
        }).to_owned())
    } else { None };
    let mut header_parts = vec![primary];
    if let Some(note) = note {
        header_parts.push(label(c, &note, if inner < 400.0 { 11.0 } else { c.m.time }, 400, color::TEXT_SECONDARY)
            .key("xray-scan-note"));
    }
    let header = Node::vstack(Align::Start, Some(1.0), header_parts);
    let cast = if let Some(limits) = c.p.xray_scan_confirm {
        // The server enforces these limits; rounding up to MiB/min is conservative for the user.
        let budget = swiftly_l10n::t_args("Diese Fassung: max. %@ MiB · %@ Min.",
            &[limits.max_bytes.div_ceil(1024*1024).to_string().into(),limits.max_seconds.div_ceil(60).to_string().into()]);
        let button = |word: &str, key: &str| {
            act(c, label(c, word, c.m.time, 600, color::TEXT_PRIMARY)
                .padding(ins(4.0,12.0,4.0,12.0))
                .background(list_glass(28.0,10.0),Alignment::CENTER), !c.p.c.scrubbing, key, key)
        };
        Node::vstack(Align::Start,Some(4.0),vec![
            label(c,&budget,if inner<400.0 {11.0} else {c.m.meta},600,color::TEXT_PRIMARY).key("xray-scan-budget"),
            Node::hstack(Align::Center,Some(8.0),vec![
                button(swiftly_l10n::tr("Scan starten"),"xray-scan-confirm"),
                button(swiftly_l10n::tr("Abbrechen"),"xray-scan-cancel"),
            ]),
        ]).padding(ins(5.0,10.0,5.0,10.0))
          .frame(Some(inner.min(440.0)),Some(card_h),Alignment::LEADING)
          .background(list_glass(card_h,XRAY_CARD_RADIUS),Alignment::CENTER)
          .key("xray-scan-confirmation")
    } else if c.p.scene_cast.is_empty() {
        let preparing = c.p.xray_preparing && !c.p.xray_full_mode && !c.p.xray_has_ready;
        let (text, key) = if preparing {
            (swiftly_l10n::tr("Schauspieler werden vorbereitet"), "xray-preparing")
        } else if c.p.xray_full_mode {
            (swiftly_l10n::tr("Keine Besetzung hinterlegt."), "xray-empty")
        } else if !c.p.xray_has_ready {
            (swiftly_l10n::tr("Noch keine Szenenchronik verfügbar."), "xray-empty")
        } else {
            (swiftly_l10n::tr("Keine Schauspieler in dieser Szene sicher erkannt."), "xray-empty")
        };
        // A placeholder uses the actual card dimensions, with outlines instead of names or guessed faces.
        // It has no tap, hover, or press semantics. Only explicit pending status pulses; complete unknown stays still.
        let count = if inner >= 2.0 * card_w + 8.0 { 2 } else { 1 };
        let skeletons = (0..count).map(|i| xray_placeholder(card_w, card_h, portrait_h)
            .key(format!("xray-placeholder:{i}").as_str())).collect();
        Node::hstack(Align::Center, Some(8.0), skeletons)
            .frame(Some(inner), Some(card_h), Alignment::LEADING)
            .opacity(c.p.xray_placeholder_alpha, Motion::Instant)
            .a11y_label(swiftly_ui::a11y::Role::Text, text.to_owned())
            .key(key)
    } else {
        let cards = c.p.scene_cast.iter().enumerate().map(|(i, (name, role, portrait, native, guest))| {
            let actor_name = name.clone();
            let inset = if card_h < 60.0 { 8.0 } else { 12.0 };
            let portrait_gap = 12.0;
            let image_w = portrait_h.min((card_w / 3.0).max(1.0));
            let text_w = (card_w - image_w - portrait_gap - inset * 2.0).max(1.0);
            let initials: String = name.split_whitespace().filter_map(|word| word.chars().next()).take(2).collect();
            let portrait = portrait.map_or_else(
                || label(c, &initials, c.m.time, 600, color::TEXT_SECONDARY)
                    .frame(Some(image_w), Some(portrait_h), Alignment::CENTER)
                    .background(Node::rect(rgba(color::SURFACE_BASE, 0.65), 13.0), Alignment::CENTER),
                |image| Node::image(image, image_w, portrait_h, 13.0),
            ).key(format!("xray-portrait:{i}").as_str());
            let name = label(c, name, if card_h < 72.0 { c.m.meta } else { 17.0 }, 600, color::TEXT_PRIMARY)
                .frame(Some(text_w), None, Alignment::LEADING).key(format!("xray-name:{i}").as_str());
            let role = label(c, role.as_deref().unwrap_or_else(|| swiftly_l10n::tr("Unbekannt")),
                if card_h < 72.0 { c.m.time } else { 14.0 }, 400, color::TEXT_SECONDARY)
                .frame(Some(text_w), None, Alignment::LEADING).key(format!("xray-role:{i}").as_str());
            let card = Node::hstack(Align::Center, Some(portrait_gap), vec![portrait, Node::vstack(Align::Start, Some(4.0), vec![name, role])])
                .padding(ins(0.0, inset, 0.0, inset))
                .frame(Some(card_w), Some(card_h), Alignment::LEADING)
                .background(swiftly_ui::components::video_glass_surface(
                    &swiftly_design::look_generated::glass::KNOPF,
                    card_h, XRAY_CARD_RADIUS), Alignment::CENTER)
                .clipped_rounded(XRAY_CARD_RADIUS)
                .key(format!("xray-card:{i}").as_str());
            match (native,guest) {
                (Some(id),_) if !c.p.c.scrubbing => card.a11y_label(swiftly_ui::a11y::Role::Button, actor_name)
                    .on_tap(Action::from(format!("xray-person:{id}").as_str())),
                (None,Some(action)) if !c.p.c.scrubbing => card.a11y_label(swiftly_ui::a11y::Role::Button, actor_name)
                    .on_tap(Action::from(format!("xray-guest:{action}").as_str())),
                _ => card,
            }
        }).collect();
        Node::scroll(Axis::Horizontal, None, Node::hstack(Align::Center, Some(8.0), cards))
            .key(if c.p.xray_full_mode { "xray-full-cards" } else { "xray-cards" })
            .frame(Some(inner), Some(card_h), Alignment::LEADING)
    };
    // The cards themselves are glass. The encompassing reveal is only a layout viewport,
    // not a second large background surface.
    let content = Node::vstack(Align::Start, Some(if height < 154.0 { 6.0 } else { 7.0 }), vec![header, cast])
        .padding(ins(pad, pad, pad, pad))
        .frame(Some(width), Some(height), Alignment::TOP_LEADING);
    let tray = content.frame(Some(width), Some(height * c.p.xray_fraction), Alignment::BOTTOM_LEADING)
        .clipped_rounded(0.0)
        .opacity(c.p.xray_fraction, Motion::Instant)
        .key("xray-tray")
        .on_tap_silent(Action::from("xray-tray"));
    fill_frame(tray.padding(ins(0.0, c.m.edge, BAR_ROW_BOTTOM, c.m.edge)), Alignment::BOTTOM_LEADING)
}

/// The time row, glass tabs and optional Actors tray below them.
fn footer(c: &Ctx<'_>) -> Node {
    let row = footer_times(c);
    if c.m.form != Form::Desktop { return row; }
    let ok = c.p.c.visible
        && (c.p.c.layer.is_none() || c.p.pm.is_some())
        && !c.p.c.scrubbing
        && !menu_up(c);
    let mut children = vec![row, bar_pills(c, ok)];
    if c.p.xray_fraction > 0.0 && c.p.c.visible && c.p.pm.is_none() && !menu_up(c) {
        children.push(xray_tray(c));
    }
    fill_frame(Node::zstack(Alignment::TOP_LEADING, children), Alignment::TOP_LEADING)
}

/// A time of the row (`SwiftlyPlayerTimeRow`): Onest 13 semibold, tracking 0.11 (`captionStrong`), tabular, full text colour.
pub(crate) fn row_time(cx: &Cx, size: f32, s: &str) -> Node {
    let st = row_time_style(size);
    Node::text(cx, s, &st, white(), Some(1), swiftly_text::Align::Start)
}

/// The style of [`row_time`].
pub(crate) fn row_time_style(size: f32) -> swiftly_text::TextStyle {
    swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size,
        weight: 600,
        tracking: 0.11,
        uppercase: false,
    })
    .onest()
    .with_tabular()
}

/// `SwiftlyProgress(.bar)`: how far something is, a capsule in the accent on the light track.
fn share_bar(w: f32, share: f32) -> Node {
    let capsule = |w: f32, ink: Color| {
        Node::rect(ink, dtok::SIZE_PROGRESS_HEIGHT / 2.0).frame(
            Some(w),
            Some(dtok::SIZE_PROGRESS_HEIGHT),
            Alignment::CENTER,
        )
    };
    Node::zstack(
        Alignment::LEADING,
        vec![
            capsule(w, Color::new(1.0, 1.0, 1.0, 0.28)),
            capsule(w * share.clamp(0.0, 1.0), color(crate::look_glow::accent())),
        ],
    )
}

/// A channel on the desktop (`SwiftlyPlayerLiveRow`): what follows, and under it the programme's start, how far it is and
/// its end. The two times keep the room of a film's times, so the bar is exactly as long.
fn live_row(c: &Ctx<'_>) -> Node {
    let (p, m) = (c.p, &c.m);
    let labels = time_widths(c.cx, c.env, &p.t, None);
    let (_, bar_w) = bar_span(c.env, labels);
    let (start, end, share) = p.live_span.clone().unwrap_or_default();
    let row = Node::hstack(
        Align::Center,
        Some(m.bar_gap),
        vec![
            row_time(c.cx, m.time, &start).frame(Some(labels.0), None, Alignment::LEADING),
            share_bar(bar_w, share),
            row_time(c.cx, m.time, &end).frame(Some(labels.1), None, Alignment::TRAILING),
        ],
    )
    .frame(None, Some(m.bar_h), Alignment::CENTER);
    let mut col = Vec::new();
    if let Some(after) = &p.live_note {
        col.push(Node::text(
            c.cx,
            after,
            &row_time_style(m.time),
            color(color::TEXT_SECONDARY),
            Some(1),
            swiftly_text::Align::Start,
        ));
    }
    col.push(row);
    fill_frame(
        Node::vstack(Align::Start, Some(dtok::SPACE_SM + 2.0), col)
            .padding(ins(0.0, m.edge, m.bottom, m.edge)),
        Alignment::BOTTOM_LEADING,
    )
}

fn footer_times(c: &Ctx<'_>) -> Node {
    let (p, m) = (c.p, &c.m);
    if p.t.live.is_some() && m.form == Form::Desktop {
        return live_row(c);
    }
    if p.t.live.is_some() {
        // A channel has no timeline: what follows the programme on air, as text (the time left is in the header line).
        let note = p.live_note.clone().unwrap_or_default();
        let t = time_label(c, &note, m.time, 500, color::TEXT_SECONDARY);
        return fill_frame(
            t.padding(ins(0.0, m.edge, m.bottom, m.edge)),
            Alignment::BOTTOM_LEADING,
        );
    }
    let labels = time_widths(c.cx, c.env, &p.t, p.ends.as_deref());
    let (_, bar_w) = bar_span(c.env, labels);
    let (at, len) = bar_range(&p.t);
    // Elapsed and remaining time: 13 regular, both in the full text colour (`SwiftlyPlayerTimeRow`).
    let desk = m.form == Form::Desktop;
    let left = if desk {
        row_time(c.cx, m.time, &play_time(at))
    } else {
        time_label(c, &play_time(at), m.time, 400, color::TEXT_PRIMARY)
    }
    .frame(Some(labels.0), None, Alignment::LEADING);
    let right_text = match &p.ends {
        Some(at) => swiftly_l10n::t_args("Endet um %@", &[at.to_string().into()]),
        None => right_label(&p.t),
    };
    let right = if desk {
        row_time(c.cx, m.time, &right_text)
    } else {
        time_label(c, &right_text, m.time, 400, color::TEXT_PRIMARY)
    }
    .frame(Some(labels.1), None, Alignment::TRAILING);
    let mut sl = time_slider(c, bar_w);
    if c.tv && p.c.visible {
        sl = sl.focusable(focus_id("bar"), None);
    }
    let sl = sl.a11y(
        swiftly_ui::a11y::A11yNode::new(
            "scrubber",
            swiftly_ui::a11y::Role::Slider,
            swiftly_l10n::tr("Position"),
        )
        .with_range(at, 0.0, len.max(1.0))
        .with_value(swiftly_l10n::t_args(
            "%@ von %@",
            &[play_time(at).into(), play_time(len).into()],
        )),
    );
    let row = Node::hstack(Align::Center, Some(m.bar_gap), vec![left, sl, right])
        .padding(ins(0.0, m.edge, m.bottom + xray_lift(c.env, c.p.xray_fraction), m.edge));
    fill_frame(row, Alignment::BOTTOM)
}

fn scrim(c: &Ctx<'_>) -> Node {
    let (w, h) = (c.env.size.w, c.env.size.h);
    let veil = Node::rect(Color::new(0.0, 0.0, 0.0, 0.45), 0.0);
    let band = |a: &[(f32, f32)], bh: f32, top: bool| {
        let _ = top;
        let s = Color::new(0.0, 0.0, 0.0, a[0].0);
        let e = Color::new(0.0, 0.0, 0.0, a[a.len() - 1].0);
        // The base fill stays clear: a gradient paint is drawn ON TOP of the fill, so a black base would keep the whole band
        // dark and cut the picture at the band's lower edge.
        Node::rect(Color::CLEAR, 0.0)
            .paint(Paint::Linear {
                gradient: LinearGradient {
                    start: s,
                    end: e,
                    from: [0.0, 0.0],
                    to: [0.0, 1.0],
                },
                radius: 0.0,
            })
            .frame(Some(w), Some(bh), Alignment::CENTER)
    };
    let top_h = if c.tv { 260.0 } else { 200.0 };
    let bot_h = (if c.tv { 340.0 } else { 260.0 }) + xray_lift(c.env, c.p.xray_fraction);
    let tv = c.tv;
    // Catalyst `PlayerScrim`: the flat veil (black 45 %), a top band of 200 (55 %, held to 45 % of it, then out) and a bottom
    // band of 260 (clear, 42 % at 55 % of it, 62 % at the edge). The tv and the other forms keep their one-ramp bands.
    let kids = if c.m.form == Form::Desktop {
        let stops = |from: f32, to: f32, bh: f32, top: bool, y: f32| {
            let g = band(&[(from, 0.0), (to, 1.0)], bh, top);
            fill_frame(g.padding(ins(y, 0.0, 0.0, 0.0)), Alignment::TOP)
        };
        let hold = 0.45 * top_h;
        let knee = 0.55 * bot_h;
        let bottom_y = h - bot_h;
        vec![
            veil.frame(Some(w), Some(h), Alignment::CENTER),
            // Top: flat 55 % for 90, then out over 110.
            fill_frame(
                Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 0.0).frame(
                    Some(w),
                    Some(hold),
                    Alignment::CENTER,
                ),
                Alignment::TOP,
            ),
            stops(0.55, 0.0, top_h - hold, true, hold),
            // Bottom: out to 42 % over the first 143, then up to 62 % over the last 117.
            stops(0.0, 0.42, knee, false, bottom_y),
            stops(0.42, 0.62, bot_h - knee, false, bottom_y + knee),
        ]
    } else {
        vec![
            veil.frame(Some(w), Some(h), Alignment::CENTER),
            fill_frame(
                band(&[(0.55, 0.0), (0.0, 1.0)], top_h, true),
                Alignment::TOP,
            ),
            fill_frame(
                band(&[(0.0, 0.0), (0.62, 1.0)], bot_h, false),
                Alignment::BOTTOM,
            ),
        ]
    };
    let _ = tv;
    Node::zstack(Alignment::TOP_LEADING, kids)
}

/// Side of the X on the auto-skip button, in points.
const SKIP_X: f32 = 24.0;
/// The press target of that X: a 32 pt square around the 24 pt circle (the circle alone is hard to hit).
pub const SKIP_X_HIT: f32 = 32.0;
/// The space to the right of the X's target, inside the pill.
pub const SKIP_X_PAD: f32 = 6.0;
/// Width of the whole X column of the pill: the target and the space right of it. The countdown fill counts the column as
/// part of the pill, so it is the one number both the layout and the fill take.
pub const SKIP_X_COLUMN: f32 = SKIP_X_HIT + SKIP_X_PAD;

fn pill(c: &Ctx<'_>) -> Node {
    if c.m.form == Form::Desktop {
        return player_offer::pill(c);
    }
    let (p, m) = (c.p, &c.m);
    let dark = color(color::SURFACE_BASE);
    let (text, sub, share, next, skip_share) = match &p.offer.view {
        OfferView::Hidden => return Node::spacer().key("offer-none"),
        // Auto-skip on: the button carries the running countdown as its fill, like the card.
        OfferView::Button {
            label: l,
            next_episode,
            countdown,
        } => (
            swiftly_l10n::tr(l).to_owned(),
            None,
            None,
            *next_episode,
            *countdown,
        ),
        OfferView::Card {
            title,
            share,
            seconds_left,
        } => (
            swiftly_l10n::tr("Nächste Folge").to_owned(),
            Some(format!(
                "{title} \u{00B7} {}",
                swiftly_l10n::plural("Startet in %lld Sekunden", *seconds_left, &[])
            )),
            Some(*share),
            true,
            None,
        ),
    };
    let _ = next;
    let size = m.pill_text;
    let glyph = c.g.node("skip-end", size, dark);
    let pill_pad = if c.tv { 36.0 } else { 18.0 };
    let mut head = vec![glyph, label(c, &text, size, 600, color::SURFACE_BASE)];
    if c.tv {
        head.insert(0, Node::spacer_min(0.0));
        head.remove(0);
    }
    let mut body = vec![Node::hstack(Align::Center, Some(8.0), head)];
    if let Some(s) = sub {
        body.push(label(c, &s, size * 0.8, 400, color::SURFACE_BASE));
    }
    // The skip button that counts down to skip by itself carries an X that stops the countdown without skipping.
    let with_x = skip_share.is_some() && !c.tv;
    let x_w = if with_x { SKIP_X_COLUMN } else { 0.0 };
    let col =
        Node::vstack(Align::Start, Some(2.0), body).padding(ins(0.0, pill_pad, 0.0, pill_pad));
    let h = if share.is_some() {
        m.pill_h + size * 1.2
    } else {
        m.pill_h
    };
    let pill_radius = if c.tv { 18.0 } else { 12.0 };
    let mut back = vec![Node::rect(white(), pill_radius)];
    if let Some(s) = share {
        let w = 340.0_f32 * s as f32;
        back.push(
            Node::rect(Color::new(dark.r, dark.g, dark.b, 0.16), 0.0).frame(
                Some(w),
                Some(h),
                Alignment::LEADING,
            ),
        );
    }
    if let Some(s) = skip_share {
        // The skip button's countdown: the pill is about as wide as glyph + label + padding.
        let full = pill_pad * 2.0 + size + 8.0 + label_width(c, &text, size, 600) + x_w;
        back.push(
            Node::rect(Color::new(dark.r, dark.g, dark.b, 0.16), 0.0)
                .frame(Some(full * s as f32), Some(h), Alignment::LEADING)
                .key("offer-fill"),
        );
    }
    let col = col.frame(None, Some(h), Alignment::LEADING);
    let n = if with_x {
        // The pill's own press stays on the label side; the X has its own target: the 24 pt circle on the right edge
        // inside a 32 pt square that takes the press.
        let x =
            c.g.node("x", SKIP_X * 0.6, dark)
                .frame(Some(SKIP_X), Some(SKIP_X), Alignment::CENTER)
                .background(
                    Node::rect(Color::new(dark.r, dark.g, dark.b, 0.10), SKIP_X * 0.5),
                    Alignment::CENTER,
                )
                .frame(Some(SKIP_X_HIT), Some(SKIP_X_HIT), Alignment::CENTER)
                .key("offer-x")
                .a11y(swiftly_ui::a11y::A11yNode::new(
                    "offer-x",
                    swiftly_ui::a11y::Role::Button,
                    swiftly_l10n::tr("Nicht überspringen"),
                ))
                .on_tap(Action::from("offer-x"));
        let x = Node::vstack(
            Align::Center,
            Some(0.0),
            vec![Node::spacer(), x, Node::spacer()],
        )
        .frame(None, Some(h), Alignment::CENTER)
        .padding(ins(0.0, 0.0, 0.0, SKIP_X_PAD));
        let press = col.key("offer").on_tap(Action::from("offer"));
        Node::hstack(Align::Center, Some(0.0), vec![press, x])
    } else {
        col
    };
    let n = n
        .frame(None, Some(h), Alignment::LEADING)
        .background(Node::zstack(Alignment::LEADING, back), Alignment::LEADING)
        // The countdown fill follows the pill's rounded corners (its left edge is square, the pill's is not).
        .clipped_rounded(pill_radius);
    let n = if with_x {
        n
    } else {
        n.key("offer").on_tap(Action::from("offer"))
    };
    let n = if c.tv {
        n.focusable(focus_id("offer"), Some(FocusLook::tile(18.0)))
    } else {
        n
    };
    fill_frame(
        n.padding(ins(0.0, m.edge, m.bottom + m.bar_h + m.over_bar + xray_lift(c.env, c.p.xray_fraction), m.edge)),
        Alignment::BOTTOM_TRAILING,
    )
}

/// Gap kept between the lowest subtitle line and the top of the controls (`swiftly_rules::subtitle_lift` spacing).
const SUBTITLE_SPACING: f32 = 10.0;

/// Where the lowest subtitle line stands above the window's bottom edge: the look's own `base` margin (from the bottom of
/// the picture, so with the bar under it), and while the controls are up at least `SUBTITLE_SPACING` above the top of the
/// real bar (`bar_hit`), by the one rule every platform shares (`swiftly_rules::subtitle_lift`; this was a flat 7 % of the
/// height, which covered the bar on short windows).
fn subtitle_margin(base: f32, env: &Env, controls_visible: bool) -> f32 {
    // Catalyst build 61 measures from the top of the bar itself (the buttons row), not from the slider's touch area above it:
    // at 1280 x 800 the box ends 128 pt over the bottom (`bar_h` + `bottom` + the 10 of spacing).
    subtitle_margin_lifted(base, env, controls_visible, 0.0)
}

fn subtitle_margin_lifted(base: f32, env: &Env, controls_visible: bool, tray_lift: f32) -> f32 {
    let top = controls_visible.then(|| f64::from(bar_hit(env).0 + metrics(env).slider_top - tray_lift));
    swiftly_rules::subtitle_lift::subtitle_bottom_margin(
        f64::from(base),
        f64::from(env.size.h),
        top,
        f64::from(SUBTITLE_SPACING),
    ) as f32
}

/// App-drawn cue (`SubtitleOverlay.swift:112-193`): size = picture height * 0.0625 * 0.78, white semibold, black
/// shadow .63 with no blur, margin 16 (above the controls' top while they are up, `subtitle_margin`), the box as one rounded
/// surface over all lines (`caption_box`, `SubtitleBox`). Everything is measured from the visible picture, not from the
/// window: in a window of another shape the line stood in the black bar.
fn subtitle_desktop(c: &Ctx<'_>, s: &str) -> Node {
    let window = c.env.size;
    let (left, top, wide, high) = c.p.picture.unwrap_or((0.0, 0.0, window.w, window.h));
    // The bar under the picture: the look's margin starts above it, the controls lift from the window's own edge.
    let bar = window.h - (top + high);
    // The stored look (`utAussehen`): size, colour, outline, shadow, box and the raised position; without one the
    // defaults of the engine path (white, 0.0625 x 0.78 of the picture).
    let look = c.p.sub_style.clone();
    let (share, rgb, outline, shadow, boxed, margin_px, raise) = match &look {
        Some(l) => (
            l.text_share,
            l.colour,
            l.outline_em,
            l.shadow,
            l.background,
            l.margin_px as f32,
            l.margin_share as f32,
        ),
        None => (0.0625 * 0.78, 0xFF_FFFF, 0.0, true, false, 16.0, 0.0),
    };
    let box_alpha = look.as_ref().map_or(128, |l| l.box_alpha);
    let size = (high * share as f32).round().max(6.0);
    // The line keeps its own place; the controls push it up with their tempo and let it down slowly
    // (`controlsSpring`). Under Reduce Motion it jumps.
    let own = bar + margin_px + raise * high;
    let margin = subtitle_margin(own, c.env, false);
    let shelf = subtitle_margin(own, c.env, c.p.c.visible);
    let lift = shelf - margin;
    let tray_lift = subtitle_margin_lifted(own, c.env, c.p.c.visible, xray_lift(c.env, c.p.xray_fraction)) - shelf;
    let lift_motion = if c.env.reduce_motion {
        Motion::Instant
    } else if c.p.c.visible || c.p.c.layer.is_some() {
        swiftly_ui::feel::controls_in()
    } else {
        swiftly_ui::feel::sheet()
    };
    let style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size,
        weight: 600,
        ..base()
    });
    let ink = Color::new(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        1.0,
    );
    let text = |col: Color| Node::text(c.cx, s, &style, col, Some(3), swiftly_text::Align::Center);
    let mut layers = Vec::new();
    let reach = (outline as f32 * size).round();
    if reach >= 1.0 {
        // The outline: the line in black, eight steps around the text.
        for (dx, dy) in [
            (-1.0, 0.0),
            (1.0, 0.0),
            (0.0, -1.0),
            (0.0, 1.0),
            (-0.7, -0.7),
            (0.7, -0.7),
            (-0.7, 0.7),
            (0.7, 0.7),
        ] {
            // Moved, not padded: the letters stay in the middle of their outline and the line keeps its place.
            layers.push(text(Color::new(0.0, 0.0, 0.0, 1.0)).offset(
                reach * dx,
                reach * dy,
                Motion::Instant,
            ));
        }
    }
    if shadow {
        layers.push(text(Color::new(0.0, 0.0, 0.0, 0.63)).padding(ins(size * 0.04, 0.0, 0.0, 0.0)));
    }
    layers.push(text(ink));
    let mut t = Node::zstack(Alignment::TOP, layers);
    let w = wide * 0.9;
    if boxed {
        // One rounded surface behind all lines (`SubtitleBox`): the lines as the text lays them out, joined into one outline.
        let (lines, block) = crate::caption_box::lines_of(c.cx, s, &style, Some(w), Some(3));
        t = match crate::caption_box::node(
            c.cx,
            crate::caption_box::PLAYER,
            &lines,
            block,
            size,
            box_alpha,
        ) {
            Some(shape) => t.background(shape, Alignment::TOP),
            None => {
                let (side, up) = crate::caption_box::padding(size);
                t.padding(ins(up, side, up, side)).background(
                    crate::caption_box::plain(box_alpha, size),
                    Alignment::CENTER,
                )
            }
        };
    }
    fill_frame(
        t.frame(Some(w), None, Alignment::TOP).padding(ins(
            0.0,
            left,
            margin,
            window.w - left - wide,
        )),
        Alignment::BOTTOM,
    )
    .offset(0.0, -lift, lift_motion)
    .frame(None, None, Alignment::BOTTOM)
    .offset(0.0, -tray_lift, Motion::Instant)
    .key("subtitle")
}

fn subtitle(c: &Ctx<'_>) -> Option<Node> {
    let s = c.p.t.subtitle.as_ref()?;
    let m = &c.m;
    if m.form == Form::Desktop {
        return Some(subtitle_desktop(c, s));
    }
    let lift = if c.p.c.visible {
        m.bottom + m.bar_h + m.over_bar + 10.0
    } else {
        m.bottom + 36.0
    };
    let t = Node::text(
        c.cx,
        s,
        &swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size: m.sub,
            weight: 600,
            ..base()
        }),
        white(),
        Some(3),
        swiftly_text::Align::Center,
    )
    .padding(ins(4.0, 12.0, 4.0, 12.0))
    .background(
        Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 6.0),
        Alignment::CENTER,
    );
    Some(fill_frame(t.padding(ins(0.0, m.edge, lift, m.edge)), Alignment::BOTTOM).key("subtitle"))
}

/// The small "2×" label at the top while a hold on the picture runs the engine at 2x (the iPhone's capsule: the fast-forward
/// glyph and the figure on the base surface at 82 %). Nothing to hit: the pointer is still on the picture.
fn hold_label(c: &Ctx<'_>) -> Option<Node> {
    if !c.p.t.holding {
        return None;
    }
    // `SwiftlyBadge(.glass)`: `labelTile` with its symbol 6 beside it, on the menu's dark at 72 %.
    let (glyph, figure, weight, gap, veil) = if c.m.form == Form::Desktop {
        (13.0, 13.0, 400, 6.0, 0.72)
    } else {
        (12.0, 14.0, 600, 5.0, 0.82)
    };
    let glyph = c.g.icons().node("fast-forward.fill", glyph, false, white());
    let figure = time_label(c, "2×", figure, weight, color::TEXT_PRIMARY);
    let capsule = Node::hstack(Align::Center, Some(gap), vec![glyph, figure])
        .padding(ins(6.0, 12.0, 6.0, 12.0))
        .background(
            Node::rect(rgba(color::SURFACE_BASE, veil), 20.0),
            Alignment::CENTER,
        );
    let motion = swiftly_ui::feel::of(swiftly_motion::catalogue::Id::Select);
    Some(
        fill_frame(capsule.padding(ins(8.0, 0.0, 0.0, 0.0)), Alignment::TOP)
            .appear_from(1.0, 0.0)
            .appear_after_first_build()
            .exit_to(1.0, 0.0)
            .opacity(1.0, motion)
            .key("hold-label"),
    )
}

fn jump_mark(c: &Ctx<'_>) -> Option<Node> {
    let (bearing, secs) = c.p.c.jump_display?;
    let desk = c.m.form == Form::Desktop;
    let sign = if bearing < 0 { "−" } else { "+" };
    let g = c.g.node(
        skip_glyph_name(bearing > 0),
        if desk { 32.0 } else { 40.0 },
        white(),
    );
    // The same bounce as on the button, anew with every jump of the chain.
    let g = if desk {
        let bounce = if bearing < 0 {
            c.p.bounce.0
        } else {
            c.p.bounce.1
        };
        g.scaled(bounce, Motion::Instant)
    } else {
        g
    };
    let t = label(
        c,
        &format!("{sign}{}", swiftly_l10n::t_args("%lld s", &[secs.into()])),
        13.0,
        500,
        color::TEXT_PRIMARY,
    );
    let gap = if desk { dtok::SPACE_XS } else { 6.0 };
    let n = Node::vstack(Align::Center, Some(gap), vec![g, t])
        .frame(Some(108.0), Some(108.0), Alignment::CENTER)
        .background(
            Node::rect(Color::new(0.0, 0.0, 0.0, 0.45), 54.0),
            Alignment::CENTER,
        );
    let side = if bearing < 0 {
        Alignment::LEADING
    } else {
        Alignment::TRAILING
    };
    let w = c.env.size.w;
    let pad = if desk { 48.0 } else { w * 0.12 };
    let motion = if desk {
        swiftly_ui::feel::toggle()
    } else {
        swiftly_ui::feel::of(swiftly_motion::catalogue::Id::SkipDisplay)
    };
    Some(
        window_middle(c, n.padding(ins(0.0, pad, 0.0, pad)), side)
            .appear_from(1.0, 0.0)
            .appear_after_first_build()
            .exit_to(1.0, 0.0)
            .opacity(1.0, motion)
            .key("jump"),
    )
}

fn row(c: &Ctx<'_>, key: &str, action: &str, text: &str, selected: bool) -> Node {
    let m = &c.m;
    let tv = c.tv;
    let size = if tv { 28.0 } else { 16.0 };
    let mut kids = vec![
        label(
            c,
            text,
            size,
            if selected { 600 } else { 400 },
            color::TEXT_PRIMARY,
        ),
        Node::rest(),
    ];
    if selected {
        kids.push(c.g.node("check", size, white()));
    }
    let n = Node::hstack(Align::Center, Some(10.0), kids)
        .padding(ins(0.0, 10.0, 0.0, 10.0))
        .frame(None, Some(m.row_h), Alignment::LEADING);
    let n = n.key(key).on_tap(Action::from(action));
    if tv {
        n.focusable(focus_id(key), Some(FocusLook::tile(14.0)))
    } else {
        n
    }
}

fn column(c: &Ctx<'_>, title: &str, rows: Vec<Node>, width: Option<f32>) -> Node {
    let mut kids = vec![
        label(
            c,
            title,
            if c.tv { 36.0 } else { 20.0 },
            700,
            color::TEXT_PRIMARY,
        )
        .padding(ins(0.0, 10.0, 8.0, 0.0)),
    ];
    kids.extend(rows);
    Node::vstack(Align::Start, Some(0.0), kids).frame(width, None, Alignment::TOP_LEADING)
}

fn delay_row(c: &Ctx<'_>, tag: &str, ms: i64) -> Node {
    let size = if c.tv { 24.0 } else { 14.0 };
    let step = |sign: &str, symbol: &str| {
        let key = format!("delay:{tag}:{sign}");
        let b = label(c, symbol, size + 6.0, 600, color::TEXT_PRIMARY).frame(
            Some(c.m.button),
            Some(c.m.row_h),
            Alignment::CENTER,
        );
        let b = b.key(key.as_str()).on_tap(Action::from(key.as_str()));
        if c.tv {
            b.focusable(focus_id(key.as_str()), Some(FocusLook::tile(14.0)))
        } else {
            b
        }
    };
    Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            label(
                c,
                swiftly_l10n::tr("Verzögerung"),
                size,
                400,
                color::TEXT_SECONDARY,
            ),
            Node::rest(),
            step("-", "−"),
            label(c, &format!("{ms} ms"), size, 500, color::TEXT_PRIMARY),
            step("+", "+"),
        ],
    )
    .padding(ins(8.0, 10.0, 0.0, 10.0))
}

/// The "Geschwindigkeit" rows: the speeds, their labels and the marked one come from the core's menu
/// (`PlayerVm::menu`); a press sends the speed back (`tempo:{value}`). Nothing is listed or formatted here.
fn speed_rows(c: &Ctx<'_>, desk: bool) -> Vec<Node> {
    c.p.player_menu
        .speeds
        .iter()
        .map(|r| {
            let key = format!("tempo:{}", r.value);
            let text = swiftly_l10n::t(&r.label);
            if desk {
                row_desktop(c, &key, &key, &text, r.selected)
            } else {
                row(c, &key, &key, &text, r.selected)
            }
        })
        .collect()
}

/// The "Untertitel-Versatz" rows: the value, the four steps and the reset, all from the core's menu. A press sends
/// `offset:{step_ms}` or `offset:reset`. `width` is the column's width; the four steps share it.
fn offset_rows(c: &Ctx<'_>, width: f32) -> Node {
    let menu = &c.p.player_menu;
    let desk = c.m.form == Form::Desktop;
    let size = if c.tv {
        24.0
    } else if desk {
        14.0
    } else {
        15.0
    };
    let height = if desk { 28.0 } else { c.m.row_h };
    let press = |key: &str, inner: Node, w: Option<f32>, live: bool| {
        let n = inner.frame(w, Some(height), Alignment::CENTER);
        let n = if desk && live {
            n.hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_SMALL)
        } else {
            n
        };
        let n = n.key(key);
        if !live {
            return n;
        }
        let n = n.on_tap(Action::from(key));
        if c.tv {
            n.focusable(focus_id(key), Some(FocusLook::tile(14.0)))
        } else {
            n
        }
    };
    let head = Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            label(
                c,
                &swiftly_l10n::t(menu.offset_title),
                size,
                400,
                color::TEXT_SECONDARY,
            ),
            Node::rest(),
            label(
                c,
                &menu.offset_text,
                size + 1.0,
                500,
                if menu.can_reset {
                    color::TEXT_PRIMARY
                } else {
                    color::TEXT_SECONDARY
                },
            ),
        ],
    )
    .padding(ins(8.0, 10.0, 0.0, 10.0));
    let step_w = ((width - 20.0) / menu.offset_steps.len().max(1) as f32).max(36.0);
    let steps = Node::hstack(
        Align::Center,
        Some(0.0),
        menu.offset_steps
            .iter()
            .map(|s| {
                press(
                    &format!("offset:{}", s.step_ms),
                    label(c, &s.label, size, 500, color::TEXT_PRIMARY),
                    Some(step_w),
                    true,
                )
            })
            .collect(),
    )
    .padding(ins(0.0, 10.0, 0.0, 10.0));
    let reset = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![
            press(
                "offset:reset",
                label(
                    c,
                    &swiftly_l10n::t(menu.reset_label),
                    size,
                    400,
                    if menu.can_reset {
                        crate::look_glow::accent()
                    } else {
                        color::TEXT_TERTIARY
                    },
                )
                .padding(ins(0.0, 10.0, 0.0, 10.0)),
                None,
                menu.can_reset,
            ),
            Node::rest(),
        ],
    );
    Node::vstack(Align::Start, Some(2.0), vec![head, steps, reset])
}

/// "+0,05 s", "+0.05 s", "+0,05 с": the sign, the separator and the unit of the app's language (`PK/Delay.swift`).
fn delay_text(ms: i64) -> String {
    let figure =
        Delay::from_milliseconds(ms).figure(swiftly_vm::decimal_separator(&menu_language()));
    swiftly_l10n::t_args("%@ s", &[figure.into()])
}

/// A menu row of the Mac layers (`PL:205`): check slot 17 on the left, 15 regular, selected white else #CCC, pad
/// 10x7, hover fill white 6 % radius 12.
/// The body of a layer row (`LayersRow`): the check column and the text, over the whole width of the column. The row takes
/// the width (`frame(maxWidth: .infinity, alignment: .leading)`); a `Spacer` beside the text would hand it half of what
/// is left, and "Unbegrenzt" would read "Unbegre..." in a 200 pt column.
fn row_layout(check: Node, text: Node) -> Node {
    let row = Node::hstack(
        Align::Center,
        Some(4.0),
        vec![check.frame(Some(17.0), None, Alignment::CENTER), text],
    )
    .padding(ins(7.0, 10.0, 7.0, 10.0));
    crate::browse::wide(row, Alignment::LEADING)
}

fn row_desktop(c: &Ctx<'_>, key: &str, action: &str, text: &str, selected: bool) -> Node {
    let check = if selected {
        c.g.node("check", 13.0, white())
    } else {
        Node::fixed(13.0, 13.0)
    };
    let tone = if selected {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_SECONDARY
    };
    row_layout(check, label(c, text, 15.0, 400, tone))
        .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CONTROL)
        .key(key)
        .on_tap(Action::from(action))
}

/// The base of every layer (`LayersReason`): the picture blurred (`.ultraThinMaterial`) under the ground colour at 0.72.
/// The desktop uses the renderer's backdrop blur; the other forms keep the flat dim.
fn layer_dim(c: &Ctx<'_>, flat: f32) -> Node {
    if c.m.form == Form::Desktop {
        Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0).paint(Paint::Blur {
            blur: LAYER_BLUR,
            tint: rgba(color::SURFACE_BASE, 0.72),
            radius: 0.0,
        })
    } else {
        Node::rect(Color::new(0.0, 0.0, 0.0, flat), 0.0)
    }
}

/// Blur radius of the layer base in points (the system's ultra thin material).
const LAYER_BLUR: f32 = swiftly_design::look_generated::blur::LAYER_BASE.sigma as f32;

/// Where a layer's columns start from the top (`PL` rail line plus the heading gap).
fn layer_columns_top(m: &Metrics) -> f32 {
    m.rail_top + m.button / 2.0 + 50.0 - 0.5
}

/// The width of the Audio and Subtitle columns: 360 pt, narrower when the window cannot hold both between its margins.
fn track_column_width(c: &Ctx<'_>) -> f32 {
    ((c.env.size.w - 2.0 * c.m.edge - 45.0) / 2.0).clamp(160.0, 360.0)
}

/// A column: its heading stays, its rows scroll (`PL:192`: `ScrollView`, 12 at the bottom, no indicator).
fn column_desktop(c: &Ctx<'_>, title: &str, rows: Vec<Node>, width: f32) -> Node {
    let head = label(c, title, 17.0, 600, color::TEXT_PRIMARY).padding(ins(0.0, 10.0, 6.0, 10.0));
    let head_h =
        c.cx.measure_text(
            title,
            &swiftly_text::TextStyle::from(swiftly_design::TextStyle {
                size: dtok::TEXT_HEADING_CATEGORY.size,
                weight: 600,
                ..base()
            }),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .h + 6.0;
    let room = (c.env.size.h - layer_columns_top(&c.m) - head_h).max(60.0);
    let list = Node::vstack(Align::Start, Some(2.0), rows).padding(ins(0.0, 0.0, 12.0, 0.0));
    let body = Node::scroll(Axis::Vertical, None, list).frame(
        Some(width),
        Some(room),
        Alignment::TOP_LEADING,
    );
    Node::vstack(Align::Start, Some(0.0), vec![head, body]).frame(
        Some(width),
        None,
        Alignment::TOP_LEADING,
    )
}

/// The width of the search panel: both track columns together, narrower in a narrow window.
fn search_width(c: &Ctx<'_>) -> f32 {
    (c.env.size.w - 2.0 * c.m.edge).clamp(200.0, 560.0)
}

/// A control of the search panel: tappable, named for the accessibility tree and the scripted runs, focusable on tv.
fn search_control(c: &Ctx<'_>, n: Node, key: &str, name: &str) -> Node {
    let n = n
        .key(key)
        .a11y_label(swiftly_ui::a11y::Role::Button, name)
        .on_tap(Action::from(key));
    if c.tv {
        n.focusable(focus_id(key), Some(FocusLook::tile(12.0)))
    } else {
        n
    }
}

/// "Untertitel suchen …" in the Subtitles column.
fn search_entry(c: &Ctx<'_>, desktop: bool) -> Node {
    let text = swiftly_l10n::t("Untertitel suchen …");
    let n = if desktop {
        row_desktop(c, "search:open", "search:open", &text, false)
    } else {
        row(c, "search:open", "search:open", &text, false)
    };
    search_control(c, n, "search:open", &text)
}

/// The core's subtitle search drawn as it is (`SubtitleSearchPart`): the language chips, then the rows of the phase.
/// Nothing is decided here; a press only sends the row's id back.
fn search_rows(c: &Ctx<'_>, part: &swiftly_vm::SubtitleSearchPart) -> Vec<Node> {
    use swiftly_vm::SubtitleSearchPhase as Phase;
    let size = if c.tv { 26.0 } else { 15.0 };
    let small = if c.tv { 22.0 } else { 13.0 };
    let chips: Vec<Node> = part
        .languages
        .iter()
        .map(|l| {
            let (tone, weight) = if l.selected {
                (color::TEXT_PRIMARY, 600)
            } else {
                (color::TEXT_SECONDARY, 400)
            };
            // The chip keeps the width of its own text (the bold selected one was cut to "Deuts...").
            let chip = label(c, &l.label, size, weight, tone)
                .frame(
                    Some(label_width(c, &l.label, size, weight) + 2.0),
                    None,
                    Alignment::CENTER,
                )
                .padding(ins(6.0, 12.0, 6.0, 12.0));
            let chip = if l.selected {
                chip.background(
                    Node::rect(color(color::RING_PROGRESS), 14.0),
                    Alignment::CENTER,
                )
            } else {
                chip.hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CARD)
            };
            search_control(c, chip, &format!("search:lang:{}", l.value), &l.label)
        })
        .collect();
    let mut rows =
        vec![Node::hstack(Align::Center, Some(8.0), chips).padding(ins(2.0, 10.0, 8.0, 10.0))];
    match part.phase {
        Phase::Idle | Phase::Loading => rows.push(
            loader(c.p.turn)
                .frame(Some(34.0), Some(34.0), Alignment::CENTER)
                .padding(ins(24.0, 10.0, 0.0, 10.0)),
        ),
        Phase::Results | Phase::Downloading => {
            for r in &part.rows {
                let mut lines = vec![
                    label(c, &r.title, size, 400, color::TEXT_PRIMARY),
                    label(c, &r.source_line, small, 400, color::TEXT_SECONDARY),
                ];
                if !r.meta_line.is_empty() {
                    lines.push(label(c, &r.meta_line, small, 400, color::TEXT_SECONDARY));
                }
                let mut kids = vec![Node::vstack(Align::Start, Some(2.0), lines)];
                if r.busy {
                    kids.push(Node::rest());
                    kids.push(label(c, "…", size, 600, color::TEXT_PRIMARY));
                }
                let row = crate::browse::wide(
                    Node::hstack(Align::Center, Some(10.0), kids)
                        .padding(ins(7.0, 10.0, 7.0, 10.0)),
                    Alignment::LEADING,
                )
                .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CONTROL);
                let name = format!("{}, {}", r.title, r.source_line);
                rows.push(search_control(
                    c,
                    row,
                    &format!("search:dl:{}", r.id),
                    &name,
                ));
            }
        }
        Phase::Empty | Phase::NoProvider | Phase::Failed | Phase::Done => {
            let text = part.message.clone().unwrap_or_default();
            rows.push(
                label(c, &text, size, 400, color::TEXT_SECONDARY)
                    .padding(ins(16.0, 10.0, 0.0, 10.0)),
            );
        }
    }
    rows
}

/// Minus, value (15 mono), plus and a reset that hides at 0 (`PL:267`).
fn delay_row_desktop(c: &Ctx<'_>, tag: &str, ms: i64) -> Node {
    let step = |key: String, inner: Node| {
        inner
            .frame(Some(30.0), Some(28.0), Alignment::CENTER)
            .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_SMALL)
            .key(key.as_str())
            .on_tap(Action::from(key.as_str()))
    };
    let mut kids = vec![
        label(
            c,
            swiftly_l10n::tr("Verzögerung"),
            13.0,
            400,
            color::TEXT_SECONDARY,
        ),
        Node::rest(),
        step(
            format!("delay:{tag}:-"),
            label(c, "−", 15.0, 600, color::TEXT_PRIMARY),
        ),
        label(c, &delay_text(ms), 15.0, 500, color::TEXT_PRIMARY),
        step(
            format!("delay:{tag}:+"),
            label(c, "+", 15.0, 600, color::TEXT_PRIMARY),
        ),
    ];
    if ms != 0 {
        kids.push(step(
            format!("delay:{tag}:0"),
            c.g.node("gobackward", 14.0, white()),
        ));
    }
    Node::hstack(Align::Center, Some(4.0), kids).padding(ins(8.0, 10.0, 0.0, 10.0))
}

/// The chapter list: the core's rows (`PlayerVm::chapters`), the running one marked, a press sends `JumpToChapter`.
/// The title of a chapter without a name is the core's numbered fallback; the start time stands right of it.
fn chapter_column(c: &Ctx<'_>) -> Node {
    let part = &c.p.chapter_list;
    let rows: Vec<Node> = part
        .rows
        .iter()
        .map(|r| {
            let check = if r.current {
                c.g.node("check", 13.0, white())
            } else {
                Node::fixed(13.0, 13.0)
            };
            let name = r.name.clone().unwrap_or_else(|| {
                swiftly_l10n::t_args(part.number_title, &[swiftly_l10n::Arg::Int(r.number)])
            });
            let (tone, weight) = if r.current {
                (color::TEXT_PRIMARY, 600)
            } else {
                (color::TEXT_SECONDARY, 400)
            };
            let line = Node::hstack(
                Align::Center,
                Some(12.0),
                vec![
                    label(c, &name, 15.0, weight, tone),
                    Node::rest(),
                    time_label(c, &play_time(r.start), 13.0, 400, color::TEXT_SECONDARY),
                ],
            );
            row_layout(check, line)
                .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CONTROL)
                .key(format!("chapter:{}", r.index).as_str())
                .on_tap(Action::from(format!("chapter:{}", r.index).as_str()))
        })
        .collect();
    column_desktop(c, &swiftly_l10n::t(part.title), rows, track_column_width(c))
}

/// The layers on the Mac (`PL:137-259`): darkened picture, columns centred with gap 45 from iconTop + 50, the only
/// header item is the X at the rail position.
fn layer_desktop(c: &Ctx<'_>, which: PlayerLayer) -> Node {
    let (p, m) = (c.p, &c.m);
    let dim = layer_dim(c, 0.72)
        .key("layer-close")
        .on_tap(Action::from("layer-close"));
    let cols: Vec<Node> = if let (PlayerLayer::Tracks, Some(part)) = (which, &p.search) {
        vec![column_desktop(
            c,
            &part.title,
            search_rows(c, part),
            search_width(c),
        )]
    } else if which == PlayerLayer::Chapters {
        vec![chapter_column(c)]
    } else if which == PlayerLayer::Tracks {
        let mut audio: Vec<Node> = p
            .tracks
            .audio
            .iter()
            .map(|t| {
                row_desktop(
                    c,
                    &format!("audio:{}", t.index),
                    &format!("audio:{}", t.index),
                    &t.label,
                    t.selected,
                )
            })
            .collect();
        let mut subs = vec![row_desktop(
            c,
            "sub:-1",
            "sub:-1",
            swiftly_l10n::tr("Aus"),
            p.tracks.subtitles_off,
        )];
        subs.extend(p.tracks.subtitles.iter().map(|t| {
            row_desktop(
                c,
                &format!("sub:{}", t.index),
                &format!("sub:{}", t.index),
                &t.label,
                t.selected,
            )
        }));
        audio.push(delay_row_desktop(c, "audio", p.tracks.audio_delay_ms));
        if p.search_offered {
            subs.push(search_entry(c, true));
        }
        subs.push(offset_rows(c, track_column_width(c)));
        vec![
            column_desktop(c, swiftly_l10n::tr("Audio"), audio, track_column_width(c)),
            column_desktop(
                c,
                swiftly_l10n::tr("Untertitel"),
                subs,
                track_column_width(c),
            ),
        ]
    } else {
        let picture = vec![
            row_desktop(c, "fill:0", "fill:0", swiftly_l10n::tr("Original"), !p.fill),
            row_desktop(c, "fill:1", "fill:1", swiftly_l10n::tr("Füllen"), p.fill),
        ];
        let mut sleep = vec![row_desktop(
            c,
            "sleep:off",
            "sleep:0",
            swiftly_l10n::tr("Aus"),
            p.c.sleep_minutes.is_none(),
        )];
        for mins in SLEEP_CHOICES {
            sleep.push(row_desktop(
                c,
                &format!("sleep:{mins}"),
                &format!("sleep:{mins}"),
                &swiftly_l10n::t_args("%lld Min.", &[i64::from(mins).into()]),
                p.c.sleep_minutes == Some(mins),
            ));
        }
        // "noch 14 Min.": the core's deadline against the clock, worded by the core; shown on every frame, no timer here.
        if let Some(text) =
            p.c.sleep_deadline_ms
                .and_then(|d| swiftly_vm::sleep_remaining_text(d, now_unix_ms()))
        {
            sleep.push(label(c, &text, 13.0, 400, color::TEXT_SECONDARY));
        }
        let shield = vec![
            row_desktop(c, "tech:0", "tech:0", swiftly_l10n::tr("Aus"), !p.tech),
            row_desktop(c, "tech:1", "tech:1", swiftly_l10n::tr("An"), p.tech),
        ];
        let mut cols = Vec::new();
        // "Gemeinsam" comes first: who is there, and below it the exit (`PlayerLayers.swift:461-487`).
        if let Some((name, _)) = &p.group {
            cols.push(column_desktop(
                c,
                &swiftly_l10n::t_args("Gemeinsam · %@", &[name.as_str().into()]),
                group_rows(c, 15.0),
                200.0,
            ));
        }
        cols.extend(vec![
            column_desktop(
                c,
                &swiftly_l10n::t(p.player_menu.speed_title),
                speed_rows(c, true),
                200.0,
            ),
            column_desktop(c, swiftly_l10n::tr("Bild"), picture, 200.0),
            column_desktop(c, swiftly_l10n::tr("Schlafzeit"), sleep, 200.0),
            column_desktop(c, swiftly_l10n::tr("Technikschild"), shield, 200.0),
        ]);
        if let Some(q) = &p.c.quality {
            let mut quality = vec![row_desktop(
                c,
                "q:dp",
                "quality:dp",
                swiftly_l10n::tr("Direct Play"),
                q.direct_play,
            )];
            for cap in QUALITY_CAPS {
                let text = if cap == 0 {
                    swiftly_l10n::tr("Unbegrenzt").to_owned()
                } else {
                    swiftly_l10n::t_args("%lld Mbit/s", &[cap.into()])
                };
                quality.push(row_desktop(
                    c,
                    &format!("q:{cap}"),
                    &format!("quality:{cap}"),
                    &text,
                    !q.direct_play && q.limit == cap,
                ));
            }
            cols.push(column_desktop(
                c,
                swiftly_l10n::tr("Qualität"),
                quality,
                200.0,
            ));
        }
        cols
    };
    let body = fill_frame(
        // The columns keep the Mac's side margin (`m.edge`): a window too narrow for two 360 pt columns narrows them, so
        // the first never touches the window edge (at 125 % the Audio column started 7 px from it).
        Node::hstack(Align::Start, Some(45.0), cols).padding(ins(
            layer_columns_top(m),
            m.edge,
            0.0,
            m.edge,
        )),
        Alignment::TOP,
    );
    // Catalyst: the layer's X is the player's X (`SwiftlyCloseButton`), the glass circle on the same spot.
    let x = glass_circle(
        c,
        "x",
        "layer-x",
        "layer-close",
        swiftly_l10n::tr("Schließen (Esc)"),
        true,
    )
    .padding(ins(m.rail_top, 0.0, 0.0, m.edge));
    fill_frame(
        Node::zstack(
            Alignment::TOP_LEADING,
            vec![dim, body, fill_frame(x, Alignment::TOP_TRAILING)],
        )
        .key("layer"),
        Alignment::TOP_LEADING,
    )
}

// ---- the menu box under the capsule ----------------------------------------------------------------------------

/// Width of the box (pt).
const PM_W: f32 = 300.0;
const PM_PAD: f32 = 6.0;

fn extras_of(p: &Params) -> RailExtras {
    RailExtras {
        chapters: !p.chapter_list.rows.is_empty(),
        episodes: p.episodes || p.t.live.is_some(),
        handover: p.group.is_none() && !p.targets.is_empty(),
    }
}

/// The capsule's slots (window points) for the current window and buttons.
fn capsule_slots(env: &Env, extras: RailExtras, tv: bool) -> crate::player_menu_box::Slots {
    let m = metrics(env);
    let (hw, hh, _) = cap_dims(tv);
    let desk = m.form == Form::Desktop;
    let extras = RailExtras {
        handover: extras.handover && !tv,
        ..extras
    };
    // Desktop: the rail line; touch and tv: the header row (top padding `m.top`, the row's right padding). The tv has no
    // X, so its capsule ends at the edge: the (absent) X slot is pushed out to the right.
    let (right, mid) = if desk {
        (env.size.w - m.edge, m.rail_top + m.button / 2.0)
    } else if tv {
        (env.size.w - m.edge + hh + CAP_GAP, m.top + hh / 2.0)
    } else {
        (
            env.size.w - m.edge + (m.button - m.glyph) / 2.0,
            m.top + hh / 2.0,
        )
    };
    if desk {
        // Desktop: the speaker is one more half at the end of the menu capsule; fullscreen and close sit in their own capsule.
        return crate::player_menu_box::desktop_slots(
            right,
            mid,
            capsule_halves(extras) + 1,
            hw,
            hh,
        );
    }
    crate::player_menu_box::slots(right, mid, capsule_halves(extras), hw, hh)
}

/// The rectangle of the half a menu hangs under.
fn half_rect(
    env: &Env,
    extras: RailExtras,
    from: crate::player_menu_box::Half,
    tv: bool,
) -> swiftly_layout::Rect {
    use crate::player_menu_box::Half;
    let s = capsule_slots(env, extras, tv);
    let panel = usize::from(extras.chapters || extras.episodes);
    let i = match from {
        Half::Folgen => 0,
        Half::Tracks => panel,
        Half::Settings => panel + 1,
        Half::Handoff => panel + 2,
    };
    s.halves[i.min(s.halves.len() - 1)]
}

/// The rectangle a menu box hangs on, on the desktop: its pill of the bottom row (the widths come from the names, as the
/// pills lay out: 14 + symbol 20 + 8 + name + 16, 8 apart), or the hand-over circle at the top right.
fn desk_anchor(c: &Ctx<'_>, from: crate::player_menu_box::Half) -> swiftly_layout::Rect {
    use crate::player_menu_box::Half;
    let m = &c.m;
    let (w, h) = (c.env.size.w, c.env.size.h);
    if from == Half::Handoff {
        let x = w - m.edge - 3.0 * m.button - 2.0 * CAP_GAP;
        return swiftly_layout::Rect::new(x, m.rail_top, m.button, m.button);
    }
    let st = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: m.pill_text,
        weight: 400,
        tracking: 0.0,
        uppercase: false,
    })
    .onest();
    let width = |t: &str| {
        14.0 + 20.0
            + 8.0
            + c.cx
                .measure_text(t, &st, Some(1), swiftly_layout::Proposal::NIL)
                .w
            + 16.0
    };
    let mut names: Vec<(Half, f32)> = Vec::new();
    if c.p.t.live.is_some() {
        names.push((Half::Folgen, width(swiftly_l10n::tr("Sender"))));
    } else if c.p.episodes {
        names.push((Half::Folgen, width(swiftly_l10n::tr("Folgen"))));
    } else if !c.p.chapter_list.rows.is_empty() {
        names.push((Half::Folgen, width(swiftly_l10n::tr("Kapitel"))));
    }
    names.push((Half::Tracks, width(swiftly_l10n::tr("Untertitel & Ton"))));
    names.push((Half::Settings, width(swiftly_l10n::tr("Einstellungen"))));
    let mut x = m.edge;
    if c.p.xray_available { x += width("X-Ray") + CAP_GAP; }
    let y = h - BAR_ROW_BOTTOM - m.pill_h - xray_lift(c.env, c.p.xray_fraction);
    for (half, pw) in names {
        if half == from {
            return swiftly_layout::Rect::new(x, y, pw, m.pill_h);
        }
        x += pw + CAP_GAP;
    }
    swiftly_layout::Rect::new(m.edge, y, 0.0, m.pill_h)
}

fn pm_text(c: &Ctx<'_>, s: &str, w: u16, tone: swiftly_design::Colour) -> Node {
    label(c, s, if c.tv { 18.0 } else { 15.0 }, w, tone)
}

fn pm_row(c: &Ctx<'_>, it: &crate::player_menu_box::Item, hl: Option<usize>) -> Node {
    let on = |act: usize| hl == Some(act);
    let hover = color(color::SURFACE_SELECTED);
    let wide = |n: Node| crate::browse::wide(n, Alignment::LEADING);
    let n = pm_row_node(c, it, hl, &on, hover, &wide);
    // The tv walks the box with the D-pad: every pressable row is a focus target.
    match (c.tv, it.act()) {
        (true, Some(act)) => n.focusable(
            focus_id(format!("pm:{act}").as_str()),
            Some(FocusLook::tile(8.0)),
        ),
        _ => n,
    }
}

fn pm_row_node(
    c: &Ctx<'_>,
    it: &crate::player_menu_box::Item,
    hl: Option<usize>,
    on: &dyn Fn(usize) -> bool,
    hover: Color,
    wide: &dyn Fn(Node) -> Node,
) -> Node {
    use crate::player_menu_box::Item;
    let _ = hl;
    match it {
        Item::Season { text, act } => {
            let cap = Node::hstack(
                Align::Center,
                Some(6.0),
                vec![
                    pm_text(c, text, 600, color::TEXT_PRIMARY),
                    c.g.node("caret-right", 12.0, color(color::TEXT_TERTIARY)),
                ],
            )
            .padding(ins(8.0, 12.0, 8.0, 10.0))
            .background(
                Node::rect(color(color::SURFACE_CONTROL), 10.0),
                Alignment::CENTER,
            )
            .hover_surface(hover, 10.0)
            .selected(on(*act))
            .key(format!("pm:{act}").as_str())
            .on_tap(Action::from(format!("pm:{act}").as_str()));
            wide(cap.padding(ins(0.0, 10.0, 0.0, 0.0)).frame(
                None,
                Some(it.height()),
                Alignment::LEADING,
            ))
        }
        Item::Episode {
            card,
            title,
            sub,
            progress,
            watched,
            current,
            act,
        } => {
            let (tw, th) = (64.0, 36.0);
            let mut pic = vec![Node::rect(color(color::SURFACE_CONTROL), 8.0).frame(
                Some(tw),
                Some(th),
                Alignment::CENTER,
            )];
            if let Some(Some((img, a))) = c.p.card_imgs.get(*card) {
                pic.push(Node::image(*img, tw, th, 8.0).opacity(*a, Motion::Instant));
            }
            if *watched {
                pic.push(Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 0.0).frame(
                    Some(tw),
                    Some(th),
                    Alignment::CENTER,
                ));
            }
            if let Some(share) = progress.filter(|_| !*watched) {
                pic.push(Node::rect(Color::new(1.0, 1.0, 1.0, 0.9), 0.0).frame(
                    Some(tw * share),
                    Some(3.0),
                    Alignment::LEADING,
                ));
            }
            let pic = Node::zstack(Alignment::BOTTOM_LEADING, pic)
                .frame(Some(tw), Some(th), Alignment::CENTER)
                .clipped_rounded(8.0);
            let tint = if *current {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_SECONDARY
            };
            let mut lines = vec![pm_text(c, title, if *current { 600 } else { 500 }, tint)];
            if let Some(sub) = sub {
                lines.push(label(
                    c,
                    sub,
                    if c.tv { 15.0 } else { 13.0 },
                    400,
                    color::TEXT_TERTIARY,
                ));
            }
            let mut kids = vec![
                pic,
                Node::vstack(Align::Start, Some(1.0), lines).layout_priority(1.0),
                Node::spacer(),
            ];
            if *watched {
                kids.push(c.g.node("check", 12.0, color(color::TEXT_SECONDARY)));
            }
            wide(
                Node::hstack(Align::Center, Some(12.0), kids)
                    .padding(ins(0.0, 12.0, 0.0, 12.0))
                    .frame(None, Some(it.height()), Alignment::LEADING),
            )
            .hover_surface(hover, 10.0)
            .selected(on(*act))
            .key(format!("pm:{act}").as_str())
            .on_tap(Action::from(format!("pm:{act}").as_str()))
            // The Mac's `.tileMenu(episode, inPlayer: true)`: right click (mouse), long press (touch, the tv's select
            // button held) and the menu key open the watched mark.
            .on_secondary(Action::from(format!("epmenu:{card}").as_str()))
            .on_long_press(Action::from(format!("epmenu:{card}").as_str()))
        }
        _ => pm_row_old(c, it, hl),
    }
}

fn pm_row_old(c: &Ctx<'_>, it: &crate::player_menu_box::Item, hl: Option<usize>) -> Node {
    use crate::player_menu_box::Item;
    let on = |act: usize| hl == Some(act);
    let hover = color(color::SURFACE_SELECTED);
    let wide = |n: Node| crate::browse::wide(n, Alignment::LEADING);
    // `SwiftlyMenuMetric.rowRadius`: the row's corner follows the box's.
    let corner = if c.m.form == Form::Desktop {
        LIST_RADIUS - PM_PAD
    } else {
        10.0
    };
    match it {
        Item::Title { text, back } => {
            let mut kids = Vec::new();
            if let Some(a) = back {
                kids.push(
                    c.g.node("caret-left", 14.0, white())
                        .frame(Some(24.0), Some(24.0), Alignment::CENTER)
                        .hover_surface(hover, 6.0)
                        .key(format!("pm:{a}").as_str())
                        .a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Zurück"))
                        .on_tap(Action::from(format!("pm:{a}").as_str())),
                );
            }
            kids.push(pm_text(c, text, 600, color::TEXT_PRIMARY));
            wide(
                Node::hstack(Align::Center, Some(6.0), kids)
                    .padding(ins(0.0, 8.0, 0.0, 12.0))
                    .frame(None, Some(it.height()), Alignment::LEADING),
            )
        }
        Item::Tabs(tabs) => {
            // The phone's segmented control (`MenuSegments`): a quiet track, the chosen segment raised on it.
            let cells: Vec<Node> = tabs
                .iter()
                .map(|(name, sel, act)| {
                    let tone = if *sel {
                        color::TEXT_PRIMARY
                    } else {
                        color::TEXT_SECONDARY
                    };
                    let cell = crate::browse::wide(
                        label(c, name, if c.tv { 18.0 } else { 13.0 }, 600, tone),
                        Alignment::CENTER,
                    )
                    .frame(None, Some(it.height() - 14.0), Alignment::CENTER);
                    let cell = if *sel {
                        cell.background(
                            Node::rect(color(color::SURFACE_RAISED), 8.0),
                            Alignment::CENTER,
                        )
                    } else {
                        cell.hover_surface(hover, 8.0)
                    };
                    cell.key(format!("pm:{act}").as_str())
                        .on_tap(Action::from(format!("pm:{act}").as_str()))
                })
                .collect();
            Node::hstack(Align::Center, Some(0.0), cells)
                .padding(ins(3.0, 3.0, 3.0, 3.0))
                .background(
                    Node::rect(color(color::SURFACE_CONTROL), 10.0),
                    Alignment::CENTER,
                )
                .padding(ins(0.0, 2.0, 0.0, 2.0))
                .frame(None, Some(it.height()), Alignment::LEADING)
        }
        Item::Nav { title, value, act } => wide(
            Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    pm_text(c, title, 600, color::TEXT_PRIMARY).layout_priority(1.0),
                    Node::spacer(),
                    pm_text(c, value, 400, color::TEXT_TERTIARY).layout_priority(1.0),
                    c.g.node("caret-right", 12.0, color(color::TEXT_TERTIARY)),
                ],
            )
            .padding(ins(0.0, 12.0, 0.0, 12.0))
            .frame(None, Some(it.height()), Alignment::LEADING),
        )
        .hover_surface(hover, corner)
        .selected(on(*act))
        .key(format!("pm:{act}").as_str())
        .on_tap(Action::from(format!("pm:{act}").as_str())),
        Item::Check {
            label: text,
            detail,
            selected,
            act,
        } => {
            let desk_form = c.m.form == Form::Desktop;
            let check = if *selected {
                c.g.node("check", 14.0, color(crate::look_glow::accent()))
            } else {
                Node::fixed(14.0, 14.0)
            };
            let mut kids = vec![
                check.frame(Some(18.0), None, Alignment::CENTER),
                // The label takes what the row has: with equal priority the stack would offer it half of the free
                // width (the spacer is the other half) and cut a long title at the middle of the row.
                // The Mac's chosen row: full colour, the others quiet (`LayersRow`: `selected ? font : fontQuiet`).
                pm_text(
                    c,
                    text,
                    600,
                    if *selected || !desk_form {
                        color::TEXT_PRIMARY
                    } else {
                        color::TEXT_SECONDARY
                    },
                )
                .layout_priority(1.0)
                .key(format!("pmt:{act}").as_str()),
                Node::rest(),
            ];
            if let Some(d) = detail {
                kids.push(label(
                    c,
                    d,
                    if c.tv { 18.0 } else { 13.0 },
                    400,
                    color::TEXT_TERTIARY,
                ));
            }
            let row = wide(
                Node::hstack(Align::Center, Some(8.0), kids)
                    .padding(ins(0.0, 12.0, 0.0, 12.0))
                    .frame(None, Some(it.height()), Alignment::LEADING),
            );
            // The chosen row of the desktop sheet stands on the faint fill of the Mac's picture.
            let row = if *selected && desk_form {
                row.background(
                    Node::rect(color(color::SURFACE_HOVER), 10.0),
                    Alignment::CENTER,
                )
            } else {
                row
            };
            row.hover_surface(hover, corner)
                .selected(on(*act))
                .key(format!("pm:{act}").as_str())
                .on_tap(Action::from(format!("pm:{act}").as_str()))
        }
        Item::Device {
            name,
            detail,
            symbol,
            act,
        } => {
            // `MenuDeviceRow`: the kind's icon in a 26 pt slot, the name, the line. On the desktop's glass the icon is white.
            let tint = if c.m.form == Form::Desktop {
                white()
            } else {
                color(crate::look_glow::accent())
            };
            let mut kids = vec![
                c.g.node(symbol, 17.0, tint)
                    .frame(Some(26.0), None, Alignment::CENTER)
                    .key("pm-device-icon"),
                pm_text(c, name, 600, color::TEXT_PRIMARY).layout_priority(1.0),
                Node::rest(),
            ];
            if let Some(d) = detail {
                kids.push(label(
                    c,
                    d,
                    if c.tv { 18.0 } else { 13.0 },
                    400,
                    color::TEXT_TERTIARY,
                ));
            }
            wide(
                Node::hstack(Align::Center, Some(8.0), kids)
                    .padding(ins(0.0, 12.0, 0.0, 12.0))
                    .frame(None, Some(it.height()), Alignment::LEADING),
            )
            .hover_surface(hover, corner)
            .selected(on(*act))
            .key(format!("pm:{act}").as_str())
            .on_tap(Action::from(format!("pm:{act}").as_str()))
        }
        Item::Press { title, act, key } => {
            let name = key.map_or_else(|| format!("pm:{act}"), str::to_owned);
            wide(
                Node::hstack(
                    Align::Center,
                    Some(6.0),
                    vec![pm_text(c, title, 600, color::TEXT_PRIMARY)],
                )
                .padding(ins(0.0, 12.0, 0.0, 12.0))
                .frame(None, Some(it.height()), Alignment::LEADING),
            )
            .hover_surface(hover, corner)
            .selected(on(*act))
            .key(name.as_str())
            .on_tap(Action::from(name.as_str()))
        }
        Item::Person { name, status } => wide(
            Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    pm_text(c, name, 600, color::TEXT_PRIMARY).layout_priority(1.0),
                    Node::rest(),
                    label(c, status, 13.0, 400, color::TEXT_TERTIARY),
                ],
            )
            .padding(ins(0.0, 12.0, 0.0, 12.0))
            .frame(None, Some(it.height()), Alignment::LEADING),
        ),
        Item::Leave { title, act } => {
            let key = format!("pm:{act}");
            wide(
                Node::hstack(
                    Align::Center,
                    Some(8.0),
                    vec![
                        c.g.icons()
                            .node("sign-out", 15.0, true, white())
                            .frame(Some(18.0), None, Alignment::CENTER)
                            .a11y_hidden(),
                        pm_text(c, title, 600, crate::look_glow::warning()),
                    ],
                )
                .padding(ins(0.0, 12.0, 0.0, 12.0))
                .frame(None, Some(it.height()), Alignment::LEADING),
            )
            .hover_surface(hover, corner)
            .selected(on(*act))
            .key(key.as_str())
            .on_tap(Action::from(key.as_str()))
        }
        Item::ColumnTitle(t) => wide(
            label(c, t, 12.0, 600, color::TEXT_TERTIARY)
                .frame(None, Some(16.0), Alignment::LEADING)
                .padding(ins(0.0, 12.0, 6.0, 12.0)),
        ),
        Item::Heading(t) => wide(
            label(
                c,
                t,
                if c.tv { 18.0 } else { 13.0 },
                600,
                color::TEXT_TERTIARY,
            )
            .frame(
                Some(label_width(c, t, if c.tv { 18.0 } else { 13.0 }, 600) + 8.0),
                None,
                Alignment::LEADING,
            )
            .padding(ins(8.0, 12.0, 4.0, 12.0))
            .frame(None, Some(it.height()), Alignment::LEADING),
        ),
        Item::Capsules(cells) => {
            let kids: Vec<Node> = cells
                .iter()
                .map(|(text, sel, act)| {
                    let fill = if *sel {
                        color(color::RING_PROGRESS)
                    } else {
                        color(color::SURFACE_SELECTED)
                    };
                    let tone = if *sel {
                        color::TEXT_PRIMARY
                    } else {
                        color::TEXT_SECONDARY
                    };
                    // Slack at the end: the text engine measures a short word a few points narrower than it draws it.
                    pm_text(c, text, 500, tone)
                        .frame(
                            Some(label_width(c, text, if c.tv { 18.0 } else { 15.0 }, 500) + 8.0),
                            None,
                            Alignment::LEADING,
                        )
                        .padding(ins(5.0, 10.0, 5.0, 10.0))
                        .background(Node::rect(fill, 14.0), Alignment::CENTER)
                        .hover_surface(hover, 14.0)
                        .key(format!("pm:{act}").as_str())
                        .on_tap(Action::from(format!("pm:{act}").as_str()))
                })
                .collect();
            wide(
                Node::hstack(Align::Center, Some(6.0), kids)
                    .padding(ins(0.0, 10.0, 0.0, 10.0))
                    .frame(None, Some(it.height()), Alignment::LEADING),
            )
        }
        Item::Choices { caption, cells } => {
            const GAP: f32 = 6.0;
            const HIGH: f32 = 32.0;
            let each =
                (LOOK_W - 24.0 - GAP * (cells.len().max(1) - 1) as f32) / cells.len().max(1) as f32;
            let kids = cells
                .iter()
                .map(|(text, sel, act)| {
                    let (fill, ink) = if *sel {
                        (color::TEXT_PRIMARY, color::SURFACE_BASE)
                    } else {
                        (color::SURFACE_CONTROL, color::TEXT_SECONDARY)
                    };
                    // `minimumScaleFactor(0.8)`: a word wider than its share shrinks before it is cut.
                    let need = label_width(c, text, 15.0, 600) + 1.0;
                    let size = 15.0 * (each / need).clamp(0.8, 1.0);
                    label(c, text, size, 600, ink)
                        .frame(Some(each), Some(HIGH), Alignment::CENTER)
                        .background(Node::rect(color(fill), HIGH / 2.0), Alignment::CENTER)
                        .key(format!("pm:{act}").as_str())
                        .on_tap(Action::from(format!("pm:{act}").as_str()))
                })
                .collect();
            wide(
                Node::vstack(
                    Align::Start,
                    Some(5.0),
                    vec![
                        label(c, caption, 13.0, 400, color::TEXT_TERTIARY).frame(
                            None,
                            Some(16.0),
                            Alignment::LEADING,
                        ),
                        Node::hstack(Align::Center, Some(GAP), kids),
                    ],
                )
                .padding(ins(3.0, 12.0, 6.0, 12.0)),
            )
        }
        Item::Stepper {
            value,
            meaning,
            reset,
            earlier,
            later,
        } => {
            use crate::player_menu_box::{STEP_BUTTON, STEP_HEAD};
            // `menuReadout`: 28 semibold, line 32. Tabular figures, so the value does not shake while it counts.
            let readout = Node::vstack(
                Align::Start,
                Some(2.0),
                vec![
                    time_label(c, value, 28.0, 600, color::TEXT_PRIMARY).frame(
                        None,
                        Some(32.0),
                        Alignment::LEADING,
                    ),
                    label(c, meaning, 13.0, 400, color::TEXT_TERTIARY)
                        .key("pm-step-meaning")
                        .frame(None, Some(16.0), Alignment::LEADING),
                ],
            )
            // Served before the room between the two, which took a third of the row and cut both texts.
            .layout_priority(1.0);
            // Three things to press in one row: each is lit by the arrow keys and a D-pad target of its own.
            let press = |n: Node, act: usize, round: f32| {
                let key = format!("pm:{act}");
                let n = n
                    .hover_surface(hover, round)
                    .selected(on(act))
                    .key(key.as_str())
                    .on_tap(Action::from(key.as_str()));
                if c.tv {
                    n.focusable(focus_id(key.as_str()), Some(FocusLook::tile(round)))
                } else {
                    n
                }
            };
            let mut head = vec![readout, Node::spacer_min(8.0)];
            if let Some((title, act)) = reset {
                head.push(
                    press(
                        label(c, title, 13.0, 600, crate::look_glow::accent())
                            .fixed_size(true, false)
                            .padding(ins(10.0, 8.0, 10.0, 8.0)),
                        *act,
                        10.0,
                    )
                    .opacity(1.0, swiftly_ui::feel::toggle())
                    .appear_from(1.0, 0.0)
                    .appear_after_first_build(),
                );
            }
            let head = wide(
                Node::hstack(Align::Center, Some(0.0), head)
                    .padding(ins(
                        8.0,
                        12.0,
                        12.0,
                        if reset.is_some() { 4.0 } else { 12.0 },
                    ))
                    .frame(None, Some(STEP_HEAD), Alignment::LEADING),
            );
            let step = |icon: &'static str, (text, act): &(String, usize)| {
                let face = crate::browse::wide(
                    Node::hstack(
                        Align::Center,
                        Some(8.0),
                        vec![
                            c.g.node(icon, 15.0, color(color::TEXT_PRIMARY)),
                            pm_text(c, text, 600, color::TEXT_PRIMARY),
                        ],
                    )
                    .frame(None, Some(STEP_BUTTON), Alignment::CENTER),
                    Alignment::CENTER,
                )
                .background(
                    Node::rect(color(color::SURFACE_CONTROL), 16.0),
                    Alignment::CENTER,
                );
                press(face, *act, 16.0)
            };
            let buttons = Node::hstack(
                Align::Center,
                Some(6.0),
                vec![step("minus", earlier), step("plus", later)],
            )
            .padding(ins(0.0, 2.0, 4.0, 2.0));
            wide(
                Node::vstack(Align::Start, Some(0.0), vec![head, buttons]).frame(
                    None,
                    Some(it.height()),
                    Alignment::TOP_LEADING,
                ),
            )
        }
        Item::Note(t) => wide(
            pm_text(c, t, 400, color::TEXT_SECONDARY)
                .padding(ins(0.0, 10.0, 0.0, 10.0))
                .frame(None, Some(it.height()), Alignment::LEADING),
        ),
        Item::Rule => Node::rect(color(color::BORDER_HAIRLINE), 0.0)
            .frame(None, Some(1.0), Alignment::CENTER)
            .padding(ins(6.0, 12.0, 6.0, 12.0)),
        // Rows of the desktop's two-list sheets (`player_sheet_content::row`) and of the episode strip.
        Item::Season { .. }
        | Item::Episode { .. }
        | Item::Pick { .. }
        | Item::Quiet { .. }
        | Item::Hint(_) => Node::spacer_min(0.0),
    }
}

/// The list of the desktop's Aussehen page, and the example beside it (`PlayerOptionsLayer.pageWidth`).
const LOOK_W: f32 = 360.0;

/// The widest the box grows for a long track title (pt).
const PM_MAX_W: f32 = 640.0;

/// The box is `base` wide and grows (to `PM_MAX_W`, to the left of its half) when a choice row's title needs more, so a
/// long track title shows whole while the window has room.
fn pm_box_width(c: &Ctx<'_>, items: &[crate::player_menu_box::Item], base: f32) -> f32 {
    use crate::player_menu_box::Item;
    let size = if c.tv { 18.0 } else { 15.0 };
    let need = items
        .iter()
        .filter_map(|i| match i {
            Item::Check { label, detail, .. } => {
                let d = detail.as_ref().map_or(0.0, |d| {
                    8.0 + label_width(c, d, if c.tv { 18.0 } else { 13.0 }, 400)
                });
                // Row padding 12 + 12, the check slot 18, its gap 8, the panel's padding on both sides, 2 pt of slack.
                Some(
                    label_width(c, label, size, 600)
                        + d
                        + 12.0
                        + 12.0
                        + 18.0
                        + 8.0
                        + 2.0 * PM_PAD
                        + 2.0,
                )
            }
            _ => None,
        })
        .fold(0.0_f32, f32::max);
    need.clamp(base, PM_MAX_W.max(base))
}

#[path = "player_next_card.rs"]
mod player_next_card;
#[path = "player_offer.rs"]
mod player_offer;
#[path = "player_sheet_content.rs"]
mod player_sheet_content;
#[path = "player_sheet_layout.rs"]
mod player_sheet_layout;

/// Catalyst PlayerScreen.swift calls PlayerOptionsLayer(sheet: true). Only the
/// route picker stays attached to the rail. The glass never changes size.
/// Glass: sheet fade. Content: same fade + menu scale unless motion is reduced.
/// Close: fixed from the first frame, on the player's existing close location.
fn desktop_player_sheet(
    c: &Ctx<'_>,
    pm: &crate::player_menu_box::Pm,
    page: &crate::player_menu_box::Page,
) -> Node {
    use crate::player_menu_box::{Half, Item};
    let (w, h) = (c.env.size.w, c.env.size.h);
    let mut sticky = Vec::new();
    let mut rows = Vec::new();
    let mut sticky_h = 0.0;
    let mut body_h = 0.0;
    let mut heading = None;
    for it in &page.items {
        if page.columns.is_some() || matches!(pm.level, swiftly_vm::MenuLevel::Episodes(_)) {
            break;
        }
        let row = pm_row(c, it, pm.hl);
        if let Item::Title { text, back } = it {
            // A pushed page: the sheet's own back button (the round glass one of the X) and the title at the heading's size.
            let mut kids = Vec::new();
            if let Some(a) = back {
                kids.push(glass_circle(
                    c,
                    "caret-left",
                    "pm-back",
                    &format!("pm:{a}"),
                    swiftly_l10n::tr("Zurück"),
                    true,
                ));
            }
            kids.push(label(c, text, 17.0, 600, color::TEXT_PRIMARY));
            heading = Some(Node::hstack(Align::Center, Some(12.0), kids));
        } else if it.sticky() {
            sticky_h += it.height();
            sticky.push(row);
        } else {
            body_h += it.height();
            rows.push(row);
        }
    }
    let layout = player_sheet_layout::layout(w, h, c.m.rail_top + c.m.button, sticky_h, body_h);
    // Only the first page of a menu stands in the middle of the height; a pushed one starts under the header.
    let pushed_top = c.m.rail_top + c.m.button + player_sheet_layout::GAP;
    let heading = heading.unwrap_or_else(|| {
        let text = match pm.from {
            Half::Tracks => swiftly_l10n::tr("Untertitel & Ton"),
            Half::Settings => swiftly_l10n::tr("Einstellungen"),
            Half::Folgen if !c.p.episodes => swiftly_l10n::tr("Kapitel"),
            Half::Folgen => swiftly_l10n::tr("Folgen"),
            Half::Handoff => swiftly_l10n::tr("Übergeben an …"),
        };
        label(c, text, 17.0, 600, color::TEXT_PRIMARY)
    });
    let (heading, body) = if matches!(pm.level, swiftly_vm::MenuLevel::Episodes(_)) {
        player_sheet_content::strip(c, pm, page)
    } else if let Some((right, tools)) = page.columns {
        (
            heading,
            player_sheet_content::columns(c, pm, page, right, tools),
        )
    } else if pm.level == swiftly_vm::MenuLevel::SubtitleLook {
        // Aussehen: the settings on the left, the example on the right (`PlayerMenuLayer.levelView`), in the middle side by side.
        let list = Node::scroll(
            Axis::Vertical,
            None,
            Node::vstack(Align::Start, Some(0.0), rows),
        )
        .key("pm-list-SubtitleLook")
        .frame(
            Some(LOOK_W),
            Some(layout.list_height),
            Alignment::TOP_LEADING,
        );
        let example = crate::settings_pages::subtitle_preview(
            c.cx,
            &c.p.sub_look,
            LOOK_W,
            // The screen's short side like the settings page (`SubtitlePreview`, `textScale: 1`), also in a small window.
            crate::subtitle_style::screen_pt(w, h),
        )
        .key("pm-look-preview");
        // `Spacing.blockGap` between the two.
        let pair = Node::hstack(Align::Start, Some(20.0), vec![list, example]);
        let left = ((w - 2.0 * LOOK_W - 20.0) / 2.0).max(8.0);
        let body = pair.padding(ins(pushed_top, left, 0.0, 0.0));
        (heading, body)
    } else {
        // Every other pushed page: one list in the middle at the menu's width (`listPageWidth`), at the top.
        let page_w = layout.width.min(MENU_W);
        sticky.push(
            Node::scroll(
                Axis::Vertical,
                None,
                Node::vstack(Align::Start, Some(0.0), rows),
            )
            .key(format!("pm-list-{:?}", pm.level).as_str())
            .frame(
                Some(page_w),
                Some(layout.list_height),
                Alignment::TOP_LEADING,
            ),
        );
        let body = Node::vstack(Align::Start, Some(0.0), sticky)
            .frame(
                Some(page_w),
                Some(sticky_h + layout.list_height),
                Alignment::TOP_LEADING,
            )
            .padding(ins(pushed_top, (w - page_w) / 2.0, 0.0, 0.0));
        (heading, body)
    };
    sheet_over(c, heading, body, &sheet_level(c, pm, page), "layer-close")
}

/// How the page of the full-screen menu comes and goes when another one takes its place.
struct SheetLevel {
    /// Names of the header and of the body: a new name is a new page.
    head: String,
    body: String,
    /// Points the page comes from and goes to sideways: a pushed page from the right, the first page from the left.
    slide: f32,
    motion: Motion,
}

/// `SwiftlyMenuMetric.slide`.
const LEVEL_SLIDE: f32 = 12.0;

/// The levels of the menu (`SwiftlyMenuBox`): a pushed page slides in 12 points from the right while the first one goes to the
/// left, and back the other way round. Episodes, chapters and seasons only cross-fade (`PlayerLayers.sheetContent`).
fn sheet_level(
    c: &Ctx<'_>,
    pm: &crate::player_menu_box::Pm,
    page: &crate::player_menu_box::Page,
) -> SheetLevel {
    if let swiftly_vm::MenuLevel::Episodes(tab) = pm.level {
        let season = match tab {
            swiftly_vm::PanelTab::Episodes => c.p.cards.first().map_or("", |card| card.id.as_str()),
            swiftly_vm::PanelTab::Chapters => "",
        };
        return SheetLevel {
            head: "pm-head-strip".to_owned(),
            body: format!("pm-body-{tab:?}-{season}"),
            slide: 0.0,
            motion: swiftly_ui::feel::toggle(),
        };
    }
    // The two columns of the settings and of the tracks are one page, whatever row is open in them.
    let pushed =
        page.columns.is_none() && crate::player_menu_box::parent(pm.level, pm.from).is_some();
    let name = if pushed {
        format!("{:?}", pm.level)
    } else {
        format!("{:?}", pm.from)
    };
    SheetLevel {
        head: format!("pm-head-{name}"),
        body: format!("pm-body-{name}"),
        slide: if pushed { LEVEL_SLIDE } else { -LEVEL_SLIDE },
        motion: swiftly_ui::feel::leap(),
    }
}

/// The player's full-screen glass (`SwiftlyPlayerFullMenu`): `heading` in the header row, `body` already in its place, the X on
/// the player's own X.
fn sheet_over(
    c: &Ctx<'_>,
    heading: Node,
    body: Node,
    level: &SheetLevel,
    close_action: &str,
) -> Node {
    let (w, h) = (c.env.size.w, c.env.size.h);
    let side = player_sheet_layout::SIDE.min(w / 2.0);
    let heading = heading
        .frame(
            Some((w - 2.0 * side - c.m.button).max(0.0)),
            Some(c.m.button),
            Alignment::LEADING,
        )
        .padding(ins(c.m.rail_top, side, 0.0, 0.0));
    // A page changes inside the menu; the first one comes and the last one goes with the menu itself.
    let paged = |n: Node, key: &str, motion: Motion| {
        n.key(key)
            .opacity(1.0, motion)
            .appear_from(1.0, 0.0)
            .exit_to(1.0, 0.0)
            .with_parent()
    };
    let heading = paged(heading, &level.head, swiftly_ui::feel::leap());
    let body = paged(body, &level.body, level.motion)
        .appear_offset(level.slide, 0.0)
        .exit_offset(level.slide, 0.0);
    // It leaves faster than it comes (`SwiftlyMotion.sheetExit`).
    let (motion, leave) = if c.env.reduce_motion {
        let fade = swiftly_ui::feel::player_layer();
        (fade, fade)
    } else {
        (swiftly_ui::feel::sheet(), swiftly_ui::feel::sheet_exit())
    };
    // The player's full-screen menu is the shared glass at its own level (`swiftlyGlass(.vollbild, in: Rectangle())`).
    let glass =
        swiftly_ui::components::shared_glass(&swiftly_design::look_generated::glass::VOLLBILD, 0.0)
            .frame(Some(w), Some(h), Alignment::CENTER)
            .opacity(1.0, motion)
            .appear_from(1.0, 0.0)
            .exit_to(1.0, 0.0)
            .exit_with(leave)
            .key("pm-glass");
    let scale = if c.env.reduce_motion {
        1.0
    } else {
        swiftly_ui::feel::PANEL_EXPAND_SCALE
    };
    let content = Node::zstack(Alignment::TOP_LEADING, vec![heading, body])
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .opacity(1.0, motion)
        .scaled(1.0, motion)
        .appear_from(scale, 0.0)
        .exit_to(scale, 0.0)
        .exit_with(leave)
        .key("pm-content");
    let close = glass_circle(
        c,
        "x",
        "pm-close",
        close_action,
        swiftly_l10n::tr("Schließen"),
        true,
    )
    .padding(ins(
        c.m.rail_top,
        (w - c.m.edge - c.m.button).max(0.0),
        0.0,
        0.0,
    ));
    Node::zstack(Alignment::TOP_LEADING, vec![glass, content, close])
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .key("pm-box")
}

/// The box: anchored under its capsule half, growing out of the corner at the button (the same `leap` as every anchored
/// panel; it leaves with the same motion because the node keeps its key and `exit_to` mirrors `appear_from`). A level
/// change swaps the rows inside the one box.
fn pm_overlay(
    c: &Ctx<'_>,
    pm: &crate::player_menu_box::Pm,
    page: &crate::player_menu_box::Page,
) -> Node {
    let env = c.env;
    let desk = c.m.form == Form::Desktop;
    let half = if desk {
        desk_anchor(c, pm.from)
    } else {
        half_rect(env, extras_of(c.p), pm.from, c.tv)
    };
    // Desktop (Catalyst): the buttons sit at the bottom, so the box grows up out of its pill; the handover circle at the top
    // keeps the downward box.
    let up = desk && pm.from != crate::player_menu_box::Half::Handoff;
    let sticky: Vec<&crate::player_menu_box::Item> =
        page.items.iter().filter(|i| i.sticky()).collect();
    let body: Vec<&crate::player_menu_box::Item> =
        page.items.iter().filter(|i| !i.sticky()).collect();
    let sticky_h: f32 = sticky.iter().map(|i| i.height()).sum();
    let body_h: f32 = body.iter().map(|i| i.height()).sum();
    let top = half.y + half.h + swiftly_ui::feel::MENU_GAP + 2.0;
    let room = if up {
        (half.y - swiftly_ui::feel::MENU_GAP - 2.0 - 56.0 - 2.0 * PM_PAD - sticky_h).max(80.0)
    } else {
        (env.size.h - top - 56.0 - 2.0 * PM_PAD - sticky_h).max(80.0)
    };
    let list_h = body_h.min(room);
    let base_w = if c.tv { PM_W * 1.4 } else { PM_W };
    let w = pm_box_width(c, &page.items, base_w).min(env.size.w - 16.0);
    let x = if up {
        half.x.clamp(8.0, (env.size.w - w - 8.0).max(8.0))
    } else {
        (half.x + half.w - w).clamp(8.0, (env.size.w - w - 8.0).max(8.0))
    };
    let mut kids: Vec<Node> = sticky.iter().map(|i| pm_row(c, i, pm.hl)).collect();
    let rows: Vec<Node> = body.iter().map(|i| pm_row(c, i, pm.hl)).collect();
    let list = Node::vstack(Align::Start, Some(0.0), rows);
    kids.push(
        Node::scroll(Axis::Vertical, None, list)
            .key(format!("pm-list-{:?}", pm.level).as_str())
            .frame(Some(w - 2.0 * PM_PAD), Some(list_h), Alignment::TOP_LEADING),
    );
    let h = sticky_h + list_h + 2.0 * PM_PAD;
    let back = if desk {
        // The Mac's menu is flat glass: no edge, no shadow.
        list_glass(h, LIST_RADIUS)
    } else {
        // The phone's box (`MenuMetric`): 16 pt corners, the quiet group fill, a hairline, a soft deep shadow.
        let (a, blur, dy) = (0.4, 16.0, 12.0);
        let r = 16.0;
        Node::flexible()
            .paint(Paint::Shadow {
                style: swiftly_render::ShadowStyle {
                    color: Color::new(0.0, 0.0, 0.0, a),
                    dx: 0.0,
                    dy,
                    blur,
                    spread: 0.0,
                },
                radius: r,
            })
            .paint(Paint::Fill {
                color: color(color::SURFACE_GROUP),
                radius: r,
            })
            .paint(Paint::Stroke {
                color: color(color::SURFACE_FOCUS),
                width: 1.0,
                radius: r,
            })
    };
    let panel = Node::vstack(Align::Start, Some(0.0), kids)
        .padding(ins(PM_PAD, PM_PAD, PM_PAD, PM_PAD))
        .background(back, Alignment::CENTER)
        .frame(Some(w), Some(h), Alignment::TOP_LEADING);
    let leap = swiftly_ui::feel::leap();
    let top = if up {
        half.y - swiftly_ui::feel::MENU_GAP - 2.0 - h
    } else {
        top
    };
    let panel = panel
        .scaled(1.0, leap)
        .appear_from(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_to(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .opacity(1.0, leap)
        .scale_about(if up { 0.0 } else { 1.0 }, if up { 1.0 } else { 0.0 })
        .key("pm-box")
        .padding(ins(top, x, 0.0, 0.0));
    let panel = if c.tv {
        panel.focus_scope(ScopeSpec::trap(focus_id("pm-box")))
    } else {
        panel
    };
    // A tap anywhere below the bar closes the box; the bar itself stays live (another half switches in place).
    let bar_bottom = half.y + half.h + 4.0;
    let catcher = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0)
        .key("pm-catcher")
        .on_tap_silent(Action::from("layer-close"));
    // Desktop: the bar is the row of pills at the bottom, so the catcher is the picture above it.
    let catcher = if up {
        catcher.frame(
            Some(env.size.w),
            Some((half.y - 4.0).max(0.0)),
            Alignment::TOP_LEADING,
        )
    } else {
        catcher.padding(ins(bar_bottom, 0.0, 0.0, 0.0))
    };
    Node::zstack(
        Alignment::TOP_LEADING,
        vec![fill_frame(catcher, Alignment::TOP_LEADING), panel],
    )
    .frame(Some(env.size.w), Some(env.size.h), Alignment::TOP_LEADING)
    .key("pm-overlay")
}

fn layer_panel(c: &Ctx<'_>, which: PlayerLayer) -> Node {
    if c.m.form == Form::Desktop {
        return layer_desktop(c, which);
    }
    let (p, m) = (c.p, &c.m);
    let w = c.env.size.w;
    let tv = c.tv;
    let dim = Node::rect(Color::new(0.0, 0.0, 0.0, if tv { 0.82 } else { 0.72 }), 0.0)
        .key("layer-close")
        .on_tap(Action::from("layer-close"));
    let col_w = if tv {
        640.0
    } else {
        ((w - 2.0 * m.edge - 24.0) / if w > 700.0 { 2.0 } else { 1.0 }).min(420.0)
    };
    let cols: Vec<Node> = match which {
        PlayerLayer::Tracks if p.search.is_some() => p
            .search
            .iter()
            .map(|part| column(c, &part.title, search_rows(c, part), Some(search_width(c))))
            .collect(),
        PlayerLayer::Chapters => vec![chapter_column(c)],
        PlayerLayer::Tracks => {
            let audio: Vec<Node> = p
                .tracks
                .audio
                .iter()
                .map(|t| {
                    row(
                        c,
                        &format!("audio:{}", t.index),
                        &format!("audio:{}", t.index),
                        &t.label,
                        t.selected,
                    )
                })
                .collect();
            let mut subs = vec![row(
                c,
                "sub:-1",
                "sub:-1",
                swiftly_l10n::tr("Aus"),
                p.tracks.subtitles_off,
            )];
            subs.extend(p.tracks.subtitles.iter().map(|t| {
                row(
                    c,
                    &format!("sub:{}", t.index),
                    &format!("sub:{}", t.index),
                    &t.label,
                    t.selected,
                )
            }));
            let mut a = audio;
            a.push(delay_row(c, "audio", p.tracks.audio_delay_ms));
            if p.search_offered {
                subs.push(search_entry(c, false));
            }
            subs.push(offset_rows(c, col_w));
            vec![
                column(c, swiftly_l10n::tr("Audio"), a, Some(col_w)),
                column(c, swiftly_l10n::tr("Untertitel"), subs, Some(col_w)),
            ]
        }
        _ => {
            // `SettingLayer`: columns Bild, Schlafzeit, Qualität (with Technikschild).
            let picture = vec![
                row(c, "fill:0", "fill:0", swiftly_l10n::tr("Original"), !p.fill),
                row(c, "fill:1", "fill:1", swiftly_l10n::tr("Füllen"), p.fill),
            ];
            let mut sleep = vec![row(
                c,
                "sleep:off",
                "sleep:0",
                swiftly_l10n::tr("Aus"),
                p.c.sleep_minutes.is_none(),
            )];
            for mins in SLEEP_CHOICES {
                sleep.push(row(
                    c,
                    &format!("sleep:{mins}"),
                    &format!("sleep:{mins}"),
                    &swiftly_l10n::t_args("%lld Min.", &[i64::from(mins).into()]),
                    p.c.sleep_minutes == Some(mins),
                ));
            }
            // "noch 14 Min.": the core's deadline against the clock, worded by the core; shown on every frame, no timer here.
            if let Some(text) =
                p.c.sleep_deadline_ms
                    .and_then(|d| swiftly_vm::sleep_remaining_text(d, now_unix_ms()))
            {
                sleep.push(label(c, &text, 13.0, 400, color::TEXT_SECONDARY));
            }
            let shield = vec![
                row(c, "tech:0", "tech:0", swiftly_l10n::tr("Aus"), !p.tech),
                row(c, "tech:1", "tech:1", swiftly_l10n::tr("An"), p.tech),
            ];
            let mut cols = Vec::new();
            if let Some((name, _)) = &p.group {
                cols.push(column(
                    c,
                    &swiftly_l10n::t_args("Gemeinsam · %@", &[name.as_str().into()]),
                    group_rows(c, if c.tv { 28.0 } else { 16.0 }),
                    Some(col_w),
                ));
            }
            cols.extend(vec![
                column(
                    c,
                    &swiftly_l10n::t(p.player_menu.speed_title),
                    speed_rows(c, false),
                    Some(col_w),
                ),
                column(c, swiftly_l10n::tr("Bild"), picture, Some(col_w)),
                column(c, swiftly_l10n::tr("Schlafzeit"), sleep, Some(col_w)),
                column(c, swiftly_l10n::tr("Technikschild"), shield, Some(col_w)),
            ]);
            if let Some(q) = &p.c.quality {
                let mut quality = vec![row(
                    c,
                    "q:dp",
                    "quality:dp",
                    swiftly_l10n::tr("Direct Play"),
                    q.direct_play,
                )];
                for cap in QUALITY_CAPS {
                    let text = if cap == 0 {
                        swiftly_l10n::tr("Unbegrenzt").to_owned()
                    } else {
                        swiftly_l10n::t_args("%lld Mbit/s", &[cap.into()])
                    };
                    quality.push(row(
                        c,
                        &format!("q:{cap}"),
                        &format!("quality:{cap}"),
                        &text,
                        !q.direct_play && q.limit == cap,
                    ));
                }
                cols.push(column(
                    c,
                    swiftly_l10n::tr("Qualität"),
                    quality,
                    Some(col_w),
                ));
            }
            cols
        }
    };
    let title = match which {
        PlayerLayer::Tracks => swiftly_l10n::tr("Audio & Untertitel").to_owned(),
        PlayerLayer::Chapters => swiftly_l10n::t(p.chapter_list.title),
        _ => swiftly_l10n::tr("Einstellungen").to_owned(),
    };
    let title = title.as_str();
    let head = Node::hstack(
        Align::Center,
        Some(12.0),
        vec![
            label(c, title, m.title, 600, color::TEXT_PRIMARY),
            Node::rest(),
            icon_button(c, "x", "layer-x", "layer-close", true),
        ],
    );
    let head = head.padding(ins(
        m.top,
        m.edge,
        12.0,
        m.edge - if tv { 0.0 } else { (m.button - m.glyph) / 2.0 },
    ));
    let cols = Node::hstack(Align::Start, Some(if tv { 80.0 } else { 24.0 }), cols).padding(ins(
        if tv { 90.0 } else { 0.0 },
        m.edge,
        0.0,
        m.edge,
    ));
    let panel = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![head, Node::scroll(Axis::Vertical, None, cols)],
    );
    let mut n = Node::zstack(
        Alignment::TOP_LEADING,
        vec![dim, fill_frame(panel, Alignment::TOP_LEADING)],
    )
    .key("layer");
    if tv {
        n = n.focus_scope(ScopeSpec::trap(focus_id("layer")));
    }
    fill_frame(n, Alignment::TOP_LEADING)
}

/// How wide the lines of the tech badge may run on the desktop.
const TECH_BADGE_W: f32 = 260.0;

/// The Technikschild on the picture (`Shared/TechBadge.swift`): delivery word in accent, then name (quiet) and
/// value per line. Information only, it takes no taps. Slides to the top edge with the controls.
fn tech_badge(c: &Ctx<'_>) -> Option<Node> {
    if !c.p.tech {
        return None;
    }
    let m = &c.m;
    let desk = m.form == Form::Desktop;
    // On the desktop every line is `Theme.small`, the word above them the same size semibold.
    let (size, head) = match (c.tv, desk) {
        (true, _) => (24.0, 25.0),
        (_, true) => (13.0, 13.0),
        _ => (12.0, 13.0),
    };
    let gap = if c.tv { 7.0 } else { 4.0 };
    let line = |name: &str, value: &str| {
        Node::hstack(
            Align::Start,
            Some(size * 0.3),
            vec![
                label(c, name, size, 400, color::TEXT_SECONDARY),
                label(c, value, size, 400, color::TEXT_PRIMARY),
            ],
        )
    };
    let (word, good) = c.p.tech_head.clone()?;
    let mut rows = vec![label(
        c,
        &word,
        head,
        600,
        if good {
            crate::look_glow::accent()
        } else {
            crate::look_glow::warning()
        },
    )];
    // The reason sits directly under the word, in warning colour, two lines at most (`TechBadge.swift:105`).
    if let Some(reason) = &c.p.tech_reason {
        let style = swiftly_design::TextStyle {
            size,
            weight: 400,
            ..base()
        };
        rows.push(
            txt(c.cx, reason, style, crate::look_glow::warning(), Some(2)).frame(
                Some(if desk { TECH_BADGE_W } else { 420.0 }),
                None,
                Alignment::TOP_LEADING,
            ),
        );
    }
    rows.extend(c.p.tech_rows.iter().map(|(n, v)| line(n, v)));
    let open = c.p.c.visible && (c.p.c.layer.is_none() || menu_up(c));
    let col = Node::vstack(Align::Start, Some(gap), rows);
    if desk {
        // Its own dark plate (`TechBadge`): over a moving picture bare words are readable only sometimes.
        let col = col
            .frame(Some(TECH_BADGE_W), None, Alignment::TOP_LEADING)
            .padding(ins(10.0, dtok::SPACE_MD, 10.0, dtok::SPACE_MD))
            .background(
                Node::rect(rgba(color::SURFACE_BASE, 0.78), dtok::RADIUS_CONTROL),
                Alignment::CENTER,
            );
        // It stands under the title row and slides to the top edge when the controls go (`Theme.tileSpacing` is the gap);
        // under Reduce Motion it jumps.
        let row = m.button + BADGE_GAP;
        let motion = if c.env.reduce_motion {
            Motion::Instant
        } else if c.p.c.layer.is_some() {
            swiftly_ui::feel::player_layer()
        } else if open {
            swiftly_ui::feel::controls_in()
        } else {
            swiftly_ui::feel::controls_out()
        };
        let slid = col.padding(ins(m.top + row, m.edge, 0.0, 0.0)).offset(
            0.0,
            if open { 0.0 } else { -row },
            motion,
        );
        return Some(
            fill_frame(slid, Alignment::TOP_LEADING)
                .key("tech-badge")
                .opacity(1.0, swiftly_ui::feel::reveal())
                .appear_from(1.0, 0.0)
                .appear_after_first_build()
                .exit_to(1.0, 0.0),
        );
    }
    let top = if open { m.top + m.button + 8.0 } else { 0.0 };
    Some(
        fill_frame(
            col.padding(ins(top, m.edge, 0.0, 0.0)),
            Alignment::TOP_LEADING,
        )
        .key("tech-badge"),
    )
}

/// What the big picture shows while the film plays in the small window (`smallerHint`): symbol, one quiet line.
/// The rows of the "Gemeinsam" column: everyone who is there (the names do nothing), then "Gruppe verlassen" in the
/// accent colour.
fn group_rows(c: &Ctx<'_>, size: f32) -> Vec<Node> {
    let mut rows: Vec<Node> =
        c.p.participants
            .iter()
            .enumerate()
            .map(|(i, who)| {
                Node::hstack(
                    Align::Center,
                    Some(4.0),
                    vec![
                        Node::fixed(17.0, 13.0),
                        label(c, who, size, 400, color::TEXT_SECONDARY),
                        Node::rest(),
                    ],
                )
                .padding(ins(7.0, 10.0, 7.0, 10.0))
                .key(format!("participant:{i}").as_str())
            })
            .collect();
    rows.push(
        Node::hstack(
            Align::Center,
            Some(9.0),
            vec![
                c.g.node("x", size + 2.0, color(crate::look_glow::accent())),
                label(
                    c,
                    swiftly_l10n::tr("Gruppe verlassen"),
                    size,
                    400,
                    crate::look_glow::accent(),
                ),
                Node::rest(),
            ],
        )
        .padding(ins(7.0, 10.0, 7.0, 10.0))
        .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CONTROL)
        .key("group-leave")
        .on_tap(Action::from("group-leave")),
    );
    rows
}

/// What happens in the group, briefly at the top, so nobody wonders why the film is paused (`GroupsEvent`): a capsule
/// on `raised` with a 1 px margin, accent symbol, one line.
fn group_event(c: &Ctx<'_>) -> Option<Node> {
    let e = c.p.event.as_ref()?;
    let m = &c.m;
    let desk = m.form == Form::Desktop;
    let (glyph, high) = if desk { (15.0, 44.0) } else { (17.0, 40.0) };
    let plate = if desk {
        Node::rect(color(color::SURFACE_CONTROL), high / 2.0)
    } else {
        Node::rect(color(color::SURFACE_RAISED), high / 2.0).paint(Paint::Stroke {
            color: color(color::SURFACE_FOCUS),
            width: 1.0,
            radius: high / 2.0,
        })
    };
    let line = Node::hstack(
        Align::Center,
        Some(10.0),
        vec![
            c.g.node(e.symbol, glyph, color(crate::look_glow::accent())),
            label(c, &e.text, 15.0, 400, color::TEXT_PRIMARY),
        ],
    )
    .padding(ins(0.0, 16.0, 0.0, 16.0))
    .frame(None, Some(high), Alignment::CENTER)
    .background(plate, Alignment::CENTER)
    .key(format!("group-event:{}", e.id).as_str())
    .opacity(1.0, swiftly_ui::feel::reveal())
    .appear_from(1.0, 0.0)
    .exit_to(1.0, 0.0);
    Some(fill_frame(
        line.padding(ins(m.top + m.button + 8.0, 0.0, 0.0, 0.0)),
        Alignment::TOP,
    ))
}

/// What went wrong with the group, at the bottom above the scrubber; a tap sends it away (`SharedError`).
fn group_error(c: &Ctx<'_>) -> Option<Node> {
    if c.m.form == Form::Desktop {
        use swiftly_ui::components::{toast, toast_layer};
        // The layer is always there, so the message can fade.
        let text = c.p.group_error.as_ref();
        let said = text.map(|t| toast(c.cx, t, "group-error"));
        return Some(toast_layer(said.into_iter().collect()).key("group-errors"));
    }
    let text = c.p.group_error.as_ref()?;
    let m = &c.m;
    let strip = label(c, text, 15.0, 400, color::TEXT_PRIMARY)
        .padding(ins(0.0, 14.0, 0.0, 14.0))
        .frame(None, Some(34.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_RAISED), 17.0).paint(Paint::Stroke {
                color: color(color::SURFACE_FOCUS),
                width: 1.0,
                radius: 17.0,
            }),
            Alignment::CENTER,
        )
        .key("group-error")
        .on_tap(Action::from("group-error"))
        .appear_from(0.97, 0.0)
        .exit_to(0.97, 0.0);
    Some(fill_frame(
        strip.padding(ins(0.0, 0.0, m.bottom + m.bar_h + m.over_bar, 0.0)),
        Alignment::BOTTOM,
    ))
}

fn small_hint(c: &Ctx<'_>) -> Option<Node> {
    if !c.p.small {
        return None;
    }
    let col = Node::vstack(
        Align::Center,
        Some(12.0),
        vec![
            c.g.node("pip", 30.0, white()),
            label(
                c,
                swiftly_l10n::tr("Läuft im kleinen Fenster"),
                15.0,
                400,
                color::TEXT_SECONDARY,
            ),
        ],
    );
    Some(
        Node::zstack(
            Alignment::CENTER,
            vec![
                Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0),
                fill_frame(col, Alignment::CENTER),
            ],
        )
        .key("small-hint"),
    )
}

/// Sizes of the episode stills: tv uses the landscape tile 448 x 252 (`Theme.landscapeWidth`), the Mac the card
/// `clamp((w - 2 edge) / 4 - 16, 240, 360)` at 16:9.
struct StripGeometry {
    tv: bool,
    card: f32,
    img: f32,
}

fn strip_geometry(env: &Env) -> StripGeometry {
    let m = metrics(env);
    if m.form == Form::Tv {
        return StripGeometry {
            tv: true,
            card: 448.0,
            img: 252.0,
        };
    }
    let card = (((env.size.w - 2.0 * m.edge) / 4.0) - 16.0).clamp(240.0, 360.0);
    StripGeometry {
        tv: false,
        card,
        img: (card * 9.0 / 16.0).round(),
    }
}

/// Desktop: the Mac's start-failed page (`PlayerScreen.swift:891`): `SwiftlyStatusPage(.error)` with the warning symbol in
/// the 64 pt disc, the core's header (20/600) and text (15, 300 wide), the compact main button "Erneut versuchen" and the
/// quiet accent button "Schließen" under it (`StatusPage.swift`, the same numbers as every status page).
fn failure_strip(c: &Ctx<'_>, f: &swiftly_vm::Failure) -> Node {
    let icons = swiftly_ui::icons::Icons::new(c.cx, c.env.scale);
    let col = crate::home::status_page_with_quiet(
        c.cx,
        &icons,
        "warning",
        swiftly_l10n::tr(f.header),
        swiftly_l10n::tr(f.text),
        (swiftly_l10n::tr(f.primary), "retry"),
        (swiftly_l10n::tr(f.quiet), "fail-quiet"),
        false,
    );
    failure_over(c, col)
}

/// The stream broke off after its first picture (`midFailure`): its page lies over the dimmed last picture, not over black.
fn broke_off(p: &Params) -> bool {
    p.live_failure.is_none() && p.t.failure == Some(swiftly_vm::Failure::MID)
}

/// The film never started ("Das startet nicht"): the page lies under the top bar, which has been up since the start
/// (`PlayerScreen.topBarPresent`) and stays.
fn did_not_start(p: &Params) -> bool {
    let failure = p.t.failure.as_ref();
    p.live_failure.is_none() && failure.is_some_and(|f| *f != swiftly_vm::Failure::MID)
}

/// The page of a failure: `col` in the middle, the X at the rail position (the page of a failed start has the whole top bar
/// over it instead). On the desktop the error's glow lies at the top (`PlayerErrorGround`), over black or, once a picture was
/// there, over the controls' own dim.
fn failure_over(c: &Ctx<'_>, col: Node) -> Node {
    let m = &c.m;
    let x = if m.form != Form::Desktop {
        Some(
            icon_button(c, "x", "fail-close", "fail-close", true).padding(ins(
                m.rail_top,
                0.0,
                0.0,
                m.edge - (m.button - m.glyph) / 2.0,
            )),
        )
    } else if did_not_start(c.p) {
        None
    } else {
        Some(
            glass_circle(
                c,
                "x",
                "fail-close",
                "fail-close",
                swiftly_l10n::tr("Schließen"),
                true,
            )
            .padding(ins(m.rail_top, 0.0, 0.0, m.edge)),
        )
    };
    let mut layers = Vec::new();
    if m.form == Form::Desktop {
        layers.push(if broke_off(c.p) {
            scrim(c)
        } else {
            Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0)
        });
        layers.push(fill_frame(
            crate::look_glow::node(crate::look_glow::error(), c.env.size.w, 0),
            Alignment::TOP_LEADING,
        ));
    } else {
        layers.push(Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0));
    }
    layers.push(fill_frame(col, Alignment::CENTER));
    layers.extend(x.map(|x| fill_frame(x, Alignment::TOP_TRAILING)));
    let n = Node::zstack(Alignment::TOP_LEADING, layers).key("failure");
    fill_frame(n, Alignment::CENTER)
}

/// A channel that does not start (`startScrim` with `liveFailure`): the core's words, "Erneut versuchen", "Anderen Stream
/// beenden" as the grey button where the user may (`endOther`), and the quiet "Schließen", 16 apart (`quietGap`).
fn live_failure_page(c: &Ctx<'_>, f: &crate::live_tv::LiveFailure) -> Node {
    let icons = swiftly_ui::icons::Icons::new(c.cx, c.env.scale);
    let mut kids = vec![crate::home::status_page_mac(
        c.cx,
        &icons,
        "warning",
        &f.text,
        f.detail.as_deref().unwrap_or(""),
        swiftly_l10n::tr("Erneut versuchen"),
        false,
        false,
        "live-retry",
    )];
    if f.end_other.is_some() {
        kids.push(failure_button(
            c,
            swiftly_l10n::tr("Anderen Stream beenden"),
            "live-end-other",
            false,
        ));
    }
    kids.push(failure_button(
        c,
        swiftly_l10n::tr("Schließen"),
        "fail-quiet",
        true,
    ));
    failure_over(c, Node::vstack(Align::Center, Some(16.0), kids))
}

/// A button under the main one of the failure page (`SwiftlyButtonStyle`, `.regular`): `secondary` on the grey field, 15
/// semibold, or `quiet`, the accent word alone; both 44 high.
fn failure_button(c: &Ctx<'_>, text: &str, action: &str, quiet: bool) -> Node {
    let (weight, tracking, tint, side) = if quiet {
        (400, 0.13, crate::look_glow::accent(), 16.0)
    } else {
        (600, 0.14, color::TEXT_PRIMARY, 24.0)
    };
    let style = swiftly_design::TextStyle {
        size: 15.0,
        weight,
        tracking,
        uppercase: false,
    };
    let mut b = crate::detail_screen::txt_onest(c.cx, text, style, tint, Some(1))
        .padding(ins(0.0, side, 0.0, side))
        .frame(None, Some(44.0), Alignment::CENTER);
    let radius = if quiet { 16.0 } else { dtok::RADIUS_CONTROL };
    if !quiet {
        b = b.background(
            Node::rect(color(color::SURFACE_CONTROL), radius),
            Alignment::CENTER,
        );
    }
    b.hover_surface(
        Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
        radius,
    )
    .a11y_label(swiftly_ui::a11y::Role::Button, text.to_owned())
    .key(action)
    .on_tap(Action::from(action))
}

fn failure_view(c: &Ctx<'_>) -> Option<Node> {
    if let Some(f) = &c.p.live_failure {
        return Some(live_failure_page(c, f));
    }
    let f = c.p.t.failure.as_ref()?;
    if c.m.form == Form::Desktop {
        return Some(failure_strip(c, f));
    }
    let tv = c.tv;
    let big = if tv { 44.0 } else { 20.0 };
    let body = if tv { 28.0 } else { 15.0 };
    let btn = |key: &str, text: &str, primary: bool| {
        let (bg, fg) = if primary {
            (white(), color::SURFACE_BASE)
        } else {
            (color(color::BORDER_HAIRLINE), color::TEXT_PRIMARY)
        };
        let n = label(c, text, body, 600, fg)
            .padding(ins(0.0, 22.0, 0.0, 22.0))
            .frame(None, Some(if tv { 76.0 } else { 44.0 }), Alignment::CENTER)
            .background(Node::rect(bg, 12.0), Alignment::CENTER)
            .key(key)
            .on_tap(Action::from(key));
        if tv {
            n.focusable(focus_id(key), Some(FocusLook::tile(18.0)))
        } else {
            n
        }
    };
    let text = Node::text(
        c.cx,
        swiftly_l10n::tr(f.text),
        &swiftly_text::TextStyle::from(swiftly_design::TextStyle {
            size: body,
            weight: 400,
            ..base()
        }),
        color(color::TEXT_SECONDARY),
        Some(4),
        swiftly_text::Align::Center,
    )
    .frame(
        Some(if tv { 760.0 } else { 300.0 }),
        None,
        Alignment::CENTER,
    );
    let col = Node::vstack(
        Align::Center,
        Some(14.0),
        vec![
            label(c, swiftly_l10n::tr(f.header), big, 700, color::TEXT_PRIMARY),
            text,
            Node::hstack(
                Align::Center,
                Some(12.0),
                vec![
                    btn("retry", swiftly_l10n::tr(f.primary), true),
                    btn("fail-close", swiftly_l10n::tr(f.quiet), false),
                ],
            ),
        ],
    );
    let mut n = Node::zstack(
        Alignment::CENTER,
        vec![
            Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0),
            fill_frame(col, Alignment::CENTER),
        ],
    )
    .key("failure");
    if tv {
        n = n.focus_scope(ScopeSpec::trap(focus_id("failure")));
    }
    Some(fill_frame(n, Alignment::CENTER))
}

/// How far the ring has turned at second `s` (`Loader`: `motion.spin`); it stands still under Reduce Motion.
fn loader_turn(s: f64, reduce: bool) -> f32 {
    if reduce {
        return 0.0;
    }
    let turn = swiftly_motion::catalogue::Id::Spinner.curve();
    (s / turn.settle_seconds().max(0.1)).fract() as f32
}

/// `SwiftlySpinner`: three quarters of a circle 18 across, 2 wide, in `ink`.
fn spinner(turn: f32, ink: Color) -> Node {
    let from = (0.25 + turn).rem_euclid(1.0);
    let to = from + 0.75;
    let mut n = Node::rect(Color::CLEAR, 0.0);
    for (from, to) in [(from, to.min(1.0)), (0.0, to - 1.0)] {
        if to > from {
            n = n.paint(Paint::Arc {
                color: ink,
                width: 2.0,
                from,
                to,
            });
        }
    }
    n.frame(Some(20.0), Some(20.0), Alignment::CENTER)
}

/// The Mac loader: a 34 pt circle with a 3 pt stroke, a track ring at 18 % and an arc over 22 % of the circle that starts at
/// 3 o'clock and turns continuously, round caps. Both rings are vector `Paint::Arc`s on one square, so the arc turns around the
/// centre of the circle at every angle (a raster glyph centred on the bounding box of the arc turned around the wrong point).
fn loader(turn: f32) -> Node {
    let (size, stroke) = (LOADER_SIZE, 3.0_f32);
    let accent = color(crate::look_glow::accent());
    let track = Color::new(accent.r, accent.g, accent.b, 0.18);
    // `Paint::Arc` counts turns from 12 o'clock; the Mac's trim starts at 3 o'clock.
    let from = (0.25 + turn).rem_euclid(1.0);
    let to = from + 0.22;
    let mut n = Node::rect(Color::CLEAR, 0.0).paint(Paint::Arc {
        color: track,
        width: stroke,
        from: 0.0,
        to: 1.0,
    });
    if to <= 1.0 {
        n = n.paint(Paint::Arc {
            color: accent,
            width: stroke,
            from,
            to,
        });
    } else {
        for (a, b) in [(from, 1.0), (0.0, to - 1.0)] {
            n = n.paint(Paint::Arc {
                color: accent,
                width: stroke,
                from: a,
                to: b,
            });
        }
    }
    // The stroke is centred on the circle's edge on the Mac, `Paint::Arc` draws it inside the square: grow the square by it.
    n.frame(Some(size + stroke), Some(size + stroke), Alignment::CENTER)
}

/// `Theme.tileSpacing`: points between the title row and the technical badge.
const BADGE_GAP: f32 = 12.0;
/// Points from the ring's top edge to the connection hint (`Theme.stallHintGap`).
const STALL_HINT_GAP: f32 = 58.0;
/// The ring's box (`Loader`), without the half stroke around it.
const LOADER_SIZE: f32 = 34.0;

/// What stands over the picture while the stream stalls (`holdLayer`, `PlayerScreen.swift:562`): the ring on the play
/// button's place, and from the core's second step on the connection hint under it. It takes no press.
fn hold_layer(c: &Ctx<'_>) -> Vec<Node> {
    let Phase::Waiting(stall) = c.p.t.phase else {
        return Vec::new();
    };
    // While another title is on its way its ring stands in the middle already.
    if c.m.form != Form::Desktop || c.p.t.live.is_some() || c.p.switching {
        return Vec::new();
    }
    let motion = swiftly_ui::feel::select();
    let faded = |n: Node, key: &str| {
        n.key(key)
            .opacity(1.0, motion)
            .appear_from(1.0, 0.0)
            .appear_after_first_build()
            .exit_to(1.0, 0.0)
    };
    let mut layers = vec![faded(
        window_middle(c, loader(c.p.turn), Alignment::CENTER),
        "stall-ring",
    )];
    if stall == swiftly_vm::Stall::Hint {
        let words = Node::vstack(
            Align::Center,
            Some(10.0),
            vec![
                label(
                    c,
                    swiftly_l10n::tr("Verbindung unterbrochen"),
                    15.0,
                    600,
                    color::TEXT_PRIMARY,
                ),
                label(
                    c,
                    swiftly_l10n::tr("Läuft weiter, sobald das Netz zurück ist."),
                    13.0,
                    400,
                    color::TEXT_SECONDARY,
                ),
            ],
        )
        .padding(ins(
            dtok::SPACE_ROW_PAD_H,
            dtok::SPACE_XL,
            dtok::SPACE_ROW_PAD_H,
            dtok::SPACE_XL,
        ))
        .background(
            // `scrimNotice`: the overlay surface at 70 %.
            Node::rect(rgba(color::SURFACE_OVERLAY, 0.7), dtok::RADIUS_CONTROL),
            Alignment::CENTER,
        );
        let top = (c.env.size.h - c.env.strip - LOADER_SIZE) / 2.0 + STALL_HINT_GAP;
        layers.push(faded(
            fill_frame(words.padding(ins(top, 0.0, 0.0, 0.0)), Alignment::TOP),
            "stall-hint",
        ));
    }
    layers
}

/// The film's picture and the change to the next title over it (`changeShrunk`): the old picture shrinks and dims, the new one
/// comes back, and the ring turns in the middle until the next title is planned. Where the host draws the film under the
/// interface it scales the picture itself (`VideoHandoff::shrink`), here it only dims.
fn picture_layers(c: &Ctx<'_>, surface: Node) -> Vec<Node> {
    let hosted = {
        let v = c.cx.video.borrow();
        v.gpu.is_some() && v.shown
    };
    let (scale, dim) = c.p.change;
    let black = || Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0);
    let mut layers = Vec::new();
    if hosted {
        layers.push(surface);
    } else {
        layers.push(black().key("ground"));
        layers.push(surface.scaled(scale, Motion::Instant));
    }
    layers.push(black().key("change").opacity(dim, Motion::Instant));
    if c.p.switch_ring {
        layers.push(window_middle(c, loader(c.p.turn), Alignment::CENTER).key("switch-ring"));
    }
    layers
}

/// The start veil: opaque black with the loader in the centre, under the controls (the top bar stays visible over it). On the
/// desktop the title's own picture stands blurred under the ring (`startScrim`, not for a channel); the veil is always there
/// and fades away over the first picture with `Motion.land`.
fn loading_veil(c: &Ctx<'_>, up: bool) -> Node {
    let spin = if c.m.form == Form::Desktop {
        loader(c.p.turn)
    } else {
        c.g.spinner(c.p.spin, if c.tv { 72.0 } else { 36.0 }, white())
    };
    let mut layers = vec![Node::rect(Color::new(0.0, 0.0, 0.0, 1.0), 0.0)];
    if let Some((image, alpha)) = c.p.backdrop {
        layers.push(crate::player_backdrop::node(
            image,
            alpha,
            c.env.size.w,
            c.env.size.h,
        ));
    }
    layers.push(window_middle(c, spin, Alignment::CENTER));
    let n = Node::zstack(Alignment::CENTER, layers).key("loading");
    if c.m.form != Form::Desktop {
        return n;
    }
    let motion = if up {
        Motion::Instant
    } else {
        swiftly_ui::feel::land()
    };
    let n = n.opacity(if up { 1.0 } else { 0.0 }, motion);
    if up { n } else { n.a11y_hidden() }
}

/// The menu of a pill that covers the desktop player as one full-screen glass, and its page. The handover menu is a box at its
/// button, and the subtitle search has a panel of its own.
fn sheet_page<'a>(
    c: &Ctx<'a>,
) -> Option<&'a (crate::player_menu_box::Pm, crate::player_menu_box::Page)> {
    c.p.pm.as_ref().filter(|(pm, _)| {
        c.m.form == Form::Desktop
            && c.p.search.is_none()
            && pm.from != crate::player_menu_box::Half::Handoff
    })
}

/// A full-screen glass is over the player: a pill's menu or the channel list.
fn menu_up(c: &Ctx<'_>) -> bool {
    sheet_page(c).is_some()
        || (c.m.form == Form::Desktop && c.p.search.is_none() && c.p.channels.is_some())
}

/// The centre, the bar and the offers step back under a full-screen menu and come forward again when it closes
/// (`PlayerMenuStepBack`): they fade, the dimming, the title and the subtitles stay under the glass.
fn step_back(c: &Ctx<'_>, n: Node) -> Node {
    if c.m.form != Form::Desktop {
        return n;
    }
    let up = menu_up(c);
    let n = fill_frame(n, Alignment::TOP_LEADING)
        .opacity(if up { 0.0 } else { 1.0 }, swiftly_ui::feel::menu());
    if up { n.a11y_hidden() } else { n }
}

/// What lies over the picture's place when the film did not start: the page, over it the top bar (title, hand over, full
/// screen, X) as during the start, and over both what the bar opens.
fn start_failed_layers(c: &Ctx<'_>) -> Vec<Node> {
    let covered = menu_up(c);
    let hide = |n: Node| if covered { n.a11y_hidden() } else { n };
    let mut kids: Vec<Node> = failure_view(c).map(hide).into_iter().collect();
    kids.push(hide(
        Node::zstack(Alignment::TOP_LEADING, vec![header(c)])
            .frame(
                Some(c.env.size.w),
                Some(c.env.size.h),
                Alignment::TOP_LEADING,
            )
            .key("controls"),
    ));
    kids.push(title_layer(c, swiftly_ui::feel::controls_in()));
    kids.extend(layer_boxes(c));
    kids.extend(group_event(c));
    kids.extend(group_error(c));
    kids.extend(full_menus(c));
    kids
}

/// The panel of an open layer, and the box at its button.
fn layer_boxes(c: &Ctx<'_>) -> Vec<Node> {
    let p = c.p;
    let mut kids = Vec::new();
    if let Some(layer) = p.c.layer {
        // The Tracks and Settings layers of the desktop are the menu box (below); only the subtitle search keeps its panel.
        let boxed = p.pm.is_some() && !(layer == PlayerLayer::Tracks && p.search.is_some());
        // The Folgen box (the capsule's Folgen key) is the episodes layer of the desktop: it draws nothing of its own.
        if !boxed && layer != PlayerLayer::Episodes {
            kids.push(layer_panel(c, layer));
        }
    }
    if !menu_up(c) {
        if let Some((pm, page)) = p.pm.as_ref().filter(|_| p.search.is_none()) {
            kids.push(pm_overlay(c, pm, page));
        }
        kids.extend(channel_box(c));
    }
    kids
}

/// The full-screen menu lies over the whole player; what stands under it stays in its place.
fn full_menus(c: &Ctx<'_>) -> Vec<Node> {
    let p = c.p;
    let mut kids = Vec::new();
    if let Some((pm, page)) = sheet_page(c) {
        kids.push(desktop_player_sheet(c, pm, page));
        kids.extend(p.menu_c.boxed().map(|b| season_box(c, &b)));
    } else if menu_up(c) {
        kids.extend(channel_sheet(c));
    }
    kids.extend(p.menu_c.overlay(c.cx, c.env));
    kids.extend(small_hint(c));
    kids
}

fn view(p: &Params, env: &Env, cx: &Cx, g: &Glyphs, surface: &dyn VideoSurface) -> Node {
    let m = metrics(env);
    let tv = m.form == Form::Tv;
    let c = Ctx {
        m,
        env,
        cx,
        g,
        p,
        tv,
        live: p.c.visible,
        surface,
    };
    let (w, h) = (env.size.w, env.size.h);
    let mut kids: Vec<Node> = Vec::new();
    let surface = c.surface.node(w, h, p.fill, p.t.position).key("surface");
    if c.m.form == Form::Desktop {
        kids.extend(picture_layers(&c, surface));
        if broke_off(p) {
            // The last picture stays; no control stands between it and the page.
            kids.extend(failure_view(&c));
            return Node::zstack(Alignment::TOP_LEADING, kids).frame(
                Some(w),
                Some(h),
                Alignment::TOP_LEADING,
            );
        }
        if did_not_start(p) {
            kids.extend(start_failed_layers(&c));
            return Node::zstack(Alignment::TOP_LEADING, kids).frame(
                Some(w),
                Some(h),
                Alignment::TOP_LEADING,
            );
        }
    } else {
        kids.push(surface);
    }
    // Taps on the bare picture are classified by the screen (`PlayerScreen::touch_up`): the nodes above would
    // swallow them, and the Swift tap areas only exist to toggle, seek and pause.
    if tv {
        // The invisible home of focus while the controls are away.
        kids.push(
            Node::rect(Color::CLEAR, 0.0)
                .frame(Some(1.0), Some(1.0), Alignment::TOP_LEADING)
                .key("idle")
                .focusable(focus_id("idle"), None),
        );
    }
    // The Mac: in `easeOut(0.18)` (`tokenPage`), out `easeOut(0.2)` and a layer opening or closing `easeOut(0.2)` (`tokenSelect`,
    // PlayerScreen.swift:245,259,318).
    let fade = if p.c.layer.is_some() {
        swiftly_ui::feel::player_layer()
    } else if p.c.visible {
        swiftly_ui::feel::controls_in()
    } else {
        swiftly_ui::feel::controls_out()
    };
    // The start veil (black, loader in the centre) lies UNDER the controls: the top bar (title, capsule, close) is up from
    // the first frame and does not change when the picture arrives; only the centre and the timeline wait for it
    // (`TransportPart::veil_up`, `ControlsPart::middle_up`).
    let veil = p.t.veil_up();
    let desk = c.m.form == Form::Desktop;
    if veil || desk {
        // The still of the next-episode card covers the change; it needs no veil under it.
        kids.push(loading_veil(&c, veil && !p.card.turning));
    }
    let controls_up = p.c.visible && (p.c.layer.is_none() || p.pm.is_some());
    let mut ui_kids = Vec::new();
    if desk {
        // Catalyst `dimmed`: one dim for the controls and for the next-episode card, so it neither doubles nor blinks when one
        // follows the other; it goes while the card's still grows into the picture. With the controls it comes with the middle
        // (`scrimPresent` = `playerMiddleUp`), so the start veil's loader is not dimmed; the top bar is up over the veil already.
        // A full-screen menu is dimmed all the time it is open (F-368): the channel list is no layer of the core, so the controls
        // go under it after their four seconds, and the L key opens it without them.
        let card = matches!(p.offer.view, OfferView::Card { .. }) && !p.card.turning;
        let on = !veil && (controls_up || card || menu_up(&c));
        let motion = if veil {
            Motion::Instant
        } else if p.c.layer.is_some() {
            fade
        } else if on {
            swiftly_ui::feel::controls_in()
        } else {
            swiftly_ui::feel::controls_out()
        };
        kids.push(
            scrim(&c)
                .opacity(if on { 1.0 } else { 0.0 }, motion)
                .fade_role(FadeRole::Veil)
                .key("dim"),
        );
    } else {
        ui_kids.push(scrim(&c));
    }
    ui_kids.push(header(&c));
    // With a menu box open the bar stays and the middle and the timeline recede to 0.3; under the veil they are away, and
    // under a full-screen menu they step back (`step_back`).
    let sheet_up = menu_up(&c);
    let recede = if veil && !desk {
        0.0
    } else if p.pm.is_some() && !sheet_up {
        0.3
    } else {
        1.0
    };
    let recede_motion = if desk {
        swiftly_ui::feel::controls_in()
    } else {
        swiftly_ui::feel::player_layer()
    };
    let middle = |n: Node| {
        let n = n.opacity(recede, recede_motion);
        if !desk {
            return n;
        }
        // Away under the start veil, and coming together with the dim, once the first picture stands.
        fill_frame(n, Alignment::TOP_LEADING).opacity(if veil { 0.0 } else { 1.0 }, recede_motion)
    };
    if !tv {
        ui_kids.push(step_back(&c, middle(center(&c))));
    }
    ui_kids.push(step_back(&c, middle(footer(&c))));
    let controls = Node::zstack(Alignment::TOP_LEADING, ui_kids)
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .opacity(if controls_up { 1.0 } else { 0.0 }, fade)
        .key("controls");
    // A screen reader reads the menu, not the bar under its glass.
    kids.push(if sheet_up {
        controls.a11y_hidden()
    } else {
        controls
    });
    if desk {
        kids.push(title_layer(&c, fade));
    }
    kids.extend(hold_layer(&c));
    // The cue lies over the controls' dim: it stays full white (Catalyst `SubtitleOverlay` is not under `PlayerScrim`) and
    // stands above the bar, so the two never meet.
    if let Some(s) = subtitle(&c) {
        kids.push(s);
    }
    // Above the scrim (the picture's own dimming does not touch it), below the layers.
    kids.extend(tech_badge(&c));
    kids.push(step_back(&c, pill(&c)));
    if let Some(j) = jump_mark(&c) {
        kids.push(j);
    }
    kids.extend(hold_label(&c));
    kids.extend(layer_boxes(&c));
    kids.extend(typing_pill(&c));
    kids.extend(player_next_card::card(&c).map(|n| step_back(&c, n)));
    kids.extend(group_event(&c));
    kids.extend(group_error(&c));
    kids.extend(full_menus(&c));
    if let Some(f) = failure_view(&c) {
        kids.push(f);
    }
    let _ = c.live;
    Node::zstack(Alignment::TOP_LEADING, kids).frame(Some(w), Some(h), Alignment::TOP_LEADING)
}

/// How high a [`menu_check`] row `w` wide is and how many lines its name takes: a long name takes a second line before it is
/// cut (`MenuText(lines: 2)`), 6 above and below (`menuRowPadV`), 44 at least.
fn menu_check_size(cx: &Cx, text: &str, detail: Option<&str>, w: f32) -> (f32, usize) {
    let end = detail.map_or(0.0, |d| text_width(cx, d, 13.0, 400) + 8.0);
    // 12 either side, the check's slot, the gap after it and the spacer's gap before the end.
    let room = (w - 24.0 - 18.0 - 8.0 - 8.0 - end).max(0.0);
    if text_width(cx, text, 15.0, 600) <= room {
        return (MENU_CHECK_H, 1);
    }
    let style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
        size: 15.0,
        weight: 600,
        ..base()
    });
    let line = cx
        .measure_text("M", &style, Some(1), swiftly_layout::Proposal::NIL)
        .h;
    (MENU_CHECK_H.max(2.0 * line + 12.0), 2)
}

/// A choice of the menu family (`MenuCheckRow`) in a list `w` wide: the check in its own slot, the name on up to two lines, a
/// quiet detail at the end; 44 high at least.
fn menu_check(
    c: &Ctx<'_>,
    text: &str,
    detail: Option<&str>,
    (selected, lit): (bool, bool),
    key: &str,
    w: f32,
) -> Node {
    let (row_h, lines) = menu_check_size(c.cx, text, detail, w);
    let check = if selected {
        c.g.node("check", 14.0, white())
    } else {
        Node::fixed(14.0, 14.0)
    };
    let name = swiftly_design::TextStyle {
        size: 15.0,
        weight: 600,
        ..base()
    };
    let mut kids = vec![
        check.frame(Some(18.0), None, Alignment::CENTER),
        txt(
            c.cx,
            text,
            name,
            swiftly_ui::components::ON_GLASS,
            Some(lines),
        )
        .layout_priority(1.0),
        Node::rest(),
    ];
    if let Some(d) = detail {
        kids.push(label(c, d, 13.0, 400, color::TEXT_TERTIARY).layout_priority(2.0));
    }
    crate::browse::wide(
        Node::hstack(Align::Center, Some(8.0), kids)
            .padding(ins(0.0, 12.0, 0.0, 12.0))
            .frame(None, Some(row_h), Alignment::LEADING),
        Alignment::LEADING,
    )
    .hover_surface(color(color::SURFACE_SELECTED), LIST_RADIUS - PM_PAD)
    .selected(lit)
    .key(key)
    .on_tap(Action::from(key))
}

/// `Size.menuRow`.
const MENU_CHECK_H: f32 = 44.0;
/// `Size.menuWidth`, also a plain level of the sheet (`playerMenuColumnWidth`).
const MENU_W: f32 = 300.0;
/// `SwiftlyMenuMetric.enterOffset`: points the box stands higher before it is open.
const MENU_RISE: f32 = 6.0;

/// The seasons over the open episodes (`SwiftlyMenuPresenter` at the season button): 300 wide, its right edge on the button's,
/// 6 below it, one choice per season.
fn season_box(c: &Ctx<'_>, menu: &swiftly_ui::popover::BoxedMenu<'_>) -> Node {
    use swiftly_ui::popover::{DISMISS, MenuEntry};
    const MARGIN: f32 = 12.0;
    let (w, h) = (c.env.size.w, c.env.size.h);
    let box_w = MENU_W.min(w - 2.0 * MARGIN);
    let row_w = box_w - 2.0 * PM_PAD;
    let mut all = 0.0;
    let rows: Vec<Node> = menu
        .entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let MenuEntry::Item(it) = e else { return None };
            all += menu_check_size(c.cx, &it.label, None, row_w).0;
            Some(menu_check(
                c,
                &it.label,
                None,
                (it.checked, menu.highlighted == Some(i)),
                &format!("season:{i}"),
                row_w,
            ))
        })
        .collect();
    let top = menu.at.y + PM_PAD;
    // `SwiftlyMenuSizing.maxBoxHeight`: what is left below, at most 72 % of the height unless the window is short, at least
    // three rows.
    let below = h - top - MARGIN;
    let cap = if h < 480.0 {
        below
    } else {
        below.min(h * 0.72)
    };
    let cap = cap.max(3.0 * MENU_CHECK_H + 2.0 * PM_PAD);
    let box_h = (all + 2.0 * PM_PAD).min(cap);
    let left = (menu.at.x - box_w).clamp(MARGIN, (w - MARGIN - box_w).max(MARGIN));
    // It comes down out of its button and closes back into it, faster (`SwiftlyMenuMotion.open`, `.close`).
    let motion = swiftly_ui::feel::menu();
    let panel = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(0.0), rows),
    )
    .key("season-list")
    .frame(
        Some(box_w - 2.0 * PM_PAD),
        Some(box_h - 2.0 * PM_PAD),
        Alignment::TOP_LEADING,
    )
    .padding(ins(PM_PAD, PM_PAD, PM_PAD, PM_PAD))
    .background(list_glass(box_h, LIST_RADIUS), Alignment::CENTER)
    .frame(Some(box_w), Some(box_h), Alignment::TOP_LEADING)
    .scaled(1.0, motion)
    .opacity(1.0, motion)
    .appear_from(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
    .appear_offset(0.0, -MENU_RISE)
    .exit_to(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
    .exit_offset(0.0, -MENU_RISE)
    .exit_with(swiftly_ui::feel::hover())
    .scale_about(((menu.at.x - left) / box_w).clamp(0.0, 1.0), 0.0)
    .key("season-box")
    .padding(ins(top, left, 0.0, 0.0));
    let catcher = Node::rect(Color::CLEAR, 0.0)
        .on_tap_silent(DISMISS)
        .key("season-catcher");
    Node::zstack(Alignment::TOP_LEADING, vec![catcher, panel])
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .key("season-over")
}

/// How far the ends of the channel list run out.
const CHANNEL_FADE: f32 = 36.0;

/// The channel sheet's inset at the left and the width of its rows in a window `w` wide.
fn channel_row_width(w: f32) -> (f32, f32) {
    let side = player_sheet_layout::SIDE.min(w / 2.0);
    (side, MENU_W.min((w - 2.0 * side).max(0.0)))
}

/// The rows (from, to) in and near the view of a list whose row `i` spans `tops[i]..tops[i + 1]`: a margin on both sides, in
/// steps, so a scroll rebuilds only now and then.
fn rows_near(tops: &[f32], pos: f32, room: f32) -> (usize, usize) {
    const STEP: usize = 8;
    const MARGIN: usize = 12;
    let rows = tops.len().saturating_sub(1);
    let first = tops.partition_point(|t| *t <= pos).saturating_sub(1);
    let last = tops.partition_point(|t| *t < pos + room);
    let to = (last / STEP * STEP + STEP + MARGIN).min(rows);
    ((first / STEP * STEP).saturating_sub(MARGIN).min(to), to)
}

/// Live TV's channels on the desktop: the player's sheet with "Sender" in its header and the channels of the open group as
/// choices at its left (`PlayerScreen.channelBox`).
fn channel_sheet(c: &Ctx<'_>) -> Option<Node> {
    let shell = c.p.channels.as_ref()?;
    let (w, h) = (c.env.size.w, c.env.size.h);
    let (side, row_w) = channel_row_width(w);
    // The rows that are not built keep their room above and below.
    let (from, to) = c.p.channel_built;
    let top_of = |i: usize| c.p.channel_tops.get(i).copied().unwrap_or(0.0);
    let room = |h: f32, key: &'static str| (h > 0.0).then(|| Node::fixed(1.0, h).key(key));
    let built = shell
        .channels
        .iter()
        .enumerate()
        .take(to)
        .skip(from)
        .map(|(i, r)| {
            let on = shell.current.as_deref() == Some(r.id.as_str());
            menu_check(
                c,
                &r.name,
                Some(r.number.as_str()),
                (on, c.p.channel_lit == Some(i)),
                &format!("chan:{i}"),
                row_w,
            )
        });
    let rows = room(top_of(from), "chan-above")
        .into_iter()
        .chain(built)
        .chain(room(
            top_of(shell.channels.len()) - top_of(to),
            "chan-below",
        ))
        .collect();
    let top = c.m.rail_top + c.m.button + player_sheet_layout::GAP;
    // The list runs to the window's edge; its end keeps the sheet's inset.
    let list = Node::vstack(Align::Start, Some(0.0), rows).padding(ins(
        0.0,
        0.0,
        player_sheet_layout::SIDE,
        0.0,
    ));
    let body = Node::scroll(Axis::Vertical, None, list)
        .key("chan-list")
        // It lies on the player's glass: the rows run out where the list goes on (`sheetFadeDepth`, `sheetFadeTravel`).
        .scroll_fade(swiftly_ui::ScrollFade {
            ground: Color::CLEAR,
            depth: CHANNEL_FADE,
            travel: 24.0,
        })
        .frame(
            Some(row_w),
            Some((h - top).max(0.0)),
            Alignment::TOP_LEADING,
        )
        .padding(ins(top, side, 0.0, 0.0));
    let heading = label(
        c,
        swiftly_l10n::tr("Sender"),
        17.0,
        600,
        color::TEXT_PRIMARY,
    );
    let level = SheetLevel {
        head: "chan-head".to_owned(),
        body: "chan-body".to_owned(),
        slide: 0.0,
        motion: swiftly_ui::feel::toggle(),
    };
    Some(sheet_over(c, heading, body, &level, "channels"))
}

/// The in-player channel list (Live TV) away from the desktop: a glass box under the capsule, number and name per row, what airs now quiet
/// under the name, the playing channel marked. A tap tunes it (`chan:{n}`), Esc or L closes it.
fn channel_box(c: &Ctx<'_>) -> Option<Node> {
    let shell = c.p.channels.as_ref()?;
    let w = 340.0_f32.min(c.env.size.w - 2.0 * c.m.edge);
    let top = c.m.rail_top + c.m.button + 12.0;
    let h = (c.env.size.h - top - 90.0).clamp(120.0, 420.0);
    let rows: Vec<Node> = shell
        .channels
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let on = shell.current.as_deref() == Some(r.id.as_str());
            let tone = if on {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_SECONDARY
            };
            let check = if on {
                c.g.node("check", 13.0, white())
            } else {
                Node::fixed(13.0, 13.0)
            };
            let mut col = vec![label(c, &r.name, 15.0, if on { 600 } else { 400 }, tone)];
            if let Some(now) = &r.now {
                col.push(label(c, now, 12.0, 400, color::TEXT_TERTIARY));
            }
            let line = Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    check,
                    label(c, &r.number, 13.0, 500, color::TEXT_TERTIARY).frame(
                        Some(34.0),
                        None,
                        Alignment::TRAILING,
                    ),
                    Node::vstack(Align::Start, Some(1.0), col),
                ],
            )
            .padding(ins(6.0, 10.0, 6.0, 10.0));
            crate::browse::wide(line, Alignment::LEADING)
                .hover_surface(color(color::SURFACE_HOVER), dtok::RADIUS_CONTROL)
                .key(format!("chan-{i}").as_str())
                .on_tap(Action::from(format!("chan:{i}").as_str()))
        })
        .collect();
    let list = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(0.0), rows),
    )
    .key("chan-list")
    .frame(Some(w - 16.0), Some(h - 16.0), Alignment::TOP_LEADING);
    let panel = list
        .padding(ins(8.0, 8.0, 8.0, 8.0))
        .background(list_glass(h, LIST_RADIUS), Alignment::CENTER)
        .frame(Some(w), Some(h), Alignment::TOP_LEADING)
        .key("chan-box")
        .appear_from(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_to(swiftly_ui::feel::PANEL_EXPAND_SCALE, 0.0)
        .scale_about(1.0, 0.0)
        .padding(ins(top, 0.0, 0.0, c.m.edge));
    Some(fill_frame(panel, Alignment::TOP_TRAILING))
}

/// The typed number's capsule: its line and 8 above and below.
const TYPING_H: f32 = 43.0;

/// The digits of a channel number being typed, with the channel they would tune (from the core).
fn typing_pill(c: &Ctx<'_>) -> Option<Node> {
    let t = c.p.typing.as_ref()?;
    let pill = label(c, t, 22.0, 600, swiftly_ui::components::ON_GLASS)
        .padding(ins(0.0, 16.0, 0.0, 16.0))
        .frame(None, Some(TYPING_H), Alignment::CENTER)
        .background(knob_glass(TYPING_H), Alignment::CENTER);
    Some(fill_frame(
        pill.padding(ins(0.0, c.m.edge, c.m.bottom + 60.0, 0.0)),
        Alignment::BOTTOM_LEADING,
    ))
}

// ---- the screen --------------------------------------------------------------------------------------------------

/// A key on a keyboard (desktop shortcuts of the Mac player).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerKey {
    /// Space: play or pause.
    Space,
    /// Left arrow: skip back.
    Left,
    /// Right arrow: skip forward.
    Right,
    /// Up arrow: volume +5 %.
    Up,
    /// Down arrow: volume -5 %.
    Down,
    /// Return: runs the skip button / card.
    Enter,
    /// The media key "next": the next episode, when there is one.
    NextEpisode,
    /// Esc.
    Escape,
    /// The context-menu key: the menu of the highlighted row (an episode: the watched mark).
    Context,
    /// A letter (`m` mute, `f` fill, `g`/`h` subtitle delay, `j`/`k` audio delay).
    Char(char),
}

/// The rows of the channel list, the width they were measured for, and the top of each.
type MeasuredChannels = (
    std::sync::Arc<Vec<crate::live_tv::LiveListRow>>,
    f32,
    std::sync::Arc<Vec<f32>>,
);

type ScenePortraitSource = Arc<dyn Fn(ScenePortraitKey) -> player_card::StillSource + Send + Sync>;
type SceneCastSource = Arc<dyn Fn(String, Option<String>, Option<swiftly_playback::xray::OfferRecoveryHints>, bool, Option<String>) -> SceneCastWait + Send + Sync>;
type SceneScanSource = Arc<dyn Fn(swiftly_playback::xray::FullScanOffer) -> SceneScanWait + Send + Sync>;

/// One explicitly authorized request; dropping the view abandons its response, never retries or stops the server job.
pub(crate) struct SceneScanWait {
    pub offer: swiftly_playback::xray::FullScanOffer,
    pub task: tokio::task::JoinHandle<swiftly_playback::xray::FullScanOutcome>,
}
impl Drop for SceneScanWait {
    fn drop(&mut self) { self.task.abort(); }
}

/// Messages are delivered only by the currently active source's cancellable task.
pub(crate) enum SceneCastMessage {
    Timeline(swiftly_playback::xray::SceneCastUpdate),
    TitleCredits(Vec<swiftly_playback::xray::ScenePerson>),
    SeriesCredits(Vec<swiftly_playback::xray::ScenePerson>),
    ScanOffer(Option<swiftly_playback::xray::FullScanOffer>),
    Supported(bool),
    SceneFirst(swiftly_playback::xray::XrayInfo),
}

/// Dropping the current source's request aborts its network task and any retry sleep.
pub(crate) struct SceneCastWait {
    pub task: tokio::task::JoinHandle<()>,
    pub updates: tokio::sync::mpsc::UnboundedReceiver<SceneCastMessage>,
}
impl Drop for SceneCastWait {
    fn drop(&mut self) { self.task.abort(); }
}

type SceneObservationSource = Arc<dyn Fn(swiftly_playback::xray::SceneObservationTarget) -> SceneObservationWait + Send + Sync>;

pub(crate) struct SceneObservationWait {
    pub target: swiftly_playback::xray::SceneObservationTarget,
    pub task: tokio::task::JoinHandle<Option<swiftly_playback::xray::SceneObservation>>,
}

impl Drop for SceneObservationWait {
    fn drop(&mut self) { self.task.abort(); }
}

type GuestProfileSource = Arc<dyn Fn(swiftly_playback::xray::GuestProfileTarget)
    -> tokio::task::JoinHandle<swiftly_playback::xray::GuestProfileOutcome> + Send + Sync>;

#[derive(Clone)]
struct GuestProfileTap {
    target: swiftly_playback::xray::GuestProfileTarget,
    role: Option<String>,
    origin: String,
    portrait_key: Option<ScenePortraitKey>,
}

struct GuestProfileWait {
    tap: GuestProfileTap,
    task: tokio::task::JoinHandle<swiftly_playback::xray::GuestProfileOutcome>,
}
impl Drop for GuestProfileWait { fn drop(&mut self) { self.task.abort(); } }

/// Handoff only after the explicitly clicked, source-bound external identity has been verified.
pub(crate) struct GuestProfileOpen {
    target: swiftly_playback::xray::GuestProfileTarget,
    pub data: crate::pages_screen::GuestProfilePageData,
    pub portrait: Option<player_card::CardStill>,
}

/// The player: view model, simulated engine, surface and the Ui over them.
pub struct PlayerScreen {
    xray_source: Option<SceneCastSource>,
    xray_wait: Option<SceneCastWait>,
    xray_scene_first_info: Option<swiftly_playback::xray::XrayInfo>,
    xray_guest_info: Option<swiftly_playback::xray::XrayInfo>,
    xray_guest_source: Option<GuestProfileSource>,
    xray_guest_wait: Option<GuestProfileWait>,
    xray_guest_open: Option<GuestProfileOpen>,
    xray_guest_hits: Vec<GuestProfileTap>,
    xray_guest_retry: Option<(String,f64)>,
    xray_observation_source: Option<SceneObservationSource>,
    xray_observation_wait: Option<SceneObservationWait>,
    xray_observation: Option<swiftly_playback::xray::SceneObservation>,
    xray_observation_attempted: bool,
    xray_scan_source: Option<SceneScanSource>,
    xray_scan_offer: Option<swiftly_playback::xray::FullScanOffer>,
    xray_scan_confirm: Option<swiftly_playback::xray::FullScanOffer>,
    xray_scan_wait: Option<SceneScanWait>,
    xray_scan_requested: bool,
    xray_scan_feedback: Option<swiftly_playback::xray::FullScanOutcome>,
    xray_portrait_source: Option<ScenePortraitSource>,
    xray_portraits: std::collections::HashMap<ScenePortraitKey, player_card::CardStill>,
    scene_cast: Option<swiftly_playback::xray::SceneCast>,
    xray_title_credits: Vec<swiftly_playback::xray::ScenePerson>,
    xray_title_credits_known: bool,
    xray_profile_series_id: Option<String>,
    xray_series_credits: Vec<swiftly_playback::xray::ScenePerson>,
    xray_series_credits_known: bool,
    xray_mode_choice: Option<bool>,
    xray_seen_scene: bool,
    xray_scene_bounds: Option<(f64, f64)>,
    xray_scene_order: Vec<String>,
    xray_person_hits: Vec<crate::pages_screen::PersonTap>,
    xray_person_request: Option<crate::pages_screen::PersonTap>,
    xray_full_people: Vec<swiftly_playback::xray::ScenePerson>,
    xray_supported: bool,
    xray_recovery_hints: Option<swiftly_playback::xray::OfferRecoveryHints>,
    xray_preparing: bool,
    xray_refreshing: bool,
    xray_full_mode: bool,
    xray_last_probe: f64,
    xray_open: bool,
    xray_reveal: XrayReveal,
    ui: Ui<Params>,
    vm: Arc<PlayerVm<DynEngine, DynReporter>>,
    engine: Arc<SimEngine>,
    /// The real engine and the subtitle look it was last given (`None` for the made-up one); the look follows the
    /// saved setting, checked a few times a second.
    sub_look: Option<(
        Arc<dyn PlaybackEngine>,
        Option<swiftly_playback::engine::SubtitleTextStyle>,
        f64,
    )>,
    /// A real engine and the frame surface it feeds; `None` for the made-up one.
    live: Option<(Arc<dyn LiveEngine>, Rc<crate::frame_surface::FrameSurface>)>,
    /// Frames the real engine delivered.
    video_frames: u64,
    /// The engine wakes the host (no redraw at every vsync while only the picture moves).
    wake_driven: bool,
    /// When the video line was last traced (seconds).
    last_video_log: f64,
    /// The skip button's countdown fill, run on the render clock between the core's reports.
    skip_fill: crate::skip_fill::SkipFill,
    /// The countdown of the next-episode card, run the same way over its 7 seconds.
    card_fill: crate::skip_fill::SkipFill,
    /// Title and second line of the header.
    head: (String, String),
    env: Env,
    glyphs: Glyphs,
    surface: Arc<dyn VideoSurface>,
    log: Vec<String>,
    t0: f64,
    last_full: f64,
    last_half: f64,
    last_frame: f64,
    last_tap: Option<(f64, i32)>,
    chain: bool,
    /// The scrubber is dragged (touch), or pressed (desktop, with what the press has become).
    scrub: bool,
    bar_press: Option<Scrub>,
    volume: i32,
    /// The value before the last mute (`volumePrior`); 0 when there was none.
    volume_prior: i32,
    fill: bool,
    /// The Technikschild (technical badge) is on.
    tech: bool,
    /// Setting `naechsteKnopfAus`: the "Next episode" button is not drawn (the countdown card and autoplay are not touched).
    hide_next_button: bool,
    /// What the file is, and the lines built from it (rebuilt every 2 s while the overlay shows).
    tech_facts: Option<crate::player_host::TechFacts>,
    tech_rows: (f64, Vec<(String, String)>),
    /// The handover menu is open.
    menu: bool,
    /// The open menu box under the capsule (desktop): button, level, highlighted row.
    pm: Option<crate::player_menu_box::Pm>,
    strip_focus: Option<(swiftly_vm::PanelTab, usize, usize)>,
    /// The film plays in the small window (set by the host).
    small: bool,
    season: usize,
    /// Where the layer gets its seasons and episodes, and what it has fetched so far.
    ep_source: Option<Arc<dyn EpisodeSource>>,
    ep_seasons: Vec<SeasonRow>,
    ep_cards: Vec<EpisodeCardData>,
    /// The card a context menu is open on (`PlayerEpisodeStrip.swift:56`).
    ep_menu: Option<usize>,
    ep_stills: Vec<Option<player_card::CardStill>>,
    /// The room their pictures share, and the cards in and near view.
    ep_cells: player_card::StillCells,
    ep_window: std::ops::Range<usize>,
    ep_asked: bool,
    /// The layer was open at the last tick (an opening asks again).
    ep_was_open: bool,
    ep_wait_seasons: Option<SeasonsWait>,
    ep_wait_cards: Option<CardsWait>,
    closed: bool,
    spin: u8,
    turn: f32,
    sections: Vec<Segment>,
    chapters: Vec<Chapter>,
    trick: Option<crate::trick_preview::TrickPreview>,
    cx: Cx,
    seen_visible: bool,
    down: Option<(f32, f32)>,
    /// The press on the bare picture that may become a hold: the second (frame clock) at which it does. Cleared by a
    /// move past the slop, the release, a cancel and the start itself.
    hold_arm: Option<f64>,
    /// A held "Früher" or "Später" of "Zeit anpassen".
    step_hold: Option<StepHold>,
    /// A hold began with the press that is down: its release is no click (no controls, no double click).
    held: bool,
    /// A drag of the bare background asks the host to move the window (see `take_window_drag`).
    window_drag: bool,
    moved: bool,
    /// A real engine drives the clock; the made-up one stays still.
    external_clock: bool,
    /// What the core was last told about the shell's own menus (`PlayerIntent::KeepOpen`).
    keeps_open: bool,
    /// The window is in real fullscreen (set by the host).
    fullscreen: bool,
    /// The host should toggle fullscreen (read once).
    fs_request: bool,
    /// The pointer is on the speaker button or the compartment.
    vol_hover: bool,
    /// The volume slider is dragged.
    vol_drag: bool,
    /// The compartment stays out until then (keys and wheel, seconds).
    vol_until: f64,
    /// A line the shortcuts announce and the time it goes (`PlayerScreen.notify`).
    notice: Option<(String, f64)>,
    /// The line under the desktop header and the second it goes at the earliest.
    hint: Option<(String, f64)>,
    /// The compartment is out (computed per frame).
    vol_open: bool,
    /// Last pointer position in window points (desktop).
    pointer: Option<(f32, f32)>,
    /// When the controls go because the pointer left the window (seconds).
    leave_at: Option<f64>,
    /// Position under the pointer on the scrubber, seconds.
    hover_pos: Option<f64>,
    /// Time of the last bare click (seconds): the second within the interval is a double-click.
    click_at: Option<f64>,
    /// "Endet um": local seconds of the day at the moment it was set, and that moment (seconds).
    end_base: Option<(f64, f64)>,
    /// Natural widths of the elapsed and remaining labels (`time_widths`), for the scrubber's span.
    time_w: (f32, f32),
    live_note: Option<String>,
    /// The in-player channel list is out ("Sender" half or the L key).
    channels_open: bool,
    /// The channel sheet just opened and has not been brought to the running channel yet.
    channels_to_current: bool,
    /// The list rows last handed out by [`PlayerScreen::take_shown_channels`].
    channels_told: Option<(u32, u32)>,
    /// The channel picked in the list, until the host takes it.
    picked_channel: Option<String>,
    /// The one lit row of the channel list, for the pointer and the arrow keys (`SwiftlyMenuNavigator.cursor`).
    channel_lit: Option<usize>,
    /// The pointer moves that light: from its last move until an arrow key.
    channel_mouse: bool,
    /// The rows and the list width [`Params::channel_tops`] was measured for, and the tops.
    channel_measured: Option<MeasuredChannels>,
    /// What the user asked for on the page of a channel that does not start, until the host takes it.
    live_ask: Option<crate::live_tv::LiveAsk>,
    /// What the core says about the channel on screen (list, typed digits).
    live_shell: Option<crate::live_tv::LiveShell>,
    /// What the core's player reads from settings (skip widths, auto skip, next episode, quality).
    prefs: PlayerPrefs,
    /// The latest frame time in seconds.
    cur_s: f64,
    /// The anchored menu (handover, season list).
    menu_c: MenuController,
    /// The next-episode card: motion, what it showed last (it keeps it while leaving), a pointer going down on it.
    card_motion: CardMotion,
    card_data: Option<(String, f64, i64, String)>,
    card_still: Option<player_card::CardStill>,
    /// The still of the episode after the one just loaded: it waits until the card has left.
    card_still_next: Option<Option<player_card::CardStill>>,
    /// The press on the card has become a drag.
    card_moved: bool,
    /// The poster for the system's media widgets, and whether a next episode is queued.
    poster: Option<crate::media_keys::Poster>,
    /// The same picture blurred, for the start veil.
    backdrop: Option<crate::player_backdrop::Backdrop>,
    has_next: bool,
    /// The rest of the title that started, while it is still being read.
    late: Option<crate::player_host::LateAsk>,
    /// A series episode: the episodes layer exists (`hasEpisodes`).
    has_episodes: bool,
    /// The picture is re-encoded: the header says so (`plan.isLossless`).
    transcode: bool,
    card_drag: Option<(f32, f32)>,
    /// When the back and forward buttons were last used (seconds), for the bounce.
    bounce_at: (f64, f64),
    /// The offer pill's last words and countdown.
    offer_last: Option<(String, Option<f64>)>,
    /// The change from one title to the next.
    change: Change,
    /// Where the volume is kept between sessions (`playerLautstaerke`, `playerLautstaerkeDavor`).
    store: Option<Arc<JsonFileStore>>,
    /// The host that plans a title for a switch (next episode, quality, subtitle on a transcode); `None`: effects are logged.
    planner: Option<Arc<dyn Planner>>,
    /// The subtitle search of the Tracks layer.
    search: SearchState,
    /// A downloaded subtitle waiting for a switch that was in flight when the download ended: `(title, track)`.
    /// Loaded once the switch is over, and only when it is still the same title.
    search_track_waiting: Option<(String, Option<i64>)>,
    /// The plan of a switch on its way.
    switch: SwitchState,
    /// A rating or Discord prompt the core asked for; the host shows it once the player is closed.
    nudge: Option<Nudge>,
    /// The file plays from the device (`spec.downloaded`).
    downloaded: bool,
    /// The title's item id (for the stream that takes over).
    item_id: String,
    /// The downloaded file did not open: the position the stream takes over at (read once by the host).
    stream_fallback: Option<f64>,
    /// The next episode's code for the card (`episode.episodeCode`).
    next_code: Option<String>,
    /// The Jellyfin account's own next-episode wish.
    account_next: Option<bool>,
    /// The server may convert video for this account (`convertAllowed`); `None`: it did not say.
    account_convert: Option<bool>,
    /// The season the running episode is in.
    season_id: Option<String>,
    /// The running episode's code, "S1 · F3".
    episode_code: Option<String>,
    /// Watching together, the other devices and the remote control (the live app only).
    together: Option<Arc<crate::together::Hub>>,
    /// What the hub last said about the group and the devices.
    view: crate::together::View,
    /// This player sits in the group: its buttons are requests to the group.
    shared: bool,
    /// The demo screen offers its one made-up TV.
    demo_targets: bool,
    /// The error of the group that is on the strip: its number and when it came up (seconds).
    error_seen: Option<(u64, f64)>,
    /// The strip was tapped away.
    error_gone: bool,
    /// A hand-over is on its way; whether the film ran when it started.
    handover_ran: Option<bool>,
    /// The title and version that play here, for a hand-over.
    ids: Option<(String, Option<String>)>,
    /// The device that took the title over; the player leaves for it.
    taken_to: Option<String>,
    /// The last picture of the video, grabbed when the title was handed over (the exit card flies with it).
    exit_still: Option<crate::together_ui::ExitStill>,
    /// When the group was last told about this player's buffering (seconds).
    last_group_tick: f64,
}

fn parts(
    vm: &PlayerVm<DynEngine, DynReporter>,
    head: &(String, String),
    chapters: &[Chapter],
    sections: &[Segment],
    st: (u8, u64, bool, bool, i32, bool, bool, bool, f32),
) -> Params {
    Params {
        scene_cast: Vec::new(),
        xray_placeholder_alpha: 1.0,
        xray_available: false,
        xray_open: false,
        xray_fraction: 0.0,
        xray_preparing: false,
        xray_refreshing: false,
        xray_has_scene: false,
        xray_has_ready: false,
        xray_has_full: false,
        xray_full_mode: false,
        xray_quality_preview: None,
        xray_scan_available: false,
        xray_scan_confirm: None,
        xray_scan_busy: false,
        xray_scan_feedback: None,
        preview_img: None,
        chapter_images: Vec::new(),
        backdrop: None,
        t: vm.transport(),
        c: vm.controls(),
        tracks: vm.tracks(),
        player_menu: vm.menu(&menu_language()),
        offer: vm.offer(),
        offer_last: None,
        switching: false,
        switch_ring: false,
        change: (1.0, 0.0),
        head_flash: Head::Off,
        season_names: Vec::new(),
        cards: Vec::new(),
        current_card: None,
        card_imgs: Vec::new(),
        strip_x: 0.0,
        fullscreen: false,
        vol_open: false,
        hover_pos: None,
        ends: None,
        live_note: None,
        live_span: None,
        menu_c: MenuController::new(),
        card: CardLook::default(),
        card_data: None,
        card_img: None,
        bounce: (1.0, 1.0),
        group: None,
        participants: Vec::new(),
        event: None,
        group_error: None,
        targets: Vec::new(),
        title: head.0.clone(),
        meta: head.1.clone(),
        episodes: true,
        transcode: false,
        chapters: chapters.iter().map(|c| (c.from, c.name.clone())).collect(),
        chapter_list: vm.chapters(),
        marks: sections.iter().flat_map(|s| [s.from, s.until]).collect(),
        spin: st.0,
        turn: st.8,
        focus: st.1,
        fill: st.2,
        muted: st.3,
        volume: st.4,
        tech: st.5,
        tech_head: None,
        channels: None,
        typing: None,
        channel_lit: None,
        channel_tops: std::sync::Arc::default(),
        channel_built: (0, 0),
        live_failure: None,
        tech_reason: None,
        tech_rows: Vec::new(),
        picture: None,
        sub_style: None,
        sub_look: swiftly_support::subtitle::SubtitleLook::default(),
        search_offered: false,
        search: None,
        menu: st.6,
        pm: None,
        small: st.7,
    }
}

/// The settings the core's player decides by (`CorePlaybackBackend.prefs`): the skip widths, "skip intro and outro
/// automatically", "next episode automatically" (own choice, else the account's, else on) and whether the server may
/// convert for this account. An account that did not answer keeps what `base` says. The quality is the planner's.
pub fn prefs_from_store(
    store: &JsonFileStore,
    base: &PlayerPrefs,
    account_next: Option<bool>,
    account_convert: Option<bool>,
) -> PlayerPrefs {
    let int = |k: &str, d: i64| match store.get(k) {
        Some(Value::Int(n)) if n > 0 => n,
        _ => d,
    };
    let flag = |k: &str| match store.get(k) {
        Some(Value::Bool(b)) => Some(b),
        _ => None,
    };
    PlayerPrefs {
        back_seconds: int("zurueckSek", 10),
        forward_seconds: int("vorSek", 10),
        auto_skip: flag("introAbspannAuto").unwrap_or(false),
        next_automatic: swiftly_playback::offering_layer::Advance::applies(
            flag("naechsteAuto"),
            account_next,
        ),
        convert_allowed: account_convert.unwrap_or(base.convert_allowed),
        ..base.clone()
    }
}

/// The remembered picture format (`PictureModeStore.load`): `bildformat`, and while that is unset the older `bildfuellend`.
pub fn picture_from_store(store: &JsonFileStore) -> PictureMode {
    match store.get("bildformat") {
        Some(Value::Str(word)) => PictureMode::from_key(&word),
        _ if matches!(store.get("bildfuellend"), Some(Value::Bool(true))) => PictureMode::Fill,
        _ => PictureMode::Original,
    }
}

/// Setting `technikschild` (`@AppStorage("technikschild")` on the Mac): the technical overlay on the picture.
pub fn tech_badge_from_store(store: &JsonFileStore) -> bool {
    matches!(store.get("technikschild"), Some(Value::Bool(true)))
}

/// Setting `naechsteKnopfAus`: the "Next episode" button is hidden.
pub fn next_button_hidden_from_store(store: &JsonFileStore) -> bool {
    matches!(store.get("naechsteKnopfAus"), Some(Value::Bool(true)))
}

/// Whether the offer is the "Next episode" button, which the setting `naechsteKnopfAus` hides. A skip button stays.
pub fn is_next_button(view: &OfferView) -> bool {
    matches!(
        view,
        OfferView::Button {
            next_episode: true,
            ..
        }
    )
}

/// Setting `endzeitImPlayer`: "Endet um" instead of the remaining time.
pub fn end_time_from_store(store: &JsonFileStore) -> bool {
    matches!(store.get("endzeitImPlayer"), Some(Value::Bool(true)))
}

impl PlayerScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// A player over the made-up episode, started at `now` ms.
    pub fn new(env: Env, cx: Cx, scenario: PlayerScenario, now: f64) -> PlayerScreen {
        PlayerScreen::with_surface(env, cx, scenario, now, Arc::new(TestPattern))
    }

    /// Like [`PlayerScreen::new`] with another picture source under the controls (a real video).
    pub fn with_surface(
        env: Env,
        cx: Cx,
        scenario: PlayerScenario,
        now: f64,
        surface: Arc<dyn VideoSurface>,
    ) -> PlayerScreen {
        let engine = Arc::new(SimEngine::default());
        engine.with(|s| s.rate = 1.0);
        let s = now / 1000.0;
        let vm = PlayerVm::new(
            Arc::new(DynEngine(Arc::clone(&engine) as Arc<dyn PlaybackEngine>)),
            Arc::new(DynReporter(Arc::new(NoReports))),
            Arc::new(words()),
            PlayerPrefs::default(),
            {
                let mut spec = spec();
                if scenario == PlayerScenario::LiveChannel {
                    spec.playback = swiftly_vm::Playback::Live(swiftly_vm::LiveInfo {
                        live_stream_id: None,
                        channel: swiftly_livetv::ChannelId("demo-channel".into()),
                        handle_gen: 1,
                        seek: swiftly_livetv::SeekInfo::Window { seconds: 1800 },
                        dvr_seconds: 1800,
                    });
                    spec.request.runtime = 0.0;
                    spec.next = None;
                }
                if scenario == PlayerScenario::ManyTracks {
                    for (i, lang) in [
                        "fra", "spa", "ita", "por", "nld", "swe", "dan", "fin", "pol", "ces",
                    ]
                    .iter()
                    .enumerate()
                    {
                        spec.request.streams.push(stream(
                            10 + i as i64,
                            "Subtitle",
                            lang,
                            "subrip",
                        ));
                    }
                    for (i, lang) in ["fra", "spa", "ita"].iter().enumerate() {
                        spec.request.streams.push(stream(
                            30 + i as i64,
                            crate::player_host::STREAM_AUDIO,
                            lang,
                            "ac3",
                        ));
                    }
                    // Two subtitles with long track titles (the box must show them whole while the window has room).
                    for (i, title) in [
                        "Full dialogue and signs, hearing impaired, retail release",
                        "Commentary by the director and the production designer",
                    ]
                    .iter()
                    .enumerate()
                    {
                        spec.request.streams.push(MediaStream {
                            title: Some((*title).into()),
                            ..stream(40 + i as i64, "Subtitle", "eng", "subrip")
                        });
                    }
                }
                spec
            },
            s,
        );
        let sections = vec![
            Segment::new(Art::IntroSegment, 20.0, 80.0),
            Segment::new(Art::Credits, DURATION - 60.0, DURATION),
        ];
        let chapters = vec![
            Chapter::new("Anfang", 0.0),
            Chapter::new("Der Hafen", 540.0),
            Chapter::new("Die Nachricht", 1260.0),
            Chapter::new("Nordlicht", 2040.0),
        ];
        vm.set_sections(sections.clone());
        vm.set_chapters(chapters.clone());
        vm.start(s);
        match scenario {
            PlayerScenario::Playing | PlayerScenario::ManyTracks => {
                vm.engine_event(EngineEvent::LoadFinished { attempt: 1 }, s);
                vm.engine_event(EngineEvent::Duration(DURATION), s);
                vm.engine_event(EngineEvent::State(EngineState::Playing), s);
                vm.engine_event(EngineEvent::FirstFrame, s);
                engine.with(|e| e.playing = true);
            }
            PlayerScenario::LiveChannel => {
                vm.engine_event(EngineEvent::LoadFinished { attempt: 1 }, s);
                vm.engine_event(EngineEvent::State(EngineState::Playing), s);
                vm.engine_event(EngineEvent::FirstFrame, s);
                engine.with(|e| e.playing = true);
            }
            PlayerScenario::Failed => {
                vm.engine_event(
                    EngineEvent::LoadFailed {
                        attempt: 1,
                        // l10n:demo (made-up failure of the `--demo` player)
                        message: "Zeitüberschreitung".into(),
                        kind: None,
                    },
                    s,
                );
            }
        }
        let glyphs = Glyphs::new(&cx, env.scale);
        let head = (
            "Nordlicht".to_owned(),
            crate::live_offline::episode_tag(Some(1), Some(3)),
        );
        let p = parts(
            &vm,
            &head,
            &chapters,
            &sections,
            (0, 0, false, false, 100, false, false, false, 0.0),
        );
        let (g2, s2) = (glyphs.clone(), Arc::clone(&surface));
        let cx_keep = cx.clone();
        let ui = Ui::new(
            move |p: &Params, env: &Env, cx: &Cx| view(p, env, cx, &g2, s2.as_ref()),
            p,
            env,
            cx,
        );
        PlayerScreen {
            xray_source: None,
            xray_wait: None,
            xray_scene_first_info: None,
            xray_guest_info: None,
            xray_guest_source: None,
            xray_guest_wait: None,
            xray_guest_open: None,
            xray_guest_hits: Vec::new(),
            xray_guest_retry: None,
            xray_observation_source: None,
            xray_observation_wait: None,
            xray_observation: None,
            xray_observation_attempted: false,
            xray_scan_source: None,
            xray_scan_offer: None,
            xray_scan_confirm: None,
            xray_scan_wait: None,
            xray_scan_requested: false,
            xray_scan_feedback: None,
            xray_portrait_source: None,
            xray_portraits: std::collections::HashMap::new(),
            scene_cast: None,
            xray_title_credits: Vec::new(),
            xray_title_credits_known: false,
            xray_profile_series_id: None,
            xray_series_credits: Vec::new(),
            xray_series_credits_known: false,
            xray_mode_choice: None,
            xray_seen_scene: false,
            xray_scene_bounds: None,
            xray_scene_order: Vec::new(),
            xray_person_hits: Vec::new(),
            xray_person_request: None,
            xray_full_people: Vec::new(),
            xray_supported: false,
            xray_recovery_hints: None,
            xray_preparing: false,
            xray_refreshing: false,
            xray_full_mode: false,
            xray_last_probe: f64::NEG_INFINITY,
            xray_open: false,
            xray_reveal: XrayReveal::default(),
            ui,
            vm: Arc::new(vm),
            engine,
            live: None,
            video_frames: 0,
            wake_driven: false,
            last_video_log: 0.0,
            skip_fill: crate::skip_fill::SkipFill::default(),
            card_fill: crate::skip_fill::SkipFill::over(crate::skip_fill::CARD_SECONDS),
            head,
            env,
            glyphs,
            surface,
            log: Vec::new(),
            t0: s,
            last_full: s,
            last_half: s,
            last_frame: s,
            last_tap: None,
            chain: false,
            scrub: false,
            bar_press: None,
            volume: 100,
            volume_prior: 0,
            fill: false,
            tech: false,
            hide_next_button: false,
            tech_facts: Some(demo_tech()),
            tech_rows: (f64::NEG_INFINITY, Vec::new()),
            menu: false,
            pm: None,
            strip_focus: None,
            small: false,
            season: 0,
            ep_source: Some(Arc::new(DemoEpisodes)),
            ep_seasons: Vec::new(),
            ep_cards: Vec::new(),
            ep_menu: None,
            ep_stills: Vec::new(),
            ep_cells: player_card::StillCells::default(),
            ep_window: 0..0,
            ep_asked: false,
            ep_was_open: false,
            ep_wait_seasons: None,
            ep_wait_cards: None,
            closed: false,
            spin: 0,
            turn: 0.0,
            sections,
            chapters,
            trick: None,
            cx: cx_keep,
            seen_visible: false,
            down: None,
            hold_arm: None,
            step_hold: None,
            held: false,
            window_drag: false,
            moved: false,
            external_clock: false,
            keeps_open: false,
            fullscreen: false,
            fs_request: false,
            vol_hover: false,
            vol_drag: false,
            vol_until: 0.0,
            notice: None,
            hint: None,
            vol_open: false,
            pointer: None,
            leave_at: None,
            hover_pos: None,
            click_at: None,
            end_base: None,
            time_w: (0.0, 0.0),
            live_note: None,
            channels_open: false,
            channels_to_current: false,
            channels_told: None,
            picked_channel: None,
            channel_lit: None,
            channel_mouse: false,
            channel_measured: None,
            live_ask: None,
            live_shell: None,
            prefs: PlayerPrefs::default(),
            cur_s: s,
            menu_c: MenuController::new(),
            card_motion: CardMotion::default(),
            card_data: None,
            card_still: None,
            card_still_next: None,
            card_moved: false,
            poster: None,
            backdrop: None,
            has_next: true,
            late: None,
            has_episodes: true,
            transcode: false,
            card_drag: None,
            bounce_at: (-10.0, -10.0),
            offer_last: None,
            change: Change::default(),
            store: None,
            sub_look: None,
            planner: None,
            search: SearchState::Closed,
            search_track_waiting: None,
            switch: SwitchState::Idle,
            nudge: None,
            downloaded: false,
            item_id: String::new(),
            stream_fallback: None,
            next_code: None,
            account_next: None,
            account_convert: None,
            season_id: None,
            episode_code: None,
            together: None,
            view: crate::together::View::default(),
            shared: false,
            demo_targets: true,
            error_seen: None,
            error_gone: false,
            handover_ran: None,
            ids: None,
            taken_to: None,
            exit_still: None,
            last_group_tick: 0.0,
        }
    }

    /// A player over a real title: `engine` plays, `reporter` tells the server, `frames` shows the picture. The
    /// header, chapters and skip sections come from the spec and the lists given.
    #[allow(clippy::too_many_arguments)]
    pub fn live(
        env: Env,
        cx: Cx,
        now: f64,
        spec: PlayerSpec,
        head: (String, String),
        engine: Arc<dyn PlaybackEngine>,
        feed: Arc<dyn LiveEngine>,
        reporter: Arc<dyn Reporter>,
        setup: impl FnOnce(&PlayerVm<DynEngine, DynReporter>),
    ) -> PlayerScreen {
        let frames = Rc::new(crate::frame_surface::FrameSurface::new(cx.clone()));
        #[allow(clippy::arc_with_non_send_sync)]
        // the UI is single-threaded; the seam only asks for Arc
        let surface: Arc<dyn VideoSurface> = Arc::new(RcSurface(Rc::clone(&frames)));
        let mut p = PlayerScreen::with_surface(env, cx, PlayerScenario::Playing, now, surface);
        let s = now / 1000.0;
        p.demo_targets = false;
        p.ids = Some((spec.item_id.clone(), spec.plan.media_source_id.clone()));
        p.has_next = spec.next.is_some();
        p.tech_facts = None;
        p.downloaded = spec.downloaded;
        p.item_id = spec.item_id.clone();
        p.set_title_kind(
            spec.series_id.is_some(),
            spec.plan.method == PlayMethod::Transcode,
        );
        p.sub_look = Some((Arc::clone(&engine), None, f64::NEG_INFINITY));
        let vm = PlayerVm::new(
            Arc::new(DynEngine(engine)),
            Arc::new(DynReporter(reporter)),
            Arc::new(words()),
            PlayerPrefs::default(),
            spec,
            s,
        );
        setup(&vm);
        vm.start(s);
        p.vm = Arc::new(vm);
        p.head = head;
        p.live = Some((feed, frames));
        p.cx.video.borrow_mut().begin();
        p.external_clock = true;
        p.sections.clear();
        p.chapters.clear();
        p.sync();
        p
    }

    /// The player of Live TV: like [`PlayerScreen::live`], but over the player model the live session already drives
    /// (`vm` is shared with it), so a tune the session starts shows here and the screen's engine events reach it.
    /// `prefs`: the settings a channel plays by (`Core::live_prefs`); [`PlayerScreen::set_store`] adds the rest.
    pub fn live_shared(
        env: Env,
        cx: Cx,
        now: f64,
        vm: Arc<PlayerVm<DynEngine, DynReporter>>,
        engine: Arc<dyn PlaybackEngine>,
        feed: Arc<dyn LiveEngine>,
        prefs: PlayerPrefs,
    ) -> PlayerScreen {
        let frames = Rc::new(crate::frame_surface::FrameSurface::new(cx.clone()));
        #[allow(clippy::arc_with_non_send_sync)]
        // the UI is single-threaded; the seam only asks for Arc
        let surface: Arc<dyn VideoSurface> = Arc::new(RcSurface(Rc::clone(&frames)));
        let mut p = PlayerScreen::with_surface(env, cx, PlayerScenario::Playing, now, surface);
        p.demo_targets = false;
        p.set_title_kind(false, false);
        vm.set_prefs(prefs.clone());
        p.prefs = prefs;
        p.sub_look = Some((engine, None, f64::NEG_INFINITY));
        p.vm = vm;
        p.live = Some((feed, frames));
        p.cx.video.borrow_mut().begin();
        p.external_clock = true;
        p.sections.clear();
        p.chapters.clear();
        p.sync();
        p
    }

    /// The channel picked in the in-player list, once.
    pub fn take_picked_channel(&mut self) -> Option<String> {
        self.picked_channel.take()
    }

    /// What the user asked for on the page of a channel that does not start, once.
    pub fn take_live_ask(&mut self) -> Option<crate::live_tv::LiveAsk> {
        self.live_ask.take()
    }

    fn live_failure(&self) -> Option<&crate::live_tv::LiveFailure> {
        self.live_shell.as_ref()?.failure.as_ref()
    }

    /// A key while the channel list is open, before the host zaps with the arrows: up and down move through the rows and stop
    /// at the ends, Return tunes the row, Escape closes (`SwiftlyMenuNavigator.press`). `false`: nothing for the list.
    pub fn channel_key(&mut self, key: PlayerKey, now: f64) -> bool {
        if !self.channels_cover() {
            return false;
        }
        let rows = self.live_shell.as_ref().map_or(0, |l| l.channels.len());
        match (key, self.channel_lit) {
            (PlayerKey::Up | PlayerKey::Down, _) if rows == 0 => return true,
            // The first arrow lights the running channel, where the list opened; without one the end the arrow comes from.
            (PlayerKey::Up | PlayerKey::Down, None) => {
                let end = if key == PlayerKey::Up { rows - 1 } else { 0 };
                self.channel_lit = Some(self.running_channel().unwrap_or(end));
            }
            (PlayerKey::Down, Some(i)) => self.channel_lit = Some((i + 1).min(rows - 1)),
            (PlayerKey::Up, Some(i)) => self.channel_lit = Some(i.saturating_sub(1)),
            (PlayerKey::Enter, Some(i)) => {
                self.pick_channel(i);
                return true;
            }
            (PlayerKey::Escape, _) => {
                self.back(now);
                return true;
            }
            _ => return false,
        }
        // The keys take the light from the pointer until it moves again.
        self.channel_mouse = false;
        self.ui.pointer_leave(now);
        self.show_lit_channel(now);
        self.sync();
        true
    }

    /// The row under the pointer is the lit one, also when the list scrolls under it.
    fn light_channel_under_pointer(&mut self) {
        if !self.channel_mouse || !self.channels_cover() {
            return;
        }
        let at = self.pointer.and_then(|(x, y)| self.channel_at(x, y));
        if at != self.channel_lit {
            self.channel_lit = at;
            self.sync();
        }
    }

    /// The row of the channel list at a point of the window.
    fn channel_at(&mut self, x: f32, y: f32) -> Option<usize> {
        let [left, top, w, h] = self.ui.frame_of("chan-list")?;
        if !(left..left + w).contains(&x) || !(top..top + h).contains(&y) {
            return None;
        }
        let (pos, _, _) = self.ui.scroll_of("chan-list")?;
        let tops = self.channel_tops();
        let under = tops.partition_point(|t| *t <= y - top + pos as f32);
        under.checked_sub(1).filter(|i| i + 1 < tops.len())
    }

    /// Tunes row `i` of the open list and closes it; the channel that plays only closes it.
    fn pick_channel(&mut self, i: usize) {
        let Some(l) = &self.live_shell else { return };
        let Some(row) = l.channels.get(i) else { return };
        if l.current.as_ref() != Some(&row.id) {
            self.picked_channel = Some(row.id.clone());
        }
        self.channels_open = false;
        self.channel_lit = None;
        self.sync();
    }

    /// Scrolls the lit row into the list's room.
    fn show_lit_channel(&mut self, now: f64) {
        let Some(i) = self.channel_lit else { return };
        let tops = self.channel_tops();
        // The row may be far away and not built: its place is known all the same.
        let (Some(&top), Some(&end), Some((pos, _, room))) =
            (tops.get(i), tops.get(i + 1), self.ui.scroll_of("chan-list"))
        else {
            return;
        };
        // Clear of the end that runs out; the first and the last row have a clean one.
        let fade = f64::from(CHANNEL_FADE);
        let all = f64::from(tops.last().copied().unwrap_or(0.0) + player_sheet_layout::SIDE);
        let top = (f64::from(top) - fade).max(0.0);
        let end = (f64::from(end) + fade).min(all);
        let delta = if top < pos {
            top - pos
        } else {
            (end - pos - room).max(0.0)
        };
        if delta != 0.0 {
            self.ui.scroll_key_by("chan-list", delta, now);
        }
    }

    /// The row of the channel that plays.
    fn running_channel(&self) -> Option<usize> {
        let shell = self.live_shell.as_ref()?;
        let id = shell.current.as_ref()?;
        shell.channels.iter().position(|r| r.id == *id)
    }

    /// The channel sheet opens with the running channel in the middle of its room (F-331: it opened at the first of 1400).
    /// Once per opening, so it never fights the user's scrolling. `true` when the list moved.
    fn show_running_channel(&mut self, now: f64) -> bool {
        if !self.channels_to_current || !self.channels_cover() {
            return false;
        }
        if self
            .live_shell
            .as_ref()
            .is_none_or(|l| l.channels.is_empty())
        {
            return false;
        }
        let at = self.running_channel();
        let Some((pos, _, room)) = self.ui.scroll_of("chan-list") else {
            return false;
        };
        self.channels_to_current = false;
        let Some(i) = at else { return false };
        let tops = self.channel_tops();
        let (Some(&top), Some(&end)) = (tops.get(i), tops.get(i + 1)) else {
            return false;
        };
        let target = (f64::from(top + end) - room) / 2.0;
        self.ui
            .scroll_key_with("chan-list", target - pos, Motion::Instant, now);
        true
    }

    /// Where each row of the channel sheet begins, measured once per list and width.
    fn channel_tops(&mut self) -> std::sync::Arc<Vec<f32>> {
        let Some(shell) = &self.live_shell else {
            return std::sync::Arc::default();
        };
        let w = channel_row_width(self.env.size.w).1;
        if let Some((rows, at, tops)) = &self.channel_measured
            && *at == w
            && std::sync::Arc::ptr_eq(rows, &shell.channels)
        {
            return std::sync::Arc::clone(tops);
        }
        let mut end = 0.0;
        let mut tops = vec![0.0];
        for r in shell.channels.iter() {
            end += menu_check_size(&self.cx, &r.name, Some(r.number.as_str()), w).0;
            tops.push(end);
        }
        let tops = std::sync::Arc::new(tops);
        self.channel_measured = Some((
            std::sync::Arc::clone(&shell.channels),
            w,
            std::sync::Arc::clone(&tops),
        ));
        tops
    }

    /// The rows of the channel sheet in and near view.
    fn channel_view(&self, tops: &[f32]) -> (usize, usize) {
        let (pos, room) = self
            .ui
            .scroll_of("chan-list")
            .map_or((0.0, f64::from(self.env.size.h)), |(pos, _, room)| {
                (pos, room)
            });
        rows_near(tops, pos as f32, room as f32)
    }

    /// What the live session shows: the header (programme and channel), the list and the typed digits, all from the
    /// core.
    pub fn set_live_shell(&mut self, shell: crate::live_tv::LiveShell) {
        if self.live_shell.as_ref() == Some(&shell) {
            return;
        }
        if !shell.title.is_empty() {
            self.head = (shell.title.clone(), shell.meta.clone());
        }
        self.live_shell = Some(shell);
        self.sync();
    }

    /// The rows of the in-player channel list on screen, with a small margin (first row, count), when they changed since the
    /// last call: the core fetches what airs now only for rows it is told about.
    pub fn take_shown_channels(&mut self) -> Option<(u32, u32)> {
        if !self.channels_open {
            self.channels_told = None;
            return None;
        }
        let all = self.live_shell.as_ref()?.channels.len() as f64;
        let (pos, max, view) = self.ui.scroll_of("chan-list")?;
        let room = max + view;
        if room <= 0.0 || all < 1.0 {
            return None;
        }
        let first = (pos / room * all) as u32 / 4 * 4;
        let shown = (first, (view / room * all).ceil() as u32 + 8);
        (self.channels_told.replace(shown) != Some(shown)).then_some(shown)
    }

    /// Opens or closes the in-player channel list (its button, its X and the L key). It is one of the player's menus: opening it
    /// takes the place of an open one.
    pub fn toggle_channels(&mut self) {
        self.channels_open = !self.channels_open;
        self.channels_to_current = self.channels_open;
        self.channel_lit = None;
        if self.channels_open && self.pm.is_some() {
            self.send(PlayerIntent::Layer(None), self.cur_s * 1000.0);
        }
        self.sync();
    }

    /// The channel list covers the picture: a press beside its rows is no press on the picture or the controls under it.
    fn channels_cover(&self) -> bool {
        self.channels_open && self.desk() && self.live_shell.is_some()
    }

    /// The "Danach 20:15 Titel" line under the live picture, worded by the core (Live TV only).
    pub fn set_live_note(&mut self, note: Option<String>) {
        self.live_note = note;
    }

    /// Frames the real engine delivered so far.
    pub fn video_frames(&self) -> u64 {
        self.video_frames
    }

    /// What the newest CPU-path video frame looks like (`None` on the GPU path or before the first frame).
    pub fn picture_stats(&self) -> Option<crate::frame_surface::PictureStats> {
        self.live.as_ref().and_then(|(_, f)| f.last_stats())
    }

    /// How to fetch the picture of the next episode for the card (the client builds the closure, like the trickplay
    /// source): raw image bytes, called once on a worker thread.
    pub fn set_card_still(&mut self, source: player_card::StillSource) {
        self.card_still = Some(player_card::CardStill::for_card(source));
    }

    /// How to fetch the poster of the playing title for the system's media widgets (raw image bytes; blocks).
    pub fn set_poster(
        &mut self,
        source: player_card::StillSource,
        dir: std::path::PathBuf,
        name: &str,
    ) {
        self.backdrop = Some(crate::player_backdrop::Backdrop::new(Arc::clone(&source)));
        self.poster = Some(crate::media_keys::Poster::new(source, dir, name));
    }

    /// What the system's media widgets show now: title card, state, position. A title that ended with
    /// a next episode to choose stays open, so it shows as paused at the end (like the Mac's now-playing); `None` while
    /// nothing plays (before the first picture, a failed start, closed) so the card goes away and the system reads "Stopped".
    pub fn now_playing(&self) -> Option<crate::media_keys::NowPlaying> {
        if self.closed {
            return None;
        }
        let t = self.vm.transport();
        let live = self.vm.spec().playback.live();
        let playing = crate::media_keys::playing_in(t.phase)?;
        Some(crate::media_keys::NowPlaying {
            meta: crate::media_keys::Metadata {
                item_id: self.vm.spec().item_id.clone(),
                // The Mac's `report`: the title's own name, the series as the album, the episode code as the artist.
                title: self.vm.spec().title.clone(),
                album: (self.has_episodes && !self.head.0.is_empty()).then(|| self.head.0.clone()),
                artist: self
                    .has_episodes
                    .then(|| self.episode_code.clone())
                    .flatten(),
                duration_s: (t.duration > 0.0).then_some(t.duration),
                cover_url: self.poster.as_ref().and_then(|p| p.url()),
            },
            playing,
            position_s: if live {
                bar_range(&t).0
            } else if t.phase == Phase::Ended && t.duration > 0.0 {
                t.duration
            } else {
                t.position.max(0.0)
            },
            rate: f64::from(t.tempo),
            has_next: self.has_next && !live,
        })
    }

    /// The trickplay offer of a real title and how to fetch its sheets (preview images under the handle).
    pub fn set_trickplay(
        &mut self,
        tp: Option<swiftly_playback::trickplay::Trickplay>,
        source: crate::trick_preview::SheetSource,
    ) {
        self.vm.set_trickplay(tp);
        self.trick = tp.map(|t| crate::trick_preview::TrickPreview::new(t, source));
    }

    /// Chapters and skip sections of a real title (the bar marks).
    pub fn set_marks(&mut self, chapters: Vec<Chapter>, sections: Vec<Segment>) {
        self.vm.set_chapters(chapters.clone());
        self.vm.set_sections(sections.clone());
        self.chapters = chapters;
        self.sections = sections;
    }

    /// A real engine delivers the clock: the made-up clock stops advancing. Events go in through [`PlayerScreen::engine_event`].
    pub fn use_external_clock(&mut self) {
        self.external_clock = true;
    }

    /// Forwards an event of a real engine to the view model.
    pub fn engine_event(&mut self, event: EngineEvent, now: f64) {
        self.vm.engine_event(event, now / 1000.0);
    }

    /// The Technikschild switched by the user: shown now and kept in the settings, as the Mac's `technikschild` key does.
    fn set_tech_kept(&mut self, on: bool) {
        self.tech = on;
        if let Some(store) = &self.store {
            crate::store::set_logged(store.as_ref(), "technikschild", Value::Bool(on));
        }
    }

    /// The Technikschild on or off (the settings layer's column does the same by tap).
    pub fn set_tech(&mut self, on: bool) {
        self.tech = on;
        self.sync();
    }

    /// The handover menu open or closed (desktop).
    pub fn set_handover(&mut self, on: bool) {
        if on {
            self.open_handover();
        } else {
            self.menu_c.close();
        }
        self.sync();
    }

    /// The film plays in the small window (host report); the big picture shows the hint.
    pub fn set_small_window(&mut self, on: bool) {
        self.small = on;
        self.sync();
    }

    /// The view model (tests).
    pub fn vm(&self) -> &PlayerVm<DynEngine, DynReporter> {
        &self.vm
    }

    /// What the UI asked of the host, as readable lines.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// The window-point frame `[x, y, w, h]` of a keyed node (tests, measuring).
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// The engine commands (tests).
    pub fn engine_calls(&self) -> Vec<String> {
        self.engine.calls()
    }

    /// The player asked to be closed.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The services (atlas pages) the renderers read.
    pub fn cx(&self) -> &Cx {
        self.ui.cx()
    }

    /// Which control has focus on tv.
    pub fn focused(&mut self) -> Option<swiftly_ui::FocusId> {
        self.ui.focused()
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.env = env;
        self.ui.set_env(env);
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.ui.render(list, Color::new(0.0, 0.0, 0.0, 1.0))
    }

    /// Moves the made-up clock (tests and the demo).
    pub fn jump_clock(&mut self, seconds: f64, now: f64) {
        self.engine.with(|e| e.position = seconds);
        let s = now / 1000.0;
        self.vm.engine_event(
            EngineEvent::Clock {
                position: seconds,
                source_time: seconds,
            },
            s,
        );
        self.vm.tick(s);
        self.last_full = s;
    }

    fn pump(&mut self, s: f64) {
        let (change, sought, pos) = self
            .engine
            .with(|e| (e.changed.take(), std::mem::take(&mut e.sought), e.position));
        match change {
            Some(true) => self
                .vm
                .engine_event(EngineEvent::State(EngineState::Playing), s),
            Some(false) => self
                .vm
                .engine_event(EngineEvent::State(EngineState::Paused), s),
            None => {}
        }
        if sought {
            self.vm.engine_event(
                EngineEvent::Clock {
                    position: pos,
                    source_time: pos,
                },
                s,
            );
        }
        let calls = PlayerCalls::fold(self.vm.take_effects());
        self.run_calls(calls, s);
    }

    /// Runs what the core asked for. Each effect arrives once (`take_effects` empties the queue) and is run here.
    fn run_calls(&mut self, c: PlayerCalls, s: f64) {
        if c.is_empty() {
            return;
        }
        let planner = self.planner.clone();
        if c.close {
            self.closed = true;
            self.xray_wait = None;
            self.xray_scan_confirm = None;
            self.xray_scan_wait = None;
            // At the end of a title the core leaves the last picture in the engine for the screen: it goes with it.
            self.vm.send(PlayerIntent::Close, s);
            if let Some(hub) = &self.together {
                hub.player_open(false);
                if self.shared {
                    hub.player_detached();
                    self.shared = false;
                }
            }
        }
        if let Some(n) = c.nudge {
            self.nudge = Some(n);
        }
        if let Some((subtitle, reason)) = c.hand_over {
            // libmpv shows every track itself: there is no second engine to hand over to.
            self.log.push(format!("handover:{subtitle}:{reason}"));
        }
        if let Some((position, paused, reason)) = c.stream_rebuilt {
            self.log
                .push(format!("rebuilt:{position}:{paused}:{reason}"));
        }
        if let Some(q) = c.quality {
            // The core's settings are written again with every title: with the choice just made, not the one before it.
            self.prefs.direct_play = q.direct_play;
            self.prefs.bitrate_limit = q.limit;
            match &planner {
                Some(p) => p.save_quality(q),
                None => self.log.push(format!("effect QualityChosen {q:?}")),
            }
        }
        if c.forget_prepared
            && let Some(p) = &planner
        {
            p.forget_prepared();
        }
        if let Some(id) = c.prepare_next
            && let Some(p) = &planner
        {
            p.prepare_next(self.ask(id, 0.0, false, None, None));
        }
        if let Some(sw) = c.switch_to {
            match planner {
                Some(p) if !self.switch.busy() => {
                    let ask = self.ask(sw.id, sw.since, sw.from_card, c.reload_subtitle, c.quality);
                    let pending = p.plan(ask.clone());
                    // From the card its still grows over the change; the same title again only loads anew.
                    if ask.from_card && !ask.reload && self.desk() {
                        let from = self.vm.spec().item_id;
                        self.card_motion
                            .start_turn(&from, s, self.env.reduce_motion);
                    }
                    self.switch = SwitchState::Planning(ask, pending);
                }
                Some(_) => {}
                None => self.log.push(format!(
                    "effect switch {} from_card={} since={} subtitle={:?}",
                    sw.id, sw.from_card, sw.since, c.reload_subtitle
                )),
            }
        }
    }

    /// The plan request for `id` with the settings of this moment; the same id is a reload and keeps the version.
    fn ask(
        &self,
        id: String,
        since: f64,
        from_card: bool,
        subtitle: Option<i64>,
        chosen: Option<Quality>,
    ) -> PlanAsk {
        let spec = self.vm.spec();
        let reload = spec.item_id == id;
        let quality = chosen
            .or_else(|| self.planner.as_ref().map(|p| p.quality()))
            .unwrap_or(Quality {
                direct_play: true,
                limit: 0,
            });
        PlanAsk {
            source_id: reload.then(|| spec.plan.media_source_id.clone()).flatten(),
            id,
            since,
            from_card,
            reload,
            subtitle,
            quality,
        }
    }

    /// "Untertitel suchen …": opens the core's search of the running title in the Tracks layer and asks in the language of
    /// the settings.
    fn open_search(&mut self) {
        let Some(planner) = &self.planner else {
            return;
        };
        if let Some(vm) = planner.subtitle_search(&self.vm.spec().item_id) {
            vm.send(SubtitleSearchIntent::Search { language: None });
            self.search = SearchState::Open {
                vm,
                reported: false,
            };
        }
    }

    /// A finished download: the server has the track, so the title loads again at the position with that track switched
    /// on (the same path as a quality change), once.
    fn poll_search(&mut self, now: f64) {
        if self.search_track_waiting.is_some()
            && !self.switch.busy()
            && let Some((item, track)) = self.search_track_waiting.take()
            && self.vm.spec().item_id == item
        {
            self.reload_with_subtitle(track);
        }
        let SearchState::Open { vm, reported } = &mut self.search else {
            return;
        };
        let part = vm.part();
        if part.phase != SubtitleSearchPhase::Done || *reported {
            return;
        }
        *reported = true;
        self.search = SearchState::Closed;
        self.send(PlayerIntent::Layer(None), now);
        if self.switch.busy() {
            // Another switch is in flight: the track is loaded when it is over (if it is still this title).
            self.search_track_waiting = Some((self.vm.spec().item_id.clone(), part.selected_track));
        } else {
            self.reload_with_subtitle(part.selected_track);
        }
    }

    fn reload_with_subtitle(&mut self, subtitle: Option<i64>) {
        let Some(planner) = self.planner.clone() else {
            return;
        };
        if self.switch.busy() {
            return;
        }
        planner.forget_prepared();
        let since = self.vm.transport().position;
        let id = self.vm.spec().item_id.clone();
        let ask = self.ask(id, since, false, subtitle, None);
        let pending = planner.plan(ask.clone());
        self.switch = SwitchState::Planning(ask, pending);
    }

    /// A press in the search panel: a language chip searches again, a row downloads.
    fn search_action(&mut self, a: &Action) -> bool {
        let SearchState::Open { vm, .. } = &self.search else {
            return false;
        };
        let part = vm.part();
        for l in &part.languages {
            if *a == Action::from(format!("search:lang:{}", l.value).as_str()) {
                vm.send(SubtitleSearchIntent::Search {
                    language: Some(l.value.clone()),
                });
                return true;
            }
        }
        for r in &part.rows {
            if *a == Action::from(format!("search:dl:{}", r.id).as_str()) {
                vm.send(SubtitleSearchIntent::Download { id: r.id.clone() });
                return true;
            }
        }
        false
    }

    /// The rest of the title comes while it already plays (see [`crate::player_host::LateParts`]).
    pub fn set_late(&mut self, late: Option<crate::player_host::LateAsk>) {
        self.late = late;
    }

    pub(crate) fn set_scene_recovery_hints(&mut self, hints: Option<swiftly_playback::xray::OfferRecoveryHints>) {
        self.xray_recovery_hints = hints;
    }

    /// Start a fresh query for the currently playing file, never for another cut.
    pub(crate) fn set_scene_source(&mut self, source: SceneCastSource, seed: Option<Vec<swiftly_playback::xray::ScenePerson>>, profile_series_id: Option<String>) {
        self.xray_source = Some(source);
        self.start_scene_cast(seed,profile_series_id);
    }

    fn start_scene_cast(&mut self, seed: Option<Vec<swiftly_playback::xray::ScenePerson>>, profile_series_id: Option<String>) {
        self.xray_wait = None;
        self.xray_scene_first_info = None;
        self.xray_guest_info = None;
        self.xray_guest_wait = None;
        self.xray_guest_open = None;
        self.xray_guest_hits.clear();
        self.xray_guest_retry = None;
        self.xray_observation_wait = None;
        self.xray_observation = None;
        self.xray_observation_attempted = false;
        self.xray_scan_offer = None;
        self.xray_scan_confirm = None;
        self.xray_scan_wait = None;
        self.xray_scan_requested = false;
        self.xray_scan_feedback = None;
        self.xray_title_credits_known = seed.is_some();
        self.xray_title_credits = seed.unwrap_or_default();
        if self.xray_profile_series_id != profile_series_id {
            self.xray_series_credits.clear();
            self.xray_series_credits_known = false;
        }
        self.xray_profile_series_id = profile_series_id;
        self.xray_mode_choice = None;
        self.xray_seen_scene = false;
        self.xray_scene_bounds = None;
        self.xray_scene_order.clear();
        self.xray_person_hits.clear();
        self.xray_person_request = None;
        self.xray_supported = false;
        self.xray_full_mode = false;
        self.xray_preparing = false;
        self.xray_refreshing = false;
        self.rebuild_full_cast();
        self.probe_current_scene();
    }

    fn probe_current_scene(&mut self) {
        let spec = self.vm.spec();
        if spec.downloaded || spec.playback.live() || self.xray_wait.is_some() { return; }
        if let Some(source) = &self.xray_source {
            self.xray_last_probe = self.cur_s;
            self.xray_wait = Some(source(spec.item_id.clone(), spec.plan.media_source_id.clone(), self.xray_recovery_hints.clone(),
                !self.xray_title_credits_known, (!self.xray_series_credits_known).then(|| self.xray_profile_series_id.clone()).flatten()));
        }
    }

    fn rebuild_full_cast(&mut self) {
        let mut names = std::collections::HashSet::new();
        self.xray_full_people = self.scene_cast.iter().flat_map(|cast| cast.people())
            .chain(self.xray_title_credits.iter())
            .filter(|person| !person.name.trim().is_empty() && names.insert(person.name.trim().to_lowercase()))
            .cloned().collect();
    }

    fn apply_scene_cast(&mut self, message: SceneCastMessage) {
        use swiftly_playback::xray::SceneCastUpdate;
        match message {
            SceneCastMessage::Supported(supported) => self.xray_supported = supported,
            SceneCastMessage::SceneFirst(info) => {
                self.xray_scene_first_info = info.scene_first_preview().then_some(info);
                self.xray_guest_info = info.guest_profiles().then_some(info);
            }
            SceneCastMessage::Timeline(SceneCastUpdate::Preparing) => {
                self.xray_preparing = self.scene_cast.is_none();
            }
            SceneCastMessage::Timeline(SceneCastUpdate::Ready {cast, refreshing}) => {
                self.scene_cast = Some(cast);
                // A genuine canonical timeline always wins, including its abstaining scene.
                self.xray_observation_wait = None;
                self.xray_observation = None;
                if self.xray_guest_wait.as_ref().is_some_and(|w|w.tap.target.sampled_second().is_some()) { self.xray_guest_wait=None; }
                if self.xray_guest_open.as_ref().is_some_and(|w|w.target.sampled_second().is_some()) { self.xray_guest_open=None; }
                self.xray_preparing = false;
                self.xray_refreshing = refreshing;
                self.rebuild_full_cast();
            }
            SceneCastMessage::Timeline(SceneCastUpdate::Refreshing(refreshing)) => {
                self.xray_refreshing = refreshing;
            }
            SceneCastMessage::Timeline(SceneCastUpdate::Unavailable) => {
                self.xray_observation_wait = None;
                self.xray_observation = None;
                self.xray_preparing = false;
                self.xray_refreshing = false;
                // An existing exact-release revision, if any, remains valid for this player.
            }
            SceneCastMessage::TitleCredits(credits) => {
                self.xray_title_credits_known = true;
                self.xray_title_credits = credits;
                self.rebuild_full_cast();
            }
            SceneCastMessage::SeriesCredits(credits) => {
                // Parent cast corroborates native actor IDs only, never establishes who is in this episode or scene.
                self.xray_series_credits = credits;
                self.xray_series_credits_known = true;
            }
            SceneCastMessage::ScanOffer(offer) => {
                let spec = self.vm.spec();
                self.xray_scan_offer = offer.filter(|offer| offer.matches_source(spec.plan.media_source_id.as_deref()));
                if self.xray_scan_confirm.as_ref() != self.xray_scan_offer.as_ref() {
                    self.xray_scan_confirm = None;
                }
            }
        }
    }

    fn poll_scene_cast(&mut self) {
        let mut messages = Vec::new();
        let mut finished = false;
        if let Some(wait) = &mut self.xray_wait {
            while let Ok(message) = wait.updates.try_recv() { messages.push(message); }
            if wait.task.is_finished() && wait.updates.is_empty() {
                self.xray_wait = None;
                finished = true;
            }
        }
        for message in messages { self.apply_scene_cast(message); }
        if finished {
            self.xray_preparing = false;
            self.xray_refreshing = false;
        }
    }

    pub(crate) fn set_guest_profile_source(&mut self,source:GuestProfileSource) {
        self.xray_guest_source=Some(source);
    }

    fn guest_target_current(&self,target:&swiftly_playback::xray::GuestProfileTarget)->bool {
        if !self.xray_open || self.vm.controls().scrubbing || !self.xray_guest_info.is_some() {return false;}
        let spec=self.vm.spec();
        let t=self.vm.transport();
        let paused=(t.phase==Phase::Paused && t.leap.is_none() && t.picture_shown).then_some(t.position);
        if target.sampled_second().is_some() && (self.scene_cast.is_some() || self.xray_observation.is_none()) {return false;}
        target.matches_current(self.xray_recovery_hints.as_ref(),&spec.item_id,spec.plan.media_source_id.as_deref(),paused)
    }

    fn start_guest_profile(&mut self,tap:GuestProfileTap,now:f64) {
        if !self.guest_target_current(&tap.target) {return;}
        if self.xray_guest_wait.as_ref().is_some_and(|w|w.tap.target==tap.target){return;}
        if self.xray_guest_retry.as_ref().is_some_and(|(key,until)|*key==tap.target.retry_key() && now<*until){
            self.announce(swiftly_l10n::tr("Personenprofil nicht verfügbar. Versuche es erneut.").into(),now);
            return;
        }
        if let Some(factory)=&self.xray_guest_source {
            let task=factory(tap.target.clone());
            self.xray_guest_wait=Some(GuestProfileWait{tap,task});
            self.xray_guest_open=None;
            self.announce(swiftly_l10n::tr("Personenprofil wird geladen.").into(),now);
        }
    }

    fn poll_guest_profile(&mut self,now:f64) {
        use futures_util::FutureExt;
        use swiftly_playback::xray::GuestProfileOutcome;
        if self.xray_guest_wait.as_ref().is_some_and(|w|!self.guest_target_current(&w.tap.target)){
            self.xray_guest_wait=None;
        }
        let Some(wait)=self.xray_guest_wait.as_mut() else{return;};
        let Some(result)=(&mut wait.task).now_or_never() else{return;};
        let tap=wait.tap.clone();
        self.xray_guest_wait=None;
        if !self.guest_target_current(&tap.target){return;}
        match result.unwrap_or(GuestProfileOutcome::Unavailable{retry_after:None}){
            GuestProfileOutcome::Ready(profile)=>{
                // Keep the portrait already loaded in the actor card. Never issue an external image lookup
                // or fetch a partial-only portrait after the player's Stop revoked its exact offer.
                let portrait = tap.portrait_key.as_ref().and_then(|key| {
                    let still=self.xray_portraits.get_mut(key)?;
                    still.poll(&self.cx,self.cur_s,self.env.reduce_motion)?;
                    self.xray_portraits.remove(key)
                });
                self.xray_guest_open=Some(GuestProfileOpen{target:tap.target,
                    data:crate::pages_screen::GuestProfilePageData{profile,origin:Some(tap.origin),clicked_role:tap.role},portrait});
                self.notice=None;
            }
            GuestProfileOutcome::Unavailable{retry_after}=>{
                self.xray_guest_retry=Some((tap.target.retry_key(),now+retry_after.unwrap_or(3) as f64*1000.0));
                self.announce(swiftly_l10n::tr("Personenprofil nicht verfügbar. Versuche es erneut.").into(),now);
            }
        }
    }

    pub(crate) fn take_xray_guest(&mut self)->Option<GuestProfileOpen>{
        let result=self.xray_guest_open.take()?;
        if !self.guest_target_current(&result.target){return None;}
        self.xray_open=false;
        Some(result)
    }

    pub(crate) fn set_scene_observation_source(&mut self, source: SceneObservationSource) {
        self.xray_observation_source = Some(source);
    }

    /// Spend the one admitted hint only at a paused point the viewer actively examines.
    /// Playback and scrubbing never start background requests for each passing second.
    fn current_observation_target(&self) -> Option<swiftly_playback::xray::SceneObservationTarget> {
        if !self.xray_open || !self.vm.controls().visible || self.xray_mode_choice == Some(true) {
            return None;
        }
        self.paused_observation_context()
    }

    /// A completed exact observation remains useful across closing/reopening the tray at the same
    /// paused frame. Its in-flight request still stops the moment the viewer leaves the tray.
    fn paused_observation_context(&self) -> Option<swiftly_playback::xray::SceneObservationTarget> {
        let spec = self.vm.spec();
        let t = self.vm.transport();
        let c = self.vm.controls();
        if spec.downloaded || spec.playback.live() || c.scrubbing
            || !t.picture_shown || t.phase != Phase::Paused || t.leap.is_some()
            || self.scene_cast.is_some() || !self.xray_preparing {
            return None;
        }
        swiftly_playback::xray::SceneObservationTarget::from_current(self.xray_scene_first_info?,
            self.xray_recovery_hints.as_ref()?, &spec.item_id, spec.plan.media_source_id.as_deref(),
            t.position)
    }

    fn poll_scene_observation(&mut self) {
        use futures_util::FutureExt;
        let current = self.current_observation_target();
        let context = self.paused_observation_context();
        if self.xray_observation.as_ref().is_some_and(|obs| Some(&obs.target) != context.as_ref()) {
            self.xray_observation = None;
        }
        if self.xray_observation_wait.as_ref().is_some_and(|wait| Some(&wait.target) != current.as_ref()) {
            self.xray_observation_wait = None;
        }
        if let Some(wait) = &mut self.xray_observation_wait {
            if let Some(result) = (&mut wait.task).now_or_never() {
                self.xray_observation_wait = None;
                self.xray_observation = result.ok().flatten()
                    .filter(|observation| Some(&observation.target) == current.as_ref());
            }
        }
        if !self.xray_observation_attempted
            && let Some(target) = current
            && let Some(factory) = &self.xray_observation_source {
            self.xray_observation_attempted = true;
            self.xray_observation_wait = Some(factory(target));
        }
    }

    pub(crate) fn set_scene_scan_source(&mut self, source: SceneScanSource) {
        self.xray_scan_source = Some(source);
    }

    fn scan_offer_available(&self) -> bool {
        let spec = self.vm.spec();
        self.xray_scan_source.is_some() && !self.xray_scan_requested && self.xray_scan_wait.is_none()
            && !spec.downloaded && !spec.playback.live()
            && self.scene_cast.as_ref().and_then(|cast| cast.preview()) != Some(false)
            && self.xray_scan_offer.as_ref().is_some_and(|offer| offer.matches_source(spec.plan.media_source_id.as_deref()))
    }

    fn confirm_scene_scan(&mut self) {
        let Some(offer) = self.xray_scan_confirm.take() else { return };
        if !self.xray_open || !self.scan_offer_available() || self.xray_scan_offer.as_ref() != Some(&offer) { return; }
        if let Some(source) = &self.xray_scan_source {
            self.xray_scan_feedback = None;
            self.xray_scan_wait = Some(source(offer));
        }
    }

    fn poll_scene_scan(&mut self) {
        use futures_util::FutureExt;
        use swiftly_playback::xray::FullScanOutcome;
        let Some(wait) = self.xray_scan_wait.as_mut() else { return };
        if let Some(result) = (&mut wait.task).now_or_never() {
            let current = wait.offer.matches_source(self.vm.spec().plan.media_source_id.as_deref());
            self.xray_scan_wait = None;
            if current {
                let outcome = result.unwrap_or(FullScanOutcome::Uncertain);
                self.xray_scan_feedback = Some(outcome);
                // Never repeat an accepted/uncertain request without a new deliberate playback context.
                self.xray_scan_requested = matches!(outcome, FullScanOutcome::Accepted | FullScanOutcome::Uncertain);
                if outcome == FullScanOutcome::Accepted {
                    self.probe_current_scene();
                }
            }
        }
    }

    /// Wake at a low rate even when paused without forcing continuous rendering during analysis.
    pub fn scene_cast_next_wake(&self, now_ms: f64) -> Option<f64> {
        (self.xray_wait.is_some() || self.xray_scan_wait.is_some() || self.xray_observation_wait.is_some() || self.xray_guest_wait.is_some())
            .then_some(now_ms + if self.xray_open && self.vm.controls().visible { 125.0 } else { 500.0 })
    }

    pub(crate) fn set_scene_portraits(&mut self, source: ScenePortraitSource) {
        self.xray_portrait_source = Some(source);
    }

    pub(crate) fn set_scene_cast(&mut self, timeline: Option<swiftly_playback::xray::SceneCast>) {
        self.scene_cast = timeline;
        if self.scene_cast.is_some() {
            self.xray_observation_wait = None;
            self.xray_observation = None;
        }
        self.rebuild_full_cast();
    }

    fn poll_late(&mut self) {
        let Some(late) = self.late.as_mut() else {
            return;
        };
        let std::task::Poll::Ready(parts) = late() else {
            return;
        };
        self.late = None;
        let Some(p) = parts else {
            return;
        };
        if p.scene_cast.is_some() {
            self.xray_wait = None;
            self.scene_cast = p.scene_cast;
            self.xray_observation_wait = None;
            self.xray_observation = None;
            self.rebuild_full_cast();
        }
        self.has_next = p.next.is_some();
        self.vm.set_next(p.next);
        self.set_title_facts(p.next_code, p.account_next, p.convert_allowed);
        self.set_marks(p.chapters, p.sections);
        if let Some((tp, fetch)) = p.trickplay {
            self.set_trickplay(Some(tp), fetch);
        }
        if let Some(still) = p.still {
            self.set_card_still(still);
        }
    }

    /// The answer of a plan: load the title at the position, or show why it cannot play.
    fn poll_switch(&mut self, s: f64) {
        // From the card the new title waits until the still covers the old picture (`EpisodeCard.swap`).
        if !self.card_motion.covers(s) {
            return;
        }
        let Some((ask, answer)) = self.switch.step() else {
            return;
        };
        match answer {
            Ok(sw) => {
                let mut spec = sw.spec;
                spec.start_at = ask.since;
                if let Some(sub) = ask.subtitle {
                    spec.subtitle_index = sub;
                }
                self.has_next = spec.next.is_some();
                // What was still coming belongs to the load before; a switch brings its own.
                self.late = None;
                // A file that does not open falls back to the stream of this title, not of the one before.
                self.item_id = spec.item_id.clone();
                self.downloaded = spec.downloaded;
                self.xray_recovery_hints = None;
                let mut expected_feature_duration = None;
                let mut seed_title_credits = None;
                let mut profile_series_id = None;
                if let Some(x) = sw.extra {
                    expected_feature_duration = x.expected_feature_duration;
                    seed_title_credits = x.seed_title_credits;
                    profile_series_id = x.profile_series_id;
                    self.xray_recovery_hints = x.offer_recovery;
                    self.set_title_facts(x.next_code, x.account_next, x.convert_allowed);
                    self.set_tech_facts(x.tech);
                    self.set_season_id(x.season_id);
                    self.episode_code = x.code;
                    self.vm.set_original_language(x.original_language);
                }
                self.strip_focus = None;
                self.ep_cards.clear();
                self.cx.images.borrow_mut().reset_stills();
                self.xray_portraits.clear();
                self.ep_stills.clear();
                self.ep_cells.clear();
                self.ep_asked = false;
                self.set_title_kind(
                    spec.series_id.is_some(),
                    spec.plan.method == PlayMethod::Transcode,
                );
                self.head = sw.head;
                self.vm.load_title(spec, s);
                self.vm.set_expected_feature_duration(expected_feature_duration);
                self.set_marks(sw.chapters, sw.sections);
                self.scene_cast = sw.scene_cast;
                self.xray_open = false;
                self.xray_reveal = XrayReveal::default();
                self.start_scene_cast(seed_title_credits,profile_series_id);
                match sw.trickplay {
                    Some((tp, fetch)) => self.set_trickplay(Some(tp), fetch),
                    None => {
                        self.vm.set_trickplay(None);
                        self.trick = None;
                    }
                }
                self.card_still_next = Some(sw.still.map(player_card::CardStill::for_card));
                if let Some((source, dir, name)) = sw.poster {
                    self.set_poster(source, dir, &name);
                }
            }
            Err(message) => {
                // The core puts the old title back (loading again, or still over) and says so in one hint; a
                // `LoadFailed` here would only mark the stopped old title as failed and leave `Switching` up.
                self.log.push(format!("switch failed: {message}"));
                self.vm.switch_failed(s);
            }
        }
    }

    /// The host that plans a title for a switch. Also takes the quality of the settings into the menu.
    pub fn set_planner(&mut self, planner: Arc<dyn Planner>) {
        let q = planner.quality();
        self.prefs.direct_play = q.direct_play;
        self.prefs.bitrate_limit = q.limit;
        self.vm.set_prefs(self.prefs.clone());
        self.planner = Some(planner);
    }

    /// Whether a plan for a switch is on its way (tests).
    pub fn switching(&self) -> bool {
        self.switch.busy()
    }

    /// The plan request in flight (tests).
    pub fn switch_ask(&self) -> Option<&PlanAsk> {
        self.switch.ask()
    }

    /// The prompt the core asked for, once (the host shows it after the close).
    pub fn take_nudge(&mut self) -> Option<Nudge> {
        self.nudge.take()
    }

    /// Shows a line over the picture for a few seconds (a link that arrived while the player is open).
    pub fn announce(&mut self, text: String, now: f64) {
        self.notice = Some((text, now / 1000.0 + NOTICE_SECONDS));
    }

    /// The line a shortcut announced and that is still showing (G/H/J/K).
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }

    /// Sends an intent as the UI would (tests, host shortcuts).
    pub fn send_intent(&mut self, intent: PlayerIntent, now: f64) {
        self.send(intent, now);
    }

    fn send(&mut self, intent: PlayerIntent, now: f64) {
        let s = now / 1000.0;
        if matches!(&intent, PlayerIntent::SeekTo(_) | PlayerIntent::EngineSeek(_) | PlayerIntent::Forward |
            PlayerIntent::Back | PlayerIntent::ScrubStart | PlayerIntent::ScrubMove(_) |
            PlayerIntent::ScrubEnd(_) | PlayerIntent::JumpToChapter(_)) {
            self.xray_guest_wait=None;
            self.xray_guest_open=None;
        }
        let redraw_cast = self.xray_open && matches!(&intent,
            PlayerIntent::SeekTo(_) | PlayerIntent::EngineSeek(_) | PlayerIntent::Forward |
            PlayerIntent::Back | PlayerIntent::ScrubStart | PlayerIntent::ScrubMove(_) |
            PlayerIntent::ScrubEnd(_) | PlayerIntent::JumpToChapter(_) | PlayerIntent::TogglePlay |
            PlayerIntent::EnginePause | PlayerIntent::EnginePlay);
        match intent {
            PlayerIntent::Back => self.bounce_at.0 = s,
            PlayerIntent::Forward => self.bounce_at.1 = s,
            PlayerIntent::Fill(on) => self.keep_picture(if on {
                PictureMode::Fill
            } else {
                PictureMode::Original
            }),
            PlayerIntent::Picture(mode) => self.keep_picture(mode),
            _ => {}
        }
        crate::script::trace(&format!("intent {intent:?}"));
        self.vm.send(intent, s);
        crate::script::trace("engine command issued");
        self.pump(s);
        // The transport exposes the seek target immediately, even before the engine catches up.
        // A paused player must not wait for its next video/clock tick to refresh visible actors.
        if redraw_cast { self.sync(); }
    }

    fn advance(&mut self, now: f64) {
        let s = (now / 1000.0).max(self.t0);
        self.cur_s = s;
        self.vol_open = self.desk() && (self.vol_hover || self.vol_drag || s < self.vol_until);
        if let Some((eng, _)) = &self.live {
            self.wake_driven = eng.wake_driven();
            if s - self.last_video_log >= 5.0 {
                self.last_video_log = s;
                if let Some(line) = eng.stats_line() {
                    crate::script::trace(&format!("video {line}"));
                }
            }
            for ev in eng.events() {
                if let EngineEvent::State(state) = &ev {
                    crate::script::trace(&format!("engine report {state:?}"));
                }
                self.vm.engine_event(ev, s);
            }
        }
        self.take_video();
        let dt = (s - self.last_frame).clamp(0.0, 1.0);
        self.last_frame = s;
        let (playing, rate) = self.engine.with(|e| (e.playing, e.rate));
        if playing && !self.external_clock {
            let pos = self.engine.with(|e| {
                e.position = (e.position + dt * f64::from(rate)).min(DURATION);
                e.position
            });
            self.vm.engine_event(
                EngineEvent::Clock {
                    position: pos,
                    source_time: pos,
                },
                s,
            );
        }
        if s - self.last_half >= 0.5 {
            self.last_half = s - (s - self.last_half) % 0.5;
        }
        if s - self.last_full >= 0.5 {
            self.last_full = s;
            // An open Actors tray is itself active user interaction. Renew the
            // controls' idle timer without holding the end-of-title / next episode.
            if self.xray_open && self.vm.controls().layer.is_none() && !self.vm.controls().scrubbing {
                self.vm.send(PlayerIntent::WakeControlsBeside, s);
            }
            self.vm.tick(s);
        } else if s - self.last_full >= 0.25 && s - self.last_half >= 0.25 {
            self.vm.display_tick(s);
            self.last_half = s + 1e9;
        }
        self.spin = ((s * 12.5) as u64 % 12) as u8;
        self.turn = loader_turn(s, self.env.reduce_motion);
        self.poll_switch(s);
        self.poll_late();
        self.poll_scene_cast();
        self.poll_scene_observation();
        self.poll_guest_profile(now);
        self.poll_scene_scan();
        self.poll_search(s);
        self.together_tick(s);
        // An open pick list or card menu is the shell's own: the core learns of it, so the end of the title waits for it.
        let menu = self.menu_c.is_open();
        if menu != self.keeps_open {
            self.keeps_open = menu;
            self.vm.send(PlayerIntent::KeepOpen(menu), s);
        }
        self.pump(s);
    }

    fn sync(&mut self) {
        let focus = self.ui.focused().map_or(0, |f| f.0);
        self.menu = self.menu_c.is_open();
        let p = parts(
            &self.vm,
            &self.head,
            &self.chapters,
            &self.sections,
            (
                self.spin,
                focus,
                self.fill,
                self.volume == 0,
                self.volume,
                self.tech,
                self.menu,
                self.small,
                self.turn,
            ),
        );
        let mut p = p;
        self.pm_follow_layer();
        p.pm = self.pm_page();
        crate::script::trace_flag("shown playing", matches!(p.t.phase, Phase::Playing));
        crate::script::trace_text(
            "shown time",
            &format!(
                "{} / −{} ({:?})",
                play_time(p.t.position),
                play_time((p.t.duration - p.t.position).max(0.0)),
                p.t.phase
            ),
        );
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| self.cur_s >= *until)
        {
            self.notice = None;
        }
        if let Some((text, _)) = &self.notice {
            p.t.hint = Some(text.clone());
        }
        if self.desk() {
            // The desktop keeps a line as long as the player page of the Mac does, whoever took it away before.
            match (&p.t.hint, &self.hint) {
                (Some(text), Some((said, _))) if text == said => {}
                (Some(text), _) => self.hint = Some((text.clone(), self.cur_s + HINT_STAYS)),
                (None, Some((_, until))) if self.cur_s >= *until => self.hint = None,
                (None, Some((said, _))) => p.t.hint = Some(said.clone()),
                (None, None) => {}
            }
        }
        if self.tech {
            // Every 2 s from what plays now (`PS:450-458`: the task re-reads the values and the playing tracks).
            if self.cur_s - self.tech_rows.0 >= 2.0 {
                let tracks = self.vm.tracks();
                let playing = |rows: &[swiftly_vm::TrackRow]| {
                    rows.iter().find(|r| r.selected).map(|r| r.index)
                };
                let duration = self.vm.transport().duration;
                if let Some(f) = &self.tech_facts {
                    self.tech_rows = (
                        self.cur_s,
                        f.rows(
                            playing(&tracks.audio),
                            playing(&tracks.subtitles),
                            duration,
                            &words(),
                        ),
                    );
                }
            }
            p.tech_head = self
                .tech_facts
                .as_ref()
                .map(|f| (f.delivery.clone(), f.good));
            p.tech_reason = self.tech_facts.as_ref().and_then(|f| f.reason.clone());
            p.tech_rows = self.tech_rows.1.clone();
        }
        if self.desk()
            && p.t.live.is_none()
            && let Some(b) = &mut self.backdrop
        {
            let reduce = self.env.reduce_motion;
            p.backdrop = if p.t.veil_up() {
                b.poll(&self.cx, self.cur_s, reduce)
            } else {
                b.look(self.cur_s, reduce)
            };
        }
        p.picture = Some(self.visible_picture());
        p.sub_style = Some(self.stored_subtitle_style());
        p.sub_look = self.stored_subtitle_look();
        if self.vm.controls().layer != Some(PlayerLayer::Tracks) {
            self.search = SearchState::Closed;
        }
        p.search_offered = !self.downloaded
            && self
                .planner
                .as_ref()
                .is_some_and(|planner| planner.offers_subtitle_search());
        p.search = match &self.search {
            SearchState::Open { vm, .. } => Some(vm.part()),
            SearchState::Closed => None,
        };
        p.season_names = self.ep_seasons.iter().map(|r| r.name.clone()).collect();
        p.cards = self.ep_cards.clone();
        p.current_card = self.current_card();
        let reduce_still = self.env.reduce_motion;
        p.card_imgs = if self.vm.controls().layer == Some(PlayerLayer::Episodes) {
            self.ep_window = self.episode_window();
            self.ep_cells.poll(
                &mut self.ep_stills,
                &self.ep_window,
                p.current_card,
                &self.cx,
                self.cur_s,
                reduce_still,
            )
        } else {
            Vec::new()
        };
        p.group = self.view.group.clone().filter(|_| self.shared);
        p.participants = self.view.participants.clone();
        p.event = self.view.event.clone().filter(|_| self.shared);
        p.group_error = self.group_error_text();
        p.targets = self.p_targets();
        if let Some(t) = &mut self.trick {
            let mut tiles = Vec::new();
            if let Some((pm, _)) = &p.pm
                && matches!(
                    pm.level,
                    swiftly_vm::MenuLevel::Episodes(swiftly_vm::PanelTab::Chapters)
                )
                && Form::of(self.env.idiom) == Form::Desktop
            {
                let key = format!("pm-list-{:?}", pm.level);
                let m = metrics(&self.env);
                let room = player_sheet_content::rail_room(self.env.size.h, &m);
                let tile =
                    player_sheet_layout::tile_width(room, player_sheet_layout::CHAPTER_CAPTION);
                let rows = &p.chapter_list.rows;
                let current = rows.iter().position(|r| r.current);
                let off = self.ui.scroll_of(key.as_str()).map_or_else(
                    || current.unwrap_or(0) as f32 * (tile + player_sheet_layout::TILE_GAP),
                    |(x, _, _)| x as f32,
                );
                for i in player_sheet_layout::chapter_window(
                    rows.len(),
                    current,
                    tile,
                    off,
                    self.env.size.w,
                ) {
                    if let Some(preview) = rows[i].preview {
                        tiles.push((rows[i].index, preview));
                    }
                }
            }
            p.chapter_images = t.chapters(&self.cx, &tiles, self.cur_s);
            // Scrubbing shows the tile of the scrub position, hovering the tile under the pointer.
            let tile = if p.c.scrubbing {
                p.c.preview
            } else {
                self.hover_pos.and_then(|at| t.offer().tile(at))
            };
            p.preview_img = t.image(&self.cx, tile);
        }
        if self.hide_next_button && is_next_button(&p.offer.view) {
            p.offer.view = OfferView::Hidden;
        }
        let reduce = self.env.reduce_motion;
        let playing = self.is_playing();
        p.xray_has_ready = self.scene_cast.is_some();
        p.xray_has_scene = p.xray_has_ready || self.xray_preparing || self.xray_supported;
        p.xray_has_full = !self.xray_full_people.is_empty();
        p.xray_preparing = self.xray_preparing;
        p.xray_refreshing = self.xray_refreshing;
        p.xray_quality_preview = self.scene_cast.as_ref().and_then(|cast| cast.preview());
        p.xray_scan_available = self.scan_offer_available();
        p.xray_scan_confirm = self.xray_scan_confirm.as_ref().map(|offer| offer.limits());
        p.xray_scan_busy = self.xray_scan_wait.is_some();
        p.xray_scan_feedback = self.xray_scan_feedback;
        p.xray_available = (p.xray_has_scene || p.xray_has_full || p.xray_scan_available || p.xray_scan_busy
            || self.xray_scan_requested) && p.t.live.is_none() && !self.downloaded;
        if !p.xray_available || p.c.layer.is_some() || p.pm.is_some() || self.channels_open {
            self.xray_open = false;
            self.xray_scan_confirm = None;
            p.xray_scan_confirm = None;
        }
        let at = if p.c.scrubbing { p.t.position } else { p.t.leap.unwrap_or(p.t.position) };
        if !self.xray_open {
            self.xray_mode_choice = None;
            self.xray_seen_scene = false;
        }
        if self.scene_cast.as_ref().is_some_and(|cast| cast.current_people(at).next().is_some()) {
            self.xray_seen_scene = true;
        }
        let observation_target = self.current_observation_target();
        let observation = self.xray_observation.as_ref()
            .filter(|observed| Some(&observed.target) == observation_target.as_ref());
        let observed_cast = observation.is_some_and(|observed| !observed.people.is_empty());
        // Until verified current-scene actors actually exist, offer the already-known general cast.
        // Keep an explicit toggle until this tray closes; do not automatically bounce modes at each cut.
        self.xray_full_mode = p.xray_has_full && (!p.xray_has_scene
            || self.xray_mode_choice.unwrap_or(!self.xray_seen_scene && !observed_cast));
        p.xray_full_mode = self.xray_full_mode;
        p.xray_placeholder_alpha = xray_placeholder_alpha(self.cur_s,
            p.xray_preparing && !p.xray_has_ready && !p.xray_full_mode && observation.is_none(), reduce);
        self.xray_person_hits.clear();
        self.xray_guest_hits.clear();
        p.xray_open = self.xray_open;
        p.xray_fraction = self.xray_reveal.update(p.xray_open && p.c.visible && p.t.picture_shown, self.cur_s, reduce);
        if (p.xray_open || p.xray_fraction > 0.0) && p.xray_available && p.t.picture_shown {
            let spec = self.vm.spec();
            let source_id = spec.plan.media_source_id.as_deref();
            let timeline = self.scene_cast.as_ref();
            let mut people: Vec<_> = if p.xray_full_mode {
                self.xray_full_people.iter().collect()
            } else if let Some(timeline) = timeline {
                timeline.current_people(at).take(24).collect()
            } else {
                observation.into_iter().flat_map(|obs| obs.people.iter()).take(24).collect()
            };
            if !p.xray_full_mode {
                let bounds = timeline.and_then(|cast| cast.current_bounds(at)).or_else(|| {
                    observation.map(|obs| (obs.target.second() as f64, obs.target.second() as f64 + 1.0))
                });
                if bounds.is_some() && bounds == self.xray_scene_bounds {
                    // A refreshed revision may reorder retained actors. Keep their prior order, but remove any
                    // person the new exact interval no longer reports; never carry a person over a scene boundary.
                    people.sort_by_key(|person| self.xray_scene_order.iter().position(|key| *key == scene_person_key(person)).unwrap_or(usize::MAX));
                }
                self.xray_scene_bounds = bounds;
                self.xray_scene_order = people.iter().map(|person| scene_person_key(person)).collect();
            }
            // Decode/fetch only the cards in or just beside the visible horizontal viewport.
            // Full credits can contain a lot of actors: never burst a request for every portrait.
            let (_, pad, _, _) = xray_dimensions(&self.env);
            let inner = (self.env.size.w - 2.0 * metrics(&self.env).edge - 2.0 * pad).max(1.0);
            let span = f64::from(inner.min(XRAY_CARD_WIDTH) + 8.0);
            let key = if p.xray_full_mode { "xray-full-cards" } else { "xray-cards" };
            let (offset, _, viewport) = self.ui.scroll_of(key).unwrap_or((0.0,0.0,f64::from(inner)));
            let first = ((offset / span).floor() as usize).saturating_sub(1);
            let last = ((offset + viewport) / span).ceil() as usize + 1;
            p.scene_cast = people.into_iter().enumerate().map(|(i, person)| {
                let key = if !p.xray_full_mode && timeline.is_none() {
                    observation.and_then(|obs| ScenePortraitKey::for_observation(person, &obs.target))
                } else {
                    ScenePortraitKey::for_person(person, source_id)
                };
                let portrait = (first..=last).contains(&i).then_some(key.clone()).flatten().and_then(|key| {
                    if !self.xray_portraits.contains_key(&key) && self.xray_portraits.len() < 160 {
                        let source = self.xray_portrait_source.as_ref()?(key.clone());
                        self.xray_portraits.insert(key.clone(), player_card::CardStill::new(source).fitted(136, 136));
                    }
                    self.xray_portraits.get_mut(&key)?.poll(&self.cx, self.cur_s, reduce).map(|(image, _)| image)
                });
                let native = verified_actor_profile_with_series(person, &self.xray_title_credits,&self.xray_series_credits);
                if let Some(id) = &native {
                    self.xray_person_hits.push(crate::pages_screen::PersonTap {
                        id: id.clone(), name: person.name.clone(), role: person.role.clone(),
                        image: None, origin: Some(spec.title.clone()), tmdb: None,
                    });
                }
                let guest = if native.is_none() {
                    self.xray_guest_info.and_then(|info| self.xray_recovery_hints.as_ref().and_then(|hints|
                        swiftly_playback::xray::GuestProfileTarget::from_actor(info,hints,&spec.item_id,source_id,person,
                            if !p.xray_full_mode && timeline.is_none(){observation.map(|o|&o.target)}else{None})))
                } else {None};
                let guest_action = guest.as_ref().map(swiftly_playback::xray::GuestProfileTarget::action_key);
                if let Some(target)=guest {
                    let portrait_key=key.filter(|k|matches!(k,ScenePortraitKey::Release{..}|ScenePortraitKey::Observation{..}));
                    self.xray_guest_hits.push(GuestProfileTap{target,role:person.role.clone(),origin:spec.title.clone(),portrait_key});
                }
                (person.name.clone(), person.role.clone().filter(|role| !role.is_empty()), portrait, native,guest_action)
            }).collect();
        }
        // The skip button's fill moves with the render clock, not with the core's few reports a second.
        if let OfferView::Button { countdown, .. } = &mut p.offer.view {
            *countdown = self.skip_fill.share(*countdown, playing, self.cur_s);
            if let Some(share) = *countdown {
                crate::script::trace(&format!("skip fill {share:.4}"));
            }
        } else {
            let _ = self.skip_fill.share(None, playing, self.cur_s);
        }
        if let OfferView::Button {
            label, countdown, ..
        } = &p.offer.view
        {
            self.offer_last = Some((swiftly_l10n::tr(label).to_owned(), *countdown));
        }
        p.offer_last = self.offer_last.clone();
        p.switching = self.switch.busy();
        if self.desk() {
            // The zoom of the next-episode card is the change itself.
            p.switch_ring = p.switching && !self.card_motion.turning();
            self.change.update(
                player_change::Now {
                    item: &self.vm.spec().item_id,
                    switching: p.switch_ring,
                    picture: p.t.picture_shown,
                    live: p.t.live.is_some(),
                },
                self.cur_s,
                self.env.reduce_motion,
            );
            p.change = self.change.look(self.cur_s);
            // Where the host draws the film under the interface, it draws it smaller too.
            self.cx.video.borrow_mut().shrink = 1.0 - p.change.0;
            p.head_flash = self.change.head(self.cur_s);
        }
        if self.card_motion.turning() {
            // The still covers the change; the glass card under it keeps its words while it fades.
            self.card_motion.follow(
                player_card::Turn {
                    item: &self.vm.spec().item_id,
                    busy: self.switch.busy(),
                    picture: p.t.picture_shown,
                },
                self.cur_s,
                reduce,
            );
        } else if let OfferView::Card {
            title,
            share,
            seconds_left,
        } = self.vm.offer().view
        {
            let code = self.next_code.clone().unwrap_or_else(|| title.clone());
            // The fill runs with the render clock between the core's reports, like the Mac's `FillClock`.
            let share = self
                .card_fill
                .share(
                    Some(share),
                    self.is_playing() || self.vm.hands_over_soon(),
                    self.cur_s,
                )
                .unwrap_or(share);
            self.card_data = Some((title, share, seconds_left, code));
            let desk = self.desk();
            self.card_motion.update(desk, self.cur_s, reduce);
        } else {
            let _ = self.card_fill.share(None, false, self.cur_s);
            self.card_motion.update(false, self.cur_s, reduce);
        }
        p.card = self.card_motion.look(self.cur_s, reduce);
        if !self.card_motion.turning()
            && let Some(still) = self.card_still_next.take()
        {
            self.card_still = still;
        }
        p.card_data = if p.card.shown {
            self.card_data.clone()
        } else {
            None
        };
        p.card_img = if p.card.shown {
            self.card_still
                .as_mut()
                .and_then(|st| st.poll(&self.cx, self.cur_s, reduce))
        } else {
            None
        };
        let bounce = |at: f64| {
            if reduce {
                1.0
            } else {
                player_card::bounce(self.cur_s - at)
            }
        };
        p.bounce = (bounce(self.bounce_at.0), bounce(self.bounce_at.1));
        p.menu_c = self.menu_c.clone();
        p.strip_x = self.ui.scroll_offsets().first().copied().unwrap_or(0.0) as f32;
        p.episodes = self.has_episodes;
        p.transcode = self.transcode;
        if self.desk() && !self.vm.spec().playback.live() {
            // Catalyst's line under the title (`pillText`): "S1 · F3 · <episode>" for an episode, nothing for a film (year, runtime
            // and genre belong to the title page). The transcode warning is not part of this header.
            p.meta = match (self.has_episodes, &self.episode_code) {
                (true, Some(code)) => format!("{code} \u{00B7} {}", self.vm.spec().title),
                (true, None) => self.vm.spec().title.clone(),
                _ => String::new(),
            };
            p.transcode = false;
        }
        p.fullscreen = self.fullscreen;
        p.vol_open = self.vol_open;
        p.hover_pos = self.hover_pos;
        // A channel has no end time.
        let channel = self.vm.spec().playback.live();
        p.ends = self.end_base.filter(|_| !channel).map(|(day, at)| {
            let t = self.vm.transport();
            let rest = (t.duration - t.position).max(0.0) / f64::from(t.tempo.max(0.1));
            let secs = (day + (self.cur_s - at) + rest).rem_euclid(86_400.0);
            // The hour style follows the app's language, like every other clock.
            swiftly_vm::clock_text_in_language(
                secs.floor(),
                0,
                swiftly_l10n::current_locale().language(),
            )
        });
        self.time_w = time_widths(&self.cx, &self.env, &p.t, p.ends.as_deref());
        p.live_note = self.live_note.clone();
        p.live_span = self.live_shell.as_ref().and_then(|l| l.span.clone());
        p.typing = self.live_shell.as_ref().and_then(|l| l.typing.clone());
        p.channels = self.live_shell.clone().filter(|_| self.channels_open);
        p.channel_lit = self.channel_lit;
        if self.channels_cover() {
            p.channel_tops = self.channel_tops();
            p.channel_built = self.channel_view(&p.channel_tops);
        }
        p.live_failure = self.live_failure().cloned();
        if self.desk() && did_not_start(&p) {
            // The bar over the page of a failed start does not go away by itself.
            p.c.visible = true;
        }
        self.ui.set_parts(p);
    }

    /// The episode cards in and next to view; away from the desktop's strip all of them.
    fn episode_window(&self) -> std::ops::Range<usize> {
        let count = self.ep_cards.len();
        let Some(pm) = self.pm.as_ref().filter(|_| self.desk()) else {
            return 0..count;
        };
        if pm.level != swiftly_vm::MenuLevel::Episodes(swiftly_vm::PanelTab::Episodes) {
            // The chapters are in front: the cards keep what they have.
            return self.ep_window.clone();
        }
        let room = player_sheet_content::rail_room(self.env.size.h, &metrics(&self.env));
        let tile = player_sheet_layout::tile_width(room, player_sheet_layout::EPISODE_CAPTION);
        // Under a description the tiles are smaller.
        let small = player_sheet_layout::tile_width(
            room - player_sheet_content::OVERVIEW_ROOM,
            player_sheet_layout::EPISODE_CAPTION,
        );
        let current = self.current_card();
        let key = format!("pm-list-{:?}", pm.level);
        let at = self.ui.scroll_of(key.as_str()).map(|(x, _, _)| x as f32);
        let window = |tile: f32| {
            let off = at.unwrap_or_else(|| {
                current.unwrap_or(0) as f32 * (tile + player_sheet_layout::TILE_GAP)
            });
            player_sheet_layout::chapter_window(count, current, tile, off, self.env.size.w)
        };
        let (a, b) = (window(tile), window(small));
        a.start.min(b.start)..a.end.max(b.end)
    }

    /// The running episode among the cards.
    fn current_card(&self) -> Option<usize> {
        let id = &self.vm.spec().item_id;
        self.ep_cards.iter().position(|c| &c.id == id)
    }

    /// Asks the source for the episodes of the chosen season; the cards stay until the answer comes.
    fn load_cards(&mut self) {
        let (Some(src), Some(series), Some(season)) = (
            self.ep_source.clone(),
            self.vm.spec().series_id.clone(),
            self.ep_seasons.get(self.season).map(|r| r.id.clone()),
        ) else {
            return;
        };
        self.ep_wait_cards = Some((self.season, src.episodes(&series, &season)));
    }

    /// Asks for the layer's data as soon as the episode plays (and again while the layer opens, so the list is fresh),
    /// and takes the answers (`EpisodesLayer.load`, `episodesLoad`). Asking only on opening made the Folgen box open
    /// as a sliver and grow while the seasons and then the episodes arrived.
    fn episodes_tick(&mut self) {
        let open = self.vm.controls().layer == Some(PlayerLayer::Episodes);
        if open && !self.ep_was_open {
            self.ep_asked = false;
        }
        self.ep_was_open = open;
        if !self.ep_asked
            && let (Some(src), Some(series)) =
                (self.ep_source.clone(), self.vm.spec().series_id.clone())
        {
            self.ep_asked = true;
            self.ep_wait_seasons = Some(src.seasons(&series, self.season_id.as_deref()));
        }
        if let Some(w) = &self.ep_wait_seasons {
            match w.0.try_recv() {
                Ok(found) => {
                    self.ep_wait_seasons = None;
                    if let Some((rows, chosen)) = found {
                        // Keep the season the person picked while this ran; else the one the episode is in.
                        let keep = self.ep_seasons.get(self.season).map(|r| r.id.clone());
                        self.season = keep
                            .and_then(|k| rows.iter().position(|r| r.id == k))
                            .unwrap_or(chosen);
                        self.ep_seasons = rows;
                        self.load_cards();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.ep_wait_seasons = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((season, w)) = &self.ep_wait_cards {
            let season = *season;
            match w.0.try_recv() {
                Ok(found) => {
                    self.ep_wait_cards = None;
                    // Someone who switched season meanwhile gets that season's episodes, not these.
                    if let (Some(cards), true) = (found, season == self.season) {
                        let g = strip_geometry(&self.env);
                        // The desktop's strip has tiles of its own size (`player_sheet_content::tile`).
                        let (card, img, larger) = if self.desk() {
                            let w = player_sheet_layout::TILE_W;
                            (w, w * 9.0 / 16.0, player_sheet_layout::CURRENT_SCALE)
                        } else {
                            (g.card, g.img, if g.tv { 1.0 } else { 1.25 })
                        };
                        let running = self.vm.spec().item_id.clone();
                        let scale = self.env.scale.max(0.5);
                        // The old stills' regions are free again before the new ones take theirs.
                        self.cx.images.borrow_mut().reset_stills();
                        self.xray_portraits.clear();
                        self.ep_cells.clear();
                        if let Some(t) = &mut self.trick {
                            t.reset_chapters();
                        }
                        self.ep_stills = cards
                            .iter()
                            .map(|c| {
                                // The card's device pixels (the running one is larger): the picture is asked for, and cut
                                // down to, exactly that, so it is drawn 1:1.
                                let k = if c.id == running { larger } else { 1.0 };
                                let (tw, th) = (
                                    (card * k * scale).round().max(1.0) as u32,
                                    (img * k * scale).round().max(1.0) as u32,
                                );
                                let address = c
                                    .image
                                    .as_deref()
                                    .and_then(|a| swiftly_images::Url::parse(a).ok())
                                    .map(|u| crate::hub::sized_for_device(&u, tw, th).to_string());
                                self.ep_source.as_ref().map(|s| {
                                    player_card::CardStill::new(s.still(&c.id, address.as_deref()))
                                        .fitted(tw, th)
                                })
                            })
                            .collect();
                        self.ep_cards = cards;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.ep_wait_cards = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// A card was chosen: the running episode just closes the layer, another one is started through the core's switch
    /// (stop report, plan, load), like the Mac's `start(item)`.
    fn start_episode(&mut self, card: &EpisodeCardData, now: f64) {
        self.send(PlayerIntent::Layer(None), now);
        if card.id == self.vm.spec().item_id {
            return;
        }
        self.vm.set_next(Some(swiftly_vm::NextEpisode {
            id: card.id.clone(),
            title: card.title.clone(),
        }));
        self.send(PlayerIntent::NextEpisode, now);
    }

    /// Where the layer gets its data.
    pub fn set_episode_source(&mut self, source: Arc<dyn EpisodeSource>) {
        self.ep_source = Some(source);
    }

    /// Hands the engine's newest picture to the host (the GPU layer or a CPU frame) and marks the video as alive for
    /// this draw. Runs on every built frame (from [`Self::frame`]) and on every frame that redraws the last built
    /// interface over a new video picture ([`Self::video_step`]): a draw without it removes the video layer.
    fn take_video(&mut self) {
        let Some((eng, frames)) = &self.live else {
            return;
        };
        let gpu = self.cx.video.borrow().gpu;
        if let Some(g) = gpu {
            // The host draws the picture under the UI: ask for the source resolution, hand the frame over by swap.
            let source = eng.source_size();
            // Zoomed, the picture reaches past its own box: the engine draws the window, as for a filled one.
            let window = (g.window.0 as f32, g.window.1 as f32);
            let whole = self.fill || picture_zoom(eng.as_ref(), window) != PictureZoom::NONE;
            let (bw, bh) = gpu_frame_box(g.window, source, whole, g.max_side);
            self.cx.video.borrow_mut().alive = true;
            // The GPU way first: a buffer on the GPU that the renderer samples as it is (no pixels on the CPU).
            match eng.shared_frame(bw, bh) {
                SharedPoll::Frame(frame) => {
                    let mut h = self.cx.video.borrow_mut();
                    h.pending = None;
                    h.shared = Some(swiftly_ui::SharedFrame(frame));
                    h.shown = true;
                    self.video_frames += 1;
                }
                SharedPoll::Nothing => {}
                SharedPoll::Unsupported => {
                    let mut h = self.cx.video.borrow_mut();
                    let mut frame = VideoFrame {
                        w: 0,
                        h: 0,
                        rgba: std::mem::take(&mut h.spare),
                    };
                    drop(h);
                    let got = eng.frame_swap(bw, bh, &mut frame);
                    let mut h = self.cx.video.borrow_mut();
                    if got {
                        h.spare = std::mem::take(&mut h.pending)
                            .map(|f| f.rgba)
                            .unwrap_or_default();
                        h.pending = Some(frame);
                        h.shown = true;
                        self.video_frames += 1;
                    } else {
                        h.spare = frame.rgba;
                    }
                }
            }
        } else {
            let counter = &mut self.video_frames;
            let window = (self.env.size.w.max(1.0), self.env.size.h.max(1.0));
            let (bw, bh) = if picture_zoom(eng.as_ref(), window) == PictureZoom::NONE {
                (1280, 720)
            } else {
                // The engine zooms for the box it draws, so the box has the window's shape.
                let k = (1280.0 / window.0).min(720.0 / window.1);
                ((window.0 * k) as u32, (window.1 * k) as u32)
            };
            eng.frame(bw, bh, &mut |w, h, rgba| {
                frames.push(w, h, rgba);
                *counter += 1;
            });
        }
    }

    /// A frame that reuses the last built interface (only the engine woke the window): bring the video picture up to
    /// date without laying out the screen. Without this the host saw no live player in such a draw, dropped the video
    /// layer and its imported buffers, and the picture stood still while the sound went on.
    pub fn video_step(&mut self) {
        self.take_video();
    }

    /// One frame at `now` ms. Returns the draw list and whether another frame is wanted.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.hold_tick(now);
        self.step_tick(now);
        self.leave_tick(now);
        self.light_channel_under_pointer();
        self.follow_subtitle_look(now);
        self.episodes_tick();
        self.advance(now);
        // A downloaded file that gives no picture: the stream takes over (`fileFailed`), once.
        if self.downloaded && self.vm.transport().failure.is_some() {
            self.downloaded = false;
            self.stream_fallback = Some(self.vm.transport().position.max(0.0));
        }
        self.sync();
        let visible = self.vm.controls().visible;
        if self.env.idiom == swiftly_ui::Idiom::Tv && visible && !self.seen_visible {
            self.ui.set_focus(focus_id("bar"), now);
        }
        self.seen_visible = visible;
        let mut list = self.ui.frame(now);
        if self.show_running_channel(now) {
            // The rows around it are built now, and the first picture of the sheet already shows them.
            self.sync();
            list = self.ui.frame(now);
        }
        // As in PlayerLayers.sheetStrip, bring the running card into view on open
        // and when a real season arrives. Never fight the user's own scrolling.
        let focus = self.pm.as_ref().and_then(|pm| {
            let swiftly_vm::MenuLevel::Episodes(tab) = pm.level else {
                return None;
            };
            self.desk()
                .then_some((tab, self.season, self.ep_cards.len()))
        });
        if focus != self.strip_focus {
            if focus.is_none() {
                self.strip_focus = None;
            } else if let Some([x, _, width, _]) = self.ui.frame_of("pm-current") {
                let target = (self.env.size.w - width) * 0.04;
                if let Some(pm) = self.pm.as_ref() {
                    let key = format!("pm-list-{:?}", pm.level);
                    if let Some((position, _, _)) = self.ui.scroll_of(key.as_str()) {
                        self.ui.jump_first_scroll(
                            Axis::Horizontal,
                            (position + f64::from(x - target)).max(0.0),
                        );
                        self.strip_focus = focus;
                    }
                }
            }
        }
        let _ = self.drain(now);
        let more = self.wants_frame();
        (list, more)
    }

    /// Whether the film plays right now, as the core counts it: the view model's phase. The made-up engine behind
    /// `self.engine` stays "playing" for a real title (its commands go to the real engine), so it never answers this.
    fn is_playing(&self) -> bool {
        matches!(self.vm.transport().phase, Phase::Playing)
    }

    /// The drawn share of the skip button's countdown fill, `None` while no countdown shows (tests, measuring).
    pub fn skip_fill_share(&self) -> Option<f64> {
        self.skip_fill.drawn()
    }

    /// Whether a frame is wanted without a new event: always while the picture runs.
    pub fn wants_frame(&self) -> bool {
        self.frame_reason().is_some()
    }

    /// Why a frame is wanted without a new event (`None`: nothing is, the screen may rest). The names show in the
    /// frame statistics (`--stats`), so a screen that keeps drawing at the display's rate says what asks for it.
    pub fn frame_reason(&self) -> Option<&'static str> {
        if self.ui.needs_frame() {
            return Some("ui-busy");
        }
        if self.late.is_some() {
            return Some("title-rest");
        }
        if self.xray_reveal.moving() { return Some("xray-tray"); }
        if self.xray_open && self.xray_preparing && self.scene_cast.is_none() && self.xray_observation.is_none()
            && !self.xray_full_mode && self.vm.controls().visible && !self.env.reduce_motion {
            return Some("xray-placeholder-pending");
        }
        if self.xray_open && self.vm.controls().visible
            && self.xray_portraits.values().any(|image| image.moving(self.cur_s))
        {
            return Some("xray-portraits");
        }
        if self.trick.as_ref().is_some_and(|t| t.chapters_pending()) {
            return Some("chapter-preview");
        }
        if self.card_motion.moving(self.cur_s)
            || self
                .card_still
                .as_ref()
                .is_some_and(|s| s.moving(self.cur_s))
        {
            return Some("card-motion");
        }
        if self.vm.controls().layer == Some(PlayerLayer::Episodes)
            && (self.ep_wait_cards.is_some()
                || self.ep_wait_seasons.is_some()
                || self
                    .ep_stills
                    .iter()
                    .flatten()
                    .any(|s| s.moving(self.cur_s)))
        {
            return Some("episodes-layer");
        }
        if self.cur_s - self.bounce_at.0.max(self.bounce_at.1) < 0.5 {
            return Some("bounce");
        }
        if self.change.moving(self.cur_s) {
            return Some("title-change");
        }
        if self.desk() && self.switch.busy() {
            return Some("switch-ring");
        }
        if self.hold_arm.is_some() {
            return Some("hold-armed");
        }
        if self.step_hold.is_some() {
            return Some("step-held");
        }
        if self.leave_at.is_some() {
            return Some("pointer-left");
        }
        if self.hint.is_some() {
            return Some("hint");
        }
        if matches!(&self.search, SearchState::Open { vm, .. }
            if !matches!(vm.part().phase, SubtitleSearchPhase::Results | SubtitleSearchPhase::Empty
                | SubtitleSearchPhase::NoProvider | SubtitleSearchPhase::Failed))
        {
            return Some("subtitle-search");
        }
        if self.skip_fill.moving(self.is_playing()) {
            return Some("skip-fill");
        }
        if self.card_fill.moving(self.is_playing()) {
            return Some("card-fill");
        }
        // After the end no picture wakes the host any more, but the card counts on and the next episode starts.
        if self.vm.hands_over_soon() {
            return Some("hand-over");
        }
        // An engine that wakes the host on every new frame and event drives the redraws itself: playing alone
        // then asks for nothing (a 24 fps film drew the UI at the display's rate before).
        if self.live.is_some() && !self.wake_driven {
            return Some("live-engine-not-waking");
        }
        if self.is_playing() && !self.wake_driven {
            return Some("playing-engine-not-waking");
        }
        if !self.vm.transport().picture_shown {
            return Some("no-picture-yet");
        }
        if matches!(self.vm.transport().phase, Phase::Waiting(_)) {
            return Some("stall-ring");
        }
        None
    }

    fn desk(&self) -> bool {
        Form::of(self.env.idiom) == Form::Desktop
    }

    /// Whether the episodes layer (the strip of cards) is open.
    pub fn episodes_open(&self) -> bool {
        self.vm.controls().layer == Some(PlayerLayer::Episodes)
    }

    /// A wheel notch or touchpad delta over the episode strip: it moves sideways whichever way the wheel turns
    /// (`ScrollView(.horizontal)` on the Mac). Returns whether the strip moved.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        let moved = self.ui.wheel_scroll(x, y, dx, dy, now);
        if moved {
            self.sync();
        }
        moved
    }

    /// The host tells whether the window is in real fullscreen.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
    }

    /// Whether the host should toggle fullscreen now (F, the rail button, double-click, Esc in fullscreen). Read once.
    pub fn take_fullscreen_request(&mut self) -> bool {
        std::mem::take(&mut self.fs_request)
    }

    /// The cursor is hidden together with the controls while the film runs (desktop). A film that waits for the stream
    /// still runs (`PlayerPointerRest`: controls away, `running`, nothing open), so the pointer stays away then too; it is
    /// there in a pause, at the end and on the failure page.
    pub fn cursor_hidden(&self) -> bool {
        let (c, t) = (self.vm.controls(), self.vm.transport());
        self.desk()
            && !c.visible
            && !self.list_open()
            && t.running
            && matches!(t.phase, Phase::Playing | Phase::Waiting(_))
    }

    /// "Endet um HH:mm" instead of the remaining time; `local_seconds` is the local time of day now.
    pub fn set_end_time(&mut self, on: bool, local_seconds: f64, now: f64) {
        self.end_base = on.then_some((local_seconds, now / 1000.0));
    }

    /// The pointer moved (no button): hover fills, tooltips, volume compartment, scrubber preview, controls wake.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        if !self.desk() {
            return;
        }
        let moved = self
            .pointer
            .is_none_or(|(px, py)| (x - px).abs() > 2.0 || (y - py).abs() > 2.0);
        self.pointer = Some((x, y));
        self.leave_at = None;
        let c = self.vm.controls();
        let (x0, y0, x1, y1) = vol_zone(&self.env, self.rail_extras(), self.vol_open);
        self.vol_hover = c.visible && x >= x0 && x <= x1 && y >= y0 && y <= y1;
        let (bx, bw) = bar_span(&self.env, self.time_w);
        let (top, h) = bar_hit(&self.env);
        let top = top - xray_lift(&self.env, self.xray_reveal.value);
        self.hover_pos =
            (c.visible && c.layer.is_none() && x >= bx && x <= bx + bw && y >= top && y <= top + h)
                .then(|| self.pos_at(x));
        if moved && c.layer.is_none() && !c.scrubbing {
            self.send(PlayerIntent::WakeControlsBeside, now);
        }
        self.sync();
        self.ui.pointer_move(x, y, now);
        self.channel_mouse = true;
        self.light_channel_under_pointer();
    }

    /// The pointer left the window: when it stays away the controls of a running film go after [`LEAVE_SECONDS`].
    pub fn pointer_leave(&mut self, now: f64) {
        self.leave_at = self.desk().then_some(now / 1000.0 + LEAVE_SECONDS);
        self.pointer = None;
        self.vol_hover = false;
        self.hover_pos = None;
        self.ui.pointer_leave(now);
    }

    /// The end of the wait [`Self::pointer_leave`] began.
    fn leave_tick(&mut self, now: f64) {
        if self.leave_at.is_none_or(|at| now / 1000.0 < at) {
            return;
        }
        self.leave_at = None;
        let c = self.vm.controls();
        if c.visible
            && c.layer.is_none()
            && !c.scrubbing
            && self.pm.is_none()
            && !self.channels_open
            && !self.xray_open
            && self.is_playing()
        {
            self.send(PlayerIntent::ToggleControls, now);
        }
    }

    /// The wheel over the speaker or compartment sets the volume (`VS`): a touchpad moves by d/24*5 %, a notch by 5 %
    /// (at most three). Returns whether the event was used.
    pub fn volume_wheel(&mut self, x: f32, y: f32, dy: f32, precise: bool, now: f64) -> bool {
        let (x0, y0, x1, y1) = vol_zone(&self.env, self.rail_extras(), self.vol_open);
        if !self.desk()
            || !self.vm.controls().visible
            || x < x0
            || x > x1
            || y < y0
            || y > y1
            || dy == 0.0
        {
            return false;
        }
        self.wheel_volume_step(dy, precise, now);
        true
    }

    /// A list or a panel lies over the picture: a layer of the core, or one only the player knows of (the channel list, the
    /// drop-downs of seasons, episodes and devices).
    fn list_open(&self) -> bool {
        self.vm.controls().layer.is_some() || self.channels_cover() || self.menu_c.is_open() || self.xray_open
    }

    /// Linux (the old Linux app did this): the wheel anywhere over the picture sets the volume while no list or panel is
    /// open over it. Elsewhere the wheel keeps to the speaker, as on the Mac. Returns whether it was used.
    pub fn volume_wheel_on_picture(&mut self, dy: f32, precise: bool, now: f64) -> bool {
        if !cfg!(target_os = "linux") || !self.desk() || dy == 0.0 || self.list_open() {
            return false;
        }
        self.wheel_volume_step(dy, precise, now);
        true
    }

    /// One wheel step of the volume (a touchpad moves by d/24*5 %, a notch by 5 %, at most three notches).
    fn wheel_volume_step(&mut self, dy: f32, precise: bool, now: f64) {
        let share = if precise {
            dy / 24.0 * 0.05
        } else {
            dy.clamp(-3.0, 3.0) * 0.05
        };
        self.volume = (self.volume + (share * 100.0).round() as i32).clamp(0, 100);
        self.vol_until = now / 1000.0 + 1.2;
        self.send(PlayerIntent::Volume(self.volume), now);
        self.send(PlayerIntent::WakeControls, now);
        self.persist_volume();
        self.sync();
    }

    /// The drop-down sets the volume by the pointer's height: the top of the track is 100 %, the bottom 0 %.
    fn volume_at(&mut self, y: f32, now: f64) {
        let top = vol_panel(&self.env, self.rail_extras()).y + VOL_PAD_TOP + VOL_INSET;
        let f = 1.0 - ((y - top) / (VOL_TRACK - 2.0 * VOL_INSET)).clamp(0.0, 1.0);
        self.volume = (f * 100.0).round() as i32;
        self.send(PlayerIntent::Volume(self.volume), now);
    }

    /// The press is on the open drop-down.
    fn on_volume_slider(&self, x: f32, y: f32) -> bool {
        let r = vol_panel(&self.env, self.rail_extras());
        self.vol_open && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    }

    /// Click on the speaker and key M (`volumeMuted`): mute remembers the value, a second time restores it (or 1 %).
    fn toggle_mute(&mut self, now: f64) {
        if self.volume > 0 {
            self.volume_prior = self.volume;
            self.volume = 0;
        } else {
            self.volume = if self.volume_prior > 0 {
                self.volume_prior
            } else {
                1
            };
        }
        self.vol_until = now / 1000.0 + 1.2;
        self.send(PlayerIntent::Volume(self.volume), now);
        self.persist_volume();
    }

    /// Keeps the volume between sessions like the Mac (`playerLautstaerke` 0...1, `playerLautstaerkeDavor` before a mute).
    fn persist_volume(&self) {
        if let Some(store) = &self.store {
            crate::store::set_logged(
                &**store,
                "playerLautstaerke",
                Value::Double(f64::from(self.volume) / 100.0),
            );
            crate::store::set_logged(
                &**store,
                "playerLautstaerkeDavor",
                Value::Double(f64::from(self.volume_prior.max(0)) / 100.0),
            );
        }
    }

    /// The saved subtitle look (`utAussehen`, synced) as the style the engine and the app-drawn route use. The 16 point
    /// margin follows the picture on screen (window size in points, source aspect).
    fn stored_subtitle_look(&self) -> swiftly_support::subtitle::SubtitleLook {
        let stored = match self.store.as_ref().and_then(|s| s.get("utAussehen")) {
            Some(Value::Data(d)) => Some(d),
            _ => None,
        };
        swiftly_support::subtitle::SubtitleLook::read(stored.as_deref())
    }

    /// The part of the picture that is on screen now (window size in points, source aspect, fitted or filled).
    fn visible_picture(&self) -> (f32, f32, f32, f32) {
        let source = self.live.as_ref().and_then(|(live, _)| live.source_size());
        let window = (self.env.size.w, self.env.size.h);
        // A zoomed picture reaches past the window, so the window's own edges count (`AetherPlayerEngine.pictureRect`).
        let zoomed = self
            .live
            .as_ref()
            .is_some_and(|(live, _)| picture_zoom(live.as_ref(), window).scale > 1.0);
        crate::subtitle_style::visible_picture(window, source, self.fill || zoomed)
    }

    fn stored_subtitle_style(&self) -> swiftly_playback::engine::SubtitleTextStyle {
        let picture = f64::from(self.visible_picture().3);
        let stored = match self.store.as_ref().and_then(|s| s.get("utAussehen")) {
            Some(Value::Data(d)) => Some(d),
            _ => None,
        };
        let look = swiftly_support::subtitle::SubtitleLook::read(stored.as_deref());
        crate::subtitle_style::style_of(&look, picture)
    }

    /// Hands the saved subtitle look (`utAussehen`, synced) to the engine: before the first frame, and again when it
    /// changes, so a running player follows the settings page at once.
    fn follow_subtitle_look(&mut self, now: f64) {
        let style = self.stored_subtitle_style();
        let Some((engine, seen, at)) = self.sub_look.as_mut() else {
            return;
        };
        if now - *at < 200.0 && seen.is_some() {
            return;
        }
        *at = now;
        if seen.as_ref() != Some(&style) {
            engine.set_subtitle_style(&style);
            *seen = Some(style);
        }
    }

    /// Gives the player the settings file: the saved volume (and a saved mute) applies at once and later changes are kept.
    pub fn set_store(&mut self, store: Arc<JsonFileStore>, now: f64) {
        let get = |k: &str| match store.get(k) {
            Some(Value::Double(v)) => Some(v.clamp(0.0, 1.0)),
            _ => None,
        };
        if let Some(v) = get("playerLautstaerke") {
            self.volume_prior =
                (get("playerLautstaerkeDavor").unwrap_or(0.0) * 100.0).round() as i32;
            self.volume = (v * 100.0).round() as i32;
            self.send(PlayerIntent::Volume(self.volume), now);
        }
        self.prefs = prefs_from_store(&store, &self.prefs, self.account_next, self.account_convert);
        self.vm.set_prefs(self.prefs.clone());
        // Before the first picture, so it opens in the format. Not sent for the whole picture: a new engine shows that.
        let picture = picture_from_store(&store);
        if picture != PictureMode::Original || self.fill {
            self.send(PlayerIntent::Picture(picture), now);
        }
        self.tech = tech_badge_from_store(&store);
        self.hide_next_button = next_button_hidden_from_store(&store);
        self.set_end_time(
            end_time_from_store(&store),
            crate::local_clock::day_seconds(),
            now,
        );
        self.store = Some(store);
        if let Some((_, _, at)) = self.sub_look.as_mut() {
            *at = f64::NEG_INFINITY;
        }
        self.follow_subtitle_look(now);
    }

    /// The next episode's code, the account's own next-episode wish and whether the server may convert for it; the
    /// prefs follow at once.
    pub fn set_title_facts(
        &mut self,
        next_code: Option<String>,
        account_next: Option<bool>,
        account_convert: Option<bool>,
    ) {
        self.next_code = next_code;
        self.account_next = account_next;
        self.account_convert = account_convert;
        if let Some(store) = self.store.clone() {
            self.prefs =
                prefs_from_store(&store, &self.prefs, self.account_next, self.account_convert);
            self.vm.set_prefs(self.prefs.clone());
        }
    }

    /// The file plays from the device, so a failed start falls back to the stream.
    pub fn set_downloaded(&mut self, on: bool) {
        self.downloaded = on;
    }

    /// What the technical overlay says about the file.
    pub fn set_tech_facts(&mut self, facts: Option<crate::player_host::TechFacts>) {
        self.tech_facts = facts;
        self.tech_rows.0 = f64::NEG_INFINITY;
    }

    /// The season of the running episode (the episodes layer opens on it).
    pub fn set_season_id(&mut self, id: Option<String>) {
        self.season_id = id;
    }

    /// The running episode's code for the system's now-playing card.
    pub fn set_episode_code(&mut self, code: Option<String>) {
        self.episode_code = code;
    }

    /// A deliberate click on a currently displayed actor verified in this item's native cast.
    pub(crate) fn take_xray_person(&mut self) -> Option<crate::pages_screen::PersonTap> {
        self.xray_person_request.take()
    }

    /// A downloaded file that would not open: the second to play the stream from (`fileFailed`), read once.
    pub fn take_stream_fallback(&mut self) -> Option<(String, f64)> {
        let since = self.stream_fallback.take()?;
        // From here on every way to this title takes the stream.
        crate::live_downloads::note_file_failed(&self.item_id);
        Some((self.item_id.clone(), since))
    }

    /// What the title is: a series episode has the episodes layer and its button; a transcode is named in the header.
    pub fn set_title_kind(&mut self, episode: bool, transcode: bool) {
        self.has_episodes = episode;
        self.transcode = transcode;
    }

    /// The player prefs the screen holds (tests).
    pub fn prefs(&self) -> &PlayerPrefs {
        &self.prefs
    }

    fn pos_at(&self, x: f32) -> f64 {
        let (bx, bw) = bar_span(&self.env, self.time_w);
        let t = self.vm.transport();
        let share = f64::from(((x - bx) / bw).clamp(0.0, 1.0));
        match &t.live {
            // A channel's bar spans its window: the target is an engine position inside it.
            Some(l) => t.position + l.behind - l.window_secs + share * l.window_secs,
            None => share * t.duration,
        }
    }

    /// The desktop scrubber as the drag needs it.
    fn film_bar(&self) -> Bar {
        let marks = self.sections.iter().flat_map(|s| [s.from, s.until]);
        Bar::new(
            bar_span(&self.env, self.time_w).1,
            self.vm.transport().duration,
            marks.collect(),
            &self.chapters,
        )
    }

    fn on_bar(&self, x: f32, y: f32) -> bool {
        let (bx, bw) = bar_span(&self.env, self.time_w);
        let (top, h) = bar_hit(&self.env);
        let top = top - xray_lift(&self.env, self.xray_reveal.value);
        self.vm.controls().visible
            && self.vm.controls().layer.is_none()
            // A channel draws no bar on the desktop.
            && !(self.desk() && self.vm.spec().playback.live())
            && x >= bx - 14.0
            && x <= bx + bw + 14.0
            && y >= top
            && y <= top + h
    }

    /// A finger or button goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        if self.env.idiom == swiftly_ui::Idiom::Tv {
            return;
        }
        if self.channels_cover() {
            self.ui.touch_down(x, y, now);
            let _ = self.drain(now);
            return;
        }
        if self.card_hit(x, y) {
            // The pills and the still take the press; a press that moves drags the whole card.
            self.card_drag = Some((x, y));
            self.card_moved = false;
            self.ui.touch_down(x, y, now);
            let _ = self.drain(now);
            return;
        }
        if self.on_volume_slider(x, y) {
            self.vol_drag = true;
            self.volume_at(y, now);
            return;
        }
        if self.on_bar(x, y) {
            if self.desk() {
                self.send(PlayerIntent::WakeControls, now);
                self.bar_press = Some(Scrub::down(x, y));
                return;
            }
            let at = self.pos_at(x);
            self.send(PlayerIntent::ScrubStart, now);
            self.send(PlayerIntent::ScrubMove(at), now);
            self.scrub = true;
            return;
        }
        if self.vm.controls().visible {
            self.send(PlayerIntent::WakeControls, now);
        }
        self.sync();
        self.down = Some((x, y));
        self.moved = false;
        self.held = false;
        self.hold_arm = None;
        self.ui.touch_down(x, y, now);
        let _ = self.drain(now);
        // A press that lands on nothing (no control, no panel) may become a hold: the picture is under it.
        if self.ui.touch_is_bare() && self.vm.controls().layer.is_none() {
            self.hold_arm = Some(now / 1000.0 + HOLD_AFTER);
        }
        self.step_hold = self.stepper_at(x, y).map(|act| StepHold {
            act,
            next: now / 1000.0 + STEP_REPEAT_AFTER,
            fired: false,
        });
    }

    /// The action of the "Früher" or "Später" button under `(x, y)`.
    fn stepper_at(&self, x: f32, y: f32) -> Option<usize> {
        let (_, page) = self.pm_page()?;
        page.items
            .iter()
            .filter_map(|i| match i {
                crate::player_menu_box::Item::Stepper { earlier, later, .. } => {
                    Some([earlier.1, later.1])
                }
                _ => None,
            })
            .flatten()
            .find(|act| {
                self.ui
                    .frame_of(format!("pm:{act}").as_str())
                    .is_some_and(|[bx, by, w, h]| {
                        (bx..=bx + w).contains(&x) && (by..=by + h).contains(&y)
                    })
            })
    }

    /// A held stepper button presses itself again (`buttonRepeatBehavior`), one step each time: the page of the
    /// Mac app sends its one action per repeat (`PlayerMenuSession.swift`, `earlierMs: -1`).
    fn step_tick(&mut self, now: f64) {
        let s = now / 1000.0;
        let Some(hold) = self.step_hold.as_mut().filter(|h| s >= h.next) else {
            return;
        };
        hold.next = s + STEP_REPEAT_EVERY;
        hold.fired = true;
        let act = hold.act;
        self.pm_press(act, now);
    }

    /// The hold's start: the press has stayed on the bare picture for [`HOLD_AFTER`]. The core decides whether it runs
    /// (playing, below 2x, no panel); when it refuses, the release is a normal click.
    fn hold_tick(&mut self, now: f64) {
        let Some(at) = self.hold_arm else { return };
        if now / 1000.0 < at {
            return;
        }
        self.hold_arm = None;
        self.send(PlayerIntent::Hold(true), now);
        if self.vm.transport().holding {
            self.held = true;
            self.click_at = None;
        }
    }

    /// The press ends or is taken away: a running hold goes back to the chosen speed.
    fn hold_end(&mut self, now: f64) {
        self.hold_arm = None;
        self.step_hold = None;
        if std::mem::take(&mut self.held) {
            self.send(PlayerIntent::Hold(false), now);
        }
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        if let Some((sx, sy)) = self.card_drag {
            if !self.card_moved && (x - sx).hypot(y - sy) >= player_card::CLICK_SLOP {
                self.card_moved = true;
                self.ui.touch_cancel(now);
            }
            if self.card_moved {
                self.card_motion.drag_to(x - sx, y - sy, now / 1000.0);
                self.sync();
            }
            return;
        }
        if self.vol_drag {
            self.volume_at(y, now);
            return;
        }
        if let Some(mut press) = self.bar_press {
            let step = press.moved(x, y, self.vm.transport().position, &self.film_bar());
            self.bar_press = Some(press);
            match step {
                Step::None => {}
                Step::Begin(at) => {
                    self.send(PlayerIntent::ScrubStart, now);
                    self.send(PlayerIntent::ScrubMove(at), now);
                }
                Step::Move(at) => self.send(PlayerIntent::ScrubMove(at), now),
            }
            return;
        }
        if self.scrub {
            let at = self.pos_at(x);
            self.send(PlayerIntent::ScrubMove(at), now);
            return;
        }
        if let Some(hold) = &self.step_hold
            && !hold.fired
            && self.stepper_at(x, y) != Some(hold.act)
        {
            self.step_hold = None;
        }
        if self.held {
            // The hold runs: the pointer may wander (no window drag, no tap); the release ends it.
            self.ui.touch_move(x, y, now);
            let _ = self.drain(now);
            return;
        }
        if let Some((dx, dy)) = self.down {
            if (x - dx).hypot(y - dy) > WINDOW_DRAG_SLOP {
                self.hold_arm = None;
            }
            self.moved |= (x - dx).abs() > 10.0 || (y - dy).abs() > 10.0;
            // The window moves by its background, like the Mac's: a drag that started on nothing (no control, no layer
            // card) hands the press to the window manager. It is no tap any more.
            if self.desk() && (x - dx).hypot(y - dy) > WINDOW_DRAG_SLOP && self.ui.touch_is_bare() {
                self.down = None;
                self.ui.touch_cancel(now);
                self.window_drag = true;
                return;
            }
        }
        self.ui.touch_move(x, y, now);
        let _ = self.drain(now);
    }

    /// Whether the last drag asks the host to move the window (read once).
    pub fn take_window_drag(&mut self) -> bool {
        std::mem::take(&mut self.window_drag)
    }

    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        if let Some((sx, sy)) = self.card_drag.take() {
            if std::mem::take(&mut self.card_moved) {
                // Far or fast enough the card is gone and the credits stay, else it springs back.
                if self.card_motion.release(x - sx, y - sy, now / 1000.0) {
                    self.send(PlayerIntent::Back2, now);
                }
                self.sync();
            } else {
                self.ui.touch_up(x, y, now);
                let _ = self.drain(now);
            }
            return;
        }
        if self.vol_drag {
            self.vol_drag = false;
            self.volume_at(y, now);
            self.persist_volume();
            return;
        }
        if let Some(press) = self.bar_press.take() {
            let (left, _) = bar_span(&self.env, self.time_w);
            if let Some(at) = press.up(x, left, &self.film_bar()) {
                if !press.along() {
                    self.send(PlayerIntent::ScrubStart, now);
                }
                self.send(PlayerIntent::ScrubEnd(at), now);
            }
            return;
        }
        if std::mem::take(&mut self.scrub) {
            let at = self.pos_at(x);
            self.send(PlayerIntent::ScrubEnd(at), now);
            return;
        }
        let held = self.held;
        let stepped = self.step_hold.as_ref().is_some_and(|h| h.fired);
        self.hold_end(now);
        if stepped {
            // The button has counted while it was held: letting go is not one more press.
            self.down = None;
            self.ui.touch_cancel(now);
            return;
        }
        self.ui.touch_up(x, y, now);
        let taken = self.drain(now);
        if held {
            // The release of a hold is no click: no controls, and it does not count toward a double click.
            self.down = None;
            self.click_at = None;
            return;
        }
        if taken == 0 && !self.moved && self.down.take().is_some() {
            self.bare_tap(x, y, now);
        }
    }

    /// Whether a pointer at (x, y) is on the next-episode card.
    fn card_hit(&self, x: f32, y: f32) -> bool {
        if self.pm.is_some()
            || !self.desk()
            || self.card_motion.turning()
            || !matches!(self.vm.offer().view, OfferView::Card { .. })
        {
            return false;
        }
        let look = self.card_motion.look(self.cur_s, self.env.reduce_motion);
        let r = player_card::card_rect(
            self.env.size.w,
            self.env.size.h,
            metrics(&self.env).edge,
            xray_countdown_bottom(&self.env, self.xray_reveal.value),
            &look,
        );
        look.shown && player_card::inside(r, x, y)
    }

    /// A tap on the bare picture: the middle zone where the pause button sits pauses, the halves toggle and seek.
    fn bare_tap(&mut self, x: f32, y: f32, now: f64) {
        let c = self.vm.controls();
        if c.layer.is_some()
            || self.vm.transport().failure.is_some()
            || self.live_failure().is_some()
        {
            return;
        }
        if self.desk() {
            // The Mac: a click shows the controls, a double-click toggles real fullscreen.
            let s = now / 1000.0;
            if self.click_at.is_some_and(|t| s - t < 0.4) {
                self.click_at = None;
                self.fs_request = true;
            } else {
                self.click_at = Some(s);
                self.send(PlayerIntent::WakeControls, now);
            }
            return;
        }
        let (w, h) = (self.env.size.w, self.env.size.h);
        if (x - w / 2.0).abs() <= 54.0 && (y - h / 2.0).abs() <= 66.0 {
            self.send(PlayerIntent::TogglePlay, now);
        } else {
            self.tap_area(if x < w / 2.0 { -1 } else { 1 }, now);
        }
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.hold_end(now);
        if self.card_drag.take().is_some() && std::mem::take(&mut self.card_moved) {
            let _ = self.card_motion.release(0.0, 0.0, now / 1000.0);
        }
        let dragged = self.bar_press.take().is_some_and(|p| p.along());
        if std::mem::take(&mut self.scrub) || dragged {
            let pos = self.vm.transport().position;
            self.send(PlayerIntent::ScrubEnd(pos), now);
        }
        self.ui.touch_cancel(now);
    }

    /// A pinch finished with this magnification (the shell's multi-touch seam): out fills, in fits.
    pub fn pinch(&mut self, magnification: f64, now: f64) {
        if self.vm.controls().layer.is_some() {
            return;
        }
        if magnification > PINCH_IN && !self.fill {
            self.set_fill(true, now);
        } else if magnification < PINCH_OUT && self.fill {
            self.set_fill(false, now);
        }
    }

    fn set_fill(&mut self, on: bool, now: f64) {
        self.send(PlayerIntent::Fill(on), now);
    }

    /// Every way to the picture format (menu, key, pinch) ends here: the screen draws in it and the next title starts in it.
    fn keep_picture(&mut self, mode: PictureMode) {
        self.fill = mode == PictureMode::Fill;
        if let Some(store) = &self.store
            && picture_from_store(store) != mode
        {
            crate::store::set_logged(store.as_ref(), "bildformat", Value::Str(mode.key().into()));
        }
    }

    fn tap_area(&mut self, bearing: i32, now: f64) {
        let s = now / 1000.0;
        let window = if self.chain { CHAIN_TAP } else { DOUBLE_TAP };
        if let Some((before, page)) = self.last_tap
            && page == bearing
            && s - before < window
        {
            self.last_tap = Some((s, bearing));
            self.chain = true;
            self.send(
                if bearing < 0 {
                    PlayerIntent::Back
                } else {
                    PlayerIntent::Forward
                },
                now,
            );
            return;
        }
        self.last_tap = Some((s, bearing));
        self.chain = false;
        self.send(PlayerIntent::ToggleControls, now);
    }

    fn drain(&mut self, now: f64) -> usize {
        let events = self.ui.take_events();
        let mut taps = 0;
        for ev in events {
            match ev {
                UiEvent::Tap(a) => {
                    taps += 1;
                    self.action(a, now);
                }
                UiEvent::Secondary { action, x, y } => self.open_episode_menu(&action, x, y),
                UiEvent::LongPress(action) => self.open_episode_menu_at_row(&action),
                _ => {}
            }
        }
        taps
    }

    /// A right click on a card of the episodes layer.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let took = self.ui.secondary_click(x, y, now);
        self.drain(now);
        self.sync();
        took
    }

    /// The tile of an episode card for the shared menu: only what its entries read.
    fn card_tile(card: &EpisodeCardData) -> swiftly_vm::Tile {
        swiftly_vm::Tile {
            id: card.id.clone(),
            row_key: card.id.clone(),
            title: card.title.clone(),
            subtitle: None,
            progress: card.progress,
            image: None,
            badges: if card.watched {
                vec![swiftly_vm::Badge::Watched]
            } else {
                Vec::new()
            },
            remaining: None,
            facts: swiftly_vm::TileFacts {
                kind: Some("Episode".to_owned()),
                ..swiftly_vm::TileFacts::default()
            },
        }
    }

    /// The menu context in the player: the Mac's `inPlayer` leaves only the watched marks.
    fn episode_menu_cx() -> crate::tile_menu::Cx {
        crate::tile_menu::Cx {
            host: swiftly_vm::MenuContext {
                in_player: true,
                ..swiftly_vm::MenuContext::default()
            },
            favourite: false,
        }
    }

    /// Opens the tile menu of card `epmenu:{i}` at the pointer.
    fn open_episode_menu(&mut self, a: &Action, x: f32, y: f32) {
        let Some(i) =
            (0..self.ep_cards.len()).find(|i| *a == Action::from(format!("epmenu:{i}").as_str()))
        else {
            return;
        };
        let tile = Self::card_tile(&self.ep_cards[i]);
        let rows = crate::tile_menu::pop_items(
            crate::home::Form::Desktop,
            &Self::episode_menu_cx(),
            Some(&tile),
        );
        if rows.is_empty() {
            return;
        }
        self.menu_c.open(
            rows,
            Anchor::Pointer(swiftly_layout::Point::new(x, y)),
            0.0,
            false,
        );
        self.log.push(format!("epmenu open {}", tile.id));
        self.ep_menu = Some(i);
    }

    /// Opens the tile menu of the episode row `action` (`epmenu:{card}`) below the row's top left corner: a long press
    /// or the menu key has no pointer position.
    fn open_episode_menu_at_row(&mut self, action: &Action) {
        let Some((_, page)) = self.pm_page() else {
            return;
        };
        let Some(&(act, _)) = page
            .episode_of
            .iter()
            .find(|&&(_, card)| *action == Action::from(format!("epmenu:{card}").as_str()))
        else {
            return;
        };
        if let Some(f) = self.ui.frame_of(format!("pm:{act}").as_str()) {
            self.open_episode_menu(action, f[0] + 24.0, f[1] + f[3] * 0.5);
        }
    }

    /// A pick `tmenu:{n}` of the card menu: the watched mark goes to the server and the card follows.
    fn episode_menu_pick(&mut self, a: &Action) -> bool {
        let Some(i) = self.ep_menu else {
            return false;
        };
        let Some(card) = self.ep_cards.get(i) else {
            return false;
        };
        let (cx, tile) = (Self::episode_menu_cx(), Self::card_tile(card));
        let entries = crate::tile_menu::entries(crate::home::Form::Desktop, &cx, Some(&tile));
        let Some((_, entry)) = entries
            .into_iter()
            .enumerate()
            .find(|(n, _)| *a == Action::from(format!("tmenu:{n}").as_str()))
        else {
            return false;
        };
        self.ep_menu = None;
        let on = matches!(entry, crate::tile_menu::Entry::Watched);
        self.log.push(format!("epmenu {entry:?} {}", tile.id));
        let _ = crate::tile_menu::run(&entry, &tile, &cx);
        // The card shows the new state at once, like the Mac's reload of the season after the write.
        if let Some(card) = self.ep_cards.get_mut(i) {
            card.watched = on;
            if on {
                card.progress = None;
            }
        }
        true
    }

    fn action(&mut self, a: Action, now: f64) {
        let is = |s: &str| a == Action::from(s);
        // Any tap that reaches the screen while a menu is up is a choice or a click outside: the menu closes either way.
        self.menu_c.close();
        if a == popover::DISMISS {
            self.ep_menu = None;
            self.sync();
            return;
        }
        if self.episode_menu_pick(&a) {
            self.sync();
            return;
        }
        self.ep_menu = None;
        if is("tap:-1") {
            self.tap_area(-1, now);
        } else if is("tap:1") {
            self.tap_area(1, now);
        } else if is("toggle") || is("toggle-btn") {
            self.send(PlayerIntent::TogglePlay, now);
        } else if is("back") {
            self.send(PlayerIntent::Back, now);
        } else if is("fwd") {
            self.send(PlayerIntent::Forward, now);
        } else if is("search:open") {
            self.open_search();
        } else if self.search_action(&a) {
        } else if let Some(n) = self
            .pm_page()
            .and_then(|(_, pg)| (0..pg.actions.len()).find(|i| is(&format!("pm:{i}"))))
        {
            self.pm_press(n, now);
        } else if is("xray") {
            if self.pm.is_some() { self.send(PlayerIntent::Layer(None), now); }
            self.xray_open = !self.xray_open;
            if !self.xray_open { self.xray_scan_confirm = None; self.xray_mode_choice = None; self.xray_seen_scene = false; }
            if self.xray_open {
                // Raising the tray must not act as a dismissal of a running next-episode card.
                self.send(PlayerIntent::WakeControlsBeside, now);
                // A later reopening may discover a manually queued revision without
                // continuously checking a completed timeline or an unsupported 404.
                if (self.scene_cast.is_some() || self.xray_supported) && self.cur_s - self.xray_last_probe >= 120.0 {
                    self.probe_current_scene();
                }
            }
        } else if is("xray-scan") {
            if self.xray_open && self.scan_offer_available() {
                self.xray_scan_confirm = self.xray_scan_offer.clone();
            }
        } else if is("xray-scan-confirm") {
            self.confirm_scene_scan();
        } else if is("xray-scan-cancel") {
            self.xray_scan_confirm = None;
        } else if is("xray-mode-full") {
            self.xray_guest_wait=None; self.xray_guest_open=None;
            if !self.xray_full_people.is_empty() { self.xray_mode_choice = Some(true); self.xray_full_mode = true; }
        } else if is("xray-mode-scene") {
            self.xray_guest_wait=None; self.xray_guest_open=None;
            if self.scene_cast.is_some() || self.xray_preparing || self.xray_supported {
                self.xray_mode_choice = Some(false); self.xray_full_mode = false;
            }
        } else if let Some(person) = self.xray_person_hits.iter().find(|person|
            is(&format!("xray-person:{}", person.id))).cloned() {
            if self.xray_open && !self.vm.controls().scrubbing {
                // The hit is tied to a stable authenticated person id, not a mutable scene-card index.
                self.xray_guest_wait=None; self.xray_guest_open=None;
                self.xray_person_request = Some(person);
            }
        } else if let Some(tap)=self.xray_guest_hits.iter().find(|tap|
            is(&format!("xray-guest:{}",tap.target.action_key()))).cloned() {
            self.start_guest_profile(tap,now);
        } else if is("xray-tray") {
            // A tap on glass is not a tap on the video beneath it.
        } else if is("tracks") {
            self.xray_open = false;
            self.pm_toggle(crate::player_menu_box::Half::Tracks, now);
        } else if is("settings") {
            self.xray_open = false;
            self.pm_toggle(crate::player_menu_box::Half::Settings, now);
        } else if is("channels") {
            self.toggle_channels();
        } else if let Some(i) = self
            .live_shell
            .as_ref()
            .and_then(|l| (0..l.channels.len()).find(|i| is(&format!("chan:{i}"))))
        {
            self.pick_channel(i);
        } else if is("live-retry") {
            self.live_ask = Some(crate::live_tv::LiveAsk::Retry);
        } else if is("live-end-other") {
            let other = self.live_failure().and_then(|f| f.end_other.clone());
            self.live_ask = other.map(crate::live_tv::LiveAsk::EndOther);
        } else if is("folgen") {
            self.xray_open = false;
            self.pm_toggle(crate::player_menu_box::Half::Folgen, now);
        } else if is("handover")
            && !self.p_targets().is_empty()
            && Form::of(self.env.idiom) != Form::Tv
        {
            self.pm_toggle(crate::player_menu_box::Half::Handoff, now);
        } else if is("chapters") {
            self.send(PlayerIntent::Layer(Some(PlayerLayer::Chapters)), now);
        } else if let Some(i) = (0..self.chapters.len()).find(|i| is(&format!("chapter:{i}"))) {
            self.send(PlayerIntent::JumpToChapter(i), now);
        } else if is("layer-close") {
            self.send(PlayerIntent::Layer(None), now);
        } else if is("close") || is("fail-close") || is("fail-quiet") {
            self.send(PlayerIntent::Close, now);
        } else if is("retry") {
            self.send(PlayerIntent::Retry, now);
        } else if is("offer-x") {
            // The X of the skip button: the countdown stops, nothing is skipped (Back closes the offer first).
            self.send(PlayerIntent::Back2, now);
        } else if is("offer") {
            self.send(PlayerIntent::PressOffering, now);
        } else if is("card-end") {
            self.send(PlayerIntent::Back2, now);
        } else if is("card-play") {
            self.send(PlayerIntent::PressCard, now);
        } else if is("fullscreen") {
            self.fs_request = true;
        } else if is("mute") {
            self.toggle_mute(now);
        } else if let Some(i) = (0..self.ep_seasons.len()).find(|i| is(&format!("season:{i}"))) {
            self.season = i;
            self.load_cards();
        } else if is("handover") {
            self.open_handover();
        } else if let Some(i) = (0..self.p_targets().len()).find(|i| is(&format!("handover:{i}"))) {
            self.start_hand_over(i, now);
        } else if is("group-error") {
            if let Some(hub) = &self.together {
                hub.dismiss_error();
            }
            self.error_gone = true;
        } else if is("group-leave") {
            self.leave_group(now);
        } else if is("tech:0") || is("tech:1") {
            self.set_tech_kept(is("tech:1"));
        } else if is("fill") || is("fill:0") || is("fill:1") {
            let on = if is("fill") { !self.fill } else { is("fill:1") };
            self.set_fill(on, now);
        } else {
            self.action_keyed(a, now);
        }
        self.sync();
    }

    /// The devices the film can go to: the account's (live) or the demo's one TV.
    fn p_targets(&self) -> Vec<(String, String)> {
        // Live TV: only a channel the core lets go has somewhere to go.
        if self
            .live_shell
            .as_ref()
            .is_some_and(|l| l.handover.is_none())
        {
            return Vec::new();
        }
        if self.together.is_some() {
            self.view
                .targets
                .iter()
                .map(|t| (t.device_id.clone(), t.name.clone()))
                .collect()
        } else if self.demo_targets {
            vec![("demo-tv".to_owned(), DEMO_TARGET.to_owned())]
        } else {
            Vec::new()
        }
    }

    /// The kind of each device of `p_targets`, in the same order (the hand-over menu's icons).
    fn p_kinds(&self) -> Vec<swiftly_playback::takeover::DevicesKind> {
        use swiftly_playback::takeover::DevicesKind;
        if self.together.is_some() {
            self.view.targets.iter().map(|t| t.kind).collect()
        } else {
            vec![DevicesKind::Tv; self.p_targets().len()]
        }
    }

    /// The hand-over button is there: devices to send to, and not in a group (the group watches here, handing
    /// over would leave it without a word).
    fn handover_on(&self) -> bool {
        !(self.shared && self.view.group.is_some()) && !self.p_targets().is_empty()
    }

    /// The optional rail buttons now (the volume compartment sits left of them).
    fn rail_extras(&self) -> RailExtras {
        RailExtras {
            chapters: !self.chapters.is_empty(),
            episodes: self.has_episodes,
            handover: self.handover_on(),
        }
    }

    /// The text of the group's error strip while it is up (4 s, or until tapped).
    fn group_error_text(&self) -> Option<String> {
        let (_, at) = self.error_seen?;
        let (_, text) = self.view.error.as_ref()?;
        let stays = if self.desk() {
            swiftly_ui::components::toast_ms(text) / 1000.0
        } else {
            ERROR_SECONDS
        };
        (!self.error_gone && self.cur_s - at < stays).then(|| text.clone())
    }

    /// The player's state as the group's session reads it.
    fn group_view(&self) -> swiftly_sync::PlayerView {
        let t = self.vm.transport();
        swiftly_sync::PlayerView {
            title: self.ids.as_ref().map(|i| i.0.clone()).unwrap_or_default(),
            ready: t.picture_shown && !self.switching(),
            spot: t.position,
        }
    }

    /// Hands the player the hub of the account. When the group watches this title, the player joins in: its buttons
    /// become requests and the group's steps move it (`sharedAn`).
    pub fn attach_together(&mut self, hub: Arc<crate::together::Hub>, item_id: &str) {
        self.ids.get_or_insert_with(|| (item_id.to_owned(), None));
        self.view = hub.view();
        hub.player_open(true);
        if self.view.group.is_some() && hub.group_title().as_deref() == Some(item_id) {
            self.shared = true;
            self.vm
                .set_group(Some(Arc::clone(&hub) as Arc<dyn swiftly_vm::GroupHook>));
            hub.player_attached(self.group_view());
        }
        self.together = Some(hub);
        self.sync();
    }

    /// Live TV gets the hub for the devices of "Übergeben an …" only: a channel is no title of a group.
    pub fn attach_devices(&mut self, hub: Arc<crate::together::Hub>) {
        self.view = hub.view();
        hub.player_open(true);
        self.together = Some(hub);
        self.sync();
    }

    /// Is the player in the group right now?
    pub fn in_group(&self) -> bool {
        self.shared && self.view.group.is_some()
    }

    /// The title and the episode line the header shows.
    pub fn head(&self) -> &(String, String) {
        &self.head
    }

    /// The still frame of the video, at most 1280 wide: a box one step off the one the GPU path asks for, so libmpv
    /// renders the picture that stands (a paused engine has no "new" frame, a different size makes it render).
    fn grab_still(&self) -> Option<crate::together_ui::ExitStill> {
        let (engine, _) = self.live.as_ref()?;
        let mut got = None;
        for (w, h) in [(1278_u32, 718_u32), (1100, 618)] {
            engine.frame(w, h, &mut |fw, fh, rgba| {
                if fw > 0 && fh > 0 && rgba.len() == fw as usize * fh as usize * 4 {
                    got = Some(crate::together_ui::ExitStill {
                        w: fw,
                        h: fh,
                        rgba: Arc::new(rgba.to_vec()),
                    });
                }
            });
            if got.is_some() {
                break;
            }
        }
        got
    }

    /// The grabbed still, once (the suite hands it to the exit card).
    pub fn take_exit_still(&mut self) -> Option<crate::together_ui::ExitStill> {
        self.exit_still.take()
    }

    /// The device the picture leaves for after a hand-over or a takeover, once the player closed.
    pub fn taken_to(&self) -> Option<&str> {
        self.taken_to.as_deref()
    }

    /// Once per frame: reads the group, tells it how this player stands, times the error strip.
    fn together_tick(&mut self, s: f64) {
        let Some(hub) = self.together.clone() else {
            return;
        };
        let was = self.view.group.is_some();
        self.view = hub.view();
        if self.shared {
            if was && self.view.group.is_none() {
                // The group is gone (left from the sheet, or it ended): the buttons are the player's own again.
                self.shared = false;
                self.vm.set_group(None);
            } else {
                hub.player_update(self.group_view());
                if s - self.last_group_tick >= 0.5 {
                    self.last_group_tick = s;
                    hub.player_tick();
                }
            }
        }
        match (&self.view.error, self.error_seen) {
            (Some((n, _)), seen) if seen.map(|e| e.0) != Some(*n) => {
                self.error_seen = Some((*n, s));
                self.error_gone = false;
            }
            _ => {}
        }
    }

    /// One thing the hub has for this player (the suite hands it over once per frame).
    pub fn hub_event(&mut self, event: crate::together::HubEvent, now: f64) {
        use crate::together::HubEvent as E;
        use swiftly_sync::{PlayerAction as A, RemoteCommand as C};
        match event {
            E::Step { action, .. } => self.send(
                match action {
                    A::Proceed => PlayerIntent::EnginePlay,
                    A::Halt => PlayerIntent::EnginePause,
                    A::Jump(to) => PlayerIntent::EngineSeek(to),
                },
                now,
            ),
            E::Command(c) => {
                let running = self.vm.transport().running;
                let group = self.in_group();
                match c {
                    // In a group a pause or a resume is a request, never a direct stop of the picture.
                    C::Pause if group => {
                        if running {
                            self.send(PlayerIntent::TogglePlay, now);
                        }
                    }
                    C::Proceed if group => {
                        if !running {
                            self.send(PlayerIntent::TogglePlay, now);
                        }
                    }
                    C::Pause => self.send(PlayerIntent::EnginePause, now),
                    C::Proceed => self.send(PlayerIntent::EnginePlay, now),
                    C::Toggle => self.send(PlayerIntent::TogglePlay, now),
                    C::Stop => self.send(PlayerIntent::Close, now),
                    C::JumpOn(to) => self.send(PlayerIntent::SeekTo(to), now),
                    C::Forward => self.send(PlayerIntent::Forward, now),
                    C::Back => self.send(PlayerIntent::Back, now),
                    C::Next => self.send(PlayerIntent::NextEpisode, now),
                    C::Previous => {}
                }
                self.send(PlayerIntent::WakeControls, now);
            }
            // A channel left for the other device: the player closes, without the card a film leaves with
            // (`LiveStore.handOver`).
            E::HandedOver { .. } if self.live_shell.is_some() => {
                self.handover_ran = None;
                self.send(PlayerIntent::Close, now);
            }
            E::TakenOver { device } | E::HandedOver { device } => {
                // The picture stands paused here; grab it before the engine is closed (`area.stillImage`).
                self.exit_still = self.grab_still();
                self.taken_to = Some(device);
                self.handover_ran = None;
                self.send(PlayerIntent::Close, now);
            }
            E::HandOverFailed { .. } => {
                if self.handover_ran.take() == Some(true) {
                    self.send(PlayerIntent::EnginePlay, now);
                }
            }
            E::LoadTitle { .. } | E::Play(_) | E::StartHere { .. } | E::SteerRefused { .. } => {}
        }
        self.sync();
    }

    /// "Übergeben an <device>": pauses here so the other device does not start behind, then sends the title at this
    /// position with these tracks. If the device does not take it, the film plays on here.
    fn start_hand_over(&mut self, i: usize, now: f64) {
        let targets = self.p_targets();
        let Some((device_id, name)) = targets.get(i).cloned() else {
            return;
        };
        if let Some(order) = self.channel_order(&device_id) {
            // The channel plays on here until the other device has it.
            if let (Some(hub), None) = (self.together.clone(), self.handover_ran) {
                self.handover_ran = Some(false);
                hub.hand_over(order);
            }
            return;
        }
        let (Some(hub), Some((item_id, source_id))) = (self.together.clone(), self.ids.clone())
        else {
            self.log.push(format!("handover:{name}"));
            return;
        };
        if self.handover_ran.is_some() {
            return;
        }
        let t = self.vm.transport();
        self.handover_ran = Some(t.running);
        let tracks = self.vm.tracks();
        let audio = tracks.audio.iter().find(|r| r.selected).map(|r| r.index);
        let subtitle = if tracks.subtitles_off {
            Some(-1)
        } else {
            tracks
                .subtitles
                .iter()
                .find(|r| r.selected)
                .map(|r| r.index)
        };
        self.send(PlayerIntent::EnginePause, now);
        hub.hand_over(crate::together::HandOver {
            device_id,
            item_id,
            position: t.position,
            source_id,
            audio,
            subtitle,
        });
    }

    /// The channel on air as the order for `device_id`: only its id, the other device tunes it itself. `None` for a film.
    fn channel_order(&self, device_id: &str) -> Option<crate::together::HandOver> {
        Some(crate::together::HandOver {
            device_id: device_id.to_owned(),
            item_id: self.live_shell.as_ref()?.handover.clone()?,
            position: 0.0,
            source_id: None,
            audio: None,
            subtitle: None,
        })
    }

    /// "Gruppe verlassen": the player goes on alone.
    fn leave_group(&mut self, now: f64) {
        if let Some(hub) = &self.together {
            hub.leave();
        }
        self.shared = false;
        self.vm.set_group(None);
        self.send(PlayerIntent::Layer(None), now);
    }

    /// The season list as a dropdown right under the "Staffel N" button of the Folgen strip (the Mac's `menuAnchor(.seasons)`).
    fn open_season_dropdown(&mut self, act: usize) {
        let Some([x, y, w, h]) = self.ui.frame_of(format!("pm:{act}").as_str()) else {
            return;
        };
        let menus = self.vm.menus(&self.menu_inputs());
        let entries: Vec<MenuEntry> = menus
            .episodes
            .seasons
            .iter()
            .enumerate()
            .map(|(i, c)| {
                MenuEntry::Item(
                    MenuItem::new(
                        format!("season:{i}").as_str(),
                        crate::player_menu_box::words(&c.label),
                    )
                    .checked(c.selected),
                )
            })
            .collect();
        // The box is the player's own (`season_box`): it hangs from the button's lower right corner.
        self.menu_c.open_boxed(
            entries,
            swiftly_l10n::tr("Staffel"),
            swiftly_layout::Point::new(x + w, y + h),
        );
    }

    /// The handover menu under its rail button (`Menu` in `PS:703`): the entries are the devices that can take over.
    fn open_handover(&mut self) {
        let m = metrics(&self.env);
        let right = self.env.size.w - (m.edge - (m.button - m.glyph) / 2.0);
        let button = if self.desk() {
            // Catalyst: the first of the three circles (hand over, full screen, X).
            swiftly_layout::Rect::new(
                self.env.size.w - m.edge - 3.0 * m.button - 2.0 * CAP_GAP,
                m.rail_top,
                m.button,
                m.button,
            )
        } else {
            swiftly_layout::Rect::new(right - 2.0 * m.button - 2.0, m.rail_top, m.button, m.button)
        };
        let mut entries = vec![MenuEntry::Item(
            MenuItem::new("handover-title", swiftly_l10n::tr("Übergeben an …")).disabled(),
        )];
        entries.extend(self.p_targets().iter().enumerate().map(|(i, (_, name))| {
            MenuEntry::Item(MenuItem::new(format!("handover:{i}").as_str(), name))
        }));
        self.menu_c.open(
            entries,
            Anchor::Button(button),
            swiftly_ui::feel::DROPDOWN_WIDTH,
            false,
        );
    }

    /// What the core's menus need from the host (the group, the stored subtitle look, the seasons, the devices).
    fn menu_inputs(&self) -> swiftly_vm::MenuInputs {
        let group = self
            .view
            .group
            .clone()
            .filter(|_| self.shared)
            .map(|(name, _)| swiftly_vm::GroupInfo {
                name,
                members: self
                    .view
                    .participants
                    .iter()
                    .map(|n| swiftly_vm::GroupMember {
                        name: n.clone(),
                        me: false,
                        status: swiftly_vm::MemberStatus::Watching,
                    })
                    .collect(),
            });
        swiftly_vm::MenuInputs {
            language: menu_language(),
            tech_badge: self.tech,
            group,
            look: self.stored_look(),
            seasons: self
                .ep_seasons
                .iter()
                .map(|r| swiftly_vm::SeasonRow {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    number: r.number,
                })
                .collect(),
            shown_season: self.ep_seasons.get(self.season).map(|r| r.id.clone()),
            handoff: swiftly_vm::HandoffInput::Devices(
                self.p_targets()
                    .into_iter()
                    .zip(self.p_kinds())
                    .map(|((id, name), kind)| swiftly_vm::HandoffDevice {
                        id,
                        name,
                        kind,
                        detail: None,
                    })
                    .collect(),
            ),
            system: swiftly_vm::MenuSystem::Desktop,
        }
    }

    fn stored_look(&self) -> swiftly_support::subtitle::SubtitleLook {
        let stored = match self.store.as_ref().and_then(|s| s.get("utAussehen")) {
            Some(Value::Data(d)) => Some(d),
            _ => None,
        };
        swiftly_support::subtitle::SubtitleLook::read(stored.as_deref())
    }

    /// The open box and its rows from the core's menus.
    fn pm_page(&self) -> Option<(crate::player_menu_box::Pm, crate::player_menu_box::Page)> {
        let pm = self.pm.clone()?;
        let menus = self.vm.menus(&self.menu_inputs());
        // A channel has no quality row; the switch of the technical overlay sits behind it, so it gets a page of its own.
        // The desktop box keeps to the Mac's, which has none.
        let menus = if self.desk() {
            menus
        } else {
            menus.with_badge_page()
        };
        let offered = !self.downloaded
            && self
                .planner
                .as_ref()
                .is_some_and(|planner| planner.offers_subtitle_search());
        let panel = crate::player_menu_box::Panel {
            cards: &self.ep_cards,
            current: self.current_card(),
            chapters: &self.vm.chapters(),
            time: play_time,
        };
        let mut page = crate::player_menu_box::page_for(
            &menus,
            pm.level,
            pm.from,
            offered,
            &panel,
            self.desk(),
        );
        // u1-9: "noch 14 Min." under the minutes. The core's deadline against the clock, worded by the core; the box is
        // built on every frame, so there is no timer of its own here.
        if pm.level == swiftly_vm::MenuLevel::Sleep
            && let Some(text) = self
                .vm
                .controls()
                .sleep_deadline_ms
                .and_then(|d| swiftly_vm::sleep_remaining_text(d, now_unix_ms()))
        {
            page.items.push(crate::player_menu_box::Item::Note(text));
            if let Some((_, end)) = &mut page.columns {
                *end += 1;
            }
        }
        Some((pm, page))
    }

    /// A capsule button: opens its menu, closes it when it is the open one, switches in place from another one.
    fn pm_toggle(&mut self, from: crate::player_menu_box::Half, now: f64) {
        self.xray_open = false;
        use crate::player_menu_box::{Half, Pm};
        if self.pm.as_ref().is_some_and(|p| p.from == from) {
            self.send(PlayerIntent::Layer(None), now);
            return;
        }
        self.channels_open = false;
        // The list of devices is read again each time the menu opens.
        if from == Half::Handoff
            && let Some(hub) = &self.together
        {
            hub.poll_now();
        }
        let (layer, level) = match from {
            Half::Tracks => (PlayerLayer::Tracks, from.first_level()),
            // A film has chapters only: its box opens on the Kapitel tab.
            Half::Folgen if !self.has_episodes => (
                PlayerLayer::Chapters,
                swiftly_vm::MenuLevel::Episodes(swiftly_vm::PanelTab::Chapters),
            ),
            Half::Folgen => (PlayerLayer::Episodes, from.first_level()),
            _ => (PlayerLayer::Settings, from.first_level()),
        };
        self.pm = Some(Pm {
            from,
            level,
            hl: None,
        });
        self.send(PlayerIntent::Layer(Some(layer)), now);
    }

    /// The first action of the open box that `is` accepts, as [`PlayerScreen::menu_press`] takes it (tests).
    pub fn menu_action(&self, is: impl Fn(&swiftly_vm::MenuAction) -> bool) -> Option<usize> {
        self.pm_page()?.1.actions.iter().position(is)
    }

    /// Presses that action as its row does (tests).
    pub fn menu_press(&mut self, act: usize, now: f64) {
        self.pm_press(act, now);
    }

    /// A row of the box was pressed (mouse, or Return on the highlighted one).
    fn pm_press(&mut self, n: usize, now: f64) {
        use swiftly_vm::MenuAction;
        let Some((_, page)) = self.pm_page() else {
            return;
        };
        let Some(action) = page.actions.get(n).cloned() else {
            return;
        };
        if let Some(&(_, card)) = page.episode_of.iter().find(|(a, _)| *a == n) {
            if let Some(d) = self.ep_cards.get(card).cloned() {
                self.start_episode(&d, now);
            }
            self.sync();
            return;
        }
        match action {
            MenuAction::SelectSeason(id) => {
                if let Some(i) = self.ep_seasons.iter().position(|r| r.id == id) {
                    self.season = i;
                    self.load_cards();
                }
                if let Some(pm) = self.pm.as_mut() {
                    pm.level = swiftly_vm::MenuLevel::Episodes(swiftly_vm::PanelTab::Episodes);
                    pm.hl = None;
                }
            }
            MenuAction::Player(intent) => self.send(intent, now),
            MenuAction::Open(swiftly_vm::MenuLevel::Seasons) if self.desk() => {
                self.open_season_dropdown(n);
            }
            MenuAction::Open(level) => {
                if let Some(pm) = self.pm.as_mut() {
                    pm.level = level;
                    pm.hl = None;
                }
            }
            MenuAction::Look(look) => {
                if let Some(store) = &self.store {
                    crate::store::set_logged(
                        store.as_ref(),
                        "utAussehen",
                        Value::Data(look.encoded()),
                    );
                }
                self.follow_subtitle_look(now * 1000.0 + 1_000_000.0);
            }
            MenuAction::TechBadge(on) => self.set_tech_kept(on),
            MenuAction::LeaveGroup => {
                self.leave_group(now);
                self.send(PlayerIntent::Layer(None), now);
            }
            MenuAction::SearchSubtitles => self.open_search(),
            MenuAction::ReportProblem => {
                // The sheet is the suite's (it needs the Seerr session); the player's box goes first.
                let at = self.vm.transport().position.max(0.0);
                crate::desk::request_report(&self.vm.spec().item_id.clone(), Some(at));
                self.send(PlayerIntent::Layer(None), now);
            }
            MenuAction::StartTogether => {
                // The create panel is the suite's (it needs the hub); the player's box goes first.
                let (title, line) = self.head.clone();
                let line = crate::together_ui::exit_line(&line);
                let what = if line.is_empty() {
                    title
                } else {
                    format!("{title} \u{b7} {line}")
                };
                crate::desk::request_together(&self.vm.spec().item_id.clone(), &what);
                self.send(PlayerIntent::Layer(None), now);
            }
            MenuAction::Handoff(id) => {
                if let Some(i) = self.p_targets().iter().position(|(t, _)| *t == id) {
                    self.send(PlayerIntent::Layer(None), now);
                    self.start_hand_over(i, now);
                }
            }
            _ => {}
        }
        self.sync();
    }

    /// Keys while the box is open: arrows move inside it, Return presses, Left goes up a level, Esc closes.
    fn pm_key(&mut self, key: PlayerKey, now: f64) -> bool {
        let Some((pm, page)) = self.pm_page() else {
            return false;
        };
        let strip = self.desk() && matches!(pm.level, swiftly_vm::MenuLevel::Episodes(_));
        let step = match key {
            PlayerKey::Right if strip => 1,
            PlayerKey::Left if strip => -1,
            PlayerKey::Down => 1,
            PlayerKey::Up => -1,
            PlayerKey::Escape => {
                self.back(now);
                return true;
            }
            PlayerKey::Enter => {
                if let Some(h) = pm.hl {
                    self.pm_press(h, now);
                }
                return true;
            }
            PlayerKey::Right => {
                if let Some(h) = pm.hl {
                    self.pm_press(h, now);
                }
                return true;
            }
            PlayerKey::Left => {
                if let Some(parent) = crate::player_menu_box::parent(pm.level, pm.from) {
                    if let Some(p) = self.pm.as_mut() {
                        p.level = parent;
                        p.hl = None;
                    }
                    self.sync();
                }
                return true;
            }
            PlayerKey::Char('t') | PlayerKey::Char('T') => {
                self.pm_toggle(crate::player_menu_box::Half::Tracks, now);
                return true;
            }
            PlayerKey::Context => {
                let card = pm
                    .hl
                    .and_then(|h| page.episode_of.iter().find(|(a, _)| *a == h));
                if let Some(&(_, card)) = card {
                    self.open_episode_menu_at_row(&Action::from(format!("epmenu:{card}").as_str()));
                    self.sync();
                }
                return true;
            }
            _ => return false,
        };
        let next = page.walk_from(pm.hl, step);
        if let Some(p) = self.pm.as_mut() {
            p.hl = next;
        }
        if (strip || page.columns.is_some())
            && let Some(n) = next
        {
            let tool = page
                .columns
                .is_some_and(|(_, first)| page.items[first..].iter().any(|it| it.act() == Some(n)));
            let key = if tool {
                "pm-tools".to_owned()
            } else {
                format!("pm-list-{:?}", pm.level)
            };
            let target = if matches!(
                page.actions.get(n),
                Some(swiftly_vm::MenuAction::SearchSubtitles)
            ) {
                "search:open".to_owned()
            } else {
                format!("pm:{n}")
            };
            if let Some([x, y, w, h]) = self.ui.frame_of(target.as_str())
                && let Some([vx, vy, vw, vh]) = self.ui.frame_of(key.as_str())
            {
                let (d, size, view) = if strip || tool {
                    (x - vx, w, vw)
                } else {
                    (y - vy, h, vh)
                };
                let delta = if d < 0.0 {
                    d
                } else {
                    (d + size - view).max(0.0)
                };
                if delta != 0.0 {
                    self.ui.scroll_key_by(key.as_str(), f64::from(delta), now);
                }
            }
        } else if let Some(h) = next.and_then(|h| page.item_of(h)) {
            let (y, hgt) = page.scroll_span(h);
            let key = format!("pm-list-{:?}", pm.level);
            if let Some((pos, _, view)) = self.ui.scroll_of(key.as_str()) {
                let (y, hgt, pos, view) = (f64::from(y), f64::from(hgt), pos, view);
                let delta = if y < pos {
                    y - pos
                } else if y + hgt > pos + view {
                    y + hgt - pos - view
                } else {
                    0.0
                };
                if delta != 0.0 {
                    self.ui.scroll_key_by(key.as_str(), delta, now);
                }
            }
        }
        self.sync();
        true
    }

    /// The box follows the core's layer: it exists exactly while the Tracks or Settings layer is open on a desktop.
    fn pm_follow_layer(&mut self) {
        use crate::player_menu_box::{Half, Pm};
        let layer = self.vm.controls().layer;
        let want = match layer {
            Some(PlayerLayer::Tracks) => Some(Half::Tracks),
            Some(PlayerLayer::Settings) => Some(Half::Settings),
            Some(PlayerLayer::Episodes | PlayerLayer::Chapters) => Some(Half::Folgen),
            _ => None,
        };
        let Some(want) = want else {
            self.pm = None;
            return;
        };
        // Handover keeps the Settings layer: its box stays while the layer is open.
        let fits = self
            .pm
            .as_ref()
            .is_some_and(|p| p.from == want || (want == Half::Settings && p.from == Half::Handoff));
        if !fits {
            let level = if layer == Some(PlayerLayer::Chapters) {
                swiftly_vm::MenuLevel::Episodes(swiftly_vm::PanelTab::Chapters)
            } else {
                want.first_level()
            };
            self.pm = Some(Pm {
                from: want,
                level,
                hl: None,
            });
        }
    }

    /// A key for the open menu.
    fn menu_key(&mut self, key: MenuKey, now: f64) {
        if let MenuOutcome::Activate(a) = self.menu_c.key(key, now) {
            self.action(a, now);
        }
        self.sync();
    }

    fn action_keyed(&mut self, a: Action, now: f64) {
        let tracks = self.vm.tracks();
        for t in &tracks.audio {
            if a == Action::from(format!("audio:{}", t.index).as_str()) {
                self.send(PlayerIntent::SelectAudio(t.index), now);
            }
        }
        for t in std::iter::once(-1).chain(tracks.subtitles.iter().map(|t| t.index)) {
            if a == Action::from(format!("sub:{t}").as_str()) {
                self.send(PlayerIntent::SelectSubtitle(t), now);
            }
        }
        // Speed and subtitle offset: the rows and their values are the core's (`PlayerVm::menu`).
        let menu = self.vm.menu(&menu_language());
        for r in &menu.speeds {
            if a == Action::from(format!("tempo:{}", r.value).as_str()) {
                self.send(PlayerIntent::Tempo(r.value), now);
            }
        }
        for s in &menu.offset_steps {
            if a == Action::from(format!("offset:{}", s.step_ms).as_str()) {
                self.send(PlayerIntent::SubtitleOffsetStep(s.step_ms), now);
            }
        }
        if a == Action::from("offset:reset") {
            self.send(PlayerIntent::SubtitleOffsetReset, now);
        }
        for m in std::iter::once(0).chain(SLEEP_CHOICES) {
            if a == Action::from(format!("sleep:{m}").as_str()) {
                self.send(PlayerIntent::Sleep((m > 0).then_some(m)), now);
            }
        }
        for (i, card) in self.ep_cards.clone().iter().enumerate() {
            if a == Action::from(format!("episode:{i}").as_str()) {
                self.start_episode(card, now);
            }
        }
        if a == Action::from("quality:dp") {
            self.send(PlayerIntent::Quality(None), now);
        }
        for q in QUALITY_CAPS {
            if a == Action::from(format!("quality:{q}").as_str()) {
                self.send(PlayerIntent::Quality(Some(q)), now);
            }
        }
        for (tag, sub) in [("audio", false), ("sub", true)] {
            if a == Action::from(format!("delay:{tag}:0").as_str()) {
                let zero = Delay::from_milliseconds(0);
                self.send(
                    if sub {
                        PlayerIntent::SubtitleDelay(zero)
                    } else {
                        PlayerIntent::AudioDelay(zero)
                    },
                    now,
                );
            }
        }
        for (tag, sub, ms) in [
            ("audio", false, tracks.audio_delay_ms),
            ("sub", true, tracks.subtitle_delay_ms),
        ] {
            for (sign, bearing) in [("-", -1_i64), ("+", 1)] {
                if a == Action::from(format!("delay:{tag}:{sign}").as_str()) {
                    self.delay(sub, bearing, ms, now);
                }
            }
        }
    }

    fn delay(&mut self, subtitle: bool, bearing: i64, ms: i64, now: f64) {
        let next = Delay::from_milliseconds(ms).shifted(bearing, 1);
        // `postpone` (`PlayerScreen.swift:1581-1590`): the new value is announced through `notify`.
        let word = if subtitle {
            // l10n:keep catalogue key, handed to `t_args` below
            "Untertitelverzögerung %@"
        } else {
            // l10n:keep catalogue key, handed to `t_args` below
            "Tonverzögerung %@"
        };
        self.notice = Some((
            swiftly_l10n::t_args(word, &[delay_text(next.milliseconds()).into()]),
            now / 1000.0 + NOTICE_SECONDS,
        ));
        self.send(
            if subtitle {
                PlayerIntent::SubtitleDelay(next)
            } else {
                PlayerIntent::AudioDelay(next)
            },
            now,
        );
    }

    /// The app goes to the background or is about to quit: the position goes to the server at once, through the
    /// core's report queue (a frozen app never reaches the next ten second beat). Playback itself is the host's call;
    /// `paused` is what the host knows now (it paused its engine on the way out; the engine's own report reaches the
    /// core only after the return), and the report carries it.
    pub fn app_backgrounded(&mut self, now: f64, paused: bool) {
        if self.closed {
            return;
        }
        self.send(PlayerIntent::Background { paused }, now);
    }

    /// The window closes during playback: the sound stops and position and end go to the server, through the same
    /// close the Close button uses (`PS:583-589`, "the same calls as `finish()`"; the report is once-only).
    pub fn window_closing(&mut self, now: f64) {
        if self.closed {
            return;
        }
        self.send(PlayerIntent::Close, now);
        self.sync();
    }

    /// Esc (desktop, tv Menu): the card first, then a layer, then the controls, then the player.
    pub fn back(&mut self, now: f64) {
        if self.channels_open {
            self.channels_open = false;
            self.sync();
            return;
        }
        if self.menu_c.is_open() {
            self.menu_c.close();
            self.sync();
            return;
        }
        if self.xray_scan_confirm.take().is_some() {
            self.sync();
            return;
        }
        if self.xray_open {
            self.xray_open = false;
            self.send(PlayerIntent::WakeControls, now);
            self.sync();
            return;
        }
        // The search panel is a step inside the Tracks layer: Esc goes back to its columns first.
        if matches!(self.search, SearchState::Open { .. }) {
            self.search = SearchState::Closed;
            self.sync();
            return;
        }
        if !self.desk() {
            self.send(PlayerIntent::Back2, now);
            return;
        }
        // The Mac (`PS:1294-1312`): layer, then offer/card, then leave fullscreen, then close.
        if self.vm.controls().layer.is_some() {
            self.send(PlayerIntent::Layer(None), now);
        } else if self.vm.offer().view != OfferView::Hidden {
            self.send(PlayerIntent::Back2, now);
        } else if self.fullscreen {
            self.fs_request = true;
        } else {
            self.send(PlayerIntent::Close, now);
        }
    }

    /// A desktop shortcut. Returns whether the key was taken. While a layer is open only Esc and Return work.
    pub fn key(&mut self, key: PlayerKey, now: f64) -> bool {
        if self.channel_key(key, now) {
            return true;
        }
        if self.menu_c.is_open() {
            let k = match key {
                PlayerKey::Escape => MenuKey::Escape,
                PlayerKey::Enter => MenuKey::Enter,
                PlayerKey::Up => MenuKey::Up,
                PlayerKey::Down => MenuKey::Down,
                PlayerKey::Char(ch) => MenuKey::Char(ch),
                _ => return true,
            };
            self.menu_key(k, now);
            return true;
        }
        if self.pm.is_some() && self.pm_key(key, now) {
            return true;
        }
        let layer = self.vm.controls().layer.is_some();
        match key {
            PlayerKey::Escape => self.back(now),
            PlayerKey::Context => return false,
            PlayerKey::Enter => {
                let view = self.vm.offer().view;
                if view == OfferView::Hidden || (self.hide_next_button && is_next_button(&view)) {
                    return false;
                }
                self.send(PlayerIntent::PressOffering, now);
            }
            PlayerKey::NextEpisode => {
                if !self.has_next || self.vm.spec().playback.live() {
                    return false;
                }
                self.send(PlayerIntent::NextEpisode, now);
            }
            _ if layer => return false,
            PlayerKey::Space => self.send(PlayerIntent::TogglePlay, now),
            PlayerKey::Left => self.send(PlayerIntent::Back, now),
            PlayerKey::Right => self.send(PlayerIntent::Forward, now),
            PlayerKey::Up | PlayerKey::Down => {
                self.volume_step(if key == PlayerKey::Up { 5 } else { -5 }, now)
            }
            PlayerKey::Char(ch) => {
                let tracks = self.vm.tracks();
                match ch.to_ascii_lowercase() {
                    'm' => self.toggle_mute(now),
                    't' if self.desk() => {
                        self.send(PlayerIntent::Layer(Some(PlayerLayer::Tracks)), now)
                    }
                    'f' if self.desk() => self.fs_request = true,
                    'f' => {
                        let on = !self.fill;
                        self.set_fill(on, now);
                    }
                    'g' => self.delay(true, -1, tracks.subtitle_delay_ms, now),
                    'h' => self.delay(true, 1, tracks.subtitle_delay_ms, now),
                    'j' => self.delay(false, -1, tracks.audio_delay_ms, now),
                    'k' => self.delay(false, 1, tracks.audio_delay_ms, now),
                    _ => return false,
                }
            }
        }
        true
    }

    fn volume_step(&mut self, step: i32, now: f64) {
        // From a mute the arrow counts up from 0 (`volumeLevel`), and the key wakes the controls.
        self.volume = (self.volume + step).clamp(0, 100);
        self.vol_until = now / 1000.0 + 1.2;
        self.send(PlayerIntent::Volume(self.volume), now);
        self.send(PlayerIntent::WakeControls, now);
        self.persist_volume();
    }

    /// Arrow, Enter or Esc on the focus engine (tv remote, desktop Tab): the Siri-remote rules of the tvOS player.
    pub fn nav_key(&mut self, key: NavKey, down: bool, now: f64) -> swiftly_ui::Outcome {
        use swiftly_ui::{Dir, Outcome};
        if self.menu_c.is_open() {
            if down {
                let k = match key {
                    NavKey::Escape => Some(MenuKey::Escape),
                    NavKey::Enter => Some(MenuKey::Enter),
                    NavKey::Arrow(Dir::Up) => Some(MenuKey::Up),
                    NavKey::Arrow(Dir::Down) => Some(MenuKey::Down),
                    _ => None,
                };
                if let Some(k) = k {
                    self.menu_key(k, now);
                }
            }
            return Outcome::None;
        }
        let tv = self.env.idiom == swiftly_ui::Idiom::Tv;
        let c = self.vm.controls();
        if key == NavKey::Escape {
            if down {
                self.back(now);
            }
            return Outcome::None;
        }
        if tv && down {
            if !c.visible && c.layer.is_none() {
                // A key with the controls away: up opens them on the buttons, Select runs the offer, anything else wakes.
                let offering = self.vm.offer().view != OfferView::Hidden;
                match key {
                    NavKey::Enter if offering && self.ui.focused() != Some(focus_id("idle")) => {}
                    NavKey::Enter if offering => {
                        self.send(PlayerIntent::PressOffering, now);
                        return Outcome::None;
                    }
                    NavKey::Arrow(Dir::Up) => {
                        self.send(PlayerIntent::WakeControls, now);
                        self.sync();
                        let _ = self.ui.frame(now);
                        self.ui.set_focus(focus_id("tracks"), now);
                        self.seen_visible = true;
                        return Outcome::None;
                    }
                    _ => {
                        self.send(PlayerIntent::WakeControls, now);
                        return Outcome::None;
                    }
                }
            } else if c.visible {
                self.send(PlayerIntent::WakeControls, now);
            }
            if c.layer.is_none() && self.ui.focused() == Some(focus_id("bar")) {
                match key {
                    NavKey::Arrow(Dir::Left) => {
                        self.send(PlayerIntent::Back, now);
                        return Outcome::None;
                    }
                    NavKey::Arrow(Dir::Right) => {
                        self.send(PlayerIntent::Forward, now);
                        return Outcome::None;
                    }
                    NavKey::Enter => {
                        self.send(PlayerIntent::TogglePlay, now);
                        return Outcome::None;
                    }
                    _ => {}
                }
            }
        }
        self.sync();
        let out = self.ui.nav_key(key, down, now);
        let _ = self.drain(now);
        out
    }

    /// Typed characters (desktop letter shortcuts).
    pub fn type_text(&mut self, s: &str, now: f64) {
        for ch in s.chars() {
            let _ = self.key(PlayerKey::Char(ch), now);
        }
    }

    /// The subtitle surface seam: the UI draws text cues itself.
    pub fn surface_name(&self) -> &'static str {
        let _ = &self.surface;
        let _ = &self.glyphs;
        "test pattern"
    }
}

/// Wire-check: maps a map of menu keys (used by the focus-plan test).
pub fn layer_keys(tracks: &TracksPart) -> HashMap<&'static str, Vec<String>> {
    let mut m = HashMap::new();
    m.insert(
        "audio",
        tracks
            .audio
            .iter()
            .map(|t| format!("audio:{}", t.index))
            .collect(),
    );
    m.insert(
        "sub",
        tracks
            .subtitles
            .iter()
            .map(|t| format!("sub:{}", t.index))
            .collect(),
    );
    m
}

/// Clippy helper so the unused import of `OfferPart` stays meaningful for readers of the parts.
pub fn offer_visible(o: &OfferPart) -> bool {
    o.view != OfferView::Hidden
}

fn base() -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size: dtok::TEXT_BODY_DEFAULT.size,
        weight: 400,
        tracking: 0.0,
        uppercase: false,
    }
}

#[cfg(test)]
mod layer_row_tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::a11y::Role;

    /// "Unbegrenzt" in the 200 pt "Qualität" column is drawn in full: the text gets its natural width.
    #[test]
    fn a_layer_row_gives_its_text_the_room_of_the_column() {
        let cx = Cx::deterministic();
        let env = Env::new(Size::new(600.0, 300.0), 1.0, swiftly_ui::Idiom::Desktop);
        let style = swiftly_design::TextStyle {
            size: 15.0,
            weight: 400,
            ..base()
        };
        let natural = cx
            .measure_text(
                "Unbegrenzt",
                &swiftly_text::TextStyle::from(style),
                Some(1),
                swiftly_layout::Proposal::NIL,
            )
            .w;
        let text = txt(&cx, "Unbegrenzt", style, color::TEXT_SECONDARY, Some(1));
        let row = row_layout(Node::fixed(13.0, 13.0), text).frame(
            Some(200.0),
            None,
            Alignment::TOP_LEADING,
        );
        let ui = Ui::new(move |_: &(), _: &Env, _: &Cx| row.clone(), (), env, cx);
        let nodes = ui.a11y_nodes();
        let shown = nodes
            .iter()
            .flat_map(|n| n.walk())
            .find(|n| n.role == Role::Text && n.label == "Unbegrenzt")
            .and_then(|n| n.bounds)
            .expect("the text is in the tree");
        assert!(
            shown[2] >= natural - 0.5,
            "the text is {} pt wide, it needs {natural}",
            shown[2]
        );
    }
}

#[cfg(test)]
mod rail_tests {
    use super::*;

    /// The speaker is the last half of the menu capsule: each optional half moves the capsule's left edge by one half,
    /// the speaker stays where the capsule ends (left of the window capsule).
    #[test]
    fn the_speaker_ends_the_menu_capsule_and_each_optional_half_widens_it() {
        let env = Env::new(
            swiftly_layout::Size::new(1920.0, 1080.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let none = RailExtras::default();
        let base = capsule_slots(&env, none, false);
        assert_eq!(base.halves.len(), 3, "Untertitel, Einstellungen, speaker");
        for extras in [
            RailExtras {
                chapters: true,
                ..none
            },
            RailExtras {
                episodes: true,
                ..none
            },
            RailExtras {
                handover: true,
                ..none
            },
        ] {
            let s = capsule_slots(&env, extras, false);
            assert_eq!(s.capsule.w, base.capsule.w + CAP_HALF_W, "{extras:?}");
            assert_eq!(s.halves.last(), base.halves.last(), "{extras:?}");
        }
        // Episodes and chapters share the one Folgen half.
        let all = RailExtras {
            chapters: true,
            episodes: true,
            handover: true,
        };
        assert_eq!(
            capsule_slots(&env, all, false).capsule.w,
            base.capsule.w + 2.0 * CAP_HALF_W,
            "{all:?}"
        );
    }

    /// Reference is now Catalyst build 61: the desktop player has no volume compartment, so its pointer zone and panel can
    /// never be hit (the capsule forms keep theirs).
    #[test]
    fn the_desktop_has_no_volume_drop_down() {
        let env = Env::new(
            swiftly_layout::Size::new(1920.0, 1080.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let e = RailExtras::default();
        let (x0, y0, x1, y1) = vol_zone(&env, e, true);
        assert!(
            x1 < 0.0 && y1 < 0.0 && x0 <= x1 && y0 <= y1,
            "a zone nobody reaches"
        );
        let panel = vol_panel(&env, e);
        assert!(panel.x < 0.0 && panel.w == 0.0 && panel.h == 0.0);
    }
}

#[cfg(test)]
mod reused_frame_video_tests {
    use super::*;
    use swiftly_layout::Size;

    /// An engine that always has a new shared (GPU) picture.
    struct AlwaysNew;
    impl LiveEngine for AlwaysNew {
        fn events(&self) -> Vec<EngineEvent> {
            Vec::new()
        }
        fn frame(&self, _: u32, _: u32, _: &mut dyn FnMut(u32, u32, &[u8])) {}
        fn shared_frame(&self, _: u32, _: u32) -> SharedPoll {
            SharedPoll::Frame(Box::new(7_u32))
        }
    }

    /// A draw that reuses the last built interface must still hand the newest picture to the host and keep the video
    /// layer alive. Before, only a built frame did, the host dropped the layer on every reused draw and the picture
    /// stood still while the sound played on (desktop player, controls hidden).
    #[test]
    fn a_reused_frame_still_hands_over_the_newest_picture() {
        let env = Env::new(Size::new(600.0, 300.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        let frames = Rc::new(crate::frame_surface::FrameSurface::new(Cx::deterministic()));
        let video = Rc::clone(&p.cx.video);
        p.live = Some((Arc::new(AlwaysNew), frames));
        video.borrow_mut().gpu = Some(swiftly_ui::GpuVideo {
            window: (1920, 1080),
            max_side: 8192,
        });
        for _ in 0..3 {
            // What the host does after each draw.
            {
                let mut v = video.borrow_mut();
                v.alive = false;
                v.shared = None;
            }
            p.video_step();
            let v = video.borrow();
            assert!(v.alive, "a reused frame must keep the video layer");
            assert!(
                v.shared.is_some(),
                "a reused frame must take the newest picture"
            );
        }
    }

    /// A 16:9 film with bars of 12.8 %, zoomed; it remembers the boxes it was asked for.
    struct Barred(Mutex<Vec<(u32, u32)>>, Option<LetterboxBars>);
    impl LiveEngine for Barred {
        fn events(&self) -> Vec<EngineEvent> {
            Vec::new()
        }
        fn frame(&self, w: u32, h: u32, _: &mut dyn FnMut(u32, u32, &[u8])) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((w, h));
        }
        fn source_size(&self) -> Option<(u32, u32)> {
            Some((1920, 1080))
        }
        fn letterbox(&self) -> Option<LetterboxBars> {
            self.1
        }
    }

    /// "Zoomen": the engine is asked for the whole window where the film can grow, and the subtitles measure from the
    /// window's edges then (`AetherPlayerEngine.pictureRect`); where it cannot, both stay with the fitted picture.
    #[test]
    fn a_zoomed_picture_takes_the_window_and_so_do_the_subtitles() {
        let bars = LetterboxBars {
            top: 0.128,
            bottom: 0.128,
        };
        let fitted = (300.0, 0.0, 1600.0, 900.0);
        for (bars, size, pixels, asked, picture) in [
            (
                Some(bars),
                (2200.0, 900.0),
                (2200, 900),
                (1920, 785),
                (0.0, 0.0, 2200.0, 900.0),
            ),
            (None, (2200.0, 900.0), (2200, 900), (1920, 900), fitted),
            (
                Some(bars),
                (1600.0, 900.0),
                (1600, 900),
                (1600, 900),
                (0.0, 0.0, 1600.0, 900.0),
            ),
            (
                Some(bars),
                (1600.0, 1000.0),
                (1600, 1000),
                (1600, 1000),
                (0.0, 50.0, 1600.0, 900.0),
            ),
        ] {
            let env = Env::new(Size::new(size.0, size.1), 1.0, swiftly_ui::Idiom::Desktop);
            let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
            let engine = Arc::new(Barred(Mutex::new(Vec::new()), bars));
            let frames = Rc::new(crate::frame_surface::FrameSurface::new(Cx::deterministic()));
            p.live = Some((Arc::clone(&engine) as Arc<dyn LiveEngine>, frames));
            p.cx.video.borrow_mut().gpu = Some(swiftly_ui::GpuVideo {
                window: pixels,
                max_side: 8192,
            });
            p.video_step();
            let last = engine
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last()
                .copied();
            assert_eq!(last, Some(asked), "{size:?}");
            let seen = p.visible_picture();
            for (a, b) in [
                (seen.0, picture.0),
                (seen.1, picture.1),
                (seen.2, picture.2),
                (seen.3, picture.3),
            ] {
                assert!((a - b).abs() < 0.5, "{size:?}: {seen:?} is not {picture:?}");
            }
        }
    }
}

#[cfg(test)]
mod controls_fade_tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_render::QuadKind;

    /// A film of one colour.
    struct Film(f32);
    impl VideoSurface for Film {
        fn node(&self, w: f32, h: f32, _: bool, _: f64) -> Node {
            let c = Color::new(self.0, self.0, self.0, 1.0);
            Node::rect(c, 0.0).frame(Some(w), Some(h), Alignment::TOP_LEADING)
        }
    }

    /// One frame of the controls over the film.
    #[derive(Clone, Copy, Debug)]
    struct Seen {
        /// How far the controls are there, as the symbols show it.
        shown: f64,
        /// The glass of the X and of a pill against the ground right above it, in levels of 255.
        glass: [f32; 2],
        /// The rim line at the top of both, the same way.
        rim: [f32; 2],
        /// The ground above both.
        ground: [f32; 2],
    }

    fn over(film: f32) -> (PlayerScreen, f64) {
        over_surface(Arc::new(Film(film)))
    }

    fn over_surface(surface: Arc<dyn VideoSurface>) -> (PlayerScreen, f64) {
        let env = Env::new(Size::new(1000.0, 640.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let mut p = PlayerScreen::with_surface(env, cx, PlayerScenario::Playing, 0.0, surface);
        let mut now = 0.0;
        for _ in 0..90 {
            now += 16.7;
            let _ = p.frame(now);
        }
        p.send(PlayerIntent::WakeControls, now);
        for _ in 0..60 {
            now += 16.7;
            let _ = p.frame(now);
        }
        assert!(p.vm.controls().visible);
        (p, now)
    }

    fn look(p: &mut PlayerScreen, now: f64) -> Seen {
        let (list, _) = p.frame(now);
        let i = p.render_software(&list);
        let at = |x: f32, y: f32| f32::from(i.pixels[(y as usize * i.width + x as usize) * 4]);
        let one = |key: &str| {
            let [x, y, w, _] = p.ui.frame_of(key).expect("the button");
            // Beside the middle no symbol and no word comes as high as this.
            let x = x + w / 2.0;
            let ground = at(x, y - 6.0);
            (at(x, y + 5.0) - ground, at(x, y) - ground, ground)
        };
        let (x, pill) = (one("close"), one("settings"));
        Seen {
            shown: p.ui.node_values("controls").expect("the controls").opacity,
            glass: [x.0, pill.0],
            rim: [x.1, pill.1],
            ground: [x.2, pill.2],
        }
    }

    /// F-241: the buttons go and come with everything else, over a bright and a dark film: glass, rim and symbols by one
    /// opacity, nothing of the glass is left when the symbols are gone, and a click in the middle turns it round without a jump.
    #[test]
    fn the_glass_of_the_controls_goes_and_comes_with_them() {
        for film in [0.95, 0.1] {
            let (mut p, mut now) = over(film);
            let rest = look(&mut p, now);
            assert!(rest.shown > 0.999);
            assert!(
                rest.glass[0].abs() > 3.0 && rest.glass[1].abs() > 3.0,
                "the glass is seen at rest: {film}: {rest:?}"
            );
            // One opacity: the tint lies on the ground of this moment by exactly the share of the symbols, the rim a little
            // lighter on it. So it ends with them and is never darker than its share.
            let on_one_value = |s: &Seen| {
                let shown = s.shown.clamp(0.0, 1.0) as f32;
                for i in 0..2 {
                    let want = 0.675 * shown * (f32::from(0x29_u8) - s.ground[i]);
                    assert!(
                        (s.glass[i] - want).abs() <= 4.0,
                        "film {film}, glass {want} expected: {s:?}"
                    );
                    let rim = s.glass[i].min(0.0) - 3.0..=s.glass[i].max(0.0) + 52.0 * shown + 3.0;
                    assert!(rim.contains(&s.rim[i]), "film {film}, rim {rim:?}: {s:?}");
                }
            };
            on_one_value(&rest);
            // Out, in, out and turned round in the middle, twice.
            let mut middle = 0;
            let mut last = rest;
            for frames in [70, 70, 5, 4, 6, 70] {
                p.send(PlayerIntent::ToggleControls, now);
                for _ in 0..frames {
                    now += 16.7;
                    let s = look(&mut p, now);
                    on_one_value(&s);
                    assert!(
                        (s.shown - last.shown).abs() <= 0.25,
                        "film {film}: a jump from {last:?} to {s:?}"
                    );
                    middle += usize::from((0.2..0.8).contains(&s.shown));
                    last = s;
                }
                if frames == 70 {
                    let up = p.vm.controls().visible;
                    assert_eq!(last.shown > 0.999, up, "it ran to its end: {last:?}");
                    let ground = if up { rest.ground[0] } else { film * 255.0 };
                    assert!((last.ground[0] - ground).abs() <= 2.0, "{last:?}");
                    if up {
                        assert_eq!(last.glass, rest.glass);
                    }
                }
            }
            assert!(middle > 10, "the way was seen: {middle}");
        }
    }

    /// F-241: with no picture behind it a fading glass is never lighter than at rest, not for one step and not when it is turned
    /// round: over black every pixel of the X and of a pill, with its rim and symbol. Both ways a player fades: its controls,
    /// and the whole list when the player comes and goes.
    #[test]
    fn the_glass_alone_is_never_lighter_than_at_rest() {
        let (mut p, mut now) = over(0.0);
        let boxes = ["close", "settings"].map(|key| p.ui.frame_of(key).expect("the button"));
        let seen = |p: &PlayerScreen, list: &DrawList| -> Vec<u8> {
            let i = p.render_software(list);
            let mut out = Vec::new();
            for [x, y, w, h] in boxes {
                for row in y as usize - 1..(y + h) as usize + 1 {
                    let from = (row * i.width + x as usize - 1) * 4;
                    out.extend_from_slice(&i.pixels[from..from + (w as usize + 2) * 4]);
                }
            }
            out
        };
        let rest_list = p.frame(now).0;
        let rest = seen(&p, &rest_list);
        assert!(rest.iter().any(|v| *v > 200), "the symbols are seen");
        let calm = |now: &[u8], what: &str| {
            let over = now.iter().zip(&rest).map(|(n, r)| n.saturating_sub(*r));
            let most = over.max().unwrap_or(0);
            assert!(most <= 1, "{what}: {most} levels lighter than at rest");
        };
        let mut middle = 0;
        // Out, in, and turned round in the middle both ways.
        for frames in [60, 60, 6, 4, 8, 5, 60] {
            p.send(PlayerIntent::ToggleControls, now);
            for _ in 0..frames {
                now += 16.7;
                let list = p.frame(now).0;
                let shown = p.ui.node_values("controls").expect("the controls").opacity;
                calm(&seen(&p, &list), &format!("the controls at {shown}"));
                middle += usize::from((0.05..0.95).contains(&shown));
            }
        }
        assert!(middle > 10, "the way was seen: {middle}");
        for step in (0..=50).rev().chain(0..=50) {
            let k = step as f32 / 50.0;
            let mut list = rest_list.clone();
            list.fade(k);
            calm(&seen(&p, &list), &format!("the player at {k}"));
        }
    }

    /// A film of fine upright stripes: what the blur of a glass takes away can be counted.
    struct Stripes;
    impl VideoSurface for Stripes {
        fn node(&self, w: f32, h: f32, _: bool, _: f64) -> Node {
            let bars = (0..(w / 2.0).ceil() as usize)
                .map(|i| {
                    let v = if i % 2 == 0 { 0.95 } else { 0.35 };
                    Node::rect(Color::new(v, v, v, 1.0), 0.0).frame(
                        Some(2.0),
                        Some(h),
                        Alignment::TOP_LEADING,
                    )
                })
                .collect();
            Node::hstack(Align::Start, Some(0.0), bars).frame(
                Some(w),
                Some(h),
                Alignment::TOP_LEADING,
            )
        }
    }

    /// F-241: the blur in the buttons runs out over many frames with the rest of the controls. It once took its radius back,
    /// and a radius is counted in whole pixels: from one frame to the next the film stood sharp in a button that was still
    /// there. Four milliseconds a frame, so that only a real jump is one; out, turned round in the middle, in and out.
    #[test]
    fn the_blur_of_the_controls_runs_out_without_a_jump() {
        let (mut p, mut now) = over_surface(Arc::new(Stripes));
        // How much of the stripes is seen in the X and in a pill, against the ground right above them.
        let sharp = |p: &mut PlayerScreen, now: f64| {
            let (list, _) = p.frame(now);
            let i = p.render_software(&list);
            let shown = p.ui.node_values("controls").expect("the controls").opacity;
            let share = ["close", "settings"].map(|key| {
                let [x, y, w, _] = p.ui.frame_of(key).expect("the button");
                // Three pairs of stripes, light against dark (the ground says which column is which).
                let from = (x + w / 2.0) as usize - 6;
                let row = |y: f32| -> [f32; 12] {
                    std::array::from_fn(|k| {
                        f32::from(i.pixels[(y as usize * i.width + from + k) * 4])
                    })
                };
                let above = row(y - 6.0);
                let middle = above.iter().sum::<f32>() / 12.0;
                let contrast = |row: [f32; 12]| {
                    let sum: f32 = row
                        .iter()
                        .zip(above)
                        .map(|(v, g)| if g > middle { *v } else { -*v })
                        .sum();
                    sum / 6.0
                };
                let ground = contrast(above);
                assert!(ground > 20.0, "the film has stripes above {key}: {ground}");
                contrast(row(y + 5.0)) / ground
            });
            (shown, share)
        };
        let (_, rest) = sharp(&mut p, now);
        assert!(
            rest.iter().all(|s| *s < 0.1),
            "at rest the glass blurs the stripes away: {rest:?}"
        );
        let mut last = rest;
        let mut between = 0;
        for frames in [40, 25, 300, 300] {
            p.send(PlayerIntent::ToggleControls, now);
            for _ in 0..frames {
                now += 4.0;
                let (shown, share) = sharp(&mut p, now);
                for (new, old) in share.iter().zip(last) {
                    assert!(
                        (new - old).abs() <= 0.2,
                        "a jump from {last:?} to {share:?}, the controls are there to {shown}"
                    );
                }
                between += usize::from(share.iter().all(|s| (0.15..0.85).contains(s)));
                last = share;
            }
            if frames == 300 {
                if p.vm.controls().visible {
                    assert!(last.iter().all(|s| *s < 0.1), "whole again: {last:?}");
                } else {
                    assert!(last.iter().all(|s| *s > 0.95), "nothing left: {last:?}");
                }
            }
        }
        assert!(between >= 12, "it takes several frames: {between}");
    }

    /// The glass is there by the opacity of the symbols, without a lead, and both are gone in the same frame.
    #[test]
    fn symbols_and_glass_run_on_one_value() {
        let (mut p, mut now) = over(0.5);
        let tint = |l: &DrawList| {
            l.quads()
                .iter()
                .filter(|q| q.kind == QuadKind::BackdropBlur)
                .map(|q| q.color2.a)
                .fold(0.0, f32::max)
        };
        let full = tint(&p.frame(now).0);
        assert!(full > 0.1);
        p.send(PlayerIntent::ToggleControls, now);
        for _ in 0..70 {
            now += 16.7;
            let list = p.frame(now).0;
            let k = p.ui.node_values("controls").unwrap().opacity as f32;
            let share = k.clamp(0.0, 1.0);
            let want = if share < 0.01 { 0.0 } else { share };
            assert!((tint(&list) / full - want).abs() < 0.01, "at {k}");
        }
        assert_eq!(tint(&p.frame(now).0), 0.0);
    }
}

/// The wall clock in unix ms, read per frame for the sleep countdown text (display only).
fn now_unix_ms() -> i64 {
    (swiftly_vm::wall_secs() * 1000.0) as i64
}

#[cfg(test)]
mod subtitle_lift_tests {
    use super::*;
    use swiftly_layout::Size;

    fn env(w: f32, h: f32) -> Env {
        Env::new(Size::new(w, h), 1.0, swiftly_ui::Idiom::Desktop)
    }

    /// The flat 7 % of the height left the lowest line on the bar of a normal window (r12-r8): now it stands the rule's
    /// spacing above the top of the real bar, measured by the same `bar_hit` the scrubber uses.
    #[test]
    fn the_subtitles_stand_above_the_bar_not_at_seven_percent() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (800.0, 450.0)] {
            let e = env(w, h);
            // Reference is now Catalyst build 61 / current: the box ends 128 pt over the bottom at 1280 x 800, i.e. the spacing
            // above the bar's own top (the slider's touch area is not part of it).
            let bar_top = bar_hit(&e).0 + metrics(&e).slider_top;
            let margin = subtitle_margin(16.0, &e, true);
            assert_eq!(margin, h - bar_top + SUBTITLE_SPACING, "{w}x{h}");
            assert!(
                h - margin <= bar_top - SUBTITLE_SPACING + 0.01,
                "the line clears the bar at {w}x{h}"
            );
        }
    }

    #[test]
    fn without_controls_or_with_a_higher_look_the_look_wins() {
        let e = env(1280.0, 720.0);
        assert_eq!(subtitle_margin(16.0, &e, false), 16.0);
        assert_eq!(subtitle_margin(300.0, &e, true), 300.0);
    }

    /// The bar under a 2.39:1 film (132 at 1280 x 800) counts into the look's margin; the controls still lift from the
    /// window's edge and win only while they reach higher.
    #[test]
    fn the_bar_under_the_picture_is_not_added_to_the_controls() {
        let e = env(1280.0, 800.0);
        let up = subtitle_margin(16.0, &e, true);
        assert!(
            up < 132.0 + 16.0,
            "the controls end below the picture's own margin: {up}"
        );
        assert_eq!(subtitle_margin(132.0 + 16.0, &e, true), 132.0 + 16.0);
        assert_eq!(subtitle_margin(40.0 + 16.0, &e, true), up);
    }

    /// The same numbers as the core rule's own table (`subtitle_lift`): 1080 high, controls from 960, spacing 8.
    #[test]
    fn it_is_the_core_rule() {
        assert_eq!(
            swiftly_rules::subtitle_lift::subtitle_bottom_margin(16.0, 1080.0, Some(960.0), 8.0),
            128.0
        );
    }
}

#[cfg(test)]
mod time_page_tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_vm::{MenuAction, MenuLevel, TrackTab};

    /// With "Zurücksetzen" beside it, the sentence under the value and the button's own word both stay whole.
    #[test]
    fn the_sentence_and_the_reset_button_are_not_cut() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        let mut now = 0.0;
        let mut run = |s: &mut PlayerScreen| {
            for _ in 0..60 {
                now += 16.7;
                let _ = s.frame(now);
            }
            now
        };
        let at = run(&mut s);
        let _ = s.key(PlayerKey::Char('t'), at);
        let at = run(&mut s);
        let open = MenuAction::Open(MenuLevel::TimeAdjust(TrackTab::Subtitles));
        let act = s.menu_action(|a| *a == open).unwrap();
        s.menu_press(act, at);
        let at = run(&mut s);
        let later = s
            .menu_action(
                |a| matches!(a, MenuAction::Player(PlayerIntent::SubtitleOffsetStep(n)) if *n > 0),
            )
            .unwrap();
        s.menu_press(later, at);
        let _ = run(&mut s);
        let page = s.pm_page().unwrap().1;
        let Some((meaning, reset)) = page.items.iter().find_map(|i| match i {
            crate::player_menu_box::Item::Stepper { meaning, reset, .. } => {
                Some((meaning.clone(), reset.clone().unwrap()))
            }
            _ => None,
        }) else {
            panic!("no stepper");
        };
        let natural = |t: &str, w: u16| text_width(&s.cx, t, 13.0, w);
        let sentence = s.ui.frame_of("pm-step-meaning").unwrap()[2];
        assert!(
            sentence >= natural(&meaning, 400) - 0.5,
            "{meaning}: {sentence}"
        );
        let button = s.ui.frame_of(format!("pm:{}", reset.1).as_str()).unwrap()[2];
        assert!(
            button >= natural(&reset.0, 600) + 15.5,
            "{}: {button}",
            reset.0
        );
    }
}

#[cfg(test)]
mod live_channel_tests {
    use super::*;
    use swiftly_layout::Size;

    /// One light for the pointer and the arrow keys (`SwiftlyMenuNavigator.cursor`): the arrows go on from the row under the
    /// pointer and take the light with them, the next move of the pointer takes it back.
    #[test]
    fn the_channel_list_lights_one_row_for_pointer_and_keys() {
        let mut p = channel(0.0);
        p.set_live_shell(crate::live_tv::LiveShell {
            title: "Kanal 0".into(),
            current: Some("c0".into()),
            channels: std::sync::Arc::new(
                (0..60)
                    .map(|i| crate::live_tv::LiveListRow {
                        id: format!("c{i}"),
                        number: i.to_string(),
                        name: format!("Kanal {i}"),
                        now: None,
                    })
                    .collect(),
            ),
            ..crate::live_tv::LiveShell::default()
        });
        p.toggle_channels();
        let mut now = 5000.0;
        let mut run = |p: &mut PlayerScreen| {
            for _ in 0..40 {
                now += 16.7;
                let _ = p.frame(now);
            }
            now
        };
        let at = run(&mut p);
        let [x, y, w, h] = p.ui.frame_of("chan:5").unwrap();
        p.pointer_move(x + w / 2.0, y + h / 2.0, at);
        assert_eq!(p.channel_lit, Some(5));
        let at = run(&mut p);
        assert!(p.channel_key(PlayerKey::Down, at));
        let at = run(&mut p);
        assert_eq!(p.channel_lit, Some(6), "on from the row under the pointer");
        p.pointer_move(x + w / 2.0, y + h / 2.0 + 1.0, at);
        assert_eq!(p.channel_lit, Some(5));
        p.pointer_move(1200.0, 700.0, at + 16.0);
        assert_eq!(p.channel_lit, None);
    }

    /// F-368: the ground of the channel list is as dark whether the controls were up when it opened or not, it stays so when they
    /// go under the open list, and it leaves in small steps.
    #[test]
    fn the_channel_list_is_dimmed_alike_with_and_without_the_controls() {
        let shell = || crate::live_tv::LiveShell {
            title: "Kanal 0".into(),
            channels: std::sync::Arc::new(vec![crate::live_tv::LiveListRow {
                id: "c0".into(),
                number: "0".into(),
                name: "Kanal 0".into(),
                now: None,
            }]),
            ..crate::live_tv::LiveShell::default()
        };
        let dim = |p: &PlayerScreen| p.ui.node_values("dim").expect("the dim").opacity;
        let run = |p: &mut PlayerScreen, now: &mut f64, ms: f64| {
            let to = *now + ms;
            while *now < to {
                *now += 16.7;
                let _ = p.frame(*now);
            }
        };
        for with_controls in [true, false] {
            let mut p = channel(0.0);
            p.set_live_shell(shell());
            let mut now = 2000.0;
            p.send(PlayerIntent::WakeControls, now);
            run(&mut p, &mut now, 600.0);
            if !with_controls {
                p.send(PlayerIntent::ToggleControls, now);
                run(&mut p, &mut now, 600.0);
                assert!(dim(&p) < 0.001, "the bare picture is not dimmed");
            }
            assert_eq!(p.vm.controls().visible, with_controls);
            p.toggle_channels();
            run(&mut p, &mut now, 600.0);
            assert!(dim(&p) > 0.999, "open, controls {with_controls}");
            run(&mut p, &mut now, 6000.0);
            assert!(!p.vm.controls().visible, "the controls went under it");
            assert!(dim(&p) > 0.999, "later, controls {with_controls}");

            p.toggle_channels();
            let mut last = dim(&p);
            for _ in 0..60 {
                run(&mut p, &mut now, 16.0);
                let next = dim(&p);
                assert!(
                    next <= last + 0.001 && last - next < 0.4,
                    "{last} to {next}"
                );
                last = next;
            }
            assert!(last < 0.001, "gone with the list: {last}");
        }
    }

    /// F-68: a scrolled channel list runs out under its header instead of being cut; at its start the first row is whole.
    #[test]
    fn the_scrolled_channel_list_runs_out_under_its_header() {
        let mut p = channel(0.0);
        p.set_live_shell(crate::live_tv::LiveShell {
            title: "Kanal 0".into(),
            channels: std::sync::Arc::new(
                (0..60)
                    .map(|i| crate::live_tv::LiveListRow {
                        id: format!("c{i}"),
                        number: i.to_string(),
                        name: format!("Kanal {i}"),
                        now: None,
                    })
                    .collect(),
            ),
            ..crate::live_tv::LiveShell::default()
        });
        p.toggle_channels();
        let mut now = 5000.0;
        let mut run = |p: &mut PlayerScreen| {
            let mut list = None;
            for _ in 0..60 {
                now += 16.7;
                list = Some(p.frame(now).0);
            }
            (list.expect("a frame"), now)
        };
        // The strongest glyph of the rows whose middle lies `from..to` below the list's upper edge.
        let strongest = |list: &DrawList, at: [f32; 4], from: f32, to: f32| {
            list.quads()
                .iter()
                .filter(|q| q.kind == swiftly_render::QuadKind::Glyph)
                .filter(|q| (at[0]..at[0] + at[2]).contains(&q.rect.x))
                .filter(|q| (at[1] + from..at[1] + to).contains(&(q.rect.y + q.rect.h / 2.0)))
                .map(|q| q.opacity)
                .fold(None, |a: Option<f32>, o| Some(a.map_or(o, |a| a.max(o))))
        };
        let (list, at) = run(&mut p);
        let frame = p.ui.frame_of("chan-list").unwrap();
        assert_eq!(
            strongest(&list, frame, 0.0, 36.0),
            Some(1.0),
            "at the start"
        );
        // 190 down: the middle of the fifth row (4 x 44 + 22) stands 8 below the edge.
        assert!(p.ui.scroll_key_by("chan-list", 190.0, at));
        let (list, _) = run(&mut p);
        let edge = strongest(&list, frame, -14.0, 30.0).expect("the row at the edge");
        assert!(edge < 0.45, "it runs out: {edge}");
        assert_eq!(
            strongest(&list, frame, 40.0, 200.0),
            Some(1.0),
            "whole below"
        );
    }

    /// A live channel playing with a 120 s window of which the viewer stands 20 s behind the edge.
    fn channel(behind: f64) -> PlayerScreen {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::LiveChannel, 0.0);
        let mut now = 0.0;
        for i in 0..90 {
            now += 16.7;
            if i == 30 {
                p.engine_event(
                    EngineEvent::Live {
                        start: 0.0,
                        end: 120.0,
                        position: 120.0 - behind,
                        behind,
                    },
                    now,
                );
            }
            let _ = p.frame(now);
        }
        p
    }

    #[test]
    fn a_channel_keeps_its_window_range_but_shows_no_seek_bar() {
        // The window range stays for the system widgets; the screen has no timeline (the remaining time is text).
        let p = channel(20.0);
        assert_eq!(bar_range(&p.vm.transport()), (100.0, 120.0));
        let nodes = p.a11y_nodes();
        assert!(find_node(&nodes, "scrubber").is_none());
    }

    fn find_node<'a>(
        nodes: &'a [swiftly_ui::a11y::A11yNode],
        key: &str,
    ) -> Option<&'a swiftly_ui::a11y::A11yNode> {
        nodes.iter().find_map(|n| {
            if n.key == key {
                Some(n)
            } else {
                find_node(&n.children, key)
            }
        })
    }

    #[test]
    fn a_channel_shows_the_distance_to_live_not_a_time_left() {
        assert_eq!(right_label(&channel(20.0).vm.transport()), "−0:20");
        assert_eq!(right_label(&channel(0.0).vm.transport()), "Live");
    }

    /// "Übergeben an …" of a channel: offered only while the core lets the channel go, sent with nothing but the channel,
    /// and the player closes once the other device has it.
    #[test]
    fn a_channel_goes_to_another_device_by_its_id_alone() {
        let mut p = channel(0.0);
        let shell = |handover: Option<&str>| crate::live_tv::LiveShell {
            handover: handover.map(str::to_owned),
            ..crate::live_tv::LiveShell::default()
        };
        p.set_live_shell(shell(None));
        assert!(!p.handover_on() && p.channel_order("tv").is_none());
        p.set_live_shell(shell(Some("c7")));
        assert!(p.handover_on());
        let order = p.channel_order("tv").expect("an order");
        assert_eq!(
            (order.device_id.as_str(), order.item_id.as_str()),
            ("tv", "c7")
        );
        assert_eq!(order.position, 0.0);
        assert!(order.source_id.is_none() && order.audio.is_none() && order.subtitle.is_none());
        p.hub_event(
            crate::together::HubEvent::HandedOver {
                device: "Wohnzimmer".into(),
            },
            2000.0,
        );
        let _ = p.frame(2016.0);
        assert!(p.is_closed());
        assert!(p.taken_to().is_none(), "no exit card for a channel");
    }

    fn xray_fixture(env: Env) -> PlayerScreen {
        let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        p.set_scene_cast(Some(serde_json::from_str(r#"{
            "People":[{"Name":"Actor One","Role":"Character One"},{"Name":"Actor Two","Role":"Character Two"},
                {"Name":"Actor Three","Role":"Character Three"}],
            "Scenes":[{"Start":0,"End":11000,"People":[0,1,2]}]
        }"#).unwrap()));
        for i in 0..=60 { let _ = p.frame(i as f64 * 1000.0 / 60.0); }
        p.send(PlayerIntent::WakeControls, 1000.0);
        let _ = p.frame(1000.0);
        assert!(p.vm.controls().visible && p.vm.transport().picture_shown);
        p
    }

    #[test]
    fn xray_tray_lifts_controls_and_hit_target_together_then_closes() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = xray_fixture(env);
        let base_bar = p.frame_of("slider").expect("slider");
        let base_pill = p.frame_of("xray").expect("X-Ray pill");
        p.action(Action::from("xray"), 1000.0);
        assert!(p.xray_open, "X-Ray button toggled");
        let _ = p.frame(1120.0);
        let mid_bar = p.frame_of("slider").unwrap();
        assert!(mid_bar[1] < base_bar[1] && mid_bar[1] > base_bar[1] - 164.0,
            "base {:?}, mid {:?}, open {}, reveal {}, visible {}", base_bar, mid_bar, p.xray_open,
            p.xray_reveal.value, p.vm.controls().visible);
        let _ = p.frame(1300.0);
        let bar = p.frame_of("slider").unwrap();
        let pill = p.frame_of("xray").unwrap();
        let tray = p.frame_of("xray-tray").expect("Actors tray");
        assert!((base_bar[1] - bar[1] - 164.0).abs() < 1.0);
        assert!((base_pill[1] - pill[1] - 164.0).abs() < 1.0);
        assert!(bar[1] + bar[3] <= pill[1] + 1.0);
        assert!(pill[1] + pill[3] + 8.0 <= tray[1]);
        assert!(p.on_bar(bar[0] + bar[2]/2.0, bar[1] + bar[3]/2.0));
        assert!(!p.on_bar(base_bar[0] + base_bar[2]/2.0, base_bar[1] + base_bar[3]/2.0));
        let image = p.frame_of("xray-portrait:0").unwrap();
        let card = p.frame_of("xray-card:0").unwrap();
        assert!(card[2] >= 280.0 && card[3] >= 90.0 && image[3] >= 66.0);
        let name = p.frame_of("xray-name:0").unwrap();
        let role = p.frame_of("xray-role:0").unwrap();
        assert!(image[0] + image[2] <= name[0] && role[1] > name[1]);
        // Optional deterministic smoke artifact; the test otherwise writes no files.
        if let Some(path) = std::env::var_os("SWIFTLY_XRAY_TEST_PNG") {
            let (list, _) = p.frame(1300.0);
            p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
        }

        // A scene without reliable matches keeps the tray at exactly the same height.
        p.set_scene_cast(Some(serde_json::from_str(r#"{"People":[],"Scenes":[]}"#).unwrap()));
        let _ = p.frame(1400.0);
        assert!(p.frame_of("xray-empty").is_some());
        assert_eq!(p.frame_of("xray-tray").unwrap(), tray);
        assert_eq!(p.frame_of("slider").unwrap(), bar);
        // The tray should survive the normal four-second controls idle timeout.
        for i in 15..=70 { let _ = p.frame(i as f64 * 100.0); }
        assert!(p.vm.controls().visible && p.frame_of("xray-tray").is_some());
        p.back(7000.0);
        let _ = p.frame(7300.0);
        assert!((p.frame_of("slider").unwrap()[1] - base_bar[1]).abs() < 1.0);
        assert!(p.frame_of("xray-tray").is_none());
    }

    #[test]
    fn xray_tray_respects_reduced_motion_and_narrow_scroll() {
        let mut env = Env::new(Size::new(360.0, 400.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        let baseline = p.frame_of("slider").unwrap();
        p.action(Action::from("xray"), 1000.0);
        let _ = p.frame(1000.0);
        let tray = p.frame_of("xray-tray").expect("instant reduced-motion tray");
        assert!(tray[0] >= 0.0 && tray[0] + tray[2] <= 360.0);
        assert!((baseline[1] - p.frame_of("slider").unwrap()[1] - 136.0).abs() < 1.0);
        let (_, max_scroll, viewport) = p.ui.scroll_of("xray-cards").expect("horizontal cast scroll");
        assert!(max_scroll > 0.0 && viewport <= tray[2] as f64);
        p.back(1000.0);
        let _ = p.frame(1000.0);
        assert!(p.frame_of("xray-tray").is_none());
        assert!((p.frame_of("slider").unwrap()[1] - baseline[1]).abs() < 1.0);
    }

    #[test]
    fn xray_skip_credits_rises_with_controls_and_clears_full_cast() {
        for (width, height, reduce) in [(1280.0, 800.0, false), (360.0, 400.0, true)] {
            let mut env = Env::new(Size::new(width, height), 1.0, swiftly_ui::Idiom::Desktop);
            env.reduce_motion = reduce;
            let mut p = xray_fixture(env);
            // A credits section with a post-credits scene produces the real Skip Credits pill.
            p.set_marks(vec![], vec![Segment::new(Art::Credits, 2400.0, 2460.0)]);
            p.jump_clock(2420.0, 1020.0);
            let _ = p.frame(1290.0);
            let base = p.frame_of("offer").expect("Skip Credits");
            let slider = p.frame_of("slider").unwrap();
            let credits = serde_json::from_str(r#"[{"Name":"Actor One","Role":"Character One"},{"Name":"Actor Two","Role":"Character Two"}]"#).unwrap();
            p.apply_scene_cast(SceneCastMessage::TitleCredits(credits));
            p.action(Action::from("xray"), 1300.0);
            let _ = p.frame(1420.0);
            let mid = p.frame_of("offer").unwrap();
            let mid_slider = p.frame_of("slider").unwrap();
            assert!(((base[1]-mid[1]) - (slider[1]-mid_slider[1])).abs() < 1.0);
            p.action(Action::from("xray-mode-full"), 1420.0);
            let (list, _) = p.frame(1610.0);
            let offer = p.frame_of("offer").unwrap();
            let tray = p.frame_of("xray-tray").unwrap();
            let toggle = p.frame_of("xray-mode-scene").expect("This scene pill");
            let control = p.frame_of("xray").unwrap();
            assert!((base[1] - offer[1] - xray_lift(&env, 1.0)).abs() < 1.0);
            assert!(offer[1] + offer[3] <= tray[1], "Skip Credits must not cover the actor cards");
            assert!((toggle[3] - control[3]).abs() < 1.0);
            assert_eq!(XRAY_CARD_RADIUS, crate::home::mac::RADIUS_LANDSCAPE);
            assert!(p.frame_of("xray-scan-note").is_none() && p.frame_of("xray-credit").is_none());
            assert!(p.frame_of("xray-full-cards").is_some() && p.frame_of("xray-card:0").is_some());
            if !reduce && let Some(path) = std::env::var_os("SWIFTLY_XRAY_FULL_CAST_TEST_PNG") {
                p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
            }
        }
    }

    #[test]
    fn xray_next_countdown_and_its_pointer_target_rise_together() {
      for (w, h) in [(1280.0, 800.0), (360.0, 400.0)] {
        let mut env = Env::new(Size::new(w, h), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        // Incidental pointer activity leaves the real VM countdown running; a deliberate
        // opening of normal controls dismisses it by design.
        p.send(PlayerIntent::ToggleControls, 1001.0);
        p.send(PlayerIntent::WakeControlsBeside, 1002.0);
        p.vm.set_next(Some(swiftly_vm::NextEpisode { id:"e2".into(), title:"Next episode".into() }));
        p.jump_clock(DURATION - 4.0, 1010.0);
        let _ = p.frame(1100.0);
        assert!(matches!(p.vm.offer().view, OfferView::Card { .. }), "expected a running countdown");
        let base = p.frame_of("card-end").expect("countdown actions");
        p.action(Action::from("xray"), 1101.0);
        let (list, _) = p.frame(1300.0);
        let raised = p.frame_of("card-end").expect("countdown still shown");
        let x = raised[0] + raised[2] / 2.0;
        assert!((base[1] - raised[1] - (xray_countdown_bottom(&env, 1.0) - player_card::BOTTOM)).abs() < 1.0);
        let panel = p.frame_of("card-panel").expect("complete countdown panel");
        let slider = p.frame_of("slider").expect("timeline");
        let mode = p.frame_of("xray-mode-full").expect("Full cast toggle");
        let panel_bottom = panel[1] + panel[3];
        assert!(panel[1] >= 0.0 && panel_bottom + 8.0 <= slider[1],
            "countdown must fit above the timeline: {panel:?} {slider:?} on {w}x{h}");
        assert!(panel_bottom + 8.0 <= mode[1], "countdown must clear the toggle too");
        assert!(p.card_hit(x, raised[1] + raised[3] / 2.0), "new countdown hit target");
        assert!(!p.card_hit(x, base[1] + base[3] / 2.0), "old blank position must not intercept");
        assert!(raised[1] + raised[3] <= p.frame_of("xray-tray").unwrap()[1]);
        let key = if w > 400.0 { "SWIFTLY_XRAY_COUNTDOWN_TEST_PNG" } else { "SWIFTLY_XRAY_NARROW_COUNTDOWN_TEST_PNG" };
        if let Some(path) = std::env::var_os(key) {
            p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
        }
      }
    }

    #[test]
    fn xray_available_for_movie_and_series_but_not_without_timeline() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = xray_fixture(env);
        assert!(p.frame_of("xray").is_some());
        // A movie with neither episodes nor chapter navigation keeps X-Ray.
        p.has_episodes = false;
        p.set_marks(Vec::new(), Vec::new());
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray").is_some());
        p.set_scene_cast(None);
        let _ = p.frame(1200.0);
        assert!(p.frame_of("xray").is_none());
        assert!(p.frame_of("xray-tray").is_none());
    }

    #[test]
    fn xray_supported_missing_offer_keeps_tab_and_unavailable_scene() {
        use swiftly_playback::xray::SceneCastUpdate;
        let mut env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(None);
        p.apply_scene_cast(SceneCastMessage::Supported(true));
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Unavailable));
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray").is_some());
        p.action(Action::from("xray"), 1100.0);
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray-empty").is_some());
        assert!(p.frame_of("xray-preparing").is_none());
        assert!(p.frame_of("xray-card:0").is_none());
        assert!(p.frame_of("xray-credit").is_none());
        p.apply_scene_cast(SceneCastMessage::Supported(false));
        let _ = p.frame(1200.0);
        assert!(p.frame_of("xray").is_none());
    }

    #[test]
    fn xray_cast_changes_on_paused_seek_and_drag_without_waiting_for_a_tick() {
        let mut env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(Some(serde_json::from_str(r#"{
            "People":[{"Name":"Actor One"},{"Name":"Actor Two"}],
            "Scenes":[{"Start":0,"End":10,"People":[0]},
                      {"Start":10,"End":20,"People":[0,1]}]
        }"#).unwrap()));
        p.send(PlayerIntent::EnginePause,1100.0);
        p.action(Action::from("xray"),1100.0);
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray-card:0").is_some() && p.frame_of("xray-card:1").is_none());
        p.send(PlayerIntent::ScrubStart,1101.0);
        p.send(PlayerIntent::ScrubMove(12.0),1101.0);
        let _ = p.ui.frame(1101.0); // no PlayerScreen tick or video/engine event
        assert!(p.frame_of("xray-card:1").is_some());
        p.send(PlayerIntent::ScrubEnd(12.0),1102.0);
        let _ = p.ui.frame(1102.0);
        assert!(p.frame_of("xray-card:1").is_some());
        p.send(PlayerIntent::SeekTo(2.0),1103.0);
        let _ = p.ui.frame(1103.0);
        assert!(p.frame_of("xray-card:1").is_none());
    }

    #[test]
    fn xray_pending_full_cast_and_refresh_are_distinct_and_safe() {
        use swiftly_playback::xray::{SceneCastUpdate, ScenePerson};
        let mut env = Env::new(Size::new(360.0, 400.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(None);
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Preparing));
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray").is_some());
        p.action(Action::from("xray"), 1100.0);
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray-preparing").is_some());
        assert!(p.frame_of("xray-card:0").is_none());
        let credits: Vec<ScenePerson> = serde_json::from_str(r#"[{"Name":"Title Actor","Role":"Character"}]"#).unwrap();
        p.apply_scene_cast(SceneCastMessage::TitleCredits(credits));
        let _ = p.frame(1200.0);
        assert!(p.frame_of("xray-mode-scene").is_some(), "general credits automatically show during the verified pending interval");
        assert!(p.xray_full_mode);
        assert!(p.frame_of("xray-card:0").is_some());
        assert!(p.frame_of("xray-preparing").is_none());
        p.action(Action::from("xray-mode-scene"), 1200.0);
        let _ = p.frame(1200.0);
        assert!(p.frame_of("xray-preparing").is_some());

        let cast = serde_json::from_str(r#"{"People":[{"Name":"Scene Actor"}],
            "Scenes":[{"Start":0,"End":11000,"People":[0]}]}"#).unwrap();
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Ready{cast,refreshing:true}));
        let _ = p.frame(1300.0);
        assert!(p.xray_refreshing && p.frame_of("xray-card:0").is_some());
        assert_eq!(p.scene_cast.as_ref().unwrap().people()[0].name, "Scene Actor");
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Refreshing(false)));
        assert_eq!(p.scene_cast.as_ref().unwrap().people()[0].name, "Scene Actor");

        // A different title with ordinary 404 can still show real, explicitly general credits.
        p.set_scene_cast(None);
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Unavailable));
        let _ = p.frame(1400.0);
        assert!(p.xray_full_mode && !p.xray_preparing);
        assert!(p.frame_of("xray-card:0").is_some());
        assert!(p.frame_of("xray-mode-scene").is_none());
    }

    #[test]
    fn xray_seed_full_cast_is_instant_then_verified_scene_and_user_choice_are_safe() {
        use swiftly_playback::xray::{SceneCastUpdate, ScenePerson};
        let mut env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(None);
        let credits: Vec<ScenePerson> = serde_json::from_str(r#"[{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Title Actor","Role":"Character A"},
            {"Id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","Name":"Another Actor","Role":"Character B"}]"#).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle = rt.handle().clone();
        let flags = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = Arc::clone(&flags);
        p.set_scene_source(Arc::new(move |_, _, _, need_credits, _| {
            seen.lock().unwrap().push(need_credits);
            let (tx, updates) = tokio::sync::mpsc::unbounded_channel();
            let task = handle.spawn(async move { let _keep = tx; std::future::pending::<()>().await; });
            SceneCastWait { task, updates }
        }), Some(credits), None);
        assert_eq!(*flags.lock().unwrap(), vec![false], "never re-fetch the known title credits");
        let _ = p.frame(1100.0);
        assert!(p.frame_of("xray").is_some(), "ready before any network capability or timeline answer");
        p.action(Action::from("xray"), 1100.0);
        let (list, _) = p.frame(1100.0);
        assert!(p.xray_full_mode && p.frame_of("xray-full-cards").is_some());
        let seeded_card_y = p.frame_of("xray-card:0").unwrap()[1];
        if let Some(path) = std::env::var_os("SWIFTLY_XRAY_SEED_TEST_PNG") {
            p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
        }
        p.apply_scene_cast(SceneCastMessage::Supported(true));
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Preparing));
        let _ = p.frame(1200.0);
        assert!(p.xray_full_mode && p.frame_of("xray-mode-scene").is_some());
        assert!((p.frame_of("xray-card:0").unwrap()[1] - seeded_card_y).abs() < 1.0,
            "async mode controls must never jump the visible card row");
        let scene = serde_json::from_str(r#"{"People":[{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Title Actor","Role":"Character A"},
            {"Name":"Unmapped Guest","Role":"Guest","Portrait":"cccccccccccccccccccccccccccccccc"}],
            "Scenes":[{"Start":0,"End":11000,"People":[0,1]}]}"#).unwrap();
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Ready {cast:scene,refreshing:false}));
        let _ = p.frame(1300.0);
        assert!(!p.xray_full_mode && p.frame_of("xray-card:1").is_some());
        assert_eq!(p.xray_person_hits.len(),1, "opaque guest has no native route");
        p.action(Action::from("xray-person:cccccccccccccccccccccccccccccccc"),1300.0);
        assert!(p.take_xray_person().is_none());
        p.action(Action::from("xray-person:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),1300.0);
        assert_eq!(p.take_xray_person().unwrap().name, "Title Actor");
        assert!(p.take_xray_person().is_none(), "one-shot actor request");
        p.action(Action::from("xray-mode-full"),1300.0);
        let _ = p.frame(1400.0);
        assert!(p.xray_full_mode, "explicit full-cast preference remains even with a valid scene");
        p.action(Action::from("xray-mode-scene"),1400.0);
        let _ = p.frame(1500.0);
        assert!(!p.xray_full_mode);
        let order = p.xray_scene_order.clone();
        let refreshed = serde_json::from_str(r#"{"People":[{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Title Actor","Role":"Character A"},
            {"Name":"Unmapped Guest","Role":"Guest","Portrait":"cccccccccccccccccccccccccccccccc"}],
            "Scenes":[{"Start":0,"End":11000,"People":[1,0]}]}"#).unwrap();
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Ready {cast:refreshed,refreshing:false}));
        let _ = p.frame(1600.0);
        assert_eq!(p.xray_scene_order, order, "same scene's refreshed matches keep their relative card order");
    }

    #[test]
    fn xray_empty_and_pending_are_outlined_nonclickable_cards() {
        use swiftly_playback::xray::SceneCastUpdate;
        let mut env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(None);
        p.apply_scene_cast(SceneCastMessage::Supported(true));
        let _ = p.frame(1100.0);
        p.action(Action::from("xray"),1100.0);
        let (list, _) = p.frame(1200.0);
        let empty = p.frame_of("xray-placeholder:0").unwrap();
        assert_eq!(empty[2..], [286.0, 92.0]);
        assert!(p.xray_person_hits.is_empty() && p.frame_of("xray-card:0").is_none());
        p.action(Action::from("xray-person:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),1200.0);
        assert!(p.take_xray_person().is_none());
        if let Some(path) = std::env::var_os("SWIFTLY_XRAY_SKELETON_TEST_PNG") {
            p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
        }
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Preparing));
        let _ = p.frame(1300.0);
        assert_eq!(p.frame_of("xray-placeholder:0").unwrap()[2..], empty[2..]);
        assert!(p.frame_of("xray-preparing").is_some());
        assert_eq!(xray_placeholder_alpha(0.0, false, false), xray_placeholder_alpha(0.5, false, false));
        assert_eq!(xray_placeholder_alpha(0.0, true, true), xray_placeholder_alpha(0.5, true, true));
        assert_ne!(xray_placeholder_alpha(0.0, true, false), xray_placeholder_alpha(0.5, true, false));
    }

    #[test]
    fn xray_native_profile_requires_exact_id_and_name_or_unique_exact_role() {
        use swiftly_playback::xray::ScenePerson;
        let person = |json: &str| -> ScenePerson { serde_json::from_str(json).unwrap() };
        let credits = vec![person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Actor One","Role":"Role One"}"#),
            person(r#"{"Id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","Name":"Actor One","Role":"Role Two"}"#)];
        assert_eq!(verified_actor_profile(&person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Actor One","Role":"Role One"}"#), &credits).as_deref(), Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(verified_actor_profile(&person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Wrong Actor","Role":"Role One"}"#), &credits).is_none());
        assert!(verified_actor_profile(&person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Actor One","Role":"Role Two"}"#), &credits).is_none());
        assert_eq!(verified_actor_profile(&person(r#"{"Name":"Actor One","Role":"Role Two","Portrait":"cccccccccccccccccccccccccccccccc"}"#), &credits).as_deref(), Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"));
        assert!(verified_actor_profile(&person(r#"{"Name":"Actor One","Portrait":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#), &credits).is_none());
        assert!(verified_actor_profile(&person(r#"{"Id":"cccccccccccccccccccccccccccccccc","Name":"Actor One","Role":"Role Two"}"#), &credits).is_none());
    }

    #[test]
    fn xray_scene_first_hint_only_paused_exact_second_clears_on_seek_and_canonical() {
        use swiftly_playback::xray::{OfferRecoveryHints, SceneCastUpdate, SceneObservationResult, XrayInfo};
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;
        let item = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let mut env = Env::new(Size::new(1280.0,800.0), 1.0, swiftly_ui::Idiom::Desktop);
        env.reduce_motion = true;
        let mut p = xray_fixture(env);
        p.set_scene_cast(None);
        let mut spec = p.vm.spec();
        spec.item_id = item.into();
        spec.request.item_id = item.into();
        spec.plan.media_source_id = Some(source.into());
        p.vm.load_title(spec, 1.0);
        p.engine_event(EngineEvent::LoadFinished { attempt: 1 }, 1000.0);
        p.engine_event(EngineEvent::Duration(2700.0),1000.0);
        p.engine_event(EngineEvent::State(EngineState::Playing),1000.0);
        p.engine_event(EngineEvent::FirstFrame,1000.0);
        p.send(PlayerIntent::WakeControls,1001.0);
        p.jump_clock(4.0,1100.0);
        let _=p.frame(1100.0);
        let model: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":2000000000
        })).unwrap();
        p.set_scene_recovery_hints(OfferRecoveryHints::from_selected(item,Some(source),Some(&model)));
        let info_body = r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"Timeline":true,"SceneFirstPreview":true,"SceneSampleSeconds":1}}"#;
        let client=Arc::new(JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,info_body)
            .route("/XRay/Scenes/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",200,
                r#"{"Schema":1,"Preview":true,"Complete":false,"Observed":true,"Second":4,"People":[{"Id":null,"Name":"Verified sample","Role":"Guest","Portrait":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Provider":"TVmaze"}],"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap());
        let info=futures_executor::block_on(XrayInfo::fetch(&client));
        p.apply_scene_cast(SceneCastMessage::Supported(true));
        p.apply_scene_cast(SceneCastMessage::SceneFirst(info));
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Preparing));
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle=rt.handle().clone();
        let calls=Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let sent=Arc::clone(&calls);
        p.set_scene_observation_source(Arc::new(move |target| {
            sent.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
            let client=Arc::clone(&client);
            let request=target.clone();
            SceneObservationWait{target,task:handle.spawn(async move {
                match request.probe(&client).await {
                    SceneObservationResult::Ready(observed)=>Some(observed),
                    _=>None,
                }
            })}
        }));
        p.action(Action::from("xray"),1100.0);
        let _=p.frame(1100.0);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),0,"no shot requested while movie runs");
        p.send(PlayerIntent::EnginePause,1101.0);
        let _=p.frame(1101.0);
        assert_eq!(p.vm.transport().phase,Phase::Paused);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1);
        rt.block_on(async {tokio::task::yield_now().await});
        p.poll_scene_observation();
        let (list, _)=p.frame(1200.0);
        if let Some(path) = std::env::var_os("SWIFTLY_XRAY_PARTIAL_TEST_PNG") {
            p.render_software(&list).write_png(std::path::Path::new(&path)).unwrap();
        }
        let observed=p.xray_observation.as_ref().expect("one sampled observation");
        assert_eq!(observed.target.second(),4);
        assert!(matches!(ScenePortraitKey::for_observation(&observed.people[0],&observed.target),Some(ScenePortraitKey::Observation{..})));
        assert!(p.frame_of("xray-card:0").is_some());
        p.action(Action::from("xray"),1200.0);
        let _=p.frame(1200.0);
        assert!(p.xray_observation.is_some() && p.current_observation_target().is_none());
        p.action(Action::from("xray"),1200.0);
        let _=p.frame(1200.0);
        assert!(p.frame_of("xray-card:0").is_some());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1,"reopen same paused frame reuses the verified observation");
        // While a direct seek is still outstanding, the last decoded picture is not a new sampled frame.
        p.vm.send(PlayerIntent::SeekTo(5.0),1.201);
        assert!(p.vm.transport().leap.is_some());
        assert!(p.current_observation_target().is_none());
        p.sync();
        let _=p.ui.frame(1201.0);
        assert!(p.frame_of("xray-card:0").is_none(),"never paint a sample over the old unlanded seek picture");
        p.vm.engine_event(EngineEvent::SeekLanded{target:5.0},1.202);
        p.jump_clock(5.0,1202.0);
        let _=p.frame(1202.0);
        assert!(p.xray_observation.is_none());
        assert!(p.frame_of("xray-card:0").is_none(),"previous second must never be shown");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1,"a new second cannot start another hint");
        let cast=serde_json::from_str(r#"{"People":[{"Name":"Canonical actor"}],"Scenes":[{"Start":0,"End":9000,"People":[0]}]}"#).unwrap();
        p.apply_scene_cast(SceneCastMessage::Timeline(SceneCastUpdate::Ready{cast,refreshing:false}));
        let _=p.frame(1400.0);
        assert!(p.xray_observation.is_none() && p.xray_observation_wait.is_none());
        assert!(p.frame_of("xray-card:0").is_some());
    }

    #[test]
    fn xray_series_regular_can_open_verified_native_profile_without_episode_credit() {
        use swiftly_playback::xray::ScenePerson;
        let person = |s:&str|->ScenePerson {serde_json::from_str(s).unwrap()};
        let series = vec![person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Series Regular","Role":"Character"}"#)];
        let matched=person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Series Regular","Role":"Character"}"#);
        assert_eq!(verified_actor_profile_with_series(&matched,&[],&series).as_deref(),Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        let wrong=person(r#"{"Id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","Name":"Series Regular","Role":"Character"}"#);
        assert!(verified_actor_profile_with_series(&matched,&[wrong],&series).is_none());
        let conflict=person(r#"{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Series Regular","Role":"Other character"}"#);
        assert!(verified_actor_profile_with_series(&matched,&[conflict],&series).is_none());
        let mut env=Env::new(Size::new(1280.0,800.0),1.0,swiftly_ui::Idiom::Desktop);
        env.reduce_motion=true;
        let mut p=xray_fixture(env);
        let cast=serde_json::from_str(r#"{"People":[{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Name":"Series Regular","Role":"Character"}],
            "Scenes":[{"Start":0,"End":11000,"People":[0]}]}"#).unwrap();
        p.set_scene_cast(Some(cast));
        p.apply_scene_cast(SceneCastMessage::SeriesCredits(series));
        p.action(Action::from("xray"),1100.0);
        let _=p.frame(1100.0);
        p.action(Action::from("xray-person:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),1100.0);
        assert_eq!(p.take_xray_person().unwrap().name,"Series Regular");
    }

    #[test]
    fn xray_verified_legacy_guest_card_clicks_only_when_explicit_and_never_navigates_after_seek() {
        use swiftly_playback::xray::{OfferRecoveryHints,XrayInfo};
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let item="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let portrait="dddddddddddddddddddddddddddddddd";
        let mut env=Env::new(Size::new(1280.0,800.0),1.0,swiftly_ui::Idiom::Desktop);
        env.reduce_motion=true;
        let mut p=xray_fixture(env);
        let mut spec=p.vm.spec();spec.item_id=item.into();spec.request.item_id=item.into();spec.plan.media_source_id=Some(source.into());
        p.vm.load_title(spec,1.0);
        p.engine_event(EngineEvent::LoadFinished{attempt:1},1000.0);
        p.engine_event(EngineEvent::Duration(2700.0),1000.0);
        p.engine_event(EngineEvent::State(EngineState::Playing),1000.0);
        p.engine_event(EngineEvent::FirstFrame,1000.0);
        p.send(PlayerIntent::WakeControls,1001.0);
        p.jump_clock(4.0,1100.0);
        let _=p.frame(1100.0);
        let model:swiftly_model::MediaSource=serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":2000000000})).unwrap();
        p.set_scene_recovery_hints(OfferRecoveryHints::from_selected(item,Some(source),Some(&model)));
        p.set_scene_cast(Some(serde_json::from_str(r#"{"People":[{"Name":"Legacy Guest","Role":"Character","Portrait":"dddddddddddddddddddddddddddddddd"}],
            "Scenes":[{"Start":0,"End":11000,"People":[0]}]}"#).unwrap()));
        let client=Arc::new(JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,
            r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"Timeline":true,"GuestProfiles":true,"GuestProfilesLegacyPortrait":true}}"#)
            .route(&format!("/XRay/GuestProfiles/{source}/Portraits/{portrait}"),200,
            r#"{"Provider":"TVmaze","PersonId":100,"Name":"Legacy Guest","CurrentRole":"Character","CreditScope":"TVmazeTelevisionCredits",
                "CreditsComplete":false,"CreditsStatus":"Available","Credits":[{"ShowId":12,"Name":"TV Show"}]}"#),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap());
        let info=futures_executor::block_on(XrayInfo::fetch(&client));
        p.apply_scene_cast(SceneCastMessage::SceneFirst(info));
        p.apply_scene_cast(SceneCastMessage::Supported(true));
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle=rt.handle().clone();
        let calls=Arc::new(std::sync::atomic::AtomicUsize::new(0));let sent=Arc::clone(&calls);
        p.set_guest_profile_source(Arc::new(move |target|{
            sent.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
            let c=Arc::clone(&client);handle.spawn(async move{target.fetch(&c).await})
        }));
        p.action(Action::from("xray"),1100.0);
        let _=p.frame(1100.0);
        assert!(p.frame_of("xray-card:0").is_some());
        assert_eq!(p.xray_guest_hits.len(),1);
        assert!(p.xray_person_hits.is_empty());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),0,"render/hover is never a provider profile request");
        let action=Action::from(format!("xray-guest:{}",p.xray_guest_hits[0].target.action_key()).as_str());
        p.action(action.clone(),1101.0);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1);
        assert!(p.take_xray_guest().is_none(),"no navigation before verified response");
        p.send(PlayerIntent::SeekTo(6.0),1102.0);
        rt.block_on(async{tokio::task::yield_now().await});
        p.poll_guest_profile(1102.0);
        assert!(p.take_xray_guest().is_none(),"seek cancelled pending profile");
        p.vm.engine_event(EngineEvent::SeekLanded{target:6.0},1.103);
        p.jump_clock(6.0,1103.0);
        let _=p.frame(1103.0);
        p.action(action,1104.0);
        rt.block_on(async{tokio::task::yield_now().await});
        p.poll_guest_profile(1105.0);
        let open=p.take_xray_guest().expect("explicit validated legacy guest");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),2);
        assert_eq!(open.data.profile.name,"Legacy Guest");
        assert_eq!(open.data.profile.credits[0].name,"TV Show");
        assert!(!p.is_closed(),"verified response is handed off; normal Suite navigation owns the close");
        assert!(p.take_xray_guest().is_none());
        let failed=Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen=Arc::clone(&failed);let handle=rt.handle().clone();
        p.set_guest_profile_source(Arc::new(move |_| {
            seen.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
            handle.spawn(async {swiftly_playback::xray::GuestProfileOutcome::Unavailable{retry_after:Some(30)}})
        }));
        p.action(Action::from("xray"),1200.0);
        let _=p.frame(1200.0);
        let retry=Action::from(format!("xray-guest:{}",p.xray_guest_hits[0].target.action_key()).as_str());
        p.action(retry.clone(),1201.0);
        rt.block_on(async{tokio::task::yield_now().await});
        p.poll_guest_profile(1202.0);
        assert!(p.take_xray_guest().is_none() && !p.is_closed(),"failed profile never navigates or closes playback");
        p.action(retry,1203.0);
        assert_eq!(failed.load(std::sync::atomic::Ordering::SeqCst),1,"explicit retry respects provider cooldown");
    }

    #[test]
    fn xray_full_scan_requires_explicit_confirmation_and_current_source() {
        use swiftly_playback::xray::{XrayInfo, FullScanOffer, FullScanOutcome};
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let client=JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,
            r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"FullAnalysis":true,"MaxBytes":8589934592,"MaxSeconds":3600}}"#),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        let info=futures_executor::block_on(XrayInfo::fetch(&client));
        let source="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let offer=FullScanOffer::new(info,Some(source)).unwrap();
        let env=Env::new(Size::new(1280.0,800.0),1.0,swiftly_ui::Idiom::Desktop);
        let mut p=xray_fixture(env);
        let mut spec=p.vm.spec();
        spec.plan.media_source_id=Some(source.into());
        p.vm.load_title(spec,1.0);
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle=rt.handle().clone();
        let calls=Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let sent=Arc::clone(&calls);
        p.set_scene_scan_source(Arc::new(move |offer| {
            sent.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
            SceneScanWait{offer,task:handle.spawn(async{FullScanOutcome::Accepted})}
        }));
        p.apply_scene_cast(SceneCastMessage::ScanOffer(Some(offer.clone())));
        assert!(p.scan_offer_available());
        p.xray_open=true;
        p.action(Action::from("xray-scan"),1000.0);
        assert!(p.xray_scan_confirm.is_some());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),0);
        p.action(Action::from("xray-scan-cancel"),1000.0);
        assert!(p.xray_scan_confirm.is_none());
        p.action(Action::from("xray-scan"),1000.0);

        // Change the source while confirmation is pending. Even a stale confirm action
        // cannot submit the prior selected release or substitute the new one.
        let mut spec=p.vm.spec();
        spec.plan.media_source_id=Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into());
        p.vm.load_title(spec,1.0);
        p.confirm_scene_scan();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),0);

        let mut spec=p.vm.spec();
        spec.plan.media_source_id=Some(source.into());
        p.vm.load_title(spec,1.0);
        p.apply_scene_cast(SceneCastMessage::ScanOffer(Some(offer)));
        p.xray_open=true;
        p.action(Action::from("xray-scan"),1000.0);
        p.action(Action::from("xray-scan-confirm"),1000.0);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1);
        rt.block_on(async{ for _ in 0..10 {tokio::task::yield_now().await;} });
        p.poll_scene_scan();
        assert!(p.xray_scan_requested);
        assert!(!p.scan_offer_available());
        // A second confirm cannot resubmit the same accepted scan.
        p.confirm_scene_scan();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst),1);
    }

    #[test]
    fn xray_portraits_are_native_or_exact_release_only() {
        let mut guest: swiftly_playback::xray::ScenePerson = serde_json::from_str(
            r#"{"Name":"Guest","Portrait":"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"}"#).unwrap();
        let source = Some("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
        assert_eq!(ScenePortraitKey::for_person(&guest, source),
            Some(ScenePortraitKey::Release { source:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                token:"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into() }));
        assert!(ScenePortraitKey::for_person(&guest, None).is_none());
        assert!(ScenePortraitKey::for_person(&guest, Some("https://bad.example")).is_none());
        guest.portrait = Some("../arbitrary".into());
        assert!(ScenePortraitKey::for_person(&guest, source).is_none());
        guest.id = Some("cccccccccccccccccccccccccccccccc".into());
        assert_eq!(ScenePortraitKey::for_person(&guest, source),
            Some(ScenePortraitKey::Native("cccccccccccccccccccccccccccccccc".into())));
        // A known Jellyfin guest may have an unavailable native portrait; a valid
        // release-specific TVmaze fallback takes precedence in that case.
        guest.portrait = Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into());
        assert!(matches!(ScenePortraitKey::for_person(&guest, source), Some(ScenePortraitKey::Release { .. })));
    }

    #[test]
    fn xray_source_switch_cancels_old_analysis_and_delivers_new_timeline() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle = rt.handle().clone();
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        let first_source = p.vm.spec().plan.media_source_id.clone();
        let next_source = Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned());
        let wanted = next_source.clone();
        p.set_scene_source(Arc::new(move |_, source, _, _, _| {
            let result = source == wanted;
            let (tx, updates) = tokio::sync::mpsc::unbounded_channel();
            let task = handle.spawn(async move {
                if result {
                    let cast = serde_json::from_str(r#"{"People":[],"Scenes":[]}"#).unwrap();
                    let _ = tx.send(SceneCastMessage::Timeline(swiftly_playback::xray::SceneCastUpdate::Ready{cast, refreshing:false}));
                } else {
                    std::future::pending::<()>().await
                }
            });
            SceneCastWait { task, updates }
        }), None, None);
        assert_ne!(first_source, next_source);
        let old = p.xray_wait.as_ref().unwrap().task.abort_handle();

        let mut next = p.vm.spec();
        next.plan.media_source_id = next_source;
        p.vm.load_title(next, 0.0);
        p.start_scene_cast(None,None);
        rt.block_on(async {
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
        });
        assert!(old.is_finished(), "discarded file's retry task was aborted");
        p.poll_scene_cast();
        assert!(p.scene_cast.is_some(), "current file's completed timeline applied");
        assert!(p.xray_wait.is_none());
    }

    /// F-348: the picture does not wait for the sections, the next episode and the account; they join while it plays.
    #[test]
    fn the_rest_of_a_title_joins_while_it_plays() {
        use std::task::Poll;
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut p = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::Playing, 0.0);
        p.vm.set_next(None);
        p.has_next = false;
        let here = Rc::new(std::cell::Cell::new(false));
        let gate = Rc::clone(&here);
        p.set_late(Some(Box::new(move || {
            if !gate.get() {
                return Poll::Pending;
            }
            Poll::Ready(Some(crate::player_host::LateParts {
                sections: vec![Segment::new(
                    swiftly_playback::sections::Art::IntroSegment,
                    10.0,
                    40.0,
                )],
                chapters: Vec::new(),
                trickplay: None,
                scene_cast: None,
                next: Some(swiftly_vm::NextEpisode {
                    id: "e2".into(),
                    title: "Ebbe".into(),
                }),
                still: None,
                next_code: Some("S1 · F2".into()),
                account_next: Some(true),
                convert_allowed: Some(false),
            }))
        })));
        let _ = p.frame(16.0);
        assert!(p.vm.spec().next.is_none() && !p.has_next);
        assert!(p.wants_frame(), "it asks again");
        here.set(true);
        let _ = p.frame(32.0);
        assert_eq!(p.vm.spec().next.map(|n| n.id).as_deref(), Some("e2"));
        assert!(p.has_next && p.late.is_none());
        assert_eq!(p.sections.len(), 1);
        assert_eq!(p.next_code.as_deref(), Some("S1 · F2"));
        assert_eq!(p.account_convert, Some(false));
    }

    #[test]
    fn the_system_widgets_get_no_length_a_window_position_and_no_next() {
        let mut p = channel(20.0);
        let np = p.now_playing().expect("now playing");
        assert_eq!(np.meta.duration_s, None);
        assert_eq!(np.position_s, 100.0);
        assert!(!np.has_next, "a channel has no next title");
        assert!(
            !p.key(PlayerKey::NextEpisode, 2000.0),
            "the media key next does nothing"
        );
    }
}

#[cfg(test)]
mod delay_text_tests {
    #[test]
    fn the_offset_is_written_in_the_language_of_the_app() {
        for (language, later, earlier) in [
            ("de", "+0,05 s", "\u{2212}1,50 s"),
            ("en", "+0.05 s", "\u{2212}1.50 s"),
            ("ru", "+0,05 с", "\u{2212}1,50 с"),
        ] {
            swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(language)));
            let said = (super::delay_text(50), super::delay_text(-1500));
            swiftly_l10n::set_thread_locale(None);
            assert_eq!(said, (later.to_owned(), earlier.to_owned()), "{language}");
        }
    }
}

#[cfg(test)]
mod near_rows_tests {
    use super::rows_near;

    #[test]
    fn only_rows_near_the_view_are_built_whatever_their_heights() {
        // 1000 rows of 44, every tenth one of 56.
        let mut tops = vec![0.0_f32];
        for i in 0..1000 {
            tops.push(tops[i] + if i % 10 == 0 { 56.0 } else { 44.0 });
        }
        let end = tops[1000];
        for step in 0..200 {
            let pos = (end - 700.0) * step as f32 / 199.0;
            let (from, to) = rows_near(&tops, pos, 700.0);
            assert!(tops[from] <= pos && tops[to] >= pos + 700.0, "{pos}");
            assert!(to - from < 60, "{from}..{to}");
        }
        assert_eq!(rows_near(&tops, 0.0, 700.0).0, 0);
        assert_eq!(rows_near(&tops, end - 700.0, 700.0).1, 1000);
        assert_eq!(rows_near(&[], 0.0, 700.0), (0, 0));
        assert_eq!(rows_near(&[0.0], 0.0, 700.0), (0, 0));
    }
}
