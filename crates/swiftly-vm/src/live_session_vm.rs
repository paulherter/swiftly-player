//! The live session as a view model: it runs the pure [`LiveSession`] reducer against real effects.
//!
//! * **One owner of the close.** Every [`SessionEffect::Close`] becomes one provider `close` call, by the route the
//!   reducer chose (`Stopped` only after the player's `Start` report was acknowledged). The player never stops a
//!   channel. The answer, [`SessionEvent::Closed`], always comes back, so an open held behind a close is released.
//! * **Generations.** Every open carries a fresh generation from the reducer; an answer for any other generation is
//!   closed as a stale stream by the reducer, never played. Debounce timers carry an id too, so a timer of an
//!   earlier selection cannot end a later one.
//! * **Acknowledged start.** [`PlayerVm::on_live_start_acked`] feeds [`SessionEvent::StartAcked`] with the handle
//!   generation; the player drops answers of older handles before they get here.
//! * **Crash safety.** The close references of the streams that are open are stored (`liveOffenerStream`) and
//!   removed when their close ends; a store that still holds some at start closes them once.
//! * **History.** The previous channel has one owner, `ChannelsVm`. The session persists only the last channel and
//!   publishes it as [`LiveSessionPart::tuned`]; `Previous` is a `Select` of the channel `ChannelsVm` chooses.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use serde::{Deserialize, Serialize};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_livetv::live_session::{
    CloseVia as SessionVia, Ctx, LiveSession, Phase, SessionEffect, SessionEvent, SessionNotice,
    first_frame_timeout_ms,
};
use swiftly_livetv::provider::SessionIds;
use swiftly_livetv::{
    ChannelId, CloseRef, CloseVia, LiveLostCause, LiveStreamHandle, LiveTvProvider, TuneFailure,
    TuneRef,
};
use swiftly_playback::engine::PlaybackEngine;
use swiftly_settings::{KeyValueStore, Settings, keys};

use crate::bell::{Bell, Changed};
use crate::host::{Host, Sleeper};
use crate::{LiveInfo, Playback, PlayerIntent, PlayerSpec, PlayerVm, Reporter};

/// Where the session keeps what must survive the process (device-local, per server).
pub trait SessionStore: Send + Sync {
    /// The stored last-channel record.
    fn last(&self) -> Option<String>;
    /// Stores (or clears) the last-channel record.
    fn set_last(&self, value: Option<String>);
    /// The stored list of streams left open.
    fn open(&self) -> Option<String>;
    /// Stores (or clears) the list of streams left open.
    fn set_open(&self, value: Option<String>);
}

/// A [`SessionStore`] over the settings of one server (`liveLetzterSender`, `liveOffenerStream`).
pub struct SettingsSessionStore<S: KeyValueStore> {
    settings: Arc<Settings<S>>,
    server: String,
}

impl<S: KeyValueStore> SettingsSessionStore<S> {
    /// The store of `server`.
    pub fn new(settings: Arc<Settings<S>>, server: &str) -> Self {
        Self {
            settings,
            server: server.into(),
        }
    }
}

impl<S: KeyValueStore + Send + Sync> SessionStore for SettingsSessionStore<S> {
    fn last(&self) -> Option<String> {
        self.settings
            .get_for_server_only(&keys::LIVE_LETZTER_SENDER, &self.server)
    }
    fn set_last(&self, value: Option<String>) {
        let _ = self
            .settings
            .set_for_server(&keys::LIVE_LETZTER_SENDER, &self.server, value);
    }
    fn open(&self) -> Option<String> {
        self.settings
            .get_for_server_only(&keys::LIVE_OFFENER_STREAM, &self.server)
    }
    fn set_open(&self, value: Option<String>) {
        let _ = self
            .settings
            .set_for_server(&keys::LIVE_OFFENER_STREAM, &self.server, value);
    }
}

/// The tune reference of a channel; `None` when the channel is unknown (the open fails with `NotFound`).
pub type TuneFor = Arc<dyn Fn(&ChannelId) -> Option<TuneRef> + Send + Sync>;
/// The player spec of a handle (title, tracks, prefs); the session fills in the live parts.
pub type SpecFor = Arc<dyn Fn(&LiveStreamHandle) -> PlayerSpec + Send + Sync>;

/// What the shell or the channel list asks of the session.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveIntent {
    /// Tune this channel (also what "previous" is: the caller picks the channel).
    Select(ChannelId),
    /// Try the failed channel again.
    Retry,
    /// Leave: stop the engine and close the stream.
    Stop,
    /// The engine lost the stream.
    EngineLost(LiveLostCause),
    /// The first frame is up.
    EngineFirstFrame,
    /// The screen is (not) visible; never closes anything.
    Visible(bool),
    /// The app is (not) in the background; never closes anything.
    Background(bool),
}

