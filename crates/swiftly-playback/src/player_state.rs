//! The pure, engine-neutral player state machine (Sources/Shared/AetherPlayerEngine.swift,
//! the facade part).
//!
//! `apply(event)` takes what an engine reports, `intent(...)` what the user or the screen wants;
//! both return [`Command`]s for the host to run (engine calls and host notifications). No I/O,
//! no clock: the 30 s start watchdog is a command the host arms and an event it feeds back.
//!
//! Rules ported 1:1:
//! - the seek target is shown instead of the clock until the seek lands (`:287-292`);
//! - `last_good` is the last clock value before a seek or a failure (`:222`, `:301`);
//! - the first picture settles the start (`:207-218`);
//! - a failure in the last 3 s is the end, not a failure (`:276-283`);
//! - no picture within 30 s is a failure (`:186-196`);
//! - tracks are applied without repeats (`:400-430`);
//! - external subtitle files map to engine track ids (`:139-150`, `:418`);
//! - cue choice and delay (`:454-477`).

use std::collections::HashMap;

use swiftly_jellyfin::TrackIndices;
use swiftly_livetv::LiveLostCause;
use swiftly_model::MediaStream;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_rules::delay::Delay;
use swiftly_rules::episodes_end;

use crate::engine::Supply;
use crate::engine::{
    AudioDelivery, Cue, CueBody, EngineEvent, EngineLoad, EngineState, EngineTrack,
    ExternalSubtitle, LiveLoad, PictureMode, PipCmd, PlaybackEngine, Rect, Route,
};
use crate::live_state::{LiveEvent, LivePlayback};
use crate::track_mapping::{SubtitleFile, live_numbers};

/// Seconds without a picture before the start counts as failed (AetherPlayerEngine.swift:191).
/// The ONE start timeout of every host: Swift reads it as `PlayerStartTimeout.seconds` (Sources/Shared), pinned by a test below.
pub const START_WATCHDOG_SECONDS: f64 = 30.0;
/// A failure this close to the end is the end of the film (AetherPlayerEngine.swift:279).
pub const END_FAILURE_WINDOW: f64 = 3.0;
/// Starts at or below this many seconds count as "from the beginning" (`:126`).
pub const START_THRESHOLD: f64 = 0.5;
/// A clock this close to the engine's duration is the end of the file, even when the engine never reports `Ended`
/// (AVPlayer's end notification does not always come; a tap on the centre button then did nothing).
pub const END_REACHED_TOLERANCE: f64 = 0.25;
/// Seconds of clock without a new picture (and with nothing ready) before the clock no longer counts.
pub const PICTURE_GAP: f64 = 2.0;
/// This little ahead of the clock is nothing.
const NOTHING_AHEAD: f64 = 0.05;
/// A clock this far past a jump's target runs.
const CLOCK_STEP: f64 = 0.05;
/// A clock this far past a jump's target played something there (an engine that cannot count its pictures).
const JUMP_PLAYED: f64 = 0.25;
/// A jump this close to the end aims at the end itself.
const JUMP_END_MARGIN: f64 = 2.0;

/// The speed while a hold on the picture runs (the "hold for 2x" gesture of every host).
pub const HOLD_RATE: f32 = 2.0;

/// The hold on the picture, one explicit state. While it is `On` the engine runs at [`HOLD_RATE`] and the chosen
/// speed ([`PlayerState::tempo`]) stays what the person picked (menu mark, memory); `Off` plays at the chosen speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoldBoost {
    /// No hold: the engine runs at the chosen speed.
    #[default]
    Off,
    /// A hold is down: the engine runs at [`HOLD_RATE`].
    On,
}

/// What the engine opens (`EngineRequest`, AetherPlayerEngine.swift:31).
#[derive(Debug, Clone, PartialEq)]
pub struct EngineRequest {
    /// Item id; empty for a file on the device without a server description.
    pub item_id: String,
    /// The server's streams of the chosen source.
    pub streams: Vec<MediaStream>,
    /// Source runtime in seconds (the duration until the engine knows it).
    pub runtime: f64,
    /// External subtitle files with full addresses.
    pub subtitle_files: Vec<SubtitleFile>,
    /// Address to open.
    pub url: String,
    /// Own headers.
    pub headers: Vec<(String, String)>,
    /// Software-decoder hint from the first-frame rules.
    pub software_decode: bool,
    /// Buffer level.
    pub buffer_level: BufferLevel,
    /// Frame-rate matching.
    pub frame_rate_match: bool,
    /// The engine's base id for external subtitle tracks (`externalSubtitleTrackIDBase`).
    pub external_track_id_base: i64,
}

/// What the host should do. Engine calls map 1:1 to [`PlaybackEngine`] methods; the rest are
/// notifications for the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `PlaybackEngine::load`.
    Load(EngineLoad),
    /// `PlaybackEngine::play`.
    Play,
    /// `PlaybackEngine::pause`.
    Pause,
    /// `PlaybackEngine::seek`; the host answers with `SeekLanded`.
    Seek(f64),
    /// `PlaybackEngine::live_edge`: jump to the live edge of a channel.
    LiveEdge,
    /// `PlaybackEngine::set_rate`.
    SetRate(f32),
    /// `PlaybackEngine::set_volume`.
    SetVolume(u8),
    /// `PlaybackEngine::set_audio_delay` in milliseconds.
    SetAudioDelay(i32),
    /// `PlaybackEngine::set_subtitle_delay` in milliseconds.
    SetSubtitleDelay(i32),
    /// `PlaybackEngine::select_audio`.
    SelectAudio(i64),
    /// `PlaybackEngine::select_subtitle` with the engine's track id.
    SelectSubtitle(i64),
    /// `PlaybackEngine::select_subtitle(-1)`: the engine may switch a forced or default track on
    /// by itself; the app's own rule decided already (`:426-428`).
    ClearSubtitle,
    /// `PlaybackEngine::set_picture`.
    SetPicture(PictureMode),
    /// `PlaybackEngine::stop`.
    Stop {
        /// Also reset the display mode.
        reset_display: bool,
    },
    /// Arm the start watchdog for this attempt; the host sends `StartWatchdog` after `seconds`.
    ArmStartWatchdog {
        /// Attempt number.
        attempt: u32,
        /// Delay.
        seconds: f64,
    },
    /// Disarm the start watchdog (the picture is there).
    CancelStartWatchdog,
    /// The running state changed (`avRunning`: idle timer, PiP state).
    Running(bool),
    /// Show the start error (`avFailed`).
    Failed(String),
    /// A wanted track is not in the engine; hand over (`avHandOver`).
    HandOver {
        /// The server subtitle index.
        subtitle: i64,
        /// Why.
        reason: String,
    },
    /// The running tracks, for the start and progress report.
    ReportTracks(TrackIndices),
    /// A log line (`AppLog`).
    Log(String),
    /// A live channel stopped delivering or ended: it is lost, never "finished". The host forwards it to the live
    /// session, which retunes (Live TV core plan 4.4).
    LiveLost(LiveLostCause),
}

impl Command {
    /// Runs an engine call on `engine`; returns `false` for host notifications.
    pub fn run(&self, engine: &dyn PlaybackEngine) -> bool {
        match self {
            Self::Load(r) => engine.load(r.clone()),
            Self::Play => engine.play(),
            Self::Pause => engine.pause(),
            Self::Seek(s) => engine.seek(*s),
            Self::LiveEdge => engine.live_edge(),
            Self::SetRate(t) => engine.set_rate(*t),
            Self::SetVolume(p) => engine.set_volume(*p),
            Self::SetAudioDelay(ms) => engine.set_audio_delay(*ms),
            Self::SetSubtitleDelay(ms) => engine.set_subtitle_delay(*ms),
            Self::SelectAudio(i) => {
                engine.select_audio(i32::try_from(*i).unwrap_or(-1));
            }
            Self::SelectSubtitle(i) => {
                engine.select_subtitle(i32::try_from(*i).unwrap_or(-1));
            }
            Self::ClearSubtitle => {
                engine.select_subtitle(-1);
            }
            Self::SetPicture(mode) => engine.set_picture(*mode),
            Self::Stop { reset_display } => engine.stop(*reset_display),
            _ => return false,
        }
        true
    }
}

/// What the screen or the user wants.
#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    /// Open the address and start at this position (`load(start:)`, `:115`).
    Start(f64),
    /// Seek (`move(to:)`, `:308`).
    Seek(f64),
    /// Jump to the live edge; a film ignores it.
    LiveEdge,
    /// Pause.
    Pause,
    /// Resume; after the end it replays from 0.
    Resume,
    /// Playback speed (`tempo`, `:341`).
    SetTempo(f32),
    /// The hold on the picture starts (`true`) or ends (`false`). Starting does nothing unless the title plays and
    /// the chosen speed is below [`HOLD_RATE`]; ending does nothing without a hold. Never changes the chosen speed.
    Hold(bool),
    /// Volume in percent (`:349`).
    SetVolume(i32),
    /// Fill the frame (`:353`).
    SetFill(bool),
    /// The picture format: original, zoom or fill.
    SetPicture(PictureMode),
    /// Switch the audio track by server index (`:372`).
    SwitchAudio(i64),
    /// Select a subtitle by server index, `-1` off (`:433`).
    SelectSubtitle(i64),
    /// Subtitle delay (`:67`).
    SetSubtitleDelay(Delay),
    /// Audio delay (`:68`).
    SetAudioDelay(Delay),
    /// Stop (`:63`).
    Stop {
        /// Also reset the display mode.
        reset_display: bool,
    },
    /// PiP; the engine decides (a no-op without PiP).
    Pip(PipCmd),
}

/// The subtitle cues on screen now (`refreshSubtitle`, `:454-477`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActiveCues {
    /// The text lines joined with line breaks; `\N` becomes a line break.
    pub text: Option<String>,
    /// Ids of the bitmap cues on screen.
    pub images: Vec<i64>,
}

