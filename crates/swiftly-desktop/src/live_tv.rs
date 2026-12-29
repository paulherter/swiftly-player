//! Live TV on the desktop: the device's time zone for the core, and the one object that joins the channel list, the
//! guide, the live session and the player (the way `swiftly-uniffi`'s `LiveTvVm` does for the Apple and Android shells),
//! here over the desktop's own libmpv engine.
//!
//! The engine's events reach the player model through the player screen's feed; the first picture and a lost stream
//! are forwarded to the session by [`LiveTv::feed_session`], called once per frame tick of the screen.
#![allow(unsafe_code)]

use crate::live::Core;
use crate::live_server::Server;
use crate::net::AppTransport;
use crate::player_screen::{DynEngine, DynReporter};
use std::collections::BTreeSet;
use std::sync::Arc;
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_livetv::LiveTvProvider as _;
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::time::ZoneOffset;
use swiftly_livetv::{self as lt, UtcMs};
use swiftly_playback::engine::PlaybackEngine;
use swiftly_vm::app_tabs::TabInputs;
use swiftly_vm::channels_vm::{ChannelsIntent, ChannelsVm, FavouriteMode};
use swiftly_vm::guide_vm::GuideVm;
use swiftly_vm::live_session_vm::{
    LiveIntent, LiveSessionVm, SessionStore, SettingsSessionStore, SpecFor, TuneFor,
};
use swiftly_vm::livetv_source::{LiveCommon, LiveSource};
use swiftly_vm::livetv_vm::LiveTvVm;
use swiftly_vm::{AccountRef, PlayerVm, Reporter, Shared};

/// The device's local offset from UTC at an instant (DST included), asked at every use.
pub struct DeviceZone;

impl ZoneOffset for DeviceZone {
    fn offset_minutes(&self, utc_ms: UtcMs) -> i32 {
        imp::offset_minutes(utc_ms.div_euclid(1000))
    }
}

/// Hands the device's zone to the core, once at start (without it the guide counts UTC).
pub fn install_time_zone() {
    swiftly_vm::set_zone_source(Some(Arc::new(DeviceZone)));
}

#[cfg(unix)]
mod imp {
    pub fn offset_minutes(utc_s: i64) -> i32 {
        let t = utc_s as libc::time_t;
        // SAFETY: `tm` is plain data that `localtime_r` fills; `t` outlives the call.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() {
                return 0;
            }
            tm
        };
        (tm.tm_gmtoff / 60) as i32
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    /// Days since 1970-01-01 of a civil date.
    fn days(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn minutes(t: &SYSTEMTIME) -> i64 {
        days(i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay)) * 1440
            + i64::from(t.wHour) * 60
            + i64::from(t.wMinute)
    }

    pub fn offset_minutes(utc_s: i64) -> i32 {
        let s = utc_s.rem_euclid(86_400);
        let (z, _) = (utc_s.div_euclid(86_400), 0);
        // civil date from days
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        // SAFETY: `SYSTEMTIME` is plain integers, valid when zeroed.
        let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
        utc.wYear = y as u16;
        utc.wMonth = m as u16;
        utc.wDay = d as u16;
        utc.wHour = (s / 3600) as u16;
        utc.wMinute = (s % 3600 / 60) as u16;
        utc.wSecond = (s % 60) as u16;
        let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
        // SAFETY: both structs outlive the call; a null zone means the current one.
        if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } == 0 {
            return 0;
        }
        (minutes(&local) - minutes(&utc)) as i32
    }
}

/// Height in pixels a channel logo is asked for (shown at most 60 points high).
const LOGO_HEIGHT: i64 = 180;

/// The player model the session drives and the screen shows.
pub type Player = PlayerVm<DynEngine, DynReporter>;
/// The whole Live TV object.
pub type Vm = LiveTvVm<LiveSource<AppTransport>, DynEngine, DynReporter, LocalFavourites>;

