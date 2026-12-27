//! The engine seam: the `PlaybackEngine` trait, its load request, and the events engines send
//! back (Sources/Shared/PlaybackBackend.swift:7-48).
//!
//! UniFFI foreign traits are synchronous and nonisolated (a UniFFI rule), so every
//! command returns `()` (or an immediate answer) and results come back as [`EngineEvent`]s. The
//! attribute `#[uniffi::export(with_foreign)]` is put on the trait by `swiftly-uniffi`; this crate
//! stays free of the macro.

use swiftly_rules::buffer_level::BufferLevel;

/// A rectangle in points, for [`PlaybackEngine::place`] (`place(in:)`, PlaybackBackend.swift:36).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// How a chosen subtitle gets onto the picture (D4: `SubtitleRoute`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleRoute {
    /// The engine delivers cues; the app draws them.
    Cues,
    /// The engine draws it itself (PGS in mpv).
    EngineDrawn,
    /// This engine cannot show the track; it stays off (PlaybackBackend.swift:38).
    Unsupported,
}

/// Picture-in-picture command; a no-op without PiP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipCmd {
    /// Start PiP.
    Start,
    /// Stop PiP.
    Stop,
    /// Rebuild/refresh the controller.
    Refresh,
}

/// An external subtitle file handed over at load (AetherPlayerEngine.swift:145-150).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSubtitle {
    /// Address of the file.
    pub url: String,
    /// Display title of the stream, if known.
    pub name: Option<String>,
    /// Language of the stream, if known.
    pub language: Option<String>,
    /// Forced flag of the stream.
    pub is_forced: bool,
    /// `srt` when the address has no file extension, else none.
    pub format_hint: Option<String>,
}

/// What kind of live stream the engine opens (Live TV core plan 5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveKind {
    /// An HLS playlist.
    Hls,
    /// A raw MPEG-TS stream.
    Ts,
}

/// How fast a channel change must start; the engines pick their small-buffer settings from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZapProfile {
    /// Smallest start buffer: a channel change.
    Fast,
}

/// The extra a live load carries; `EngineLoad::start` is `None` for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveLoad {
    /// Stream kind.
    pub kind: LiveKind,
    /// Seconds of back buffer the engine keeps for stepping behind live; 0 = none.
    pub dvr_seconds: u32,
    /// Start profile.
    pub zap: ZapProfile,
}

/// Everything an engine needs to open a title (D4: `EngineLoad`).
#[derive(Debug, Clone, PartialEq)]
pub struct EngineLoad {
    /// Address to open.
    pub url: String,
    /// Own headers sent along.
    pub headers: Vec<(String, String)>,
    /// Start position; `None` for from the beginning (a start of 0.5 s or less).
    pub start: Option<f64>,
    /// The wanted audio track goes in with the load (a selection afterwards reloads).
    pub audio_server_index: Option<i64>,
    /// The wanted subtitle track (`-1` none).
    pub subtitle_server_index: i64,
    /// External subtitle files, in the order of their engine track ids.
    pub external_subtitles: Vec<ExternalSubtitle>,
    /// Open with the software decoder right away.
    pub software_decode: bool,
    /// Buffer level (`pufferstufe`).
    pub buffer_level: BufferLevel,
    /// Frame-rate matching (`bildrateAnpassen`).
    pub frame_rate_match: bool,
    /// `Some` for a live channel: the engine uses its live profile and never reports a duration.
    pub live: Option<LiveLoad>,
}