/// The player state. Pure data; feed it events and intents.
#[derive(Debug, Clone)]
pub struct PlayerState {
    request: EngineRequest,
    audio_index: Option<i64>,
    subtitle_index: i64,
    audio_applied: Option<i64>,
    subtitle_applied: Option<i64>,
    /// The subtitle index already handed over because the engine lacked it (reported once).
    handed_over_subtitle: Option<i64>,
    /// The track drawn before a pick was already cleared for this pick: the engine has not echoed it yet, so a
    /// second list must not send the same clear again.
    pick_cleared: bool,
    /// A hand-pick whose external file the engine may still be adding: the next track list decides, not this one.
    pick_grace: bool,
    external_track_ids: HashMap<i64, i64>,
    attempt: u32,
    seek_target: Option<f64>,
    last_position: f64,
    clock: f64,
    source_time: f64,
    duration: f64,
    /// A converted stream: its first lengths are short and grow (see `SectionLogic::effective_duration`).
    growing_duration: bool,
    video_size: (f64, f64),
    ended: bool,
    picture_shown: bool,
    stopped: bool,
    running: bool,
    failure_reported: bool,
    tempo: f32,
    hold: HoldBoost,
    picture: PictureMode,
    subtitle_delay: Delay,
    audio_delay: Delay,
    engine_state: EngineState,
    engine_audio: Vec<EngineTrack>,
    engine_subtitles: Vec<EngineTrack>,
    active_audio: Option<i64>,
    active_subtitle: Option<i64>,
    /// A channel's tracks as `(server number, engine number)`, audio and subtitles; the engine lists above then carry the
    /// server's numbers. Empty for films: every engine numbers those as the server does.
    live_audio_numbers: Vec<(i64, i64)>,
    live_subtitle_numbers: Vec<(i64, i64)>,
    cues: Vec<Cue>,
    route: Route,
    pip_possible: bool,
    pip_active: bool,
    /// `Some` while a live channel plays: no duration, no end, no resume.
    live: Option<LiveLoad>,
    /// What the engine has to show ([`EngineEvent::Supply`]); all unknown until it says so.
    supply: Supply,
    /// A jump went out and no picture came since.
    awaits_picture: bool,
    /// Where the clock stood at the last new picture.
    pictured_at: f64,
    /// The clock runs without a picture: it counts neither as played nor as the end.
    clock_empty: bool,
    /// The target of a jump that landed in an engine that cannot count its pictures, until its clock moves on from there.
    /// libmpv lands on a dead server too, and then says that the file is over.
    landed: Option<f64>,
    /// Where the title stood when such an engine sought without being asked, until its clock runs on from there. libmpv does
    /// so when a jump finds no data: it seeks to the last frame and says its time is the full length, though nothing played
    /// ("seeking to last frame"). It never does at the real end.
    unasked: Option<f64>,
    /// The time such a seek threw the clock to: nobody watched up to it.
    thrown: Option<f64>,
    /// The engine says the file is over, but the stream broke off ([`Self::ends_early`]): it waits like a stalled one.
    cut_off: bool,
    /// Where the title last really played: a jump alone does not move it, a new load of the same title neither.
    seen: f64,
    /// The seekable live window `(start, end)` and the seconds behind live, from the last `Live` event.
    live_window: Option<LiveWindow>,
    live_playback: LivePlayback,
}

/// The live window as the engine last reported it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveWindow {
    /// Start of the seekable range, seconds.
    pub start: f64,
    /// End of the seekable range (the live edge), seconds.
    pub end: f64,
    /// Seconds behind the live edge.
    pub behind: f64,
}

fn finite_ok(seconds: f64) -> bool {
    seconds.is_finite() && seconds >= 0.0
}

/// Gives `tracks` and `active` the server's numbers and returns the pairs `(server, engine)`.
fn renumber(
    tracks: &mut [EngineTrack],
    active: &mut Option<i64>,
    streams: &[MediaStream],
    kind: &str,
) -> Vec<(i64, i64)> {
    if !streams.iter().any(|s| s.type_.as_deref() == Some(kind)) {
        return Vec::new();
    }
    let numbers = live_numbers(tracks, streams, kind);
    let playing = tracks.iter().position(|t| Some(t.id) == *active);
    let mut pairs = Vec::new();
    for (track, number) in tracks.iter_mut().zip(numbers) {
        if let Some(server) = number {
            pairs.push((server, track.id));
        }
        track.id = number.unwrap_or(UNKNOWN_TRACK);
    }
    *active = active.map(|_| playing.map_or(UNKNOWN_TRACK, |p| tracks[p].id));
    pairs
}

/// The engine's own number of a track the server counts as `server`.
fn engine_number(pairs: &[(i64, i64)], server: i64) -> i64 {
    pairs
        .iter()
        .find(|(s, _)| *s == server)
        .map_or(server, |(_, e)| *e)
}

/// The number of an engine track of a channel that is none of the server's: no pick ever means it.
const UNKNOWN_TRACK: i64 = i64::MIN;

/// Whether an engine load error says the server no longer has the stream (HTTP 404 or 410).
fn stale_stream(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("404") || m.contains("410") || m.contains("not found") || m.contains("gone")
}

impl PlayerState {
    /// A fresh state for a request with the tracks chosen by the track rules.
    pub fn new(request: EngineRequest, audio_index: Option<i64>, subtitle_index: i64) -> Self {
        Self {
            request,
            audio_index,
            subtitle_index,
            audio_applied: None,
            subtitle_applied: None,
            handed_over_subtitle: None,
            pick_cleared: false,
            pick_grace: false,
            external_track_ids: HashMap::new(),
            attempt: 0,
            seek_target: None,
            last_position: 0.0,
            clock: f64::NAN,
            source_time: 0.0,
            duration: 0.0,
            growing_duration: false,
            video_size: (0.0, 0.0),
            ended: false,
            picture_shown: false,
            stopped: false,
            running: false,
            failure_reported: false,
            tempo: 1.0,
            hold: HoldBoost::Off,
            picture: PictureMode::Original,
            subtitle_delay: Delay::from_milliseconds(0),
            audio_delay: Delay::from_milliseconds(0),
            engine_state: EngineState::Idle,
            engine_audio: Vec::new(),
            engine_subtitles: Vec::new(),
            active_audio: None,
            active_subtitle: None,
            live_audio_numbers: Vec::new(),
            live_subtitle_numbers: Vec::new(),
            cues: Vec::new(),
            route: Route::Local,
            pip_possible: false,
            pip_active: false,
            live: None,
            supply: Supply::default(),
            awaits_picture: false,
            pictured_at: 0.0,
            clock_empty: false,
            landed: None,
            unasked: None,
            thrown: None,
            cut_off: false,
            seen: 0.0,
            live_window: None,
            live_playback: LivePlayback::Tuning,
        }
    }

    /// Marks the stream as converted by the server: a short engine length next to a known runtime is not trusted.
    pub fn set_growing_duration(&mut self, on: bool) {
        self.growing_duration = on;
    }

    /// Marks this player as playing a live channel: loads carry the live profile, the duration is never known, the
    /// end of the stream is a lost channel and a failure is never "near the end".
    pub fn set_live(&mut self, live: LiveLoad) {
        self.live = Some(live);
    }

    /// Whether a live channel plays.
    pub fn live(&self) -> bool {
        self.live.is_some()
    }

    /// Where the live channel stands (`Tuning` for a film, never read there).
    pub fn live_playback(&self) -> LivePlayback {
        self.live_playback
    }

    /// The stream was torn down under a channel: it is a lost channel like any other.
    pub fn live_torn_down(&mut self) {
        if self.live() {
            self.live_step(LiveEvent::Lost);
        }
    }

    fn live_step(&mut self, event: LiveEvent) {
        self.live_playback = self.live_playback.reduce(event);
    }

    /// The live window from the last `Live` event; `None` for a film or before the first event.
    pub fn live_window(&self) -> Option<LiveWindow> {
        self.live_window
    }

    // MARK: Readouts

    /// The position shown: the end, else the seek target until it lands, else the clock
    /// (AetherPlayerEngine.swift:287-292).
    pub fn position(&self) -> f64 {
        if self.ended && self.duration_seconds() > 0.0 {
            return self.duration_seconds();
        }
        if let Some(t) = self.seek_target {
            return t;
        }
        if self.cut_off || self.thrown.is_some() {
            return self.last_position;
        }
        if finite_ok(self.clock) && !self.clock_empty {
            self.clock
        } else {
            self.last_position
        }
    }

    /// The engine's duration if known and plausible, else the source runtime (`:294-297`).
    pub fn duration_seconds(&self) -> f64 {
        // A channel has no length: neither the engine's nor the request's runtime counts.
        if self.live() {
            return 0.0;
        }
        // Once the engine reports the end its length is final, however short.
        if self.ended && self.duration.is_finite() && self.duration > 0.0 {
            return self.duration;
        }
        crate::sections::SectionLogic::effective_duration(
            self.duration,
            self.request.runtime,
            self.growing_duration,
        )
    }

    /// Whether the title is at its end, whichever way it was noticed.
    pub fn is_ended(&self) -> bool {
        self.ended
    }

    /// The length the title should have, whatever the engine says once it stopped: a conversion's own length only grows
    /// while it arrives, so there the source's runtime counts.
    pub fn known_length(&self) -> f64 {
        let runtime = self.request.runtime;
        if self.growing_duration && runtime.is_finite() && runtime > 0.0 {
            return runtime;
        }
        crate::sections::SectionLogic::effective_duration(self.duration, runtime, false)
    }

    /// A jump landed on the end of the file: that is the end, an engine that starts over from there is not followed.
    pub fn ends_at(&mut self, target: f64) {
        if self.seek_target.is_none() && self.at_end(target) {
            self.last_position = target;
            self.ended = true;
        }
    }

    /// The engine loads, seeks, waits for data or runs its clock without a picture (its own state, not the screen's): a
    /// stall once the picture is there.
    pub fn engine_waits(&self) -> bool {
        if self.cut_off {
            return true;
        }
        match self.engine_state {
            EngineState::Loading | EngineState::Seeking => true,
            EngineState::Playing => self.supply.waiting || self.clock_empty,
            _ => false,
        }
    }

    /// Bytes read from the source so far, if the engine can tell.
    pub fn bytes_read(&self) -> Option<u64> {
        self.supply.bytes
    }

    /// The stream delivers no picture any more ([`swiftly_rules::stream_wait::gives_up`]): the engine rests and the title has
    /// failed where the last picture or the last jump was, however close to the end that is.
    pub fn give_up(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        if self.stopped || self.live() || self.ended {
            return out;
        }
        out.push(Command::Pause);
        self.run_changed(false, &mut out);
        self.report_failure("no picture any more", &mut out);
        out
    }

    /// An end the engine reports now would be a stream that broke off: the title stopped well before its known length, or
    /// nothing played since the last jump. With `keep-open` libmpv sends no `end-file` and so no reason: a lost server and the
    /// real end both arrive as `eof-reached`, only the place tells them apart.
    pub fn ends_early(&self) -> bool {
        let length = self.known_length();
        // A jump of an engine that counts its pictures has its own rule ([`Self::jumped_into_nothing`]).
        !self.live()
            && self.picture_shown
            && self.seek_target.is_none()
            && !self.awaits_picture
            && (episodes_end::cut_short(self.last_position, length)
                || ((self.landed.is_some() || self.thrown.is_some())
                    && self.last_position < length - JUMP_END_MARGIN))
    }

