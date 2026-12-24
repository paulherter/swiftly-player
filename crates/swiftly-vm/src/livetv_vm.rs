//! Live TV as ONE object: the channel list, the guide and the live session, wired together here so
//! no shell connects them.
//!
//! What the facade does by itself:
//!
//! * a tune from the guide ([`GuideOut::Tune`]), a channel list tune, a typed number or "previous
//!   channel" ([`Effect::Tune`]) all end as one [`LiveIntent::Select`] of the session;
//! * a channel that plays is told to the channel list ([`ChannelsInput::Tuned`], recent and last
//!   channel) and to the guide ([`GuideIntent::Playing`]), so a reopened guide starts on its row;
//! * every change of the channel list that moves rows, groups or hidden channels tells the guide
//!   ([`GuideIntent::ListChanged`]); the shell never does;
//! * a tuner that is busy while the user may end the other stream becomes one [`BusyPart`] with the
//!   candidates; [`LiveTvVm::end_session`] ends the chosen one and retries the tune once;
//! * a track change of the playing channel goes to the provider ([`LiveSessionVm::change_tracks`]);
//! * the tab layout (Live TV on: Downloads move into the profile with the badge) is one state here.
//!
//! The shell sends intents through the facade's `send_*` methods (they route what the parts hand
//! back) and reads the parts through [`LiveTvVm::channels`], [`LiveTvVm::guide`] and
//! [`LiveTvVm::session`].

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use swiftly_l10n::Translator;
use swiftly_livetv::favourites::FavouriteStore;
use swiftly_livetv::live_session::Phase;
use swiftly_livetv::{ChannelId, EndFailure, HolderCandidate, LiveTvProvider, TuneFailure};
use swiftly_playback::engine::PlaybackEngine;

use crate::app_tabs::{self, AppTab, AppTabsState, TabInputs, TabLayout, TabsIntent};
use crate::bell::{Bell, Changed};
use crate::channels_vm::{ChannelList, ChannelsInput, ChannelsIntent, ChannelsVm, Effect};
use crate::guide_vm::{Activation, GuideIntent, GuideOut, GuideVm};
use crate::host::Host;
use crate::live_failure_text::{self, TuneFailureText};
use crate::live_session_vm::{LiveIntent, LiveSessionVm};
use crate::{PlayerVm, Reporter};

/// The bell parts of the facade itself.
pub mod part {
    /// The busy tuner state ([`super::LiveTvPart::busy`]).
    pub const BUSY: u32 = 1;
    /// The tab layout ([`super::LiveTvPart::tabs`]).
    pub const TABS: u32 = 2;
}

/// A busy tuner the signed-in user may free: who holds it and what ending does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyPart {
    /// The channel that could not be tuned.
    pub channel: ChannelId,
    /// The other viewers' sessions that may hold the tuner (never empty); the shell lists them when
    /// there are several.
    pub candidates: Vec<HolderCandidate>,
    /// Ending the chosen session is running.
    pub ending: bool,
    /// Why the last end did not work (shown until the next end or the next tune).
    pub failure: Option<EndFailure>,
}

/// The tab layout the shell draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabsPart {
    /// The tabs of the bar, in order.
    pub tabs: Vec<AppTab>,
    /// Where the download count shows.
    pub layout: TabLayout,
    /// The selected tab.
    pub selected: AppTab,
}

/// What the facade itself shows (the parts have their own states).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveTvPart {
    /// Moves with the bell.
    pub version: u64,
    /// A busy tuner the user may free, if any.
    pub busy: Option<BusyPart>,
    /// The tabs.
    pub tabs: TabsPart,
}

struct State {
    tabs: AppTabsState,
    busy: Option<BusyPart>,
    /// The failed channel whose candidates were asked for.
    busy_asked: Option<ChannelId>,
    /// The last tuned channel told to the list and the guide.
    forwarded: Option<ChannelId>,
    version: u64,
}

struct Inner<P: LiveTvProvider + 'static, E: PlaybackEngine + 'static, R: Reporter + 'static, S> {
    provider: Arc<P>,
    host: Host,
    channels: Arc<ChannelsVm<S>>,
    guide: GuideVm<P>,
    session: LiveSessionVm<P, E, R>,
    player: Arc<PlayerVm<E, R>>,
    bell: Arc<Bell>,
    state: Mutex<State>,
}