/// Live TV for one account: the facade plus the engine it plays into.
pub struct LiveTv {
    vm: Vm,
    engine: Arc<dyn PlaybackEngine>,
    first_frame_sent: std::sync::atomic::AtomicBool,
    /// The channel to tune as soon as the list is loaded (`Some(None)`: the first one).
    start: std::sync::Mutex<Option<Option<String>>>,
    /// Where the server's pictures live (base address and token), for channel logos.
    addresses: Option<swiftly_vm::ImageAddresses>,
    /// When the channel list wants its clock next (a typed number times out).
    wake: std::sync::Mutex<Option<UtcMs>>,
    /// The last session phase written to the trace.
    last_phase: std::sync::Mutex<String>,
    /// The channel list as the player shows it, kept until the list changes: the player asks on every frame.
    listed: std::sync::Mutex<Option<Listed>>,
    /// The frame count of the last tick.
    last_frames: std::sync::atomic::AtomicU64,
    /// Writes the chosen group to the per-server setting `liveGruppe|<server>`.
    remember_group: Arc<dyn Fn(&str) + Send + Sync>,
}

/// The channel list at one version of the core's list.
#[derive(Clone)]
struct Listed {
    version: u64,
    state: Arc<swiftly_vm::channels_vm::ChannelsState>,
    rows: Arc<Vec<LiveListRow>>,
}

/// What the live player shows (see [`LiveTv::shell`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveShell {
    /// The programme on air, else the channel name.
    pub title: String,
    /// "<number> <name>".
    pub meta: String,
    /// The time left of the programme, worded by the core.
    pub remaining: Option<String>,
    /// The programme on air: its start and end as clock times, and how far it is (0 to 1).
    pub span: Option<(String, String, f32)>,
    /// The digits being typed and the channel they would tune.
    pub typing: Option<String>,
    /// The channel that plays (list marker).
    pub current: Option<String>,
    /// The channels of the in-player list: every one of the open group.
    pub channels: Arc<Vec<LiveListRow>>,
    /// Why the channel does not start, once its tune has failed.
    pub failure: Option<LiveFailure>,
    /// The channel on air as another device can take it over; `None` while nothing is tuned and for a server that cannot
    /// tell a device to play (the core's rule).
    pub handover: Option<String>,
}

/// What the player shows for a channel that does not start (`liveFailure` in `PlayerScreen.swift`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveFailure {
    /// The line, worded by the core.
    pub text: String,
    /// A second line (who holds the tuner).
    pub detail: Option<String>,
    /// The session "Anderen Stream beenden" ends; only where the core says the user may.
    pub end_other: Option<String>,
}

/// What the user asked for on that page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveAsk {
    /// "Erneut versuchen".
    Retry,
    /// "Anderen Stream beenden": this session.
    EndOther(String),
}

/// One line of the in-player channel list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveListRow {
    /// The channel id.
    pub id: String,
    /// The number as the server prints it.
    pub number: String,
    /// The name.
    pub name: String,
    /// What airs now.
    pub now: Option<String>,
}

/// One card of Start's "Läuft gerade" shelf (`MacLiveNowShelf`, `MacLivePlayer.swift:184-213`): the channel's tile, the
/// line under it (what airs, or "Weiter auf <Sender>") and the second line (time left, or the number).
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfCard {
    /// The channel id (a click tunes it).
    pub id: String,
    /// First line.
    pub title: String,
    /// Second line.
    pub sub: String,
    /// The channel's initials (the tile's fallback).
    pub initials: String,
    /// Hue 0 to 359 of the fallback tile.
    pub hue: u16,
    /// The channel's logo with the server address resolved.
    pub logo: Option<swiftly_vm::ImageRef>,
    /// How far the running programme is, 0 to 1.
    pub progress: Option<f32>,
}

/// Whether the core offers a hand-over for a channel of `source`.
fn can_hand_over(source: swiftly_vm::LiveHandoffSource) -> bool {
    use swiftly_vm::{LiveHandoffEvent, LiveHandoffState, live_handoff_next};
    let tuned = LiveHandoffEvent::Tuned(Some(source));
    live_handoff_next(&LiveHandoffState::Unavailable, tuned).0 == LiveHandoffState::Idle
}

/// The page of a failed tune: the core's words, and the other session where the user may end it.
fn live_failure(
    words: swiftly_vm::live_failure_text::TuneFailureText,
    cause: &lt::TuneFailure,
    other: Option<&lt::HolderCandidate>,
) -> LiveFailure {
    let may_end = matches!(cause, lt::TuneFailure::TunerBusy { can_end: true, .. });
    LiveFailure {
        text: words.text,
        detail: words.detail,
        end_other: other.filter(|_| may_end).map(|c| c.session_id.clone()),
    }
}

/// Words the core has for an effect go to the strip every refused action uses.
fn tell(effect: &swiftly_vm::channels_vm::Effect) {
    if let Some(key) = effect.hint() {
        crate::desk::post_hint(swiftly_l10n::t(key));
    }
}