    /// The engine said `Ended` on a stream that broke off ([`Self::ends_early`]): the title is not over. It stands where it
    /// was and waits, until [`Self::give_up`] or until the viewer plays or jumps, which opens it again there.
    pub fn break_off(&mut self) -> Vec<Command> {
        self.engine_state = EngineState::Ended;
        let mut out = Vec::new();
        if self.stopped {
            return out;
        }
        self.run_changed(false, &mut out);
        self.ended = false;
        self.cut_off = true;
        out.push(Command::Log(
            "[Aether] ended early: the stream broke off".to_owned(),
        ));
        out
    }

    /// The last jump never brought a picture and did not aim at the end itself: whatever ends or fails now is no end.
    fn jumped_into_nothing(&self) -> bool {
        self.awaits_picture && self.last_position < self.known_length() - JUMP_END_MARGIN
    }

    /// Whether a clock at `position` has nothing to show: no picture since the last jump, or none for
    /// [`PICTURE_GAP`] seconds, and nothing ready. A still picture with data ahead (a slide show, sound that runs on
    /// after the video) is fine.
    fn clock_is_empty(&self, position: f64) -> bool {
        if self.live() || self.supply.pictures.is_none() || !self.picture_shown {
            return false;
        }
        // The last moment of a title that played so far (sound that outlasts the video): nothing is ready because it is over.
        if !self.clock_empty && !self.awaits_picture && self.at_end(position) {
            return false;
        }
        let overdue = if self.awaits_picture {
            position > self.last_position + CLOCK_STEP
        } else {
            position - self.pictured_at > PICTURE_GAP
        };
        overdue && self.supply.ahead.is_none_or(|a| a <= NOTHING_AHEAD)
    }

    /// Whether the clock at `position` only shows where the engine sought by itself ([`Self::unasked`]). A clock that runs, from
    /// where the title stood or from the new place, counts again.
    fn clock_is_thrown(&mut self, position: f64) -> bool {
        if let Some(at) = self.thrown {
            let runs = position > at + JUMP_PLAYED || position < at - JUMP_END_MARGIN;
            if runs {
                self.thrown = None;
            }
            return !runs;
        }
        let Some(from) = self.unasked else {
            return false;
        };
        if position > from + JUMP_END_MARGIN {
            self.thrown = Some(position);
        }
        if (position - from).abs() > JUMP_PLAYED {
            self.unasked = None;
        }
        self.thrown.is_some()
    }

    fn supplied(&mut self, supply: Supply) {
        let new = match (self.supply.pictures, supply.pictures) {
            (Some(before), Some(now)) => now > before,
            _ => false,
        };
        self.supply = supply;
        // A picture drawn while the jump is still on its way belongs to the place before it.
        if new && self.seek_target.is_none() {
            self.awaits_picture = false;
            self.clock_empty = false;
            self.pictured_at = f64::NAN;
        }
    }

    /// The last position the clock reported before a seek or a failure (`:301`).
    pub fn last_good(&self) -> f64 {
        self.last_position
    }

    /// Whether the start seek has landed (or there was none) (`:300`).
    pub fn start_settled(&self) -> bool {
        self.seek_target.is_none()
    }

    /// Where the title last really played.
    pub fn seen(&self) -> f64 {
        self.seen
    }

    /// The title stands somewhere it has shown nothing of: after a jump without a picture, or on a clock without one.
    pub fn picture_missing(&self) -> bool {
        !self.ended && (self.awaits_picture || self.clock_empty || self.cut_off)
    }

    /// Whether the first picture is there (`:61`).
    pub fn picture_shown(&self) -> bool {
        self.picture_shown
    }

    /// Whether playback runs (`:299`).
    pub fn is_playing(&self) -> bool {
        self.running
    }

    /// The server audio track that plays (`audioIndex`).
    pub fn audio_index(&self) -> Option<i64> {
        self.audio_index
    }

    /// The server subtitle track that shows; `-1` none (`subtitleIndex`).
    pub fn subtitle_index(&self) -> i64 {
        self.subtitle_index
    }

    /// Source picture size (`:303-306`).
    pub fn video_size(&self) -> (f64, f64) {
        self.video_size
    }

    /// The picture format now.
    pub fn picture(&self) -> PictureMode {
        self.picture
    }

    /// The playback speed.
    pub fn tempo(&self) -> f32 {
        self.tempo
    }

    /// Whether a hold on the picture runs the engine at [`HOLD_RATE`] right now.
    pub fn hold(&self) -> HoldBoost {
        self.hold
    }

    /// The speed the engine should run at: [`HOLD_RATE`] during a hold, else the chosen speed.
    pub fn engine_rate(&self) -> f32 {
        match self.hold {
            HoldBoost::On => HOLD_RATE,
            HoldBoost::Off => self.tempo,
        }
    }

    /// The streams the panels work from; for a file on the device they are taken from the
    /// engine once its lists are there (`:381`).
    pub fn streams(&self) -> &[MediaStream] {
        &self.request.streams
    }

    /// Whether PiP is possible / active.
    pub fn pip(&self) -> (bool, bool) {
        (self.pip_possible, self.pip_active)
    }

    /// The output route.
    pub fn route(&self) -> Route {
        self.route
    }

    /// The cues on screen now, with the subtitle delay applied (`refreshSubtitle`, `:454-477`).
    pub fn active_cues(&self) -> ActiveCues {
        if self.subtitle_index < 0 {
            return ActiveCues::default();
        }
        let time = self.source_time - f64::from(self.subtitle_delay.milliseconds() as i32) / 1000.0;
        let on = |c: &&Cue| c.start <= time && time < c.end;
        let lines: Vec<String> = self
            .cues
            .iter()
            .filter(on)
            .filter_map(|c| match &c.body {
                CueBody::Text(t) => Some(t.clone()),
                CueBody::Rich(runs) => Some(runs.concat()),
                CueBody::Image { .. } => None,
            })
            .collect();
        let text = (!lines.is_empty()).then(|| lines.join("\n").replace("\\N", "\n"));
        let images = self
            .cues
            .iter()
            .filter(on)
            .filter(|c| matches!(c.body, CueBody::Image { .. }))
            .map(|c| c.id)
            .collect();
        ActiveCues { text, images }
    }

    // MARK: Events

    /// Takes one engine event and returns what to do about it.
    pub fn apply(&mut self, event: EngineEvent) -> Vec<Command> {
        // The engine's state is recorded even when stopped; every reaction is guarded (`:244`).
        if let EngineEvent::State(s) = &event {
            self.engine_state = s.clone();
        }
        if self.stopped {
            return Vec::new();
        }
        let mut out = Vec::new();
        if matches!(
            event,
            EngineEvent::State(EngineState::Playing | EngineState::Paused)
        ) {
            self.cut_off &= event != EngineEvent::State(EngineState::Playing);
            // An engine that cannot count its pictures plays or pauses again with one.
            self.awaits_picture &= self.supply.pictures.is_some();
        }
        match event {
            EngineEvent::State(EngineState::Seeking)
                if self.supply.pictures.is_none() && self.seek_target.is_some() =>
            {
                self.awaits_picture = self.picture_shown;
            }
            EngineEvent::State(EngineState::Seeking)
                if self.supply.pictures.is_none() && self.picture_shown && !self.live() =>
            {
                self.unasked.get_or_insert(self.last_position);
            }
            EngineEvent::State(state) => match state {
                EngineState::Playing => self.run_changed(true, &mut out),
                EngineState::Paused => self.run_changed(false, &mut out),
                EngineState::Ended if self.live() => {
                    self.live_step(LiveEvent::Ended);
                    // A channel never finishes: the end of its stream is a lost channel to retune.
                    self.run_changed(false, &mut out);
                    out.push(Command::Log("[Aether] Live Ende".to_owned()));
                    out.push(Command::LiveLost(LiveLostCause::Ended));
                }
                EngineState::Ended if self.jumped_into_nothing() => {
                    self.run_changed(false, &mut out);
                    self.report_failure(
                        "the stream ended without a picture after the jump",
                        &mut out,
                    );
                }
                EngineState::Ended => {
                    self.run_changed(false, &mut out);
                    self.mark_ended("Ende", &mut out);
                }
                EngineState::Error { message, kind } => {
                    let kind = kind.map(|k| format!(" ({k})")).unwrap_or_default();
                    self.failed(&format!("{message}{kind}"), &mut out);
                }
                EngineState::Idle | EngineState::Loading | EngineState::Seeking => {}
            },
            EngineEvent::Supply(supply) => self.supplied(supply),
            EngineEvent::FirstFrame => self.first_frame(&mut out),
            EngineEvent::Clock {
                position,
                source_time,
            } => {
                self.clock = position;
                self.source_time = source_time;
                if self.seek_target.is_none() {
                    // The first clock after a picture is where that picture stood.
                    if self.pictured_at.is_nan() {
                        self.pictured_at = position;
                    }
                    self.clock_empty = finite_ok(position) && self.clock_is_empty(position);
                }
                if finite_ok(position)
                    && self.seek_target.is_none()
                    && !self.ended
                    && !self.cut_off
                    && !self.clock_empty
                    && !self.clock_is_thrown(position)
                {
                    if self.landed.is_some_and(|at| position > at + JUMP_PLAYED) {
                        self.landed = None;
                    }
                    if (!self.awaits_picture && self.landed.is_none())
                        || self.supply.ahead.is_some_and(|a| a > NOTHING_AHEAD)
                    {
                        self.seen = position;
                    }
                    self.last_position = position;
                    if self.at_end(position) {
                        self.mark_ended("Ende (Position)", &mut out);
                    }
                }
            }
            // A channel's duration is never read: `duration_seconds` is 0 for it.
            EngineEvent::Duration(d) | EngineEvent::OpenedDuration(d) => self.duration = d,
            EngineEvent::VideoSize { width, height } => self.video_size = (width, height),
            EngineEvent::Tracks {
                audio,
                subtitles,
                active_audio,
                active_subtitle,
            } => {
                self.engine_audio = audio;
                self.engine_subtitles = subtitles;
                self.active_audio = active_audio;
                self.active_subtitle = active_subtitle;
                self.number_live_tracks();
                self.check_tracks(&mut out);
            }
            EngineEvent::Cues(cues) => self.cues = cues,
            EngineEvent::AudioDelivery(d) => {
                if d == AudioDelivery::DroppedNoPipeline {
                    self.failed(swiftly_l10n::tr("Ton nicht lieferbar"), &mut out);
                }
            }
            EngineEvent::Route(r) => self.route = r,
            EngineEvent::PipPossible(p) => self.pip_possible = p,
            EngineEvent::PipActive(p) => {
                self.pip_active = p;
                // The picture moved to the small window: the hold on it is over.
                if p {
                    self.end_hold(&mut out);
                }
            }
            EngineEvent::PipRestoreUi | EngineEvent::DisplayModeSwitch => {}
            EngineEvent::Live {
                start,
                end,
                position,
                behind,
            } => {
                // A damaged window (not a number, upside down) is dropped: cue timing and the scrub clamp read it.
                let sane = [start, end, position, behind].iter().all(|v| v.is_finite())
                    && end >= start
                    && behind >= 0.0;
                if self.live() && sane {
                    self.live_window = Some(LiveWindow { start, end, behind });
                    self.live_step(LiveEvent::Window { behind });
                    // Window-relative time only: a live clock carries no absolute media time.
                    self.clock = position;
                    self.source_time = position;
                    if self.seek_target.is_none() {
                        self.last_position = position;
                    }
                }
            }
            EngineEvent::LiveLost if self.live() => {
                self.live_step(LiveEvent::Lost);
                out.push(Command::LiveLost(LiveLostCause::EngineError(
                    "live source lost".to_owned(),
                )));
            }
            EngineEvent::LiveEnded if self.live() => {
                self.live_step(LiveEvent::Ended);
                out.push(Command::LiveLost(LiveLostCause::Ended));
            }
            EngineEvent::LiveLost | EngineEvent::LiveEnded => {}
            EngineEvent::LoadFinished { attempt } => {
                if attempt == self.attempt {
                    out.push(Command::Play);
                    self.settle_start(&mut out);
                    self.seek_target = None;
                    self.check_tracks(&mut out);
                }
            }
            EngineEvent::LoadFailed {
                attempt,
                message,
                kind,
            } => {
                if attempt == self.attempt && self.live() && stale_stream(&message) {
                    // The server dropped the stream while it was paused: the live session retunes.
                    self.live_step(LiveEvent::Lost);
                    out.push(Command::LiveLost(LiveLostCause::StaleId));
                } else if attempt == self.attempt {
                    let kind = kind.map(|k| format!(" ({k})")).unwrap_or_default();
                    self.failed(&format!("Laden: {message}{kind}"), &mut out);
                }
            }
            EngineEvent::StartWatchdog { attempt } => {
                if attempt == self.attempt && !self.picture_shown {
                    self.failed(swiftly_l10n::tr("kein Bild nach 30 s"), &mut out);
                }
            }
            EngineEvent::SeekLanded { target } => {
                if self.seek_target == Some(target) {
                    self.seek_target = None;
                    // An engine that cannot count its pictures lands with one.
                    self.awaits_picture &= self.supply.pictures.is_some();
                    self.landed =
                        (self.picture_shown && self.supply.pictures.is_none()).then_some(target);
                    self.pictured_at = target;
                }
            }
        }
        out
    }

