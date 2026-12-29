#![allow(missing_docs)]
//! The running part of the old Android playback (`Kern`'s `playbackTick`, offer card, resume after a pause,
//! prebuffering, the report queue, episode and quality switch): the glue between the packages' rules, in the same
//! order and with the same answers and log rows as the Swift code. See `legacy_playback` for the open title.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::json;
use swiftly_jellyfin::{PendingReport, PlayMethod, ReportPlan, TrackIndices};
use swiftly_l10n::Translator;
use swiftly_model::{DeliveryMethod, ticks_from_seconds};
use swiftly_net::{HttpRequest, HttpTransport, Method};
use swiftly_playback::offering_layer::{OfferingLayer, OfferingPresentation, Opening};
use swiftly_playback::pause_jump_back;
use swiftly_playback::prebuffer;
use swiftly_playback::sections::{ButtonOffering, SectionLogic, Segment};
use swiftly_rules::episodes_end;
use swiftly_rules::episodes_switch::{EpisodeSwitch, Outcome, Phase, Steps, StopLock};
use swiftly_rules::playback_tick::{self, Reading, Snapshot, TICK_LENGTH};

use crate::autoplay_chain::{AutoplayChain, AutoplayEvent};
use crate::core_words;
use crate::legacy_playback::{LegacyPlayback, State};
use crate::play_display::PlayDisplay;
use crate::player_report::{ReportDesk, ReportKind, ReportMessage, ReportOutcome};
use crate::player_start::ReadyStart;

/// What the open title keeps while it runs (`Playback` of the Swift core besides the plan).
pub(crate) struct Live {
    pub(crate) snap: Snapshot,
    /// Wall-clock spacing of the progress reports (the tick count alone falls behind when ticks run late).
    pub(crate) beat: crate::progress_beat::ProgressBeat,
    pub(crate) layer: OfferingLayer,
    /// Since when it has been paused, seconds on the core's clock (`pausedSince`).
    pub(crate) paused_since: Option<f64>,
    /// Sections already skipped on their own, by start second (bits).
    /// When it opened, seconds on the core's clock.
    pub(crate) start: f64,
    /// Whether the tick may ask the host to advance to the next episode (see [`Advance`]).
    pub(crate) advance: Advance,
    /// The held chain was logged for this title (it asks on every tick, the row comes once).
    pub(crate) held_said: bool,
    /// Where the chain was held (seconds), once this title would have handed over by itself with the chain used up: it
    /// stays held until Play (the chain goes on and the held title hands over) or a seek back away from that point.
    pub(crate) held_at: Option<f64>,
}

/// A seek back by at least this many seconds from the furthest point reached after a failed switch is a new run up to
/// the end of the title (a skip of ten seconds is not).
const SEEK_BACK: f64 = 30.0;

/// The tick's permission to ask the host to advance to the next episode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Advance {
    /// The card countdown and the end of the file ask.
    Open,
    /// The switch to the next episode failed (no plan): the tick stops asking, or the host would repeat the failed
    /// switch (plan request, stop report, hint) on every tick. The user can still press Next. Asking resumes when the
    /// user seeks back well before the end (playing to the end again is a new attempt), when the link to the server
    /// comes back after a real outage (the failure may have been the outage's), and with a new title (`install`
    /// starts with a fresh `Live`).
    Failed {
        /// The furthest position seen since the failure.
        furthest: f64,
        /// [`crate::ViewCache::links_back`] when it failed.
        links_back: u64,
    },
}

/// Whether the open title is the one with this [`StopLock::key`] (a title opened again is a new session).
fn is_open(s: &State, key: &str) -> bool {
    s.ready
        .as_ref()
        .is_some_and(|r| StopLock::key(&r.item.id, r.plan.play_session_id.as_deref()) == key)
}

/// What a switch is for: only the one to the queued next episode is what the tick asks the host for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Switch {
    /// Same title, replanned at the same position (the bitrate limit changed).
    Quality,
    /// The next episode the plan noted (`id` empty): the card countdown and the end of the file ask for it.
    Queued,
    /// An episode the user picked.
    Chosen,
}

/// The four answers one playback tick hands to the shell next to its numbers.
#[derive(Clone, Copy, Default)]
struct TickFlags {
    advance: bool,
    auto_skip: bool,
    sleep_fired: bool,
    hold: HoldOut,
}

impl Live {
    pub(crate) fn new() -> Self {
        let mut layer = OfferingLayer::new();
        // The card waits while the controls are open: it goes away, the countdown pauses, and returns when they close.
        layer.card_waits_controls = true;
        Self {
            snap: Snapshot::default(),
            beat: crate::progress_beat::ProgressBeat::Idle,
            layer,
            paused_since: None,
            start: 0.0,
            advance: Advance::Open,
            held_said: false,
            held_at: None,
        }
    }
}

impl Live {
    /// The switch to the next episode failed with the player at `position`.
    pub(crate) fn advance_failed(&mut self, position: f64, links_back: u64) {
        self.advance = Advance::Failed {
            furthest: position,
            links_back,
        };
    }

    /// Once per tick: whether the host may be asked to advance. A failed attempt is forgotten when the user seeks back
    /// well before the end or the server link came back.
    pub(crate) fn advance_allowed(
        &mut self,
        spot: f64,
        shows_image: bool,
        links_back: u64,
    ) -> bool {
        if let Advance::Failed {
            furthest,
            links_back: then,
        } = &mut self.advance
        {
            if links_back != *then || (shows_image && spot < *furthest - SEEK_BACK) {
                self.advance = Advance::Open;
            } else {
                *furthest = furthest.max(spot);
            }
        }
        self.advance == Advance::Open
    }

    /// An episode switch carried the start report on: the new title's schedule starts here, so the first beat report
    /// comes ten seconds after the start report and only once a picture shows (the old title's last report is no
    /// reason to send a position of zero before the first frame).
    pub(crate) fn switched_title(&mut self, now: f64) {
        playback_tick::new_title(&mut self.snap, true);
        self.start = now;
        self.beat.started(now);
    }
}

struct Prepared {
    ready: ReadyStart,
    display: PlayDisplay,
    moment: f64,
}