impl LiveTv {
    /// Start asks for the channels (the Mac's `LiveTvModel.startObserving`: "The shelf on Home reads what airs now: load
    /// the list and the first rows even before the page is opened"). Once per `LiveTv` is enough; asking again is cheap.
    pub fn open_shelf(&self) {
        self.vm.send_channels(ChannelsIntent::Open);
        self.vm.send_guide(swiftly_vm::guide_vm::GuideIntent::Open);
        self.vm.send_channels(ChannelsIntent::Window {
            first: 0,
            count: 40,
        });
    }

    /// The shelf's cards as the apps' `LiveHomeRail` has them: "Weiter auf <last channel>" first with what runs there, then
    /// what airs now on the core's `on_now` (favourites first, by number, at most the core's limit) without that channel,
    /// each with the channel's name, the time left worded by the core and how far it is. Empty while nothing is known.
    #[must_use]
    pub fn shelf(&self) -> Vec<ShelfCard> {
        let state = self.vm.channels().state();
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        let now = self.now_ms();
        let card = |c: &swiftly_vm::channels_vm::ChannelCard,
                    title: String,
                    sub: [Option<String>; 2],
                    progress: Option<f32>| ShelfCard {
            id: c.id.0.clone(),
            title,
            sub: sub
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" \u{b7} "),
            initials: c.initials.clone(),
            hue: c.hue,
            logo: c.logo.as_ref().and_then(|l| self.logo_ref(l)),
            progress,
        };
        let left = |p: &swiftly_vm::channels_vm::ProgramCard| {
            swiftly_vm::live_texts::remaining_text(&tr, now, p.end)
        };
        let mut out = Vec::new();
        let last = state.last_channel();
        if let Some(last) = &last {
            let row = state
                .rows(0, u32::MAX)
                .into_iter()
                .find(|r| r.channel.id == last.id);
            let running = row.as_ref().and_then(|r| r.now.as_ref());
            out.push(card(
                last,
                swiftly_l10n::t_args("Weiter auf %@", &[last.name.clone().into()]),
                [running.map(|p| p.title.clone()), running.and_then(left)],
                row.as_ref().and_then(|r| r.progress),
            ));
        }
        for item in state.on_now() {
            if last.as_ref().is_some_and(|l| l.id == item.channel.id) {
                continue;
            }
            out.push(card(
                &item.channel,
                item.program.title.clone(),
                [Some(item.channel.name.clone()), left(&item.program)],
                Some(item.progress),
            ));
        }
        out
    }

    /// Stores the group the user picked, so it survives a restart.
    pub fn remember_group(&self, id: &str) {
        (self.remember_group)(id);
    }

    /// Sends a channel-list intent (what has to be stored goes to the keeper by itself, see [`Core::live_tv`]).
    pub fn send_channels(&self, intent: ChannelsIntent) {
        self.note_effects(self.vm.send_channels(intent));
    }

    /// The facade: channels, guide, session and player.
    #[must_use]
    pub fn vm(&self) -> &Vm {
        &self.vm
    }

    /// The device clock in UTC milliseconds.
    #[must_use]
    pub fn now_ms(&self) -> UtcMs {
        (swiftly_vm::wall_secs() * 1000.0) as UtcMs
    }

    /// The core's channel list, read again only when it changed (`LiveStore.refreshRows`).
    fn listed(&self) -> Listed {
        let version = self.vm.channels().version();
        let mut kept = self
            .listed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(l) = kept.as_ref().filter(|l| l.version == version) {
            return l.clone();
        }
        let state = self.vm.channels().state();
        let rows = state
            .rows(0, u32::MAX)
            .into_iter()
            .map(|r| LiveListRow {
                id: r.channel.id.0,
                number: r.channel.number,
                name: r.channel.name,
                now: r.now.map(|n| n.title),
            })
            .collect();
        let read = Listed {
            version,
            state: Arc::new(state),
            rows: Arc::new(rows),
        };
        *kept = Some(read.clone());
        read
    }

    /// The channel the session is on or opening, if any (`LiveStore.tunedId`).
    fn on_channel(&self) -> Option<lt::ChannelId> {
        use swiftly_livetv::live_session::Phase;
        match &self.vm.session().state().phase {
            Phase::Selecting { channel, .. } | Phase::Failed { channel, .. } => {
                Some(channel.clone())
            }
            Phase::Opening { attempt, .. } | Phase::Retuning { attempt, .. } => {
                Some(attempt.channel.clone())
            }
            Phase::Playing(p) => Some(p.handle.channel.clone()),
            Phase::Idle | Phase::Closing { .. } => None,
        }
    }

    /// "Noch 12 Min." for the channel that plays, worded by the core (`swiftly_vm::live_texts`); `None` without a
    /// programme on air.
    #[must_use]
    pub fn remaining_text(&self) -> Option<String> {
        let row = self.listed().state.row_of(&self.on_channel()?)?;
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        swiftly_vm::live_texts::remaining_text(&tr, self.now_ms(), row.now?.end)
    }

    /// "Danach 20:15 Titel" / "Danach keine Daten" for the channel that plays, worded by the core; `None` without a
    /// programme on air.
    #[must_use]
    pub fn after_text(&self) -> Option<String> {
        let row = self.listed().state.row_of(&self.on_channel()?)?;
        row.now?;
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        Some(swiftly_vm::live_texts::after_text(
            &tr,
            &*swiftly_vm::system_zone(),
            row.next.as_ref().map(|p| (p.start, p.title.as_str())),
        ))
    }

    /// What the live player shows, all read from the core: title (the programme on air, else the channel name), the
    /// line under it (number, name, time left), the digits being typed, and the channel list of the in-player box.
    #[must_use]
    pub fn shell(&self) -> LiveShell {
        let listed = self.listed();
        let tuned = self.on_channel();
        let current = tuned.as_ref().and_then(|id| listed.state.row_of(id));
        let remaining = self.remaining_text();
        let (title, meta) = match &current {
            Some(r) => {
                let title = r
                    .now
                    .as_ref()
                    .map_or_else(|| r.channel.name.clone(), |n| n.title.clone());
                let line = format!("{} {}", r.channel.number, r.channel.name);
                (
                    title,
                    remaining
                        .as_ref()
                        .map_or_else(|| line.clone(), |left| format!("{line} \u{b7} {left}")),
                )
            }
            None => (String::new(), String::new()),
        };
        let span = current.and_then(|r| {
            let clock = crate::live_page::clock;
            // In thousandths: a share that moved with every read would redraw the resting player.
            let share = (r.progress.unwrap_or(0.0) * 1000.0).round() / 1000.0;
            r.now
                .as_ref()
                .map(|n| (clock(n.start), clock(n.end), share))
        });
        let entry = listed.state.entry();
        let typing = (!entry.digits.is_empty()).then(|| match &entry.candidate {
            Some(c) => format!("{}  {}", entry.digits, c.name),
            None => entry.digits.clone(),
        });
        LiveShell {
            title,
            meta,
            remaining,
            span,
            typing,
            current: tuned.map(|c| c.0),
            channels: listed.rows,
            failure: self.failure(),
            handover: self.handover(),
        }
    }

    /// The channel on air, where the core lets another device take it over (`LiveTvVm::handoff_state`).
    fn handover(&self) -> Option<String> {
        let id = self.vm.session().state().tuned.clone()?;
        let source = {
            let listed = self.listed();
            swiftly_vm::LiveHandoffSource::of(&listed.state.channel(&id)?.tune)
        };
        can_hand_over(source).then_some(id.0)
    }

    /// The failed tune of the session with the core's words, and whose stream the user may end instead (`endOther`).
    fn failure(&self) -> Option<LiveFailure> {
        let state = self.vm.session().state();
        let swiftly_livetv::live_session::Phase::Failed { cause, .. } = &state.phase else {
            return None;
        };
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        let busy = self.vm.state().busy;
        let first = busy.as_ref().and_then(|b| b.candidates.first());
        let words = self.vm.tune_failure_text(&tr, cause);
        Some(live_failure(words, cause, first))
    }

    /// Does what the user asked for on the failure page.
    pub fn answer(&self, ask: LiveAsk) {
        self.tuned();
        match ask {
            LiveAsk::Retry => self.vm.send_session(LiveIntent::Retry),
            LiveAsk::EndOther(session) => self.vm.end_session(&session),
        }
    }

    /// A digit of a typed channel number (the core times the entry out and tunes).
    pub fn digit(&self, d: u8) {
        let now = self.now_ms();
        self.note_effects(self.vm.send_channels(ChannelsIntent::Digit(d, now)));
    }

    /// The separator of a typed channel number ("5.1").
    pub fn separator(&self) {
        let now = self.now_ms();
        self.note_effects(self.vm.send_channels(ChannelsIntent::Separator(now)));
    }

    fn note_effects(&self, effects: Vec<swiftly_vm::channels_vm::Effect>) {
        use swiftly_vm::channels_vm::Effect;
        for e in effects {
            tell(&e);
            if let Effect::WakeAt(at) = e {
                *self
                    .wake
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(at);
            }
        }
    }

    /// What the server answered in the background and the user has to be told (a refused favourite); call once a frame.
    pub fn tell_answers(&self) {
        for e in self.vm.channels().take_events() {
            tell(&e);
        }
    }

    /// Gives the channel list its clock when a wake-up is due (the typed number times out and tunes).
    pub fn tick(&self) {
        let now = self.now_ms();
        let due = {
            let mut w = self
                .wake
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match *w {
                Some(at) if at <= now => w.take().is_some(),
                _ => false,
            }
        };
        if due {
            self.tuned();
            let effects = self
                .vm
                .apply_channels(swiftly_vm::channels_vm::ChannelsInput::Clock(now));
            self.note_effects(effects);
        }
    }

    /// The complete address of a channel logo (server base and token resolved), loaded as it is; `None` without a logo
    /// or a session.
    #[must_use]
    pub fn logo_ref(&self, logo: &lt::ImageRef) -> Option<swiftly_vm::ImageRef> {
        let url = self.addresses.as_ref()?.now().server_image(
            &logo.path,
            logo.tag.as_deref(),
            swiftly_images::ImageMetric::AtMostHigh(LOGO_HEIGHT),
        )?;
        Some(swiftly_vm::ImageRef {
            address: url.to_string(),
            kind: swiftly_vm::ImageKind::Poster,
            wanted_width: LOGO_HEIGHT as u32,
            wanted_height: LOGO_HEIGHT as u32,
        })
    }

    /// The engine the session loads each channel into (give the same one to the player screen).
    #[must_use]
    pub fn engine(&self) -> Arc<dyn PlaybackEngine> {
        Arc::clone(&self.engine)
    }

    /// The player model, shared with the player screen.
    #[must_use]
    pub fn player(&self) -> &Arc<Player> {
        self.vm.player()
    }

    /// Forwards the picture signal to the session: the engine's first frame ends its "waiting for the picture" phase
    /// (without it the picture deadline retunes a channel that plays). Call with the screen's frame count each tick.
    pub fn feed_session(&self, frames: u64) {
        use std::sync::atomic::Ordering;
        self.start_when_loaded();
        let phase = format!("{:?}", self.vm.session().state().phase);
        {
            let mut last = self
                .last_phase
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *last != phase {
                crate::script::trace(&format!("live phase {phase} frames={frames}"));
                *last = phase;
            }
        }
        // A frame counts as the first picture of THIS tune only when the stream is open and the frame counter moved
        // since the last tick (the counter runs on from the stream before it).
        let before = self.last_frames.swap(frames, Ordering::SeqCst);
        let state = self.vm.session().state();
        if frames > before
            && state.waiting_for_picture
            && matches!(state.phase, swiftly_livetv::live_session::Phase::Playing(_))
        {
            crate::script::trace(&format!("live first frame fed frames={frames}"));
            self.vm.send_session(LiveIntent::EngineFirstFrame);
        }
    }

    /// Tunes `channel` (else the first one of the open group) once the channel list has loaded. A channel is tuned whatever
    /// group is open: the search and Start's shelf name channels of the whole list.
    pub fn start_on(&self, channel: Option<String>) {
        *self
            .start
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(channel);
    }

    fn start_when_loaded(&self) {
        let mut slot = self
            .start
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(want) = slot.as_ref() else { return };
        let state = self.vm.channels().state();
        let pick = match want {
            Some(id) => state
                .channel(&lt::ChannelId(id.clone()))
                .map(|c| c.id.clone()),
            None => state.zap_order().first().cloned(),
        };
        if let Some(c) = pick {
            *slot = None;
            drop(slot);
            self.tuned();
            self.vm.select(c);
        }
    }

    /// A new tune starts again with "no picture yet".
    pub fn tuned(&self) {
        self.first_frame_sent
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Core {
    /// The Live TV source of `account` with its guide cache and scope.
    fn live_source(
        &self,
        account: &AccountRef,
    ) -> Result<(Arc<LiveSource<AppTransport>>, EpgCache, Scope), String> {
        let host = self.host();
        let epg = match host.cache.as_ref() {
            Some(c) => EpgCache::new(c.entity_cache().clone()),
            None => EpgCache::new(
                EntityCache::in_memory(CacheConfig::default())
                    .map_err(|e| format!("guide cache: {e:?}"))?,
            ),
        };
        let scope = Scope::new(&account.base_url, &account.user_id);
        let common = LiveCommon::new(Arc::clone(&host.clock), Some(epg.clone()), scope.clone());
        // A Swiftly Engine account takes Live TV over the Engine's own v1 API.
        if let Some(client) = swiftly_vm::engine_live_client_for(&self.net, &host, account)
            .map_err(|e| crate::live::say(&e))?
        {
            let Ok(Server::Jellyfin(jelly)) = self.server_for(account) else {
                return Err("Engine account without a Jellyfin client".into());
            };
            let bitrate = swiftly_playback::device_profile::DEFAULT_MAX_BITRATE;
            let profile = swiftly_playback::device_profile::DeviceProfile::for_flavour(
                swiftly_playback::device_profile::Flavour::Aether,
                bitrate,
            )
            .to_json();
            let fallback = LiveSource::jellyfin(jelly, profile, bitrate, common.clone());
            return Ok((
                Arc::new(LiveSource::engine(client, fallback, common)),
                epg,
                scope,
            ));
        }
        let source: LiveSource<AppTransport> = match self.server_for(account) {
            Ok(Server::Plex(plex)) => {
                LiveSource::plex(plex, common).with_own_user(Some(account.user_id.clone()))
            }
            Ok(Server::Jellyfin(client)) => {
                let bitrate = swiftly_playback::device_profile::DEFAULT_MAX_BITRATE;
                let profile = swiftly_playback::device_profile::DeviceProfile::for_flavour(
                    swiftly_playback::device_profile::Flavour::Aether,
                    bitrate,
                )
                .to_json();
                LiveSource::jellyfin(client, profile, bitrate, common)
            }
            Err(e) => return Err(crate::live::say(&e)),
        };
        let source = Arc::new(source);
        Ok((source, epg, scope))
    }

    /// Whether the server of `account` offers Live TV: 0 not known yet, 1 yes, 2 no. The answer arrives later.
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_available(
        &self,
        account: &AccountRef,
    ) -> Result<Arc<std::sync::atomic::AtomicU8>, String> {
        let (source, ..) = self.live_source(account)?;
        let store = Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>;
        Ok(spawn_availability(
            &source,
            &self.host(),
            store,
            account.base_url.clone(),
        ))
    }

    /// Builds Live TV for `account` over `engine` (the libmpv engine of the player screen). `reporter` is the
    /// playback reporter of the account's server. `wide` is the sidebar layout.
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_tv(
        &self,
        account: &AccountRef,
        engine: Arc<dyn PlaybackEngine>,
        reporter: Arc<dyn Reporter>,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Result<LiveTv, String> {
        let host = self.host();
        let (source, epg, scope) = self.live_source(account)?;
        let addresses = swiftly_vm::image_addresses_for(&self.net, &host, account);
        let mode = FavouriteMode::for_family(source.family());
        let now = (host.clock.now() * 1000.0) as UtcMs;
        let store = LocalFavourites::from_ids(local_favourites.into_iter().map(lt::ChannelId), now);
        // Writes the hidden channels (`liveVersteckt|<server>`) and the local favourites (`liveFavoritenLokal|<server>`).
        let keeper: swiftly_vm::channels_vm::Keeper = {
            let settings = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>,
            ));
            let server = account.base_url.clone();
            Arc::new(move |e: &swiftly_vm::channels_vm::Effect| {
                use swiftly_vm::channels_vm::Effect;
                let ids = |v: &[lt::ChannelId]| v.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
                match e {
                    Effect::SaveHidden(v) => {
                        let key = &swiftly_settings::keys::LIVE_VERSTECKT;
                        let kept = settings.set_for_server(key, &server, ids(v));
                        crate::store::logged(key.name, kept);
                    }
                    Effect::SaveLocalFavourites(v) => {
                        let key = &swiftly_settings::keys::LIVE_FAVORITEN_LOKAL;
                        let kept = settings.set_for_server(key, &server, ids(v));
                        crate::store::logged(key.name, kept);
                    }
                    _ => {}
                }
            })
        };
        let channels = Arc::new(
            ChannelsVm::with_hidden(store, mode, hidden.into_iter().map(lt::ChannelId).collect())
                .with_locale(swiftly_l10n::current_locale())
                .with_keeper(keeper)
                .with_provider(
                    Arc::clone(&source),
                    Arc::clone(&host.spawner),
                    Arc::clone(&host.clock),
                )
                .with_loading(self.sleeper())
                .with_cache(epg.clone(), scope.clone()),
        );
        let dyn_engine = Arc::new(DynEngine::new(Arc::clone(&engine)));
        let player = Arc::new(PlayerVm::new(
            Arc::clone(&dyn_engine),
            Arc::new(DynReporter(reporter)),
            Arc::new(swiftly_vm::LabelWords::new(swiftly_l10n::current_locale())),
            crate::live_play::live_prefs(&self.settings, account, None),
            live_spec(
                String::new(),
                String::new(),
                lt::PlayMethod::DirectPlay,
                Vec::new(),
            ),
            host.clock.now(),
        ));
        let tune: TuneFor = {
            let list = Arc::clone(&channels);
            Arc::new(move |id| list.state().channel(id).map(|c| c.tune.clone()))
        };
        let spec: SpecFor = {
            let list = Arc::clone(&channels);
            Arc::new(move |h| {
                let title = list
                    .state()
                    .channel(&h.channel)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                live_spec(
                    h.channel.0.clone(),
                    title,
                    h.method.clone(),
                    h.tracks.clone(),
                )
            })
        };
        let remember_group: Arc<dyn Fn(&str) + Send + Sync> = {
            let settings = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>,
            ));
            let server = account.base_url.clone();
            Arc::new(move |id: &str| {
                // The empty value means all channels.
                let value = if id == "all" {
                    String::new()
                } else {
                    id.to_owned()
                };
                let _ =
                    settings.set_for_server(&swiftly_settings::keys::LIVE_GRUPPE, &server, value);
            })
        };
        let session_store: Arc<dyn SessionStore> = Arc::new(SettingsSessionStore::new(
            Arc::new(swiftly_settings::Settings::new(
                crate::settings_screen::Mem::shared(
                    Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>
                ),
            )),
            &account.base_url,
        ));
        let session = LiveSessionVm::new(
            Arc::clone(&source),
            host.clone(),
            self.sleeper(),
            Arc::clone(&player),
            session_store,
            lt::SessionIds {
                session_id: self.new_session_id(),
            },
            tune,
            spec,
        );
        let guide = GuideVm::new(
            Arc::clone(&source),
            host.clone(),
            epg,
            scope,
            self.sleeper(),
        );
        let vm = LiveTvVm::new(
            source,
            host,
            channels,
            guide,
            session,
            player,
            TabInputs {
                live_available: true,
                live_enabled: true,
                wide: true,
                watchlist: true,
                downloads_on: false,
                hidden: BTreeSet::new(),
                active_downloads: swiftly_vm::app_tabs::ActiveDownloads(0),
            },
        );
        Ok(LiveTv {
            vm,
            engine,
            first_frame_sent: std::sync::atomic::AtomicBool::new(false),
            start: std::sync::Mutex::new(None),
            addresses,
            wake: std::sync::Mutex::new(None),
            last_phase: std::sync::Mutex::new(String::new()),
            listed: std::sync::Mutex::new(None),
            last_frames: std::sync::atomic::AtomicU64::new(0),
            remember_group,
        })
    }

    /// The playback reporter of the account's server (what the player reports to).
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_reporter(&self, account: &AccountRef) -> Result<Arc<dyn Reporter>, String> {
        let pending = Arc::new(crate::live_play::SettingsPending(Arc::clone(
            &self.settings,
        )));
        let host = self.host();
        let key = account.key();
        match self.server_for(account) {
            Ok(Server::Jellyfin(c)) => Ok(Arc::new(swiftly_vm::ClientReporter::new(
                c,
                &key,
                host.spawner,
                host.clock,
                pending,
            ))),
            Ok(Server::Plex(c)) => Ok(Arc::new(swiftly_vm::PlexReporter::new(
                c,
                &key,
                None,
                host.spawner,
                host.clock,
                pending,
            ))),
            Err(e) => Err(crate::live::say(&e)),
        }
    }

    fn new_session_id(&self) -> String {
        format!("swiftly-{}", crate::live::new_device_id())
    }
}