    /// Whether a clock reading is the end of the file: a film (no channel) whose picture of this attempt is there, the
    /// engine's own length is the one shown (not a growing conversion's), and the clock is within
    /// [`END_REACHED_TOLERANCE`] of it. The picture guard drops a late clock of the previous attempt after a restart.
    fn at_end(&self, position: f64) -> bool {
        if self.live() || !self.picture_shown {
            return false;
        }
        let d = self.duration;
        d.is_finite()
            && d > 0.0
            && self.duration_seconds() == d
            && position >= d - END_REACHED_TOLERANCE
    }

    /// Sets the end once, whichever way it was noticed (the engine's `Ended` or the clock at the duration).
    fn mark_ended(&mut self, how: &str, out: &mut Vec<Command>) {
        if self.ended {
            return;
        }
        self.ended = true;
        out.push(Command::Log(format!("[Aether] {how}")));
    }

    fn run_changed(&mut self, go: bool, out: &mut Vec<Command>) {
        if go == self.running {
            return;
        }
        self.running = go;
        out.push(Command::Running(go));
        // A pause (or the end) takes the picture away from the finger: the hold is over, and the engine is back at
        // the chosen speed before it plays again.
        if !go {
            self.end_hold(out);
        }
    }

    /// Ends a running hold: the engine goes back to the chosen speed. Nothing happens without a hold.
    fn end_hold(&mut self, out: &mut Vec<Command>) {
        if self.hold == HoldBoost::Off {
            return;
        }
        self.hold = HoldBoost::Off;
        out.push(Command::SetRate(self.tempo));
        out.push(Command::Log(format!(
            "[Player] hold: off, back to {}x",
            self.tempo
        )));
    }

    /// The `Hold` intent. Starts only while the title plays and the chosen speed is below [`HOLD_RATE`].
    fn hold_intent(&mut self, on: bool, out: &mut Vec<Command>) {
        if !on {
            self.end_hold(out);
            return;
        }
        if self.hold == HoldBoost::On || !self.running || self.stopped || self.tempo >= HOLD_RATE {
            return;
        }
        self.hold = HoldBoost::On;
        out.push(Command::SetRate(HOLD_RATE));
        out.push(Command::Log(format!(
            "[Player] hold: {HOLD_RATE}x on (chosen {}x)",
            self.tempo
        )));
    }

    /// Fill mode and speed after the start landed (`:170-171`, `:212-214`).
    fn settle_start(&self, out: &mut Vec<Command>) {
        if self.tempo != 1.0 && self.engine_state_is_load_play_rate() {
            out.push(Command::SetRate(self.tempo));
        }
        out.push(Command::SetPicture(self.picture));
    }

    fn engine_state_is_load_play_rate(&self) -> bool {
        true
    }

    fn first_frame(&mut self, out: &mut Vec<Command>) {
        if self.picture_shown {
            return;
        }
        self.picture_shown = true;
        out.push(Command::CancelStartWatchdog);
        out.push(Command::Log("[Aether] erstes Bild".to_owned()));
        // The first picture settles the start: when the engine rebuilds itself for the chosen
        // audio track right after `load`, the original call never reports back (`:207-211`).
        if self.seek_target.is_some() {
            self.seek_target = None;
            out.push(Command::SetPicture(self.picture));
            if self.tempo != 1.0 {
                out.push(Command::SetRate(self.tempo));
            }
            self.check_tracks(out);
        }
        self.check_tracks(out);
    }

    fn failed(&mut self, reason: &str, out: &mut Vec<Command>) {
        if self.stopped || self.failure_reported {
            return;
        }
        // A channel never "fails to start" like a film: the live session owns the way out (retune ladder, then
        // the failure card with retry). Without this the session stayed `Playing` over a dead engine, with no
        // picture, no spinner and no card.
        if self.live() {
            self.failure_reported = true;
            self.live_step(LiveEvent::Lost);
            out.push(Command::Log(format!("[Aether] live failure: {reason}")));
            out.push(Command::LiveLost(LiveLostCause::EngineError(
                reason.to_owned(),
            )));
            return;
        }
        // A stream that died within the last seconds is the end of the film, not a failure.
        let duration = self.duration_seconds();
        if duration > 0.0
            && self.position() > duration - END_FAILURE_WINDOW
            && !self.jumped_into_nothing()
            && !self.ends_early()
        {
            self.ended = true;
            return;
        }
        self.report_failure(reason, out);
    }

    /// Reports a failure once.
    fn report_failure(&mut self, reason: &str, out: &mut Vec<Command>) {
        if self.failure_reported {
            return;
        }
        self.failure_reported = true;
        out.push(Command::Log(format!("[Aether] failure: {reason}")));
        out.push(Command::Failed(reason.to_owned()));
    }

    /// A channel: the engine's lists get the server's numbers (what the menu shows and a pick sends), and the way back is
    /// kept. Without server streams of a kind the engine's own numbers stay.
    fn number_live_tracks(&mut self) {
        if !self.live() {
            return;
        }
        self.live_audio_numbers = renumber(
            &mut self.engine_audio,
            &mut self.active_audio,
            &self.request.streams,
            // l10n:keep (Jellyfin stream type, compared with the server's field)
            "Audio",
        );
        self.live_subtitle_numbers = renumber(
            &mut self.engine_subtitles,
            &mut self.active_subtitle,
            &self.request.streams,
            "Subtitle",
        );
        // The menu marks what plays until the person picks.
        if self.audio_index.is_none()
            && let Some(playing) = self.active_audio.filter(|i| *i != UNKNOWN_TRACK)
        {
            self.audio_index = Some(playing);
            self.audio_applied = Some(playing);
        }
    }

    /// Hands the wanted tracks to the engine once its own lists are there, and only if the engine
    /// has the track under that number; each choice is applied once (`:400-430`).
    fn check_tracks(&mut self, out: &mut Vec<Command>) {
        if self.stopped {
            return;
        }
        if self.engine_audio.is_empty() && self.engine_subtitles.is_empty() {
            return;
        }
        self.adopt_engine_tracks(out);
        if let Some(want) = self.audio_index
            && self.audio_applied != Some(want)
            && !self.engine_audio.is_empty()
        {
            self.audio_applied = Some(want);
            if self.engine_audio.iter().any(|t| t.id == want) {
                if self.active_audio != Some(want) {
                    out.push(Command::SelectAudio(engine_number(
                        &self.live_audio_numbers,
                        want,
                    )));
                    // The engine may list its tracks anew only later: a pick back to the first sound still goes out.
                    self.active_audio = Some(want);
                }
            } else {
                out.push(Command::Log(format!(
                    "[Aether] audio track {want} is not in the list of the engine"
                )));
            }
        }
        if self.engine_subtitles.is_empty() && self.engine_state == EngineState::Loading {
            return;
        }
        if self.subtitle_index >= 0 {
            if self.subtitle_applied == Some(self.subtitle_index) {
                return;
            }
            let wanted = self
                .external_track_ids
                .get(&self.subtitle_index)
                .copied()
                .unwrap_or(self.subtitle_index);
            if self.engine_subtitles.iter().any(|t| t.id == wanted) {
                self.subtitle_applied = Some(self.subtitle_index);
                self.handed_over_subtitle = None;
                out.push(Command::SelectSubtitle(engine_number(
                    &self.live_subtitle_numbers,
                    wanted,
                )));
            } else if self.pick_grace && self.external_track_ids.contains_key(&self.subtitle_index)
            {
                self.pick_grace = false;
                // The wanted file is not there (yet): the track drawn before must not stay on screen meanwhile.
                self.clear_drawn_subtitle(out);
            } else if self.picture_shown && self.handed_over_subtitle != Some(self.subtitle_index) {
                // Only once the first picture is up: an engine adds external files after its first track list
                // (libmpv: sub-add after file-loaded), so a missing track before that is not yet a missing track.
                // Not latched as applied: an engine adds external tracks after the first track
                // list, and the later list must still select the wanted one.
                self.handed_over_subtitle = Some(self.subtitle_index);
                // Same as above: a pick without a track in the engine leaves nothing drawn.
                self.clear_drawn_subtitle(out);
                let reason = format!("subtitle {} is not in the engine", self.subtitle_index);
                // Nobody takes a channel over: the running picture would only go behind the loading screen for a moment.
                // The wish stays, so a later track list still selects it.
                out.push(if self.live() {
                    Command::Log(format!("[Aether] {reason}"))
                } else {
                    Command::HandOver {
                        subtitle: self.subtitle_index,
                        reason,
                    }
                });
            }
        } else if self.subtitle_applied != Some(-1) {
            self.subtitle_applied = Some(-1);
            if self.active_subtitle.is_some() {
                out.push(Command::ClearSubtitle);
            }
        }
    }