/// What the shell reads.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveSessionPart {
    /// Version of the view model.
    pub version: u64,
    /// What the session is doing.
    pub phase: Phase,
    /// Notices since the start (info bar, failures, retunes), oldest first.
    pub notices: Vec<SessionNotice>,
    /// The channel that played last (set when a stream starts to play).
    pub tuned: Option<ChannelId>,
    /// A channel is tuned or opening but no picture is up yet: the shell shows the spinner from the tune
    /// until the first frame (the session phase is `Playing` as soon as the handle is open).
    pub waiting_for_picture: bool,
}

#[derive(Serialize, Deserialize)]
enum StoredRef {
    Jellyfin([String; 4]),
    Plex([String; 2]),
    Engine([String; 1]),
}

fn encode(refs: &[CloseRef]) -> Option<String> {
    if refs.is_empty() {
        return None;
    }
    let list: Vec<StoredRef> = refs
        .iter()
        .map(|r| match r {
            CloseRef::Jellyfin {
                item_id,
                live_stream_id,
                play_session_id,
                media_source_id,
            } => StoredRef::Jellyfin([
                item_id.clone(),
                live_stream_id.clone(),
                play_session_id.clone(),
                media_source_id.clone(),
            ]),
            CloseRef::Plex {
                transcode_uuid,
                session_id,
            } => StoredRef::Plex([transcode_uuid.clone(), session_id.clone()]),
            CloseRef::Engine { stream_id } => StoredRef::Engine([stream_id.clone()]),
        })
        .collect();
    serde_json::to_string(&list).ok()
}

fn decode(text: &str) -> Vec<CloseRef> {
    let list: Vec<StoredRef> = serde_json::from_str(text).unwrap_or_default();
    list.into_iter()
        .map(|r| match r {
            StoredRef::Jellyfin([item_id, live_stream_id, play_session_id, media_source_id]) => {
                CloseRef::Jellyfin {
                    item_id,
                    live_stream_id,
                    play_session_id,
                    media_source_id,
                }
            }
            StoredRef::Plex([transcode_uuid, session_id]) => CloseRef::Plex {
                transcode_uuid,
                session_id,
            },
            StoredRef::Engine([stream_id]) => CloseRef::Engine { stream_id },
        })
        .collect()
}

/// The id the reports and the stored list carry for a handle.
fn stream_id(close: &CloseRef) -> String {
    match close {
        CloseRef::Jellyfin { live_stream_id, .. } => live_stream_id.clone(),
        CloseRef::Plex { transcode_uuid, .. } => transcode_uuid.clone(),
        CloseRef::Engine { stream_id } => stream_id.clone(),
    }
}

/// Counts the crash-recovery closes still running; opens wait until it is zero, so no open ever overlaps a
/// close on the same tuner.
struct Recovery(Mutex<(usize, Vec<std::task::Waker>)>);

impl Recovery {
    fn new(n: usize) -> Self {
        Self(Mutex::new((n, Vec::new())))
    }

    fn done(&self) {
        let wakers = {
            let mut s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            s.0 = s.0.saturating_sub(1);
            if s.0 == 0 {
                std::mem::take(&mut s.1)
            } else {
                Vec::new()
            }
        };
        wakers.into_iter().for_each(std::task::Waker::wake);
    }