/// The player spec of a live channel: no item, no next, no start; the plan is what the open returned.
fn live_spec(
    item_id: String,
    title: String,
    method: lt::PlayMethod,
    tracks: Vec<swiftly_model::MediaStream>,
) -> swiftly_vm::PlayerSpec {
    swiftly_vm::PlayerSpec {
        item_id: item_id.clone(),
        title,
        plan: swiftly_jellyfin::ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: match method {
                lt::PlayMethod::DirectPlay => swiftly_jellyfin::PlayMethod::DirectPlay,
                lt::PlayMethod::Transcode { .. } => swiftly_jellyfin::PlayMethod::Transcode,
            },
        },
        request: swiftly_playback::player_state::EngineRequest {
            item_id,
            streams: tracks,
            runtime: 0.0,
            subtitle_files: Vec::new(),
            url: String::new(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: swiftly_rules::buffer_level::BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: 0.0,
        audio_index: None,
        subtitle_index: -1,
        next: None,
        series_id: None,
        track_title: None,
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    }
}

#[allow(dead_code)]
type _Unused = Shared<AppTransport>;

/// Asks the server whether Live TV is offered, off the UI thread; the result lands in the returned cell.
fn spawn_availability(
    source: &Arc<LiveSource<AppTransport>>,
    host: &swiftly_vm::Host,
    store: Arc<dyn swiftly_settings::KeyValueStore>,
    server: String,
) -> Arc<std::sync::atomic::AtomicU8> {
    use std::sync::atomic::{AtomicU8, Ordering};
    let cell = Arc::new(AtomicU8::new(0));
    let (src, out) = (Arc::clone(source), Arc::clone(&cell));
    host.spawner.spawn(Box::pin(async move {
        // The last known answer stands while the server is unreachable (cold start offline).
        let answer = src.availability().await.map(|a| a.enabled);
        let offered =
            swiftly_vm::app_tabs::resolve_live_offer(&SettingsOffer(store), &server, &answer);
        let v = if offered { 1 } else { 2 };
        out.store(v, Ordering::SeqCst);
    }));
    cell
}

/// The settings file as the place for the remembered Live TV offer.
struct SettingsOffer(Arc<dyn swiftly_settings::KeyValueStore>);

impl swiftly_vm::app_tabs::OfferStore for SettingsOffer {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        match self.0.get(key)? {
            swiftly_settings::Value::Data(d) => Some(d),
            _ => None,
        }
    }
    fn set(&self, key: &str, value: Vec<u8>) {
        let _ = self.0.set(key, swiftly_settings::Value::Data(value));
    }
}