    /// Clears the track drawn before a pick, once per pick (the engine's echo of the clear may still be on its way).
    fn clear_drawn_subtitle(&mut self, out: &mut Vec<Command>) {
        if self.active_subtitle.is_some() && !self.pick_cleared {
            self.pick_cleared = true;
            out.push(Command::ClearSubtitle);
        }
    }

    /// A file on the device has no server description: the lists then come from the engine's own
    /// tracks (same numbers) so panels, memory and selection work as for a server title (`:381`).
    /// A kind the stored title already lists (the subtitles a download kept in `info.json`) stays as it is; only the
    /// missing kinds come from the engine, as on the Mac (`AetherPlayerEngine.adoptEngineTracks`).
    fn adopt_engine_tracks(&mut self, out: &mut Vec<Command>) {
        if !self.request.item_id.is_empty() {
            return;
        }
        let kind = |ty: &str| {
            self.request
                .streams
                .iter()
                .any(|s| s.type_.as_deref() == Some(ty))
        };
        // l10n:keep (Jellyfin stream type)
        let want_audio = !kind("Audio");
        let want_subtitles = !kind("Subtitle");
        if !((want_audio && !self.engine_audio.is_empty())
            || (want_subtitles && !self.engine_subtitles.is_empty()))
        {
            return;
        }
        let entry = |t: &EngineTrack, ty: &str| MediaStream {
            index: Some(t.id),
            type_: Some(ty.to_owned()),
            codec: Some(t.codec.clone()),
            language: Some(t.language.clone().unwrap_or_default()),
            display_title: Some(t.name.clone()),
            channels: Some(t.channels),
            is_default: Some(t.is_default),
            is_forced: Some(t.is_forced),
            ..MediaStream::default()
        };
        let mut streams = std::mem::take(&mut self.request.streams);
        if want_audio {
            streams.extend(self.engine_audio.iter().map(|t| {
                // l10n:keep (Jellyfin stream type)
                let mut s = entry(t, "Audio");
                // The server leaves the language of such a track out, so its line starts with the codec (F-431).
                if s.language
                    .as_deref()
                    .is_some_and(crate::track_label::is_undetermined)
                {
                    s.language = None;
                }
                s
            }));
        }
        if want_subtitles {
            streams.extend(self.engine_subtitles.iter().map(|t| entry(t, "Subtitle")));
        }
        self.request.streams = streams;
        if self.audio_index.is_none() {
            self.audio_index = self
                .active_audio
                .or_else(|| {
                    self.engine_audio
                        .iter()
                        .find(|t| t.is_default)
                        .map(|t| t.id)
                })
                .or_else(|| self.engine_audio.first().map(|t| t.id));
        }
        self.audio_applied = self.audio_index;
        out.push(Command::ReportTracks(TrackIndices {
            audio: self.audio_index,
            subtitle: Some(self.subtitle_index),
        }));
        out.push(Command::Log(format!(
            "[Aether] file without a description: {} audio tracks, {} subtitles {}",
            if want_audio {
                self.engine_audio.len()
            } else {
                0
            },
            if want_subtitles {
                self.engine_subtitles.len()
            } else {
                self.request
                    .streams
                    .iter()
                    .filter(|s| s.type_.as_deref() == Some("Subtitle"))
                    .count()
            },
            if want_subtitles {
                "aus der Engine"
            } else {
                "aus dem Download"
            }
        )));
    }

    // MARK: Intents

    /// Takes one intent and returns what to do about it.
    pub fn intent(&mut self, intent: Intent) -> Vec<Command> {
        let mut out = Vec::new();
        match intent {
            Intent::Start(start) => self.load(start, &mut out),
            Intent::Seek(seconds) => {
                let target = seconds.max(0.0);
                if self.ended || self.cut_off {
                    self.load(target, &mut out);
                } else {
                    self.landed = None;
                    self.unasked = None;
                    self.thrown = None;
                    self.seek_target = Some(target);
                    self.last_position = target;
                    // An engine that cannot count its pictures says itself that it moves (`Seeking`).
                    self.awaits_picture = self.picture_shown && self.supply.pictures.is_some();
                    self.clock_empty = false;
                    out.push(Command::Seek(target));
                }
            }
            Intent::LiveEdge => {
                if self.live() {
                    out.push(Command::LiveEdge);
                }
            }
            Intent::Pause => {
                self.end_hold(&mut out);
                out.push(Command::Pause);
            }
            Intent::Resume => {
                if self.ended {
                    self.load(0.0, &mut out);
                } else if self.cut_off {
                    self.load(self.last_position, &mut out);
                } else {
                    out.push(Command::Play);
                }
            }
            Intent::Hold(on) => self.hold_intent(on, &mut out),
            Intent::SetTempo(t) => {
                // A new chosen speed replaces the hold's temporary one.
                self.hold = HoldBoost::Off;
                self.tempo = t;
                if self.running || self.engine_state == EngineState::Paused {
                    out.push(Command::SetRate(t));
                }
            }
            Intent::SetVolume(p) => out.push(Command::SetVolume(p.clamp(0, 100) as u8)),
            Intent::SetFill(on) => {
                let mode = if on {
                    PictureMode::Fill
                } else {
                    PictureMode::Original
                };
                self.picture = mode;
                out.push(Command::SetPicture(mode));
            }
            Intent::SetPicture(mode) => {
                self.picture = mode;
                out.push(Command::SetPicture(mode));
            }
            Intent::SwitchAudio(index) => {
                if Some(index) != self.audio_index {
                    self.audio_index = Some(index);
                    self.audio_applied = None;
                    self.check_tracks(&mut out);
                }
            }
            Intent::SelectSubtitle(index) => {
                self.select_subtitle(index, &mut out);
            }
            Intent::SetSubtitleDelay(d) => {
                if d != self.subtitle_delay {
                    self.subtitle_delay = d;
                    out.push(Command::SetSubtitleDelay(d.milliseconds() as i32));
                }
            }
            Intent::SetAudioDelay(d) => {
                if d != self.audio_delay {
                    self.audio_delay = d;
                    out.push(Command::SetAudioDelay(d.milliseconds() as i32));
                }
            }
            Intent::Stop { reset_display } => {
                self.hold = HoldBoost::Off;
                self.stopped = true;
                out.push(Command::Stop { reset_display });
            }
            Intent::Pip(_) => {}
        }
        out
    }

    /// Takes back an [`Intent::Stop`] that only began a switch which then failed: the title that was over stays
    /// over on its last frame, and its next replay or seek loads it again (`load` does nothing while stopped).
    pub fn reopen(&mut self) {
        self.stopped = false;
    }

    /// Selects a subtitle by server index; `false` if this source has no such track, in which
    /// case nothing changes (`selectSubtitle`, `:433-448`).
    pub fn select_subtitle(&mut self, index: i64, out: &mut Vec<Command>) -> bool {
        if index < 0 {
            self.subtitle_index = -1;
            // A pick that was sent and not yet echoed back counts too: "Aus" right after it must clear the engine.
            let sent = self.subtitle_applied.is_some_and(|i| i >= 0);
            self.subtitle_applied = None;
            if self.active_subtitle.is_some() || sent {
                out.push(Command::ClearSubtitle);
            }
            self.subtitle_applied = Some(-1);
            return true;
        }
        let known = self
            .request
            .streams
            .iter()
            .any(|s| s.type_.as_deref() == Some("Subtitle") && s.index == Some(index));
        if !known {
            return false;
        }
        self.subtitle_index = index;
        self.subtitle_applied = None;
        self.pick_cleared = false;
        self.pick_grace = true;
        self.check_tracks(out);
        self.pick_grace = false;
        true
    }