/// The thin driver behind the player (D4). Commands return at once; results arrive as
/// [`EngineEvent`]s through `PlayerVm::engine_event`.
pub trait PlaybackEngine: Send + Sync {
    /// Opens and starts loading.
    fn load(&self, request: EngineLoad);
    /// Plays.
    fn play(&self);
    /// Pauses.
    fn pause(&self);
    /// Seeks to a position in seconds.
    fn seek(&self, seconds: f64);
    /// Playback speed.
    fn set_rate(&self, tempo: f32);
    /// Volume 0...100.
    fn set_volume(&self, percent: u8);
    /// Audio delay in milliseconds.
    fn set_audio_delay(&self, milliseconds: i32);
    /// Subtitle delay in milliseconds (positive: later). Engines that draw the cues themselves
    /// (mpv) apply it, the others let the host's cue drawing shift; the default does nothing.
    fn set_subtitle_delay(&self, _milliseconds: i32) {}
    /// How text subtitles look when the engine draws them itself (mpv/libass). Takes effect at once, also
    /// for the cue on screen; engines that do not draw text ignore it.
    fn set_subtitle_style(&self, _style: &SubtitleTextStyle) {}
    /// Selects an audio track by server index; `false` if the engine has no such track.
    fn select_audio(&self, server_index: i32) -> bool;
    /// Selects a subtitle track by server index (`-1` off).
    fn select_subtitle(&self, server_index: i32) -> SubtitleRoute;
    /// Fill the frame instead of fitting it.
    fn set_fill(&self, on: bool);
    /// The picture format: whole picture, zoomed onto the real picture (burnt-in bars cut away, sides keep their margin)
    /// or filling the frame. Engines without the zoom keep the whole picture for [`PictureMode::Zoom`].
    fn set_picture(&self, mode: PictureMode) {
        self.set_fill(mode == PictureMode::Fill);
    }
    /// Places the video surface.
    fn place(&self, rect: Rect);
    /// Jumps to the live edge; engines without a live mode ignore it.
    fn live_edge(&self);
    /// Stops; `reset_display` also resets the display mode.
    fn stop(&self, reset_display: bool);
    /// Picture in picture.
    fn pip(&self, command: PipCmd);
    /// Audio passthrough and exclusive device access (`Player.passthrough(spdif:exclusive:)`),
    /// prepared as switches: effective from the next load. Engines that cannot do it ignore it
    /// (`Capabilities::audio_passthrough` says which can).
    fn set_audio_output(&self, _mode: &crate::decoder_choice::AudioOutputMode) {}
}

/// The look of text subtitles as plain numbers, the same for every engine that draws them (`SubtitleLook` in
/// `swiftly-support` turns into this). Sizes are shares of the picture, so the text keeps its weight in any window:
/// the Apple overlay's text is `picture height * 0.0625 * base scale * size step` tall.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleTextStyle {
    /// Font family as the engine's font lookup knows it.
    pub font: String,
    /// Text size (em) as a share of the picture height.
    pub text_share: f64,
    /// Fill colour `0xRRGGBB`.
    pub colour: u32,
    /// Outline thickness as a share of the text size (0 = none).
    pub outline_em: f64,
    /// Hard shadow below the text.
    pub shadow: bool,
    /// Box behind the text.
    pub background: bool,
    /// Opacity of that box, 0 to 255 (the look's `BoxOpacity`: 128 is black at 50 %).
    pub box_alpha: u32,
    /// Distance of the text from the bottom of the picture: this many points (logical pixels at the window's UI
    /// scale; 16 like the Apple overlay) ...
    pub margin_px: f64,
    /// Height of the picture on screen in points (window height / UI scale, letterboxing taken out). The frame the
    /// engine draws is the picture at some pixel size, so a point is `frame height / picture_pt` frame pixels.
    /// 0 = unknown: a point is one frame pixel.
    pub picture_pt: f64,
    /// ... plus this share of the picture height (the "raised" position).
    pub margin_share: f64,
    /// ASS and SSA keep the file's own style (colours, outline, bold, italic, position).
    pub keep_file_style: bool,
}

/// The engine's playback state (D4: `State(Idle|Loading|Playing|Paused|Seeking|Ended|Error)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineState {
    /// Nothing loaded.
    Idle,
    /// Opening.
    Loading,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Seeking.
    Seeking,
    /// The stream ended; final for the engine (a replay is a new load).
    Ended,
    /// An error with the engine's message and error kind.
    Error {
        /// Engine message.
        message: String,
        /// Error kind, shown in brackets (`errorInfo.kind`).
        kind: Option<String>,
    },
}

/// A track as the engine lists it (`TrackInfo` in AetherPlayerEngine.swift:383).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineTrack {
    /// The engine's track id (the server's `Index` for the file's own tracks).
    pub id: i64,
    /// Codec name.
    pub codec: String,
    /// Language.
    pub language: Option<String>,
    /// Name.
    pub name: String,
    /// Channels (audio).
    pub channels: i64,
    /// Default flag.
    pub is_default: bool,
    /// Forced flag.
    pub is_forced: bool,
}

/// Body of a subtitle cue (AetherPlayerEngine.swift:462-465).
#[derive(Debug, Clone, PartialEq)]
pub enum CueBody {
    /// Plain text.
    Text(String),
    /// Styled text runs; the app flattens them.
    Rich(Vec<String>),
    /// A bitmap (RGBA) placed on a canvas.
    Image {
        /// Position on the canvas.
        position: Rect,
        /// Canvas size (width, height).
        canvas: (f64, f64),
    },
}

/// A timed subtitle cue.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Cue id.
    pub id: i64,
    /// Start in source time (seconds).
    pub start: f64,
    /// End in source time (seconds).
    pub end: f64,
    /// Content.
    pub body: CueBody,
}