    async fn wait(&self) {
        futures_util::future::poll_fn(|cx| {
            let mut s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if s.0 == 0 {
                std::task::Poll::Ready(())
            } else {
                s.1.push(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
        .await;
    }
}

struct Live {
    session: LiveSession,
    /// The last generation handed out.
    generation: u64,
    /// Id of the newest debounce timer; older timers do nothing.
    debounce: u64,
    /// Streams opened and not yet closed, by generation.
    open: Vec<(u64, CloseRef)>,
    /// Streams of an earlier run, closed at start.
    recovering: Vec<CloseRef>,
    notices: Vec<SessionNotice>,
    tuned: Option<ChannelId>,
    /// The handle after a track change (same stream, new address), until the channel changes.
    retracked: Option<LiveStreamHandle>,
    version: u64,
}

struct Inner<P: LiveTvProvider + 'static, E: PlaybackEngine, R: Reporter> {
    provider: Arc<P>,
    host: Host,
    sleeper: Arc<dyn Sleeper>,
    player: Arc<PlayerVm<E, R>>,
    store: Arc<dyn SessionStore>,
    session_ids: SessionIds,
    tune: TuneFor,
    spec: SpecFor,
    bell: Arc<Bell>,
    recovery: Recovery,
    live: Mutex<Live>,
}

/// The live session view model. Cheap to clone (a handle).
pub struct LiveSessionVm<
    P: LiveTvProvider + 'static,
    E: PlaybackEngine + 'static,
    R: Reporter + 'static,
> {
    inner: Arc<Inner<P, E, R>>,
}

impl<P: LiveTvProvider + 'static, E: PlaybackEngine + 'static, R: Reporter + 'static> Clone
    for LiveSessionVm<P, E, R>
{
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
fn now_ms(host: &Host) -> i64 {
    (host.clock.now() * 1000.0) as i64
}

impl<P: LiveTvProvider + 'static, E: PlaybackEngine + 'static, R: Reporter + 'static>
    LiveSessionVm<P, E, R>
{
    /// A session over `provider` that plays into `player`. Streams the store still holds from a run that
    /// did not close them are closed at once.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        provider: Arc<P>,
        host: Host,
        sleeper: Arc<dyn Sleeper>,
        player: Arc<PlayerVm<E, R>>,
        store: Arc<dyn SessionStore>,
        session_ids: SessionIds,
        tune: TuneFor,
        spec: SpecFor,
    ) -> Self {
        let recovering = store.open().map(|t| decode(&t)).unwrap_or_default();
        let inner = Arc::new(Inner {
            provider,
            host,
            sleeper,
            player: Arc::clone(&player),
            store,
            session_ids,
            tune,
            spec,
            bell: Bell::new(),
            recovery: Recovery::new(recovering.len()),
            live: Mutex::new(Live {
                session: LiveSession::idle(),
                generation: 0,
                debounce: 0,
                open: Vec::new(),
                recovering: recovering.clone(),
                notices: Vec::new(),
                tuned: None,
                retracked: None,
                version: 0,
            }),
        });
        let weak: Weak<Inner<P, E, R>> = Arc::downgrade(&inner);
        player.on_live_start_acked(move |generation| {
            if let Some(inner) = weak.upgrade() {
                Inner::step(&inner, SessionEvent::StartAcked { generation });
            }
        });
        let weak: Weak<Inner<P, E, R>> = Arc::downgrade(&inner);
        player.on_live_lost(move |cause| {
            if let Some(inner) = weak.upgrade() {
                Inner::step(&inner, SessionEvent::EngineLost(cause));
            }
        });
        for close in recovering {
            Inner::recover(&inner, close);
        }
        Self { inner }
    }

    /// The version; moves when the state changes.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// Waits until the view model is newer than `seen`.
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// What the shell shows.
    #[must_use]
    pub fn state(&self) -> Arc<LiveSessionPart> {
        let picture = self.inner.player.picture_shown();
        let l = self.inner.live();
        let phase = l.session.phase().clone();
        let waiting_for_picture = match &phase {
            Phase::Opening { .. } | Phase::Retuning { .. } => true,
            Phase::Playing(_) => !picture,
            _ => false,
        };
        Arc::new(LiveSessionPart {
            version: l.version,
            phase,
            notices: l.notices.clone(),
            tuned: l.tuned.clone(),
            waiting_for_picture,
        })
    }

    /// An intent. Never blocks; the network and the timers run on the host's spawner.
    pub fn send(&self, intent: LiveIntent) {
        let event = match intent {
            LiveIntent::Select(c) => SessionEvent::Select(c),
            LiveIntent::Retry => SessionEvent::Retry,
            LiveIntent::Stop => SessionEvent::Stop,
            LiveIntent::EngineLost(c) => SessionEvent::EngineLost(c),
            LiveIntent::EngineFirstFrame => SessionEvent::EngineFirstFrame,
            LiveIntent::Visible(v) => SessionEvent::Visible(v),
            LiveIntent::Background(b) => SessionEvent::Background(b),
        };
        let first_frame = event == SessionEvent::EngineFirstFrame;
        Inner::step(&self.inner, event);
        if first_frame {
            // The reducer leaves its state alone on a first frame, but the shell hides its spinner now.
            let mut l = self.inner.live();
            l.version = self.inner.bell.bump(&[0]);
        }
    }

    /// Switches the audio or subtitle track of the channel that plays (server indexes, `None` = unchanged).
    /// The provider answers a new address of the SAME stream, which is loaded into the player; no open or
    /// close happens, so the tuner count stays. A server that cannot switch without a new tune
    /// ([`TuneFailure::Stale`]) gets a retune. Does nothing unless a channel plays.
    pub fn change_tracks(&self, audio: Option<i64>, subtitle: Option<i64>) {
        let inner = Arc::clone(&self.inner);
        let handle = {
            let l = inner.live();
            let Phase::Playing(p) = l.session.phase() else {
                return;
            };
            match &l.retracked {
                Some(h) if h.generation == p.handle.generation => h.clone(),
                _ => p.handle.clone(),
            }
        };
        self.inner.host.spawner.spawn(Box::pin(async move {
            match inner.provider.change_tracks(&handle, audio, subtitle).await {
                Ok(new) => {
                    // Only while the stream the answer belongs to still plays.
                    let same = matches!(
                        inner.live().session.phase(),
                        Phase::Playing(p) if p.handle.generation == handle.generation
                    );
                    if same {
                        inner.live().retracked = Some(new.clone());
                        inner.load(&new);
                    }
                }
                Err(TuneFailure::Stale) => {
                    Inner::step(&inner, SessionEvent::EngineLost(LiveLostCause::StaleId));
                }
                Err(_) => {}
            }
        }));
    }
}

impl<P: LiveTvProvider + 'static, E: PlaybackEngine + 'static, R: Reporter + 'static>
    Inner<P, E, R>
{
    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The one way the session changes: reduce under the lock, run the effects after it.
    fn step(this: &Arc<Self>, event: SessionEvent) {
        let (effects, debounce) = {
            let mut l = this.live();
            let ctx = Ctx {
                now: now_ms(&this.host),
                fresh: l.generation + 1,
            };
            let (next, effects) = l.session.reduce(event, ctx);
            if next != l.session {
                l.session = next;
                l.version = this.bell.bump(&[0]);
            }
            for e in &effects {
                match e {
                    SessionEffect::Open { generation, .. } => {
                        l.generation = l.generation.max(*generation)
                    }
                    SessionEffect::StartDebounce { .. } => l.debounce += 1,
                    _ => {}
                }
            }
            (effects, l.debounce)
        };
        for effect in effects {
            Self::run(this, effect, debounce);
        }
    }

    fn run(this: &Arc<Self>, effect: SessionEffect, debounce: u64) {
        match effect {
            SessionEffect::StartDebounce { channel, ms } => {
                let weak = Arc::downgrade(this);
                let sleeper = Arc::clone(&this.sleeper);
                this.host.spawner.spawn(Box::pin(async move {
                    sleeper.sleep(f64::from(ms) / 1000.0).await;
                    if let Some(inner) = weak.upgrade() {
                        if inner.live().debounce != debounce {
                            return;
                        }
                        Self::step(&inner, SessionEvent::DebounceElapsed(channel));
                    }
                }));
            }
            SessionEffect::Open {
                channel,
                generation,
                after_ms,
            } => Self::open(this, channel, generation, after_ms),
            SessionEffect::ArmTimeout { generation, ms } => {
                let weak = Arc::downgrade(this);
                let sleeper = Arc::clone(&this.sleeper);
                this.host.spawner.spawn(Box::pin(async move {
                    sleeper.sleep(f64::from(ms) / 1000.0).await;
                    if let Some(inner) = weak.upgrade() {
                        // The open timer ends with the open: once the stream plays, the no-first-frame
                        // wait (`arm_first_frame`, same generation) is the only timer that may act.
                        if matches!(inner.live().session.phase(), Phase::Playing(_)) {
                            return;
                        }
                        Self::step(&inner, SessionEvent::Timeout { generation });
                    }
                }));
            }
            SessionEffect::Close {
                generation,
                close,
                via,
            } => Self::close(this, generation, close, via),
            SessionEffect::AbandonOpen { .. } => {
                // No server call: a late answer is closed by the reducer as a stale stream.
            }
            SessionEffect::LoadEngine(handle) => {
                this.load(&handle);
                Self::arm_first_frame(
                    this,
                    handle.generation,
                    first_frame_timeout_ms(&handle.method),
                );
            }
            SessionEffect::StopEngine => {
                // Only a stop closes the player; a zap just stops the old picture (the next `LoadEngine` loads
                // into the same player).
                let closing = matches!(
                    this.live().session.phase(),
                    Phase::Closing { .. } | Phase::Idle
                );
                let intent = if closing {
                    PlayerIntent::Close
                } else {
                    PlayerIntent::StopPicture
                };
                this.player.send(intent, this.host.clock.now());
            }
            SessionEffect::Emit(notice) => {
                let mut l = this.live();
                l.notices.push(notice);
                l.version = this.bell.bump(&[0]);
            }
            SessionEffect::Persist(last) => {
                // The previous channel belongs to `ChannelsVm`; only the last one is kept here.
                let text = serde_json::json!({ "last": last.last.0 }).to_string();
                this.store.set_last(Some(text));
                let mut l = this.live();
                l.tuned = Some(last.last);
                l.version = this.bell.bump(&[0]);
            }
        }
    }

    /// No first frame within [`first_frame_timeout_ms`] of the load: the reducer retunes once, then fails.
    fn arm_first_frame(this: &Arc<Self>, generation: u64, timeout_ms: u32) {
        let weak = Arc::downgrade(this);
        let sleeper = Arc::clone(&this.sleeper);
        this.host.spawner.spawn(Box::pin(async move {
            sleeper.sleep(f64::from(timeout_ms) / 1000.0).await;
            if let Some(inner) = weak.upgrade() {
                if inner.player.picture_shown() {
                    return;
                }
                Self::step(&inner, SessionEvent::Timeout { generation });
            }
        }));
    }

    fn open(this: &Arc<Self>, channel: ChannelId, generation: u64, after_ms: u32) {
        let inner = Arc::clone(this);
        this.host.spawner.spawn(Box::pin(async move {
            if after_ms > 0 {
                inner.sleeper.sleep(f64::from(after_ms) / 1000.0).await;
            }
            // The close of a stream left by a crashed run must finish before any open (one tuner).
            inner.recovery.wait().await;
            let event = match (inner.tune)(&channel) {
                None => SessionEvent::OpenFailed {
                    generation,
                    cause: TuneFailure::NotFound,
                },
                Some(tune) => match inner
                    .provider
                    .open(&tune, generation, &inner.session_ids)
                    .await
                {
                    Ok(handle) => {
                        inner.remember(generation, &handle.close);
                        SessionEvent::Opened(handle)
                    }
                    Err(cause) => SessionEvent::OpenFailed { generation, cause },
                },
            };
            Self::step(&inner, event);
        }));
    }

    /// Stores the close reference of a stream before anything else happens to it.
    fn remember(&self, generation: u64, close: &CloseRef) {
        let mut l = self.live();
        l.open.push((generation, close.clone()));
        self.persist_open(&l);
    }

    fn persist_open(&self, l: &Live) {
        let refs: Vec<CloseRef> = l
            .recovering
            .iter()
            .cloned()
            .chain(l.open.iter().map(|(_, c)| c.clone()))
            .collect();
        self.store.set_open(encode(&refs));
    }

    fn close(this: &Arc<Self>, generation: u64, close: CloseRef, via: SessionVia) {
        let via = match via {
            SessionVia::Stopped => CloseVia::Stopped,
            SessionVia::LiveStreams => CloseVia::LiveStreams,
        };
        let inner = Arc::clone(this);
        this.host.spawner.spawn(Box::pin(async move {
            inner.provider.close(&close, via).await;
            {
                let mut l = inner.live();
                l.open.retain(|(g, _)| *g != generation);
                inner.persist_open(&l);
            }
            Self::step(&inner, SessionEvent::Closed { generation });
        }));
    }

    fn recover(this: &Arc<Self>, close: CloseRef) {
        let inner = Arc::clone(this);
        this.host.spawner.spawn(Box::pin(async move {
            inner.provider.close(&close, CloseVia::LiveStreams).await;
            {
                let mut l = inner.live();
                l.recovering.retain(|c| *c != close);
                inner.persist_open(&l);
            }
            inner.recovery.done();
        }));
    }

    fn load(&self, handle: &LiveStreamHandle) {
        let mut spec = (self.spec)(handle);
        spec.request.url = handle.url.expose().to_string();
        if let CloseRef::Jellyfin {
            play_session_id,
            media_source_id,
            ..
        } = &handle.close
        {
            spec.plan = ReportPlan {
                play_session_id: Some(play_session_id.clone()),
                media_source_id: Some(media_source_id.clone()),
                method: PlayMethod::Transcode,
            };
        }
        let dvr_seconds = match handle.seekable {
            swiftly_livetv::SeekInfo::Window { seconds } => seconds,
            _ => 0,
        };
        spec.playback = Playback::Live(LiveInfo {
            channel: handle.channel.clone(),
            handle_gen: handle.generation,
            seek: handle.seekable.clone(),
            dvr_seconds,
            live_stream_id: Some(stream_id(&handle.close)),
        });
        spec.start_at = 0.0;
        self.player.load_title(spec, self.host.clock.now());
    }
}