pub(crate) struct RunState {
    next_automatic: bool,
    /// The chain of automatic episodes (the "still watching" limit), the same machine as the player's.
    autoplay: AutoplayChain,
    reported_paused: bool,
    /// The sleep timer: the minutes it was set to and the deadline on the run clock; the same rule as the player's.
    pub(crate) sleep: Option<(u32, f64)>,
    /// The deadline as a fixed point in time (unix ms), set with `sleep`.
    pub(crate) sleep_wall: Option<i64>,
    /// The timer was set to the end of the episode: the episode does not hand over by itself, deadline passed or not.
    pub(crate) sleep_end: bool,
    prepared: Option<Prepared>,
    preparation: Option<String>,
    rows: Vec<String>,
    stops: Vec<Stop>,
}

/// A stop, for the download's watch state and the pending catch-up report of the same title (`StopRemember`).
#[derive(Clone)]
pub struct Stop {
    pub item_id: String,
    pub account: String,
    pub ticks: i64,
    pub moment: f64,
    pub sent: bool,
}

/// The parts of one playback that live next to the plan: the report queue, the clock, the switch latch.
pub(crate) struct Run {
    desk: Arc<ReportDesk>,
    epoch: Instant,
    /// Milliseconds the clock was moved on by [`LegacyPlayback::advance_clock`] (tests only; 0 in the app).
    skew_ms: AtomicU64,
    switch: Mutex<Arc<EpisodeSwitch>>,
    inner: Mutex<RunState>,
}

impl Run {
    pub(crate) fn new(desk: Arc<ReportDesk>) -> Self {
        Self {
            desk,
            epoch: Instant::now(),
            skew_ms: AtomicU64::new(0),
            switch: Mutex::new(Arc::new(EpisodeSwitch::new())),
            inner: Mutex::new(RunState {
                next_automatic: true,
                autoplay: AutoplayChain::default(),
                reported_paused: false,
                sleep: None,
                sleep_wall: None,
                sleep_end: false,
                prepared: None,
                preparation: None,
                rows: Vec::new(),
                stops: Vec::new(),
            }),
        }
    }

    fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
            + 1.0
            + self.skew_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub(crate) fn advance(&self, ms: u64) {
        self.skew_ms.fetch_add(ms, Ordering::Relaxed);
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut RunState) -> R) -> R {
        f(&mut self.inner.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn switch(&self) -> Arc<EpisodeSwitch> {
        Arc::clone(&self.switch.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// A new player: its own latch, nothing prepared (`_episodesSwitch = EpisodeSwitch()`).
    pub(crate) fn reset_switch(&self) {
        *self.switch.lock().unwrap_or_else(PoisonError::into_inner) =
            Arc::new(EpisodeSwitch::new());
        self.with(|r| {
            r.prepared = None;
            r.preparation = None;
        });
    }

    pub(crate) fn row(&self, text: String) {
        self.with(|r| {
            r.rows.push(text);
            if r.rows.len() > 50 {
                let extra = r.rows.len() - 50;
                r.rows.drain(..extra);
            }
        });
    }

    /// The stop of a playback, awaited; empty if reported, otherwise the catch-up report as JSON (`stopReport`).
    pub(crate) async fn stop_report(
        self: Arc<Self>,
        message: ReportMessage,
        user: String,
    ) -> String {
        let seconds = message.seconds;
        let item = message.item_id.clone();
        let session = message.plan.play_session_id.clone();
        let moment = wall();
        let result = self.desk.report_and_wait(message).await;
        if !user.is_empty() {
            self.with(|r| {
                r.stops.push(Stop {
                    item_id: item.clone(),
                    account: user.clone(),
                    ticks: ticks_from_seconds(seconds),
                    moment,
                    sent: result == ReportOutcome::Sent,
                });
            });
        }
        let session_text = session.as_deref().unwrap_or("nil");
        match result {
            ReportOutcome::Sent => {
                self.row(format!(
                    "Stopped {} s {item} session {session_text}",
                    whole(seconds)
                ));
                String::new()
            }
            ReportOutcome::Discarded => {
                self.row(format!(
                    "Stopped doppelt verworfen {item} session {session_text}"
                ));
                String::new()
            }
            ReportOutcome::Failed | ReportOutcome::TimedOut => {
                self.row(format!("Stopped {result:?} \u{2192} Nachmeldung {item}"));
                if user.is_empty() {
                    return String::new();
                }
                serde_json::to_string(&PendingReport {
                    item_id: item,
                    account: user.clone(),
                    ticks: ticks_from_seconds(seconds),
                    moment,
                    taken_over: false,
                })
                .unwrap_or_default()
            }
        }
    }
}

#[derive(Serialize)]
struct TickOut {
    #[serde(rename = "ladeschirmWeg")]
    loading_screen_gone: bool,
    #[serde(rename = "spurenAnwenden")]
    tracks_apply: bool,
    position: f64,
    /// The length the host shows: the engine's own, or the item's known runtime when the engine has none (a file
    /// without a length in its header). The host uses it for the bar and for seeking.
    #[serde(rename = "dauer")]
    duration: f64,
    #[serde(rename = "angebot")]
    offering: &'static str,
    #[serde(rename = "nach", skip_serializing_if = "Option::is_none")]
    to: Option<f64>,
    #[serde(rename = "angebotstext")]
    offering_text: String,
    #[serde(rename = "einblendung")]
    overlay: &'static str,
    countdown: f64,
    #[serde(rename = "countdownRest")]
    countdown_rest: i64,
    #[serde(rename = "countdownLaenge")]
    countdown_length: f64,
    #[serde(rename = "weiterschalten")]
    advance: bool,
    #[serde(rename = "autoUeberspringen")]
    auto_skip: bool,
    /// The sleep timer's deadline passed on this tick: the host pauses and says "Schlafzeit abgelaufen."
    #[serde(
        rename = "schlafAbgelaufen",
        skip_serializing_if = "std::ops::Not::not"
    )]
    sleep_fired: bool,
    /// Fill of the skip button's countdown (0..1); only present with auto-skip on and a skip button showing.
    #[serde(rename = "knopfCountdown", skip_serializing_if = "Option::is_none")]
    button_countdown: Option<f64>,
    /// Milliseconds the host waits before the next tick (the core's pacing: slow while paused).
    #[serde(rename = "tickMs")]
    tick_ms: u64,
    /// Paused long enough that the host stops its foreground work.
    idle: bool,
    /// The chain of automatic episodes is held at the end of this one: the host pauses, shows its controls and says this
    /// one line once (the core's hint line, like Apple); only Play (`playback_present`) lets the chain go on.
    #[serde(rename = "schaustDuNoch", skip_serializing_if = "Option::is_none")]
    still_watching: Option<String>,
    /// The hint line stays until an answer (the held chain's question): every shell follows this one rule, no shell
    /// times it out on its own.
    #[serde(rename = "hinweisBleibt", skip_serializing_if = "Option::is_none")]
    hint_stays: Option<bool>,
    /// The hold ended without Play (a seek): someone is there, the host plays on from the new point (once).
    #[serde(rename = "weiterspielen", skip_serializing_if = "Option::is_none")]
    play_on: Option<bool>,
}

/// What the tick says about the held chain.
#[derive(Clone, Copy, Default, PartialEq)]
enum HoldOut {
    /// Nothing held.
    #[default]
    Free,
    /// Held: the question, which stays.
    Held,
    /// The hold just ended by a seek: play on.
    Released,
}

struct Status {
    art: &'static str,
    to: Option<f64>,
    text: &'static str,
    overlay: &'static str,
    share: f64,
}

fn status(live: &Live, sections: &[Segment], has_next: bool) -> Status {
    let presentation = live.layer.display();
    // The closing-seconds rule (`offering_with_tail`) belongs to the card and button the layer shows. With nothing shown, the
    // offer the controls carry is the plain rule: a file of five minutes or less (`MIN_RUNTIME`) has no "Next episode" there.
    let offering = if matches!(presentation, OfferingPresentation::Nothing) {
        SectionLogic::offering(live.snap.position, live.snap.duration, sections, has_next)
    } else {
        SectionLogic::offering_with_tail(live.snap.position, live.snap.duration, sections, has_next)
    };
    let art = core_words::angebot::of(&offering);
    let to = match offering {
        ButtonOffering::Skip { to, .. } => Some(to),
        ButtonOffering::Nobody | ButtonOffering::NextEpisode => None,
    };
    let overlay = core_words::einblendung::of(&presentation);
    let share = match presentation {
        OfferingPresentation::Card { share } => share,
        OfferingPresentation::Nothing | OfferingPresentation::Button(_) => 0.0,
    };
    Status {
        art,
        to,
        text: offering.label(),
        overlay,
        share,
    }
}

fn catch_up(
    live: &mut Live,
    sections: &[Segment],
    has_next: bool,
    automatic: bool,
    running: bool,
    elapsed: f64,
    at_end: bool,
) -> bool {
    let (spot, duration) = (live.snap.position, live.snap.duration);
    // The closing seconds of an episode no outro reaches the end of offer "Next episode" as well (`tail_due`).
    let offering = SectionLogic::offering_with_tail(spot, duration, sections, has_next);
    // "Skip intro and outro automatically" lets the outro's card count down and advance as well.
    let auto_next = live.layer.auto_skip
        && SectionLogic::automatic(spot, duration, sections, has_next).is_some();
    let due = (automatic || auto_next)
        && SectionLogic::card_due_with_tail(spot, duration, sections, has_next);
    let countdown = SectionLogic::countdown(spot, duration);
    live.layer
        .tick(offering, due, running, elapsed, countdown, at_end)
}

fn play_method(m: DeliveryMethod) -> PlayMethod {
    match m {
        DeliveryMethod::DirectPlay => PlayMethod::DirectPlay,
        DeliveryMethod::DirectStream => PlayMethod::DirectStream,
        DeliveryMethod::Transcode => PlayMethod::Transcode,
    }
}

fn track_text(t: &TrackIndices) -> String {
    let one = |v: Option<i64>| v.map_or("\u{2014}".to_owned(), |n| n.to_string());
    format!("{}/{}", one(t.audio), one(t.subtitle))
}

/// Whole seconds as the old log wrote them (`Int(capped:)`).
fn whole(seconds: f64) -> i64 {
    if seconds.is_finite() {
        seconds as i64
    } else {
        0
    }
}

fn wall() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl<T: HttpTransport + 'static> LegacyPlayback<T> {
    fn message(&self, kind: ReportKind, s: &State, seconds: f64) -> Option<ReportMessage> {
        let ready = s.ready.as_ref()?;
        Some(ReportMessage {
            live_stream_id: None,
            kind,
            item_id: ready.item.id.clone(),
            plan: ReportPlan {
                play_session_id: ready.plan.play_session_id.clone(),
                media_source_id: ready.plan.media_source_id.clone(),
                method: play_method(ready.plan.method),
            },
            seconds,
            tracks: TrackIndices {
                audio: s.chosen.audio,
                subtitle: s.chosen.subtitle,
            },
            runtime_ms: None,
        })
    }

    fn start_report(&self, s: &State, seconds: f64) {
        self.run.with(|r| r.reported_paused = false);
        if let Some(m) = self.message(ReportKind::Start, s, seconds) {
            self.run.row(format!(
                "Start {} s {} session {} Spuren {}",
                whole(seconds),
                m.item_id,
                m.plan.play_session_id.as_deref().unwrap_or("nil"),
                track_text(&m.tracks)
            ));
            self.run.desk.enqueue(m);
        }
    }

    fn progress_report(&self, s: &State, seconds: f64, paused: bool) {
        let Some(m) = self.message(ReportKind::Progress { paused }, s, seconds) else {
            return;
        };
        let item = m.item_id.clone();
        let text = format!(
            "Progress {} s pausiert {} {} Spuren {}",
            whole(seconds),
            paused,
            item,
            track_text(&m.tracks)
        );
        if self.run.desk.enqueue(m) {
            self.run.row(text);
            self.run.with(|r| r.reported_paused = paused);
        } else {
            self.run
                .row(format!("progress after the stop dropped {item}"));
        }
    }

    /// The running playback when reporting out of turn is allowed (`reportable()`): the start went out, no switch runs.
    fn reportable(&self, s: &State) -> bool {
        s.ready.is_some() && self.run.switch().messages_allowed() && s.live.snap.start_reported
    }

    /// `Kern.playbackPoint`.
    pub fn playback_point(&self, since: f64) {
        self.locked(|s| s.live.snap.position = since);
    }

    /// `Kern.displayTime`: the time between two ticks; -1 if nothing plays or a switch is in progress.
    pub fn display_time(&self, position: f64, at_push: bool) -> f64 {
        let now = self.run.now();
        if !self.run.switch().messages_allowed() {
            return -1.0;
        }
        self.locked(|s| {
            if s.ready.is_none() {
                return -1.0;
            }
            let since = now - s.live.start;
            playback_tick::time_adopt(&mut s.live.snap, position, at_push, since, now);
            s.live.snap.position
        })
    }

    /// `Kern.controlsChanged`: the overlay after the controls opened or closed (`nichts`, `knopf`, `karte`).
    pub fn controls_changed(&self, opened: bool) -> String {
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return core_words::einblendung::NOTHING.to_owned();
            };
            let (sections, has_next) = (ready.sections.clone(), ready.next.is_some());
            s.live.layer.controls(opened, Opening::Deliberate);
            status(&s.live, &sections, has_next).overlay.to_owned()
        })
    }

    /// `Kern.offeringClose`: true if something was closed; then Back must not leave the player.
    pub fn offering_close(&self) -> bool {
        let closed = self.locked(|s| s.ready.is_some() && s.live.layer.close());
        if closed {
            self.run.row("Angebot: geschlossen".to_owned());
        }
        closed
    }

    /// `Kern.offeringPressed`.
    pub fn offering_pressed(&self) {
        self.locked(|s| s.live.layer.pressed());
    }

    /// Someone is there (a touch or press): the chain of automatic episodes starts again.
    pub fn playback_present(&self) {
        self.run
            .with(|r| r.autoplay = r.autoplay.reduce(AutoplayEvent::Input));
    }

    /// The app lost the screen (the process came back from death, the activity went to the background, the TV
    /// slept): no episode starts by itself until someone is there again (`playback_present`).
    pub fn playback_screen_lost(&self) {
        self.run
            .with(|r| r.autoplay = r.autoplay.reduce(AutoplayEvent::ScreenLost));
    }

    /// The sleep timer in minutes, or off (`PlayerIntent::Sleep`).
    pub fn sleep_set(&self, minutes: Option<u32>) {
        let now = self.run.now();
        self.run.with(|r| {
            r.sleep = minutes.map(|m| (m, now + f64::from(m) * 60.0));
            r.sleep_wall = minutes.map(|m| crate::player::wall_ms() + i64::from(m) * 60_000);
            r.sleep_end = false;
        });
    }

    /// The sleep timer at the end of the episode (`PlayerIntent::SleepEndOfEpisode`), at the current speed.
    pub fn sleep_end_of_episode(&self, tempo: f32) {
        let now = self.run.now();
        let snap = self.locked(|s| (s.live.snap.position, s.live.snap.duration));
        let left = (snap.1 - snap.0).max(0.0) / f64::from(tempo.max(0.1));
        self.run.with(|r| {
            r.sleep = Some(((left / 60.0).ceil() as u32, now + left));
            r.sleep_wall = Some(crate::player::wall_ms() + (left * 1000.0) as i64);
            r.sleep_end = true;
        });
    }

    /// The minutes the timer was set to, `None` when off.
    pub fn sleep_minutes(&self) -> Option<u32> {
        self.run.with(|r| r.sleep.map(|(m, _)| m))
    }

    /// The timer is set to the end of the episode.
    pub fn sleep_is_end(&self) -> bool {
        self.run.with(|r| r.sleep.is_some() && r.sleep_end)
    }

    /// The deadline as a fixed point in time (unix ms), `None` when off.
    pub fn sleep_deadline_ms(&self) -> Option<i64> {
        self.run.with(|r| r.sleep.and(r.sleep_wall))
    }

    /// Seconds left on the timer, `0` when off.
    pub fn sleep_left(&self) -> f64 {
        let now = self.run.now();
        self.run
            .with(|r| r.sleep.map_or(0.0, |(_, at)| (at - now).max(0.0)))
    }

    /// `Kern.nextAutomaticSet`.
    pub fn next_automatic_set(&self, on: bool) {
        self.run.with(|r| r.next_automatic = on);
    }

    /// `Kern.resumeTarget`: a bit back after a long pause, -1 for none.
    pub fn resume_target(&self, position: f64, in_group: bool) -> f64 {
        let now = self.run.now();
        let since = self.locked(|s| s.live.paused_since.take());
        match pause_jump_back::target(position, since, now, in_group) {
            Some(z) => {
                self.run.row(format!(
                    "resumed after {} s of pause \u{2014} first to {} s",
                    whole(now - since.unwrap_or(now)),
                    whole(z)
                ));
                z
            }
            None => -1.0,
        }
    }

    fn slab_known(s: &State, id: &str) -> bool {
        serde_json::from_str::<Vec<serde_json::Value>>(&s.downloads)
            .is_ok_and(|list| list.iter().any(|e| e["id"] == id && e["stand"] == "fertig"))
    }

    /// `Kern.prebufferDue`: whether the next episode is prepared now.
    pub fn prebuffer_due(&self, position: f64, duration: f64, network_favorable: bool) -> bool {
        if !self.run.switch().messages_allowed() {
            return false;
        }
        let preparation = self.run.with(|r| r.preparation.clone());
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return false;
            };
            let Some(next) = ready.next.as_ref() else {
                return false;
            };
            if s.without_next
                || preparation.as_deref() == Some(next.id.as_str())
                || Self::slab_known(s, &next.id)
            {
                return false;
            }
            let credits = ready
                .sections
                .iter()
                .find(|x| x.art == swiftly_playback::sections::Art::Credits)
                .map(|x| x.from);
            prebuffer::now(position, duration, credits, network_favorable)
        })
    }

    /// `Kern.episodePrepare`: the plan of the next episode and the start of its file, once per episode.
    pub async fn episode_prepare(&self) {
        let next = self.locked(|s| {
            s.ready
                .as_ref()
                .and_then(|r| r.next.as_ref())
                .map(|n| n.id.clone())
        });
        let Some(next) = next else { return };
        let begin = self.run.now();
        let first = self.run.with(|r| {
            if r.preparation.as_deref() == Some(next.as_str()) {
                return false;
            }
            r.preparation = Some(next.clone());
            r.prepared = None;
            true
        });
        if !first {
            return;
        }
        let ms = |now: f64| whole((now - begin) * 1000.0);
        let Ok((ready, display)) = self.fetch(&next, "").await else {
            self.run
                .row(format!("Vorpuffer: plan for {next} not fetched"));
            return;
        };
        let applies = self.locked(|s| {
            s.ready
                .as_ref()
                .and_then(|r| r.next.as_ref())
                .is_some_and(|n| n.id == next)
        }) && self
            .run
            .with(|r| r.preparation.as_deref() == Some(next.as_str()));
        if !applies {
            return;
        }
        let (address, method) = (ready.plan.url.clone(), ready.plan.method);
        let moment = self.run.now();
        self.run.row(format!(
            "Vorpuffer: plan ready after {} ms \u{b7} {}",
            ms(moment),
            method.raw_value()
        ));
        self.run.with(|r| {
            r.prepared = Some(Prepared {
                ready,
                display,
                moment,
            })
        });
        if !prebuffer::start_load(&address, method) {
            return;
        }
        let Ok(url) = address.parse() else { return };
        let mut request = HttpRequest::new(Method::Get, url);
        request.set_header("Range", &prebuffer::range_header());
        match self.transport.send(request).await {
            Ok(answer) => self.run.row(format!(
                "Vorpuffer: start preloaded, {} KB after {} ms",
                answer.body.len() / 1024,
                ms(self.run.now())
            )),
            Err(_) => self
                .run
                .row("Prefetch: start not loaded (error)".to_owned()),
        }
    }

    fn tick_out(
        &self,
        job: playback_tick::WorkItem,
        live: &Live,
        ready: &ReadyStart,
        flags: TickFlags,
    ) -> String {
        let TickFlags {
            advance,
            auto_skip,
            sleep_fired,
            hold,
        } = flags;
        let st = status(live, &ready.sections, ready.next.is_some());
        let now = self.run.now();
        serde_json::to_string(&TickOut {
            loading_screen_gone: job.loading_screen_gone,
            tracks_apply: job.tracks_apply,
            position: live.snap.position,
            duration: live.snap.duration,
            offering: st.art,
            to: st.to,
            offering_text: if st.text.is_empty() {
                String::new()
            } else {
                Translator::new(self.host.locale.clone()).t(st.text)
            },
            overlay: st.overlay,
            countdown: st.share,
            countdown_rest: live.layer.countdown_rest(),
            countdown_length: live.layer.countdown_length(),
            advance,
            auto_skip,
            sleep_fired,
            button_countdown: live.layer.skip_share(),
            tick_ms: u64::try_from(playback_tick::tick_after(&live.snap, now).as_millis())
                .unwrap_or(250),
            idle: playback_tick::is_idle(&live.snap, now),
            still_watching: (hold == HoldOut::Held)
                .then(|| Translator::new(self.host.locale.clone()).t(crate::STILL_WATCHING_HINT)),
            hint_stays: (hold == HoldOut::Held).then_some(true),
            play_on: (hold == HoldOut::Released).then_some(true),
        })
        .unwrap_or_else(|_| "{}".to_owned())
    }

    /// `Kern.playbackTick`: every 500 ms. Start and progress go to the server from here; what the UI does comes back.
    #[allow(clippy::too_many_arguments)]
    pub fn playback_tick(
        &self,
        duration: f64,
        position: f64,
        shows_image: bool,
        running: bool,
        has_audio_tracks: bool,
        at_push: bool,
        auto_skip: bool,
    ) -> String {
        if !self.run.switch().messages_allowed() {
            return "{}".to_owned();
        }
        let now = self.run.now();
        let (setting, chain_goes_on) = self
            .run
            .with(|r| (r.next_automatic, r.autoplay.allows_automatic()));
        let links_back = self.links_back();
        let mut report: Option<(bool, f64, bool)> = None;
        let text = self.locked(|s| {
            let Some(ready) = s.ready.clone() else {
                return "{}".to_owned();
            };
            let reading = Reading {
                // The host's engine length, unless it is a short growing one next to the item's known runtime.
                duration: SectionLogic::effective_duration(
                    duration,
                    ready.item.runtime_seconds().unwrap_or(0.0),
                    ready.plan.method != DeliveryMethod::DirectPlay,
                ),
                position,
                good_point: position,
                shows_image,
                seeks_to_start: false,
                running,
                has_audio_tracks,
            };
            let live = &mut s.live;
            live.layer.auto_skip = auto_skip;
            let job = playback_tick::compute(
                &mut live.snap,
                &reading,
                false,
                at_push,
                now - live.start,
                now,
            );
            let spot = live.snap.position;
            let sections = &ready.sections;
            let has_next = ready.next.is_some() && !s.without_next;
            // The card counts down by the setting alone, like the player core on Apple and desktop
            // (`offering_catch_up`): whether its end hands over is the chain's call below, not the card's.
            let ready_countdown = catch_up(
                live,
                sections,
                has_next,
                setting,
                running && shows_image && !at_push,
                TICK_LENGTH.as_secs_f64(),
                (episodes_end::at_end(spot, live.snap.duration)
                    || episodes_end::short_at_end(spot, live.snap.duration))
                    && !at_push,
            );
            // Auto-skip: the offer was shown and its countdown ran out; the UI now presses the button.
            let auto_step = live.layer.take_auto_skip();
            if ready_countdown {
                self.run.row("Angebot: Countdown abgelaufen".to_owned());
            }
            let may_advance = live.advance_allowed(spot, shows_image, links_back);
            // "Sleep at the end of the episode": the episode the user wants to end on does not hand over by itself.
            let sleep_holds = self.run.with(|r| r.sleep_end);
            // ONE decision, as `start_episode` on Apple: would this title hand over by itself now (the card's countdown
            // ran out, or the end of a file over a minute)? Then the chain of automatic episodes decides: it goes on, or
            // it is held where the next one would have started. A twelve-second clip only ever hands over through the
            // card, so a hold that looked at the end-of-file rule alone never came (u1-1b: a frozen frame, no question).
            let by_itself = has_next
                && !sleep_holds
                && may_advance
                && (ready_countdown
                    || (live.layer.next_at_end_with(setting)
                        && episodes_end::advance(
                            spot,
                            live.snap.duration,
                            now - live.start,
                            live.layer.card_counts(),
                        )));
            // The card's countdown runs out once: the hold keeps that moment until Play, unless the title can no
            // longer hand over or the user seeks back away from it.
            if live.held_at.is_some_and(|at| {
                !has_next || sleep_holds || !may_advance || (shows_image && spot < at - 2.0)
            }) {
                live.held_at = None;
                live.held_said = false;
            }
            let wants_next = by_itself || live.held_at.is_some();
            let proceed = wants_next && chain_goes_on;
            let held = wants_next && !chain_goes_on;
            if held && live.held_at.is_none() {
                live.held_at = Some(spot);
            }
            if proceed {
                live.held_at = None;
            }
            if held && !live.held_said {
                live.held_said = true;
                self.run.row("Chain held: still watching?".to_owned());
            }
            if job.start_report {
                live.beat.started(now);
                report = Some((true, spot, false));
            } else if live.beat.progress_due(&job, &mut live.snap, now) && !held {
                // Ten seconds of wall time (the tick count is held at zero): a late host tick must not let the
                // server fall behind, and a faster one must not report twice.
                live.beat.reported(now);
                report = Some((false, spot, !live.snap.running));
            }
            let mut ready_view = ready;
            if s.without_next {
                ready_view.next = None;
            }
            if proceed {
                self.run
                    .with(|r| r.autoplay = r.autoplay.reduce(AutoplayEvent::Automatic));
            }
            // The deadline passing clears the minutes but not `sleep_end` (it can pass before or after the engine's end).
            let sleep_fired = self.run.with(|r| match r.sleep {
                Some((_, at)) if now >= at => {
                    r.sleep = None;
                    true
                }
                _ => false,
            });
            if sleep_fired {
                self.run.row("Schlafzeit abgelaufen".to_owned());
            }
            self.tick_out(
                job,
                &s.live,
                &ready_view,
                TickFlags {
                    advance: proceed,
                    auto_skip: auto_step,
                    sleep_fired,
                    hold: if held { HoldOut::Held } else { HoldOut::Free },
                },
            )
        });
        if let Some((start, spot, paused)) = report {
            self.locked(|s| {
                if start {
                    self.start_report(s, spot);
                } else {
                    self.progress_report(s, spot, paused);
                }
            });
        }
        text
    }

    /// `Kern.runStateReported`: paused or resumed, reported at once; once per change.
    pub fn run_state_reported(&self, running: bool, position: f64) {
        let now = self.run.now();
        self.locked(|s| {
            if s.ready.is_some() {
                if running {
                    s.live.paused_since = None;
                } else if s.live.paused_since.is_none() {
                    s.live.paused_since = Some(now);
                }
            }
            if !self.reportable(s) || self.run.with(|r| r.reported_paused) != running {
                return;
            }
            self.run.row(format!(
                "sofort: {} at {} s",
                // l10n:keep (debug trace row, not shown to the user)
                if running { "weiter" } else { "Pause" },
                whole(position)
            ));
            self.progress_report(s, position, !running);
        });
    }

    /// `Kern.jumpReported`: a seek, reported and shown at once.
    pub fn jump_reported(&self, target: f64) -> String {
        let now = self.run.now();
        // The card follows the setting alone, as in `playback_tick`; the chain decides only whether its end hands over.
        let automatic = self.run.with(|r| r.next_automatic);
        self.locked(|s| {
            let Some(ready) = s.ready.clone() else {
                return "{}".to_owned();
            };
            playback_tick::jumped(&mut s.live.snap, target, now);
            // A seek away from where the chain is held is someone there: the hold ends, the chain starts again and the
            // host plays on from the new point (the phone stayed paused on a still).
            let hold = match s.live.held_at {
                Some(at) if target < at - 2.0 => {
                    s.live.held_at = None;
                    s.live.held_said = false;
                    self.run
                        .with(|r| r.autoplay = r.autoplay.reduce(AutoplayEvent::Input));
                    self.run.row("Kette: Sprung beendet das Halten".to_owned());
                    HoldOut::Released
                }
                Some(_) => HoldOut::Held,
                None => HoldOut::Free,
            };
            let has_next = ready.next.is_some() && !s.without_next;
            // A hand-over under way (its plan is being fetched) owns the card: a seek neither arms it again nor
            // ticks it, as `offering_catch_up` in player.rs does not. The tick is answered `{}` meanwhile.
            if self.run.switch().messages_allowed() {
                s.live.layer.jumped();
                let _ = catch_up(
                    &mut s.live,
                    &ready.sections,
                    has_next,
                    automatic,
                    false,
                    0.0,
                    false,
                );
            }
            if self.reportable(s) {
                let paused = self.run.with(|r| r.reported_paused);
                self.progress_report(s, s.live.snap.position.max(0.0), paused);
            }
            self.tick_out(
                playback_tick::WorkItem::default(),
                &s.live,
                &ready,
                TickFlags {
                    hold,
                    ..TickFlags::default()
                },
            )
        })
    }

    /// `Kern.backgroundReport`: the activity goes to the background, report now.
    pub fn background_report(&self, position: f64, paused: bool) {
        self.locked(|s| {
            if !self.reportable(s) {
                return;
            }
            self.run.row(format!(
                "Hintergrund: {} s pausiert {paused}",
                whole(position)
            ));
            self.progress_report(s, position, paused);
        });
    }

    fn stop_message(&self, s: &State, seconds: f64) -> Option<ReportMessage> {
        self.message(ReportKind::Stop, s, seconds)
    }

    /// `Kern.playbackEnd`: stopped on close; empty if reported, otherwise the catch-up report as JSON.
    pub async fn playback_end(&self, position: f64) -> String {
        let change = self.run.switch();
        self.locked(|s| {
            if s.ordered.as_ref().is_some_and(|(id, _)| {
                Some(id.as_str()) == s.ready.as_ref().map(|r| r.item.id.as_str())
            }) {
                s.ordered = None;
            }
        });
        if change.phase() == Phase::Closed {
            return String::new();
        }
        // The latch closes (`EpisodeSwitch.close`); a start still on its way goes first, the stop after it.
        let spot_key = self.locked(|s| {
            s.ready
                .as_ref()
                .map(|r| StopLock::key(&r.item.id, r.plan.play_session_id.as_deref()))
        });
        let message = self.locked(|s| {
            let live_spot = s.live.snap.position;
            let same = spot_key
                == s.ready
                    .as_ref()
                    .map(|r| StopLock::key(&r.item.id, r.plan.play_session_id.as_deref()));
            let spot = if same { position } else { live_spot };
            self.stop_message(s, spot)
        });
        let user = self.account.user_id.clone();
        let out = Arc::new(Mutex::new(String::new()));
        let cell = Arc::clone(&out);
        let run = Arc::clone(&self.run);
        let deferred = change.close(Box::new(move || {
            Box::pin(async move {
                if let Some(m) = message {
                    *cell.lock().unwrap_or_else(PoisonError::into_inner) =
                        run.stop_report(m, user).await;
                }
            })
        }));
        if let Some(stop) = deferred {
            stop().await;
        }
        // The stop may answer slowly; a title opened meanwhile has its own switch and stays open.
        self.locked(|s| {
            if Arc::ptr_eq(&change, &self.run.switch()) {
                s.ready = None;
                s.display = None;
            }
        });
        out.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The stops since the last pickup (for `stoppsProcess`): item, account, ticks, moment, whether the server took it.
    pub fn stops_take(&self) -> Vec<Stop> {
        self.run.with(|r| std::mem::take(&mut r.stops))
    }

    /// The rows for logcat since the last pickup (`logFetch`).
    pub fn log_fetch(&self) -> String {
        self.run.with(|r| std::mem::take(&mut r.rows)).join("\n")
    }

    fn switch_answer(
        result: Outcome,
        plan: Option<String>,
        error: Option<String>,
        pending: Option<String>,
    ) -> String {
        Self::switch_answer_with(result, plan, error, pending, false)
    }

    /// As [`Self::switch_answer`]; `paused` (`pausiert`) is only written when it is true: the new stream of a reload
    /// of the same title replaces one that was paused, and the host loads it without starting it.
    fn switch_answer_with(
        result: Outcome,
        plan: Option<String>,
        error: Option<String>,
        pending: Option<String>,
        paused: bool,
    ) -> String {
        let mut o = serde_json::Map::new();
        o.insert("ergebnis".into(), json!(Self::outcome_word(result)));
        if let Some(p) = plan {
            o.insert("spielplan".into(), json!(p));
        }
        if paused {
            o.insert("pausiert".into(), json!(true));
        }
        if let Some(e) = error {
            o.insert("fehler".into(), json!(e));
        }
        if let Some(p) = pending {
            o.insert("nachmeldung".into(), json!(p));
        }
        serde_json::Value::Object(o).to_string()
    }

    fn outcome_word(o: Outcome) -> &'static str {
        core_words::ergebnis::of(o)
    }

    /// The same flow for episode and quality switch (`EpisodeSwitch.execute`): the old playback stays until the plan is there.
    async fn switch_to(
        &self,
        target: &str,
        position: f64,
        prepared: Option<(ReadyStart, PlayDisplay)>,
        kind: Switch,
    ) -> String {
        let quality = kind == Switch::Quality;
        let change = self.run.switch();
        let Some((old, old_display)) = self.locked(|s| s.ready.clone().zip(s.display.clone()))
        else {
            return Self::switch_answer(Outcome::Failed, None, None, None);
        };
        let _ = old_display;
        let user = self.account.user_id.clone();
        let pending = Arc::new(Mutex::new(String::new()));
        let error = Arc::new(Mutex::new(None::<String>));
        let plan_text = Arc::new(Mutex::new(None::<String>));
        // Whether the stream this switch replaces was paused when the new plan went in (read before the title's state
        // is renewed). Only a reload of the same title carries it: another episode always starts playing.
        let was_paused = Arc::new(AtomicBool::new(false));
        let fetched = Arc::new(Mutex::new(None::<(ReadyStart, PlayDisplay)>));
        let stop_msg = self.locked(|s| self.stop_message(s, position));
        let old_key = StopLock::key(&old.item.id, old.plan.play_session_id.as_deref());
        let me: &Self = self;
        let steps = Steps {
            stop_now: Box::new({
                let pending = Arc::clone(&pending);
                let user = user.clone();
                move || {
                    Box::pin(async move {
                        if let Some(m) = stop_msg {
                            *pending.lock().unwrap_or_else(PoisonError::into_inner) =
                                Arc::clone(&me.run).stop_report(m, user).await;
                        }
                    })
                }
            }),
            plan_out: Box::new({
                let error = Arc::clone(&error);
                let fetched = Arc::clone(&fetched);
                let target = target.to_owned();
                move || {
                    Box::pin(async move {
                        let result = match prepared {
                            Some(p) => Ok(p),
                            None => me.fetch(&target, "").await,
                        };
                        match result {
                            Ok(p) => {
                                *fetched.lock().unwrap_or_else(PoisonError::into_inner) =
                                    Some(p.clone());
                                Some(p)
                            }
                            Err(e) => {
                                *error.lock().unwrap_or_else(PoisonError::into_inner) =
                                    Some(crate::tile::Words::new(me.host.locale.clone()).error(&e));
                                None
                            }
                        }
                    })
                }
            }),
            apply: Box::new({
                let plan_text = Arc::clone(&plan_text);
                let was_paused = Arc::clone(&was_paused);
                move |p: &(ReadyStart, PlayDisplay)| {
                    let text = me.plan_json(&p.0, &p.1).ok();
                    // `install` starts a fresh `Live`: read the pause before it. A reload of the same title keeps it (the
                    // title is still paused until the host reports `Playing`), so the next reload carries it too.
                    let paused_since = me.locked(|s| s.live.paused_since).filter(|_| quality);
                    was_paused.store(paused_since.is_some(), Ordering::SeqCst);
                    me.install(p.0.clone(), p.1.clone());
                    let now = me.run.now();
                    me.locked(|s| {
                        s.live.paused_since = paused_since;
                        s.live.switched_title(now);
                        if quality && position > 0.0 {
                            playback_tick::jumped(&mut s.live.snap, position, now);
                        }
                    });
                    *plan_text.lock().unwrap_or_else(PoisonError::into_inner) = text;
                }
            }),
            start: Box::new(move |_p: (ReadyStart, PlayDisplay)| {
                Box::pin(async move {
                    me.locked(|s| me.start_report(s, if quality { position } else { 0.0 }));
                })
            }),
            failed: Box::new({
                let old_key = old_key.clone();
                move || {
                    me.locked(|s| {
                        if is_open(s, &old_key) {
                            s.live.snap.start_reported = false;
                        }
                    });
                }
            }),
        };
        let outcome = change.execute(steps).await;
        let _ = fetched;
        self.run.row(if quality {
            format!(
                "quality {} \u{2192} {} at {} s",
                Self::outcome_word(outcome),
                old.item.id,
                whole(position)
            )
        } else {
            format!("Wechsel {} \u{2192} {target}", Self::outcome_word(outcome))
        });
        let pending = pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let pending = (!pending.is_empty()).then_some(pending);
        match outcome {
            Outcome::Switched => {
                let plan = plan_text
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let paused = was_paused.load(Ordering::SeqCst);
                Self::switch_answer_with(Outcome::Switched, plan, None, pending, paused)
            }
            Outcome::Failed => {
                if kind == Switch::Queued {
                    // One attempt per title end: the tick no longer asks the host to advance (see `Live::advance_failed`).
                    // A quality change or a pick of the user's own is not what the tick asks for: it leaves the end alone.
                    let links_back = self.links_back();
                    // The answer can come late: only the title it started on takes the mark, not one opened meanwhile.
                    self.locked(|s| {
                        if is_open(s, &old_key) {
                            s.live.advance_failed(position, links_back);
                        }
                    });
                }
                let e = error.lock().unwrap_or_else(PoisonError::into_inner).clone();
                Self::switch_answer(
                    Outcome::Failed,
                    None,
                    Some(e.unwrap_or_else(|| swiftly_l10n::tr("Nicht verfügbar").to_owned())),
                    pending,
                )
            }
            other => Self::switch_answer(other, None, None, pending),
        }
    }

    /// How often the server link came back after a real outage (0 without a cache).
    fn links_back(&self) -> u64 {
        self.host
            .cache
            .as_ref()
            .map_or(0, crate::ViewCache::links_back)
    }

    /// `Kern.qualitySwitch`: same title, replanned at the same position (the bitrate limit was set beforehand).
    pub async fn quality_switch(&self, position: f64) -> String {
        self.run.with(|r| {
            r.prepared = None;
            r.preparation = None;
        });
        let Some(id) = self.locked(|s| s.ready.as_ref().map(|r| r.item.id.clone())) else {
            return Self::switch_answer(Outcome::Failed, None, None, None);
        };
        self.switch_to(&id, position, None, Switch::Quality).await
    }

    /// `Kern.decoderRetry`: the device's decoder refused the open title at the start (no decoder for the codec, bit depth or
    /// picture size). The same title is planned again as a server transcode and switched to at `position`, as a quality
    /// change is. Once per title: a second call for it answers `Failed` and the host shows the error as before. The new plan
    /// can still be the original when the server cannot transcode: the host reads the method.
    pub async fn decoder_retry(&self, position: f64) -> String {
        self.run.with(|r| {
            r.prepared = None;
            r.preparation = None;
        });
        let Some(id) = self.locked(|s| s.ready.as_ref().map(|r| r.item.id.clone())) else {
            return Self::switch_answer(Outcome::Failed, None, None, None);
        };
        let again = self.locked(|s| {
            let again = s.decoder_refused.as_deref() == Some(id.as_str());
            s.decoder_refused = Some(id.clone());
            again
        });
        if again {
            return Self::switch_answer(Outcome::Failed, None, None, None);
        }
        self.run.row(format!(
            "Dekoder lehnt {id} ab \u{2192} Plan als Umwandlung"
        ));
        self.switch_to(&id, position, None, Switch::Quality).await
    }

    /// `Kern.episodeSwitch`: `id` empty means the queued next episode.
    pub async fn episode_switch(&self, id: &str, position: f64) -> String {
        let target = if id.is_empty() {
            self.locked(|s| {
                s.ready
                    .as_ref()
                    .and_then(|r| r.next.as_ref())
                    .map(|n| n.id.clone())
            })
        } else {
            Some(id.to_owned())
        };
        let Some(target) = target else {
            return Self::switch_answer(Outcome::Failed, None, None, None);
        };
        let now = self.run.now();
        let prepared = self.run.with(|r| {
            let p = r.prepared.take();
            p.filter(|p| p.ready.item.id == target && prebuffer::fresh_value(p.moment, now))
                .map(|p| (p.ready, p.display))
        });
        self.run.row(format!(
            "Wechsel Beginn \u{2192} {target} \u{b7} Plan vorbereitet: {}",
            if prepared.is_some() { "ja" } else { "nein" }
        ));
        let kind = if id.is_empty() {
            Switch::Queued
        } else {
            Switch::Chosen
        };
        self.switch_to(&target, position, prepared, kind).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress_beat::ProgressBeat;
    use swiftly_rules::playback_tick::WorkItem;

    /// After an episode switch the new title has no picture yet: the old title's schedule must not send a position
    /// of zero ten seconds after the old title's last report, and the new schedule counts from the switch.
    #[test]
    fn a_switched_title_reports_nothing_before_its_first_picture_and_counts_from_the_switch() {
        let mut live = Live::new();
        // The old title reported at 100 s.
        live.beat.started(100.0);
        live.snap.start_reported = true;
        live.snap.first_image_present = true;
        live.snap.duration = 3600.0;
        // Switch at 108 s: a beat that counted on from the old title would be due at 110 s.
        live.switched_title(108.0);
        assert!(matches!(live.beat, ProgressBeat::Early { last } if last == 108.0));
        let job = WorkItem::default();
        assert!(
            !live.beat.progress_due(&job, &mut live.snap, 111.0),
            "nothing is due 3 s after the switch"
        );
        assert!(
            !live.beat.progress_due(&job, &mut live.snap, 300.0),
            "no position before the first picture, however late it comes"
        );
        live.snap.first_image_present = true;
        live.snap.duration = 1800.0;
        assert!(live.beat.progress_due(&job, &mut live.snap, 300.0));
    }
}