/// How the audio reaches the output (`audioDelivery`); only the failing case matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioDelivery {
    /// Playing normally (any non-failing delivery).
    Ok,
    /// The source has sound and none of it could be delivered
    /// (`droppedNoPipeline`, AetherPlayerEngine.swift:231).
    DroppedNoPipeline,
}

/// Where the sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// AirPlay.
    AirPlay,
    /// Cast.
    Cast,
    /// This device.
    Local,
}

/// What the engine has to show, as far as it can tell: a clock alone does not prove a picture (after a jump on a dead server
/// AetherEngine's clock runs on to the end with nothing to show).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Supply {
    /// Pictures handed to the display so far; it only grows while this engine lives. `None`: the engine cannot tell, its clock
    /// is trusted.
    pub pictures: Option<u64>,
    /// Seconds of the title that lie ready ahead of the clock; `None` when unknown.
    pub ahead: Option<f64>,
    /// Bytes read from the source so far; `None` when unknown.
    pub bytes: Option<u64>,
    /// The engine itself says it plays and waits for data.
    pub waiting: bool,
}

/// Driver to core (D4). The host forwards these to `PlayerState::apply`.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// What there is to show. Sent before the clock it belongs to and whenever `waiting` changes.
    Supply(Supply),
    /// Playback state changed.
    State(EngineState),
    /// The first picture is ready for display (`hasFirstFrameReadyForDisplay`).
    FirstFrame,
    /// The clock: position and the source time used for subtitle cues.
    Clock {
        /// Playback position in seconds.
        position: f64,
        /// Source time in seconds.
        source_time: f64,
    },
    /// Duration in seconds.
    Duration(f64),
    /// The first positive duration from the newly opened file (not a stale property from the previous load).
    OpenedDuration(f64),
    /// Source picture size, pixel aspect ratio already applied to the width.
    VideoSize {
        /// Width.
        width: f64,
        /// Height.
        height: f64,
    },
    /// The engine's track lists and its active tracks.
    Tracks {
        /// Audio tracks.
        audio: Vec<EngineTrack>,
        /// Subtitle tracks.
        subtitles: Vec<EngineTrack>,
        /// Active audio track id.
        active_audio: Option<i64>,
        /// Active subtitle track id.
        active_subtitle: Option<i64>,
    },
    /// The subtitle cues the engine currently holds.
    Cues(Vec<Cue>),
    /// Audio delivery changed.
    AudioDelivery(AudioDelivery),
    /// Output route changed.
    Route(Route),
    /// PiP possible or not.
    PipPossible(bool),
    /// PiP active or not.
    PipActive(bool),
    /// The user returned from PiP.
    PipRestoreUi,
    /// The display mode was switched (HDR/frame rate).
    DisplayModeSwitch,
    /// The `load` call of this attempt returned successfully.
    LoadFinished {
        /// The attempt number from [`Command::Load`]'s `ArmStartWatchdog`.
        attempt: u32,
    },
    /// The `load` call of this attempt failed.
    LoadFailed {
        /// The attempt number.
        attempt: u32,
        /// Error text of the engine.
        message: String,
        /// Error kind of the engine.
        kind: Option<String>,
    },
    /// The 30 s start watchdog of this attempt fired.
    StartWatchdog {
        /// The attempt number.
        attempt: u32,
    },
    /// A seek to `target` has landed.
    SeekLanded {
        /// The target the seek was started with.
        target: f64,
    },
    /// The live window: the seekable range, the playback position and the distance to the live edge, all in
    /// seconds. Sent instead of `Duration` and an absolute clock when the load was live.
    Live {
        /// Start of the seekable window.
        start: f64,
        /// End of the seekable window (the live edge).
        end: f64,
        /// Playback position inside the window.
        position: f64,
        /// Seconds behind the live edge.
        behind: f64,
    },
    /// The live source stopped delivering (reset, dead playlist); the session retunes.
    LiveLost,
    /// The live playlist ended (`ENDLIST` / end of stream); the session retunes.
    LiveEnded,
}

/// The picture format of the player: one choice in the "Bild" menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PictureMode {
    /// The whole picture, nothing cut (bars of the file stay).
    #[default]
    Original,
    /// The real picture (without burnt-in black bars) as large as the frame lets it, sides keep their margin.
    Zoom,
    /// The picture fills the frame, edges are cut, nothing is distorted.
    Fill,
}

impl PictureMode {
    /// The word stored in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Zoom => "zoom",
            Self::Fill => "fill",
        }
    }

    /// Reads a stored word; anything unknown is the whole picture.
    pub fn from_key(word: &str) -> Self {
        match word {
            "zoom" => Self::Zoom,
            "fill" => Self::Fill,
            _ => Self::Original,
        }
    }
}