#[cfg(test)]
mod failure_tests {
    use super::*;

    #[test]
    fn only_a_jellyfin_channel_goes_to_another_device() {
        use swiftly_vm::LiveHandoffSource as S;
        assert!(can_hand_over(S::Jellyfin));
        assert!(!can_hand_over(S::Plex) && !can_hand_over(S::Engine));
    }

    #[test]
    fn the_other_stream_can_be_ended_only_where_the_core_says_so() {
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        let anna = lt::HolderCandidate {
            session_id: "s-anna".into(),
            user: Some("Anna".into()),
            device: None,
            channel: None,
        };
        let busy = |can_end| lt::TuneFailure::TunerBusy {
            holder: Some("Anna".into()),
            can_end,
        };
        let page = |cause: &lt::TuneFailure, other: Option<&lt::HolderCandidate>| {
            let words = swiftly_vm::live_failure_text::tune_failure_text(&tr, cause);
            live_failure(words, cause, other)
        };
        let f = page(&busy(true), Some(&anna));
        assert_eq!(f.end_other.as_deref(), Some("s-anna"));
        assert!(f.detail.is_some_and(|d| d.contains("Anna")));
        assert_eq!(page(&busy(false), Some(&anna)).end_other, None);
        assert_eq!(page(&busy(true), None).end_other, None);
        let down = page(&lt::TuneFailure::SourceDown, Some(&anna));
        assert_eq!(down.end_other, None);
        // The server refused to end it: the page says so and still offers the button.
        for refused in [lt::EndFailure::Failed, lt::EndFailure::NotOnThisServer] {
            let words = swiftly_vm::live_failure_text::tune_failure_text_after_end(
                &tr,
                &busy(true),
                Some(refused),
            );
            let f = live_failure(words, &busy(true), Some(&anna));
            assert_eq!(f.detail, Some(tr.t(refused.text_key())));
            assert_eq!(f.end_other.as_deref(), Some("s-anna"));
        }
    }
}