    /// Opens the address and starts at `start` (`load(start:)`, `:115-184`).
    fn load(&mut self, start: f64, out: &mut Vec<Command>) {
        if self.stopped {
            return;
        }
        // A start that is negative or not a number (a damaged resume point) means the beginning.
        let start = if finite_ok(start) { start } else { 0.0 };
        self.attempt += 1;
        if self.attempt == 1 {
            self.seen = start;
        }
        self.ended = false;
        self.picture_shown = false;
        self.last_position = if self.live() { 0.0 } else { start };
        self.live_window = None;
        self.live_step(LiveEvent::Load);
        self.audio_applied = None;
        self.subtitle_applied = None;
        self.handed_over_subtitle = None;
        self.pick_cleared = false;
        self.failure_reported = false;
        self.supply = Supply::default();
        self.awaits_picture = false;
        self.pictured_at = start;
        self.clock_empty = false;
        self.landed = None;
        self.unasked = None;
        self.thrown = None;
        self.cut_off = false;
        self.seek_target = (start > START_THRESHOLD && !self.live()).then_some(start);
        out.push(Command::ArmStartWatchdog {
            attempt: self.attempt,
            seconds: START_WATCHDOG_SECONDS,
        });

        // External subtitle files are not in the container: the engine only knows them when
        // they are handed over at load; its track id is base + position in that list.
        let external: Vec<&SubtitleFile> = self
            .request
            .subtitle_files
            .iter()
            .filter(|f| {
                self.request
                    .streams
                    .iter()
                    .any(|s| s.index == Some(f.index) && s.is_external == Some(true))
            })
            .collect();
        self.external_track_ids = external
            .iter()
            .enumerate()
            .map(|(i, f)| (f.index, self.request.external_track_id_base + i as i64))
            .collect();
        let external_subtitles: Vec<ExternalSubtitle> = external
            .iter()
            .map(|f| {
                let stream = self
                    .request
                    .streams
                    .iter()
                    .find(|s| s.index == Some(f.index));
                let path = f.address.split('?').next().unwrap_or("");
                let has_ext = path
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.contains('.'));
                ExternalSubtitle {
                    url: f.address.clone(),
                    name: stream.and_then(|s| s.display_title.clone()),
                    language: stream.and_then(|s| s.language.clone()),
                    is_forced: stream.and_then(|s| s.is_forced).unwrap_or(false),
                    format_hint: (!has_ext).then(|| "srt".to_owned()),
                }
            })
            .collect();
        // The wanted audio track goes in with the load: a selection afterwards reloads the session.
        let first_audio = self.audio_index.filter(|want| {
            self.request
                .streams
                .iter()
                // l10n:keep (Jellyfin stream type)
                .any(|s| s.type_.as_deref() == Some("Audio") && s.index == Some(*want))
        });
        // EngineLoad carries the preference. Confirm it against the engine's first audio track list.
        self.audio_applied = None;
        out.push(Command::Load(EngineLoad {
            url: self.request.url.clone(),
            headers: self.request.headers.clone(),
            // A channel never starts at a position: it joins at the live edge.
            start: (start > START_THRESHOLD && !self.live()).then_some(start),
            audio_server_index: first_audio,
            subtitle_server_index: self.subtitle_index,
            external_subtitles,
            software_decode: self.request.software_decode,
            buffer_level: self.request.buffer_level,
            frame_rate_match: self.request.frame_rate_match,
            live: self.live,
        }));
    }

    /// The place command for the surface is a plain pass-through for hosts that route it here.
    pub fn place(&self, _rect: Rect) {}
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn request(files: Vec<SubtitleFile>) -> EngineRequest {
        EngineRequest {
            item_id: "i".into(),
            streams: vec![
                stream(1, "Audio", "ger", false),
                stream(2, "Audio", "eng", false),
                stream(3, "Subtitle", "ger", false),
                stream(5, "Subtitle", "eng", true),
            ],
            runtime: 100.0,
            subtitle_files: files,
            url: "https://s/v".into(),
            headers: vec![],
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: true,
            external_track_id_base: 1000,
        }
    }

    fn file(index: i64) -> SubtitleFile {
        SubtitleFile {
            index,
            address: format!("https://s/s/{index}"),
            attribute: None,
        }
    }

    fn state() -> PlayerState {
        PlayerState::new(request(vec![file(5)]), Some(2), -1)
    }

    fn tracks_event(active_audio: Option<i64>, active_sub: Option<i64>) -> EngineEvent {
        EngineEvent::Tracks {
            audio: vec![track(1), track(2)],
            subtitles: vec![track(3), track(1000)],
            active_audio,
            active_subtitle: active_sub,
        }
    }

    fn clock(p: f64) -> EngineEvent {
        EngineEvent::Clock {
            position: p,
            source_time: p,
        }
    }

    /// Start with resume: the load carries the start and the audio track, the target is shown.
    #[test]
    fn start_with_resume() {
        let mut s = state();
        let cmds = s.intent(Intent::Start(61.0));
        assert_eq!(
            cmds[0],
            Command::ArmStartWatchdog {
                attempt: 1,
                seconds: 30.0
            }
        );
        let Command::Load(load) = &cmds[1] else {
            panic!("no load")
        };
        assert_eq!(load.start, Some(61.0));
        assert_eq!(load.audio_server_index, Some(2));
        assert_eq!(load.external_subtitles.len(), 1);
        assert_eq!(
            load.external_subtitles[0].format_hint.as_deref(),
            Some("srt")
        );
        // The clock reads 0 while the start seek is outstanding: the target is shown.
        s.apply(clock(0.0));
        assert_eq!(s.position(), 61.0);
        assert!(!s.start_settled());
        // The load returns: play, fill, tracks.
        let cmds = s.apply(EngineEvent::LoadFinished { attempt: 1 });
        assert_eq!(cmds[0], Command::Play);
        assert!(cmds.contains(&Command::SetPicture(PictureMode::Original)));
        assert!(s.start_settled());
        s.apply(clock(61.4));
        assert_eq!(s.position(), 61.4);
        assert_eq!(s.last_good(), 61.4);
    }

    /// A start at 0.5 s or less loads without a start position and without a seek target.
    #[test]
    fn start_from_beginning() {
        let mut s = state();
        let cmds = s.intent(Intent::Start(0.3));
        let Command::Load(load) = &cmds[1] else {
            panic!("no load")
        };
        assert_eq!(load.start, None);
        assert!(s.start_settled());
    }

    /// The first picture settles the start when `load` never reports back.
    #[test]
    fn first_picture_settles_start() {
        let mut s = state();
        s.intent(Intent::Start(120.0));
        assert!(!s.start_settled());
        s.intent(Intent::SetTempo(1.5));
        let cmds = s.apply(EngineEvent::FirstFrame);
        assert!(s.start_settled() && s.picture_shown());
        assert!(cmds.contains(&Command::CancelStartWatchdog));
        assert!(cmds.contains(&Command::SetPicture(PictureMode::Original)));
        assert!(cmds.contains(&Command::SetRate(1.5)));
        // A second first-frame event does nothing.
        assert!(s.apply(EngineEvent::FirstFrame).is_empty());
    }

    /// Seek then settle: the target is shown until it lands; lastGood holds the target.
    #[test]
    fn seek_then_settle() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::LoadFinished { attempt: 1 });
        s.apply(clock(10.0));
        assert_eq!(s.intent(Intent::Seek(50.0)), vec![Command::Seek(50.0)]);
        s.apply(clock(10.2));
        assert_eq!(
            s.position(),
            50.0,
            "target shown while the clock still reads the old time"
        );
        assert_eq!(
            s.last_good(),
            50.0,
            "clock updates are ignored during the seek"
        );
        // A landing for another target changes nothing.
        s.apply(EngineEvent::SeekLanded { target: 40.0 });
        assert_eq!(s.position(), 50.0);
        s.apply(EngineEvent::SeekLanded { target: 50.0 });
        s.apply(clock(50.3));
        assert_eq!(s.position(), 50.3);
        // Negative targets clamp to 0.
        assert_eq!(s.intent(Intent::Seek(-4.0)), vec![Command::Seek(0.0)]);
    }

    /// A failure in the last 3 s is the end, not an error; elsewhere it is reported once.
    #[test]
    fn failure_near_the_end() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::Duration(100.0));
        s.apply(clock(98.5));
        let err = EngineEvent::State(EngineState::Error {
            message: "boom".into(),
            kind: Some("net".into()),
        });
        let cmds = s.apply(err.clone());
        assert!(!cmds.iter().any(|c| matches!(c, Command::Failed(_))));
        assert_eq!(s.position(), 100.0, "the end shows the duration");
        // Mid-film the same error is a failure, with the kind in brackets, once.
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::Duration(100.0));
        s.apply(clock(40.0));
        let cmds = s.apply(err.clone());
        assert!(cmds.contains(&Command::Failed("boom (net)".into())));
        assert!(!s.apply(err).iter().any(|c| matches!(c, Command::Failed(_))));
    }

    /// Pinned: Swift's `PlayerStartTimeout.seconds` is the same number.
    #[test]
    fn start_timeout_is_thirty_seconds() {
        assert_eq!(START_WATCHDOG_SECONDS, 30.0);
    }

    /// No picture within 30 s fails the start; a picture disarms it.
    #[test]
    fn start_watchdog() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        let cmds = s.apply(EngineEvent::StartWatchdog { attempt: 1 });
        assert!(cmds.contains(&Command::Failed("kein Bild nach 30 s".into())));
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::FirstFrame);
        assert!(
            s.apply(EngineEvent::StartWatchdog { attempt: 1 })
                .is_empty()
        );
        // A watchdog of an older attempt is ignored.
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.intent(Intent::Start(0.0));
        assert!(
            s.apply(EngineEvent::StartWatchdog { attempt: 1 })
                .is_empty()
        );
    }

    #[test]
    fn start_corrects_the_engine_default_once() {
        let mut s = state();
        s.intent(Intent::Start(0.0));

        assert!(
            s.apply(tracks_event(Some(1), None))
                .contains(&Command::SelectAudio(2))
        );
        assert!(
            !s.apply(tracks_event(Some(1), None))
                .contains(&Command::SelectAudio(2))
        );
    }

    /// Audio switch with the lists present selects once.
    #[test]
    fn audio_switch_selects_once() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(tracks_event(Some(2), None));
        assert_eq!(
            s.intent(Intent::SwitchAudio(1)),
            vec![Command::SelectAudio(1)]
        );
        // Same track again: no command; the list publishing again: no repeat.
        assert!(s.intent(Intent::SwitchAudio(1)).is_empty());
        assert!(
            s.apply(tracks_event(Some(2), None))
                .iter()
                .all(|c| !matches!(c, Command::SelectAudio(_)))
        );
        // A track the engine does not list is logged, not selected.
        let cmds = s.intent(Intent::SwitchAudio(9));
        assert!(cmds.iter().all(|c| !matches!(c, Command::SelectAudio(_))));
        assert!(cmds.iter().any(|c| matches!(c, Command::Log(_))));
    }

    /// Subtitle switch with an external file: the server index maps to base + position.
    #[test]
    fn subtitle_switch_with_external_file() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        // Off by rule, the engine switched one on by itself: cleared once.
        let cmds = s.apply(tracks_event(Some(2), Some(3)));
        assert!(cmds.contains(&Command::ClearSubtitle));
        assert!(
            !s.apply(tracks_event(Some(2), Some(3)))
                .contains(&Command::ClearSubtitle)
        );
        // External file (server index 5) -> engine id 1000.
        let mut out = Vec::new();
        assert!(s.select_subtitle(5, &mut out));
        assert_eq!(out, vec![Command::SelectSubtitle(1000)]);
        // Embedded track 3 maps to itself; selecting it again after another is a new choice.
        let mut out = Vec::new();
        assert!(s.select_subtitle(3, &mut out));
        assert_eq!(out, vec![Command::SelectSubtitle(3)]);
        // A subtitle the source does not have: refused, nothing changes.
        let mut out = Vec::new();
        assert!(!s.select_subtitle(77, &mut out));
        assert!(out.is_empty());
        assert_eq!(s.subtitle_index(), 3);
        // Off clears the engine's track.
        let mut out = Vec::new();
        assert!(s.select_subtitle(-1, &mut out));
        assert_eq!(out, vec![Command::ClearSubtitle]);
    }

    /// Cue choice and delay: the delay shifts the time the cues are matched against.
    #[test]
    fn cue_choice_and_delay() {
        let mut s = state();
        let mut out = Vec::new();
        s.select_subtitle(3, &mut out);
        let cue = |id, a, b, t: &str| Cue {
            id,
            start: a,
            end: b,
            body: CueBody::Text(t.into()),
        };
        s.apply(EngineEvent::Cues(vec![
            cue(1, 10.0, 12.0, "one\\Ntwo"),
            Cue {
                id: 2,
                start: 10.0,
                end: 12.0,
                body: CueBody::Rich(vec!["ri".into(), "ch".into()]),
            },
            Cue {
                id: 3,
                start: 10.0,
                end: 12.0,
                body: CueBody::Image {
                    position: Rect::default(),
                    canvas: (1.0, 1.0),
                },
            },
        ]));
        s.apply(EngineEvent::Clock {
            position: 11.0,
            source_time: 11.0,
        });
        let now = s.active_cues();
        assert_eq!(now.text.as_deref(), Some("one\ntwo\nrich"));
        assert_eq!(now.images, vec![3]);
        // A 2 s delay looks 2 s back: at 11.0 the cues of 9.0 are due, so none.
        s.intent(Intent::SetSubtitleDelay(Delay::from_milliseconds(2000)));
        assert_eq!(s.active_cues(), ActiveCues::default());
        // Subtitles off: nothing is drawn.
        s.intent(Intent::SetSubtitleDelay(Delay::from_milliseconds(0)));
        let mut out = Vec::new();
        s.select_subtitle(-1, &mut out);
        assert_eq!(s.active_cues(), ActiveCues::default());
    }

    /// After the end a resume or a seek reloads (`.ended` is final for the engine).
    #[test]
    fn ended_replays_with_a_new_load() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::Duration(100.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        let cmds = s.apply(EngineEvent::State(EngineState::Ended));
        assert!(cmds.contains(&Command::Running(false)));
        assert_eq!(s.position(), 100.0);
        let cmds = s.intent(Intent::Resume);
        assert!(matches!(cmds[1], Command::Load(_)));
        assert!(cmds.contains(&Command::ArmStartWatchdog {
            attempt: 2,
            seconds: 30.0
        }));
        // A late event of the first attempt is ignored.
        assert!(s.apply(EngineEvent::LoadFinished { attempt: 1 }).is_empty());
    }

    /// The clock at the duration ends the file without the engine's `Ended` (AVPlayer's end notification can be
    /// missing): a resume then reloads from 0, every time. A late clock of the old attempt never ends the new one.
    #[test]
    fn clock_at_duration_ends_without_engine_event() {
        let mut s = state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::FirstFrame);
        s.apply(EngineEvent::Duration(12.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        s.apply(clock(11.5));
        assert!(matches!(
            s.intent(Intent::Resume).as_slice(),
            [Command::Play]
        ));
        let cmds = s.apply(clock(11.9));
        assert!(cmds.contains(&Command::Log("[Aether] Ende (Position)".to_owned())));
        s.apply(EngineEvent::State(EngineState::Paused));
        assert_eq!(s.position(), 12.0);
        for attempt in 2..12 {
            let cmds = s.intent(Intent::Resume);
            assert!(
                cmds.iter().any(|c| matches!(c, Command::Load(_))),
                "tap {attempt} did not restart"
            );
            // The old item's last clock arrives after the reload, before the new picture: it does not end the new one.
            assert!(s.apply(clock(12.0)).is_empty());
            s.apply(EngineEvent::FirstFrame);
            let cmds = s.apply(clock(12.0));
            assert!(cmds.contains(&Command::Log("[Aether] Ende (Position)".to_owned())));
            assert_eq!(s.position(), 12.0);
        }
        // The engine's own end after the clock's sets nothing twice.
        let cmds = s.apply(EngineEvent::State(EngineState::Ended));
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, Command::Log(l) if l.contains("Ende")))
        );
    }

    /// A growing conversion's short engine length is not the end of the film.
    #[test]
    fn clock_at_growing_length_is_not_the_end() {
        let mut req = request(vec![]);
        req.runtime = 3600.0;
        let mut s = PlayerState::new(req, None, -1);
        s.set_growing_duration(true);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::FirstFrame);
        s.apply(EngineEvent::Duration(60.0));
        s.apply(clock(60.0));
        assert!(matches!(
            s.intent(Intent::Resume).as_slice(),
            [Command::Play]
        ));
    }

    /// A file on the device without description takes its tracks from the engine.
    #[test]
    fn file_without_description_adopts_engine_tracks() {
        let mut req = request(vec![]);
        req.item_id = String::new();
        req.streams = vec![];
        let mut s = PlayerState::new(req, None, -1);
        s.intent(Intent::Start(0.0));
        let cmds = s.apply(tracks_event(None, None));
        assert!(cmds.contains(&Command::ReportTracks(TrackIndices {
            audio: Some(1),
            subtitle: Some(-1)
        })));
        assert_eq!(s.streams().len(), 4);
        assert_eq!(s.audio_index(), Some(1));
    }

    /// A download keeps its subtitles in `info.json` but has no audio rows: the audio list comes from the engine's
    /// tracks while the stored subtitles stay as they are.
    #[test]
    fn download_with_stored_subtitles_takes_its_audio_from_the_engine() {
        let stored = MediaStream {
            index: Some(3),
            type_: Some("Subtitle".to_owned()),
            codec: Some("subrip".to_owned()),
            is_external: Some(true),
            ..MediaStream::default()
        };
        let mut req = request(vec![]);
        req.item_id = String::new();
        req.streams = vec![stored];
        let mut s = PlayerState::new(req, None, -1);
        s.intent(Intent::Start(0.0));
        s.apply(tracks_event(None, None));
        let of = |ty: &str| {
            s.streams()
                .iter()
                .filter(|m| m.type_.as_deref() == Some(ty))
                .map(|m| m.index)
                .collect::<Vec<_>>()
        };
        assert_eq!(of("Audio"), [Some(1), Some(2)]);
        assert_eq!(of("Subtitle"), [Some(3)], "the stored subtitles stay");
        assert_eq!(s.audio_index(), Some(1));
    }

    /// F-431: the engine says "und" where the server says nothing about a sound track's language. Without the server the line
    /// reads the same as with it; a known language stays, and so does the word that is all a subtitle line would have.
    #[test]
    fn a_file_track_without_a_language_is_named_as_the_server_names_it() {
        let named = |id: i64, language: &str, channels: i64| EngineTrack {
            codec: "aac".into(),
            language: Some(language.into()),
            channels,
            ..track(id)
        };
        let mut req = request(vec![]);
        req.item_id = String::new();
        req.streams = vec![];
        let mut s = PlayerState::new(req, None, -1);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::Tracks {
            audio: vec![named(1, "und", 1), named(2, "ger", 2)],
            subtitles: vec![named(3, "und", 0)],
            active_audio: None,
            active_subtitle: None,
        });
        let words = crate::track_label::tests::Names("de");
        let labels: Vec<_> = s
            .streams()
            .iter()
            .filter(|m| m.type_.as_deref() == Some("Audio"))
            .map(|m| {
                crate::track_label::audio(
                    m.language.as_deref(),
                    m.codec.as_deref(),
                    m.channels,
                    &words,
                )
            })
            .collect();
        assert_eq!(
            labels,
            [
                Some("AAC · Mono".to_owned()),
                Some("Deutsch · AAC · Stereo".to_owned())
            ]
        );
        let subtitle = s.streams().iter().find(|m| m.index == Some(3));
        assert_eq!(subtitle.and_then(|m| m.language.as_deref()), Some("und"));
    }

    /// The engine lists its subtitles late (external ones are added after the file loaded): a
    /// start with a chosen subtitle must still select it when the later list has it.
    #[test]
    fn subtitle_chosen_at_start_is_selected_when_the_track_list_arrives_late() {
        let mut s = PlayerState::new(request(vec![file(5)]), Some(2), 5);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        let early = s.apply(EngineEvent::Tracks {
            audio: vec![track(1), track(2)],
            subtitles: vec![],
            active_audio: Some(2),
            active_subtitle: None,
        });
        assert!(!early.contains(&Command::SelectSubtitle(1000)));
        let late = s.apply(tracks_event(Some(2), None));
        assert!(late.contains(&Command::SelectSubtitle(1000)), "{late:?}");
        // Once applied it is not sent again.
        assert!(
            !s.apply(tracks_event(Some(2), Some(1000)))
                .contains(&Command::SelectSubtitle(1000))
        );
    }

    /// A track list without the external file before the first picture is not a hand-over (the engine adds the file
    /// right after); one still missing at the first picture is. Failed before: the early list handed over at once.
    #[test]
    fn missing_subtitle_is_handed_over_only_after_the_first_picture() {
        let mut s = PlayerState::new(request(vec![file(5)]), Some(2), 5);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        let none = || EngineEvent::Tracks {
            audio: vec![track(1), track(2)],
            subtitles: vec![],
            active_audio: Some(2),
            active_subtitle: None,
        };
        let early = s.apply(none());
        assert!(
            !early.iter().any(|c| matches!(c, Command::HandOver { .. })),
            "{early:?}"
        );
        let late = s.apply(EngineEvent::FirstFrame);
        assert!(
            late.iter().any(|c| matches!(c, Command::HandOver { .. })),
            "{late:?}"
        );
        // The file arrives after all: it is selected and the first picture adds no hand-over.
        let mut s = PlayerState::new(request(vec![file(5)]), Some(2), 5);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        s.apply(none());
        s.apply(tracks_event(Some(2), None));
        let frame = s.apply(EngineEvent::FirstFrame);
        assert!(
            !frame.iter().any(|c| matches!(c, Command::HandOver { .. })),
            "{frame:?}"
        );
    }

    /// A hand-pick of an external file while the engine is still adding it is not a hand-over; the list that has it selects it.
    #[test]
    fn picking_an_external_file_the_engine_is_still_adding_is_not_a_hand_over() {
        let mut s = PlayerState::new(request(vec![file(5)]), Some(2), -1);
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        s.apply(EngineEvent::FirstFrame);
        s.apply(EngineEvent::Tracks {
            audio: vec![track(1), track(2)],
            subtitles: vec![],
            active_audio: Some(2),
            active_subtitle: None,
        });
        let mut out = Vec::new();
        assert!(s.select_subtitle(5, &mut out));
        assert!(
            !out.iter().any(|c| matches!(c, Command::HandOver { .. })),
            "{out:?}"
        );
        let late = s.apply(tracks_event(Some(2), None));
        assert!(late.contains(&Command::SelectSubtitle(1000)), "{late:?}");
    }

    /// Stopped states ignore everything; stop and volume/tempo intents.
    #[test]
    fn stop_volume_tempo() {
        let mut s = state();
        assert_eq!(
            s.intent(Intent::SetVolume(180)),
            vec![Command::SetVolume(100)]
        );
        assert_eq!(s.intent(Intent::SetVolume(-3)), vec![Command::SetVolume(0)]);
        // Tempo is only sent while running or paused.
        assert!(s.intent(Intent::SetTempo(2.0)).is_empty());
        s.apply(EngineEvent::State(EngineState::Playing));
        assert_eq!(
            s.intent(Intent::SetTempo(1.25)),
            vec![Command::SetRate(1.25)]
        );
        assert_eq!(
            s.intent(Intent::Stop {
                reset_display: true
            }),
            vec![Command::Stop {
                reset_display: true
            }]
        );
        assert!(s.apply(EngineEvent::State(EngineState::Paused)).is_empty());
        assert!(s.intent(Intent::Start(5.0)).is_empty());
    }

    /// A playing state at the given chosen speed.
    fn playing_at(tempo: f32) -> PlayerState {
        let mut s = state();
        s.apply(EngineEvent::State(EngineState::Playing));
        s.intent(Intent::SetTempo(tempo));
        s
    }

    fn rates(cmds: &[Command]) -> Vec<f32> {
        cmds.iter()
            .filter_map(|c| match c {
                Command::SetRate(r) => Some(*r),
                _ => None,
            })
            .collect()
    }

    /// The hold runs the engine at 2x, the release goes back to the chosen speed, and the chosen speed never moves.
    #[test]
    fn hold_runs_at_2x_and_restores_the_chosen_speed() {
        for chosen in [1.0, 0.75, 1.25, 1.5] {
            let mut s = playing_at(chosen);
            assert_eq!(s.hold(), HoldBoost::Off);
            assert_eq!(rates(&s.intent(Intent::Hold(true))), vec![HOLD_RATE]);
            assert_eq!(s.hold(), HoldBoost::On);
            assert_eq!(s.engine_rate(), HOLD_RATE);
            assert_eq!(s.tempo(), chosen, "the chosen speed is untouched");
            assert_eq!(rates(&s.intent(Intent::Hold(false))), vec![chosen]);
            assert_eq!(s.hold(), HoldBoost::Off);
            assert_eq!(s.engine_rate(), chosen);
            assert_eq!(s.tempo(), chosen);
        }
    }

    /// Nothing to do at 2x already, while paused or loading, twice in a row, or on a release without a hold.
    #[test]
    fn hold_is_a_no_op_where_it_would_change_nothing() {
        let mut fast = playing_at(2.0);
        assert!(fast.intent(Intent::Hold(true)).is_empty());
        assert_eq!(fast.hold(), HoldBoost::Off);
        assert!(fast.intent(Intent::Hold(false)).is_empty());

        let mut idle = state();
        assert!(idle.intent(Intent::Hold(true)).is_empty(), "nothing plays");
        assert_eq!(idle.hold(), HoldBoost::Off);

        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        assert!(s.intent(Intent::Hold(true)).is_empty(), "a second press");
        assert_eq!(rates(&s.intent(Intent::Hold(false))), vec![1.0]);
        assert!(s.intent(Intent::Hold(false)).is_empty(), "a second release");
    }

    /// A pause (by intent or by the engine's report), the end, a stop, the small window and a new chosen speed end
    /// the hold; the engine is back at the chosen speed when it does.
    #[test]
    fn hold_ends_with_what_takes_the_picture_away() {
        let mut s = playing_at(1.25);
        s.intent(Intent::Hold(true));
        let cmds = s.intent(Intent::Pause);
        assert_eq!(rates(&cmds), vec![1.25]);
        assert!(cmds.contains(&Command::Pause));
        assert_eq!(s.hold(), HoldBoost::Off);

        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        let cmds = s.apply(EngineEvent::State(EngineState::Paused));
        assert_eq!(rates(&cmds), vec![1.0], "the engine paused by itself");
        assert_eq!(s.hold(), HoldBoost::Off);

        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        let cmds = s.apply(EngineEvent::State(EngineState::Ended));
        assert_eq!(rates(&cmds), vec![1.0]);
        assert_eq!(s.hold(), HoldBoost::Off);

        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        assert_eq!(rates(&s.apply(EngineEvent::PipActive(true))), vec![1.0]);
        assert_eq!(s.hold(), HoldBoost::Off);

        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        s.intent(Intent::Stop {
            reset_display: true,
        });
        assert_eq!(s.hold(), HoldBoost::Off);

        // A speed picked while the hold runs replaces the temporary one and is what the engine gets.
        let mut s = playing_at(1.0);
        s.intent(Intent::Hold(true));
        assert_eq!(rates(&s.intent(Intent::SetTempo(1.5))), vec![1.5]);
        assert_eq!((s.hold(), s.tempo()), (HoldBoost::Off, 1.5));
        assert!(s.intent(Intent::Hold(false)).is_empty());
    }

    // ---- Live (Live TV core plan 5.3, places 1, 2, 11, 25) ----

    fn live_state() -> PlayerState {
        use crate::engine::{LiveKind, ZapProfile};
        let mut req = request(vec![]);
        req.runtime = 7200.0; // an EPG length someone filled in
        let mut s = PlayerState::new(req, None, -1);
        s.set_live(LiveLoad {
            kind: LiveKind::Hls,
            dvr_seconds: 1800,
            zap: ZapProfile::Fast,
        });
        s
    }

    fn live_event(start: f64, end: f64, position: f64) -> EngineEvent {
        EngineEvent::Live {
            start,
            end,
            position,
            behind: end - position,
        }
    }

    #[test]
    fn live_never_reports_duration() {
        let mut s = live_state();
        assert_eq!(s.duration_seconds(), 0.0, "no runtime fallback");
        s.apply(EngineEvent::Duration(3600.0));
        assert_eq!(s.duration_seconds(), 0.0, "an engine duration is ignored");
        let mut vod = state();
        vod.apply(EngineEvent::Duration(3600.0));
        assert_eq!(vod.duration_seconds(), 3600.0, "a film keeps its length");
    }

    #[test]
    fn live_load_joins_at_the_edge_with_the_live_profile() {
        let mut s = live_state();
        let out = s.intent(Intent::Start(1234.0));
        let load = out
            .iter()
            .find_map(|c| match c {
                Command::Load(l) => Some(l.clone()),
                _ => None,
            })
            .expect("a load");
        assert_eq!(load.start, None, "no start position for a channel");
        assert!(load.live.is_some_and(|l| l.dvr_seconds == 1800));
        assert!(s.start_settled(), "no start seek to wait for");
        let vod = state().intent(Intent::Start(1234.0));
        assert!(
            vod.iter().any(
                |c| matches!(c, Command::Load(l) if l.live.is_none() && l.start == Some(1234.0))
            )
        );
    }

    #[test]
    fn live_ended_is_lost_not_finished() {
        let mut s = live_state();
        s.intent(Intent::Start(0.0));
        s.apply(EngineEvent::State(EngineState::Playing));
        let out = s.apply(EngineEvent::State(EngineState::Ended));
        assert!(out.contains(&Command::LiveLost(LiveLostCause::Ended)));
        s.apply(live_event(0.0, 100.0, 90.0));
        assert_eq!(
            s.position(),
            90.0,
            "the position does not jump to a duration"
        );
        // A later seek or resume does not replay from 0 as after a film's end.
        let out = s.intent(Intent::Seek(10.0));
        assert!(!out.iter().any(|c| matches!(c, Command::Load(_))));
        // The film still ends as before.
        let mut vod = state();
        vod.apply(EngineEvent::Duration(100.0));
        let out = vod.apply(EngineEvent::State(EngineState::Ended));
        assert!(!out.iter().any(|c| matches!(c, Command::LiveLost(_))));
        assert_eq!(vod.position(), 100.0);
    }

    #[test]
    fn live_engine_words_become_lost_causes() {
        let mut s = live_state();
        assert!(matches!(
            s.apply(EngineEvent::LiveLost).as_slice(),
            [Command::LiveLost(LiveLostCause::EngineError(_))]
        ));
        assert_eq!(
            s.apply(EngineEvent::LiveEnded),
            vec![Command::LiveLost(LiveLostCause::Ended)]
        );
        // A film ignores them.
        assert!(state().apply(EngineEvent::LiveLost).is_empty());
    }

    #[test]
    fn live_failure_is_never_the_end_of_a_film() {
        let mut s = live_state();
        s.intent(Intent::Start(0.0));
        s.apply(live_event(0.0, 100.0, 99.0));
        let out = s.apply(EngineEvent::State(EngineState::Error {
            message: "boom".into(),
            kind: None,
        }));
        // A channel that fails is a lost channel: the live session retunes it or shows its failure card.
        assert!(out.iter().any(|c| matches!(c, Command::LiveLost(_))));
        assert!(!out.iter().any(|c| matches!(c, Command::Failed(_))));
    }

    /// A channel whose load fails (a limited tuner answers a playlist error), whose engine errors, or that shows
    /// no picture in time is a lost channel for the live session, never a film's start error.
    #[test]
    fn a_failing_live_load_is_a_lost_channel_not_a_film_error() {
        let lost = |out: &[Command]| out.iter().any(|c| matches!(c, Command::LiveLost(_)));
        let film_error = |out: &[Command]| out.iter().any(|c| matches!(c, Command::Failed(_)));
        for event in [
            EngineEvent::LoadFailed {
                attempt: 1,
                message: "HTTP 500".into(),
                kind: None,
            },
            EngineEvent::State(EngineState::Error {
                message: "boom".into(),
                kind: None,
            }),
            EngineEvent::StartWatchdog { attempt: 1 },
        ] {
            let mut s = live_state();
            s.intent(Intent::Start(0.0));
            let out = s.apply(event.clone());
            assert!(lost(&out), "{event:?} must be a lost channel: {out:?}");
            assert!(!film_error(&out), "{event:?} must not be a film error");
            // Reported once per load.
            assert!(!lost(&s.apply(event)));
        }
    }

    #[test]
    fn live_window_follows_the_engine_and_drops_damaged_ones() {
        let mut s = live_state();
        s.apply(live_event(10.0, 130.0, 100.0));
        let w = s.live_window().expect("window");
        assert_eq!((w.start, w.end, w.behind), (10.0, 130.0, 30.0));
        s.apply(live_event(f64::NAN, 130.0, 100.0));
        s.apply(live_event(50.0, 40.0, 45.0));
        s.apply(live_event(0.0, f64::INFINITY, 1.0));
        assert_eq!(s.live_window(), Some(w), "damaged windows change nothing");
        assert!(state().live_window().is_none());
    }

    #[test]
    fn live_cue_time_is_window_relative_and_finite() {
        let mut s = live_state();
        s.apply(live_event(0.0, 120.0, 100.0));
        s.apply(EngineEvent::Cues(vec![Cue {
            id: 1,
            start: 99.0,
            end: 101.0,
            body: CueBody::Text("hi".into()),
        }]));
        s.subtitle_index = 0;
        assert_eq!(s.active_cues().text.as_deref(), Some("hi"));
        // The cue chain rule never sees a damaged span: every span the live state hands out is finite and positive.
        let w = s.live_window().expect("window");
        assert!(w.end >= w.start && w.start.is_finite() && w.end.is_finite());
    }
}