/// Live TV for a shell. Cheap to clone (a handle).
pub struct LiveTvVm<
    P: LiveTvProvider + 'static,
    E: PlaybackEngine + 'static,
    R: Reporter + 'static,
    S: FavouriteStore + Send + 'static,
> {
    inner: Arc<Inner<P, E, R, S>>,
}

impl<
    P: LiveTvProvider + 'static,
    E: PlaybackEngine + 'static,
    R: Reporter + 'static,
    S: FavouriteStore + Send + 'static,
> Clone for LiveTvVm<P, E, R, S>
{
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<
    P: LiveTvProvider + 'static,
    E: PlaybackEngine + 'static,
    R: Reporter + 'static,
    S: FavouriteStore + Send + 'static,
> LiveTvVm<P, E, R, S>
{
    /// Joins the three parts and starts the wiring on `host.spawner`. The guide gets the channel
    /// list; nothing loads before the first `Open` intent.
    pub fn new(
        provider: Arc<P>,
        host: Host,
        channels: Arc<ChannelsVm<S>>,
        guide: GuideVm<P>,
        session: LiveSessionVm<P, E, R>,
        player: Arc<PlayerVm<E, R>>,
        tabs: TabInputs,
    ) -> Self {
        guide.attach_channel_list(Arc::clone(&channels) as Arc<dyn ChannelList>);
        let inner = Arc::new(Inner {
            provider,
            host,
            channels,
            guide,
            session,
            player,
            bell: Bell::new(),
            state: Mutex::new(State {
                tabs: AppTabsState::new(tabs),
                busy: None,
                busy_asked: None,
                forwarded: None,
                version: 0,
            }),
        });
        Inner::watch(&inner);
        Self { inner }
    }

    /// The channel list, for its queries (rows, groups, entry, search hits, views). Send intents
    /// through [`Self::send_channels`], not through this handle: only that one routes a tune.
    #[must_use]
    pub fn channels(&self) -> &Arc<ChannelsVm<S>> {
        &self.inner.channels
    }

    /// The guide, for its queries (body, rows, ruler, days, focus, cell detail). Activate a cell
    /// through [`Self::activate`] so a tune reaches the session at once.
    #[must_use]
    pub fn guide(&self) -> &GuideVm<P> {
        &self.inner.guide
    }

    /// The session, for its state (phase, notices).
    #[must_use]
    pub fn session(&self) -> &LiveSessionVm<P, E, R> {
        &self.inner.session
    }

    /// The player the session plays into (the hand-off to the player screen).
    #[must_use]
    pub fn player(&self) -> &Arc<PlayerVm<E, R>> {
        &self.inner.player
    }

    /// The version of the facade's own part.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// Resolves when the facade's own part moved past `seen` ([`part`] bits).
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// The busy tuner and the tabs.
    #[must_use]
    pub fn state(&self) -> LiveTvPart {
        let s = self.inner.state();
        LiveTvPart {
            version: s.version,
            busy: s.busy.clone(),
            tabs: tabs_part(&s.tabs),
        }
    }

    /// An intent of the channel list. A tune (a row, a typed number, "previous channel") goes to
    /// the session; the rest (what to save, rollbacks, unknown numbers) comes back for the shell.
    pub fn send_channels(&self, intent: ChannelsIntent) -> Vec<Effect> {
        let effects = self.inner.channels.send(intent);
        self.inner.route(effects)
    }

    /// Routes effects the channel list handed out some other way (an answer applied by the host's driver, the
    /// list's own queued events): tunes go to the session, the rest comes back for the shell.
    pub fn route_effects(&self, effects: Vec<Effect>) -> Vec<Effect> {
        self.inner.route(effects)
    }

    /// What the host reports to the channel list (a clock tick, cached or loaded channels); a tune
    /// that comes out of it (a typed number that timed out) goes to the session.
    pub fn apply_channels(&self, input: ChannelsInput) -> Vec<Effect> {
        let effects = self.inner.channels.apply(input);
        self.inner.route(effects)
    }

    /// An intent of the guide.
    pub fn send_guide(&self, intent: GuideIntent) {
        self.inner.guide.send(intent);
        self.inner.pump_guide();
    }

    /// OK or a tap on a cell: a program that airs now is tuned.
    pub fn activate(&self, row: u32, cell: u32) -> Activation {
        let activation = self.inner.guide.activate(row, cell);
        self.inner.pump_guide();
        activation
    }

    /// Tunes a channel.
    pub fn select(&self, channel: ChannelId) {
        self.send_session(LiveIntent::Select(channel));
    }

    /// Channel up (`delta` -1) or down (`delta` +1): tunes the neighbour of the channel in view in
    /// the list's zap order, wrapping around. With nothing in view, down starts at the first and
    /// up at the last channel. Does nothing while the list is empty.
    pub fn zap(&self, delta: i32) {
        let order = self.inner.channels.zap_order();
        let current = match &self.inner.session.state().phase {
            Phase::Selecting { channel, .. } | Phase::Failed { channel, .. } => {
                Some(channel.clone())
            }
            Phase::Opening { attempt, .. } | Phase::Retuning { attempt, .. } => {
                Some(attempt.channel.clone())
            }
            Phase::Playing(p) => Some(p.handle.channel.clone()),
            Phase::Idle | Phase::Closing { .. } => self.inner.session.state().tuned.clone(),
        };
        let from = current.unwrap_or_else(|| ChannelId(String::new()));
        if let Some(next) = swiftly_livetv::groups::zap_step(&order, &from, delta) {
            self.select(next);
        }
    }

    /// The words for a failed tune, with the server's refusal to end the other stream when that was tried
    /// ([`Self::end_session`]). Every shell shows the failure through this.
    #[must_use]
    pub fn tune_failure_text(&self, t: &Translator, failure: &TuneFailure) -> TuneFailureText {
        let refused = self.inner.state().busy.as_ref().and_then(|b| b.failure);
        live_failure_text::tune_failure_text_after_end(t, failure, refused)
    }

    /// An intent of the session (retry, stop, visibility, engine events).
    pub fn send_session(&self, intent: LiveIntent) {
        if matches!(intent, LiveIntent::Retry | LiveIntent::Select(_)) {
            self.inner.forget_refusal();
        }
        self.inner.session.send(intent);
    }

    /// Switches the audio or subtitle track of the playing channel (server indexes).
    pub fn change_tracks(&self, audio: Option<i64>, subtitle: Option<i64>) {
        self.inner.session.change_tracks(audio, subtitle);
    }

    /// Ends the other viewer's session `session_id` (one of [`BusyPart::candidates`]) and, when
    /// that worked, tunes the failed channel again, once. A failure stays in [`BusyPart::failure`].
    pub fn end_session(&self, session_id: &str) {
        let Some(channel) = ({
            let mut s = self.inner.state();
            match &mut s.busy {
                Some(b) if !b.ending && b.candidates.iter().any(|c| c.session_id == session_id) => {
                    b.ending = true;
                    b.failure = None;
                    Some(b.channel.clone())
                }
                _ => None,
            }
        }) else {
            return;
        };
        self.inner.bump(part::BUSY);
        let inner = Arc::clone(&self.inner);
        let id = session_id.to_owned();
        self.inner.host.spawner.spawn(Box::pin(async move {
            match inner.provider.end_session(&id).await {
                Ok(()) => {
                    {
                        let mut s = inner.state();
                        s.busy = None;
                        // The retry below is the one retry of this busy state.
                        s.busy_asked = Some(channel);
                    }
                    inner.bump(part::BUSY);
                    inner.session.send(LiveIntent::Retry);
                }
                Err(failure) => {
                    if let Some(b) = &mut inner.state().busy {
                        b.ending = false;
                        b.failure = Some(failure);
                    }
                    inner.bump(part::BUSY);
                }
            }
        }));
    }

    /// A change of the tab inputs or the selection (Live TV available or switched off, downloads,
    /// the number of running downloads, the picked tab).
    pub fn send_tabs(&self, intent: TabsIntent) {
        {
            let mut s = self.inner.state();
            let old = std::mem::replace(&mut s.tabs, AppTabsState::new(TabInputs::default()));
            s.tabs = app_tabs::reduce(old, intent);
        }
        self.inner.bump(part::TABS);
    }
}

fn tabs_part(t: &AppTabsState) -> TabsPart {
    TabsPart {
        tabs: t.tabs(),
        layout: t.layout(),
        selected: t.selected(),
    }
}

impl<
    P: LiveTvProvider + 'static,
    E: PlaybackEngine + 'static,
    R: Reporter + 'static,
    S: FavouriteStore + Send + 'static,
> Inner<P, E, R, S>
{
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn bump(&self, part: u32) {
        let mut idx = Vec::new();
        for i in 0..2 {
            if part & (1 << i) != 0 {
                idx.push(i);
            }
        }
        let v = self.bell.bump(&idx);
        self.state().version = v;
    }

    /// Tunes go to the session; the other effects are for the shell.
    fn route(&self, effects: Vec<Effect>) -> Vec<Effect> {
        let mut rest = Vec::new();
        for e in effects {
            match e {
                Effect::Tune(c) => self.session.send(LiveIntent::Select(c)),
                other => rest.push(other),
            }
        }
        rest
    }

    fn pump_guide(&self) {
        for out in self.guide.take_events() {
            match out {
                GuideOut::Tune(c) => self.session.send(LiveIntent::Select(c)),
            }
        }
    }

    /// A new tune starts: why the last end was refused is no news any more.
    fn forget_refusal(&self) {
        let had = {
            let mut s = self.state();
            s.busy.as_mut().is_some_and(|b| b.failure.take().is_some())
        };
        if had {
            self.bump(part::BUSY);
        }
    }

    /// The session changed: tell the list and the guide what plays, look for a busy tuner.
    fn on_session(this: &Arc<Self>) {
        let st = this.session.state();
        let new_tuned = {
            let mut s = this.state();
            if st.tuned.is_some() && st.tuned != s.forwarded {
                s.forwarded.clone_from(&st.tuned);
                st.tuned.clone()
            } else {
                None
            }
        };
        if let Some(c) = new_tuned {
            let effects = this.channels.apply(ChannelsInput::Tuned(c.clone()));
            let _ = this.route(effects);
            this.guide.send(GuideIntent::Playing(Some(c)));
        }
        match &st.phase {
            Phase::Failed {
                channel,
                cause: TuneFailure::TunerBusy { can_end: true, .. },
                ..
            } => {
                let ask = {
                    let mut s = this.state();
                    if s.busy_asked.as_ref() == Some(channel) {
                        false
                    } else {
                        s.busy_asked = Some(channel.clone());
                        true
                    }
                };
                if ask {
                    let inner = Arc::clone(this);
                    let channel = channel.clone();
                    this.host.spawner.spawn(Box::pin(async move {
                        let candidates = inner.provider.busy_candidates().await;
                        if candidates.is_empty() {
                            return;
                        }
                        inner.state().busy = Some(BusyPart {
                            channel,
                            candidates,
                            ending: false,
                            failure: None,
                        });
                        inner.bump(part::BUSY);
                    }));
                }
            }
            // A tune that came another way (a typed number, a guide cell).
            Phase::Selecting { .. } | Phase::Opening { .. } => this.forget_refusal(),
            Phase::Failed { .. } => {}
            _ => {
                // Playing, stopped or idle: whatever was busy is over.
                let cleared = {
                    let mut s = this.state();
                    s.busy_asked = None;
                    s.busy.take().is_some()
                };
                if cleared {
                    this.bump(part::BUSY);
                }
            }
        }
    }

    /// Starts the three watchers; each holds the facade weakly and ends with it.
    fn watch(this: &Arc<Self>) {
        let spawner = Arc::clone(&this.host.spawner);
        let weak: Weak<Self> = Arc::downgrade(this);
        spawner.spawn(Box::pin(Self::watcher(
            Weak::clone(&weak),
            |i, seen| i.session.changed(seen),
            |i, _| Self::on_session(i),
        )));
        spawner.spawn(Box::pin(Self::watcher(
            Weak::clone(&weak),
            |i, seen| i.guide.changed(seen),
            |i, _| i.pump_guide(),
        )));
        spawner.spawn(Box::pin(Self::watcher(
            weak,
            |i, seen| i.channels.changed(seen),
            |i, parts| {
                // Rows, view/hidden and groups; the number entry overlay is not the guide's business.
                if parts & 0b111 != 0 {
                    i.guide.send(GuideIntent::ListChanged);
                    i.pump_guide();
                }
            },
        )));
    }

    async fn watcher(
        weak: Weak<Self>,
        bell: impl Fn(&Self, u64) -> Changed,
        react: impl Fn(&Arc<Self>, u32),
    ) {
        let mut seen = 0;
        loop {
            let wait = {
                let Some(this) = weak.upgrade() else { return };
                bell(&this, seen)
            };
            let change = wait.await;
            seen = change.version;
            let Some(this) = weak.upgrade() else { return };
            react(&this, change.parts);
        }
    }
}
