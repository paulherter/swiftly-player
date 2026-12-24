//! The Live TV channel list as ONE state (LT-01, LT-14, LT-15, LT-16, LT-17, LT-19, LT-21).
//!
//! [`ChannelsState`] holds the channels, the active group, favourites, hidden channels, the
//! search text, the digits being typed and the now/next data the host fetched. One [`reduce`]
//! takes a [`Msg`] (an intent of the user or an input of the host) and returns the next state and
//! the [`Effect`]s the host must run (fetches, a tune, a wake-up call). Nothing here talks to a
//! server: the host answers an effect with a [`ChannelsInput`]. The rules live in
//! `swiftly-livetv` (`groups`, `search`, `number_entry`); this module only wires them to one state.
//!
//! * F-1 favourites sort first when asked; toggling writes to the server when it can
//!   ([`FavouriteMode::Server`]), else to the device ([`FavouriteMode::Local`], through a
//!   [`FavouriteStore`] in [`ChannelsVm`]). A removed favourite leaves the favourites group at once.
//! * F-2 the active group is a pure filter; hidden channels are in no list, no search result, no
//!   shelf and no number lookup; an empty group is [`ListView::EmptyGroup`], never an empty grid.
//! * Offline: rows from the cache stay on screen as [`ListView::Stale`] when a refresh fails.
//!
//! [`ChannelsVm`] is the shared object a shell holds: the state behind a lock, a version that
//! moves when a part changes, and the favourite store.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use swiftly_livetv::LiveTvProvider;
use swiftly_livetv::favourites::FavouriteStore;
use swiftly_livetv::groups::{self, ChannelSort, Listing};
use swiftly_livetv::now_next::now_next;
use swiftly_livetv::number_entry::{self, NumberEntry};
use swiftly_livetv::search::{ProgramHit, SearchRow, search_programs};
use swiftly_livetv::{
    Channel, ChannelGroup, ChannelId, GroupKind, GuideFailure, ImageRef, NowNext, Program, UtcMs,
};

use swiftly_l10n::{Arg, Locale, Translator};

use swiftly_cache::{EpgCache, Scope};

use crate::bell::{Bell, Changed};
use crate::{Clock, Sleeper, Spawner};

/// The parts of the channel list a shell redraws separately (bits of [`crate::Change::parts`]).
pub mod channels_part {
    /// The rows, the search hits and the on-now shelf.
    pub const ROWS: u32 = 1;
    /// The [`ListView`](super::ListView).
    pub const STATE: u32 = 2;
    /// The group chips.
    pub const GROUPS: u32 = 4;
    /// The digits being typed.
    pub const ENTRY: u32 = 8;
}

/// The catalogue key of the title over the list of hidden channels.
pub const HIDDEN_TITLE_KEY: &str = "Ausgeblendet";

/// How long [`ListView::BackOnline`] stays.
pub const BACK_ONLINE_MS: i64 = 3_000;

/// How many tuned channels the recent order remembers.
pub const RECENT_LIMIT: usize = 100;

/// The most cards on the on-now shelf.
pub const SHELF_LIMIT: usize = 20;

/// Where favourites are written (F-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FavouriteMode {
    /// The server keeps them (Jellyfin `isFavorite`); the channel list carries the flag.
    Server,
    /// This device keeps them (Plex today), in a [`FavouriteStore`].
    Local,
}

/// The sentence for a failed guide or channel-list load: one text per kind, so a shell never shows one line for all.
pub fn failure_text(tr: &Translator, failure: swiftly_livetv::GuideFailure) -> String {
    use swiftly_livetv::GuideFailure as F;
    tr.t(match failure {
        F::Offline => "Live TV ist gerade nicht erreichbar.",
        F::Server => "Der Server hat einen Fehler gemeldet.",
        F::Unreadable => "Die Antwort des Servers war unverständlich.",
        F::NoLiveTv => "Dieser Server hat kein Live TV.",
        F::SessionExpired => "Die Anmeldung gilt nicht mehr.",
        F::NeedsPremiere => "Live TV braucht Emby Premiere",
    })
}

impl FavouriteMode {
    /// Jellyfin and Emby write favourites back; Plex keeps them on the device for now.
    pub fn for_family(family: swiftly_livetv::ServerFamily) -> Self {
        match family {
            swiftly_livetv::ServerFamily::Jellyfin
            | swiftly_livetv::ServerFamily::Emby
            | swiftly_livetv::ServerFamily::Engine => Self::Server,
            swiftly_livetv::ServerFamily::Plex => Self::Local,
        }
    }
}

/// What the user does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelsIntent {
    /// The screen opens: cache first, then the server.
    Open,
    /// The screen shows or hides; hiding drops the digits, showing retries a failed load.
    Visible(bool),
    /// A place that shows channels ("Läuft gerade" on Start, the search, the Live TV page, each under its own name) is in
    /// sight or gone. The list renews itself while any place uses it; [`Visible`](Self::Visible) is one such place.
    InUse {
        /// The place's own name.
        place: String,
        /// In sight, or gone.
        on: bool,
    },
    /// Fetch the channels again (rows stay while it runs).
    Refresh,
    /// Pick a group by id (`all`, `favourites`, `movies`, `sports`, `news`, `kids`, `tag:<name>`).
    Group(String),
    /// Add or remove a favourite.
    ToggleFavourite(ChannelId),
    /// Hide (`true`) or show a channel.
    Hide(ChannelId, bool),
    /// A digit key (0 to 9) and the host time it was pressed at (UTC ms), so the typing pause
    /// does not depend on how often the host sends [`ChannelsInput::Clock`].
    Digit(u8, UtcMs),
    /// The separator key ("."), so "5.1" can be typed.
    Separator(UtcMs),
    /// Drop the digits.
    ClearDigits,
    /// Tune the channel before the current one (toggles between the last two). Nothing happens
    /// when there is none or it is hidden or gone.
    PreviousChannel,
    /// The search text; empty means no search.
    Search(String),
    /// A search beside the list's own found these channels: fetch the now/next they lack. The list itself stays as it is.
    Found(Vec<ChannelId>),
    /// Favourites first in the list or plain number order.
    FavouritesFirst(bool),
    /// The order of the list (setting `liveSortierung`); favourites still come first when asked.
    Sort(ChannelSort),
    /// The rows on screen; the VM asks for what they lack.
    Window {
        /// Index of the first row.
        first: u32,
        /// How many rows.
        count: u32,
    },
}

/// What the host reports back.
#[derive(Debug, Clone, PartialEq)]
pub enum ChannelsInput {
    /// The channels the cache has (shown while the server fetch runs).
    Cached(Vec<Channel>),
    /// When the stored list was fetched (UTC ms); feeds [`ChannelsState::cache_fetched`].
    CacheTime(UtcMs),
    /// The channels from the server.
    Loaded(Vec<Channel>),
    /// The channel fetch failed.
    LoadFailed(GuideFailure),
    /// Now/next for some channels (answers [`Effect::FetchNowNext`] and [`Effect::FetchOnNow`]).
    NowNext(Vec<NowNext>),
    /// What is on now for the shelf (answers [`Effect::FetchOnNow`]). These carry no `next`, so a row that
    /// already has a full now/next keeps its `next`, and a row that only has this is fetched again with
    /// [`Effect::FetchNowNext`].
    OnNow(Vec<NowNext>),
    /// A now/next fetch failed; it may be asked again.
    NowNextFailed,
    /// The clock moved (the host sends it every 60 s and at each [`Effect::WakeAt`]).
    Clock(UtcMs),
    /// The server refused a favourite change (the `request` of [`Effect::SetServerFavourite`]);
    /// the flag goes back. An answer for another request than the one in flight is ignored.
    FavouriteRejected(ChannelId, u64),
    /// The server accepted a favourite change (the `request` of [`Effect::SetServerFavourite`]);
    /// ends the pending toggle. An answer for another request than the one in flight is ignored.
    FavouriteConfirmed(ChannelId, u64),
    /// A channel was tuned (for [`ChannelsState::last_channel`] and the previous channel).
    Tuned(ChannelId),
}

/// One message for [`reduce`].
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// From the user.
    Intent(ChannelsIntent),
    /// From the host.
    Input(ChannelsInput),
}

impl From<ChannelsIntent> for Msg {
    fn from(i: ChannelsIntent) -> Self {
        Self::Intent(i)
    }
}

impl From<ChannelsInput> for Msg {
    fn from(i: ChannelsInput) -> Self {
        Self::Input(i)
    }
}

/// What the host must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Read the channel list from the cache, answer [`ChannelsInput::Cached`] (or nothing).
    LoadCached,
    /// Fetch the channel list, answer [`ChannelsInput::Loaded`] or [`ChannelsInput::LoadFailed`].
    FetchChannels,
    /// Fetch now/next for these channels (the rows on screen), answer [`ChannelsInput::NowNext`].
    FetchNowNext(Vec<ChannelId>),
    /// Fetch what is on now for the whole shelf (LT-21), answer [`ChannelsInput::NowNext`].
    FetchOnNow,
    /// Write a favourite to the server; answer [`ChannelsInput::FavouriteConfirmed`] or
    /// [`ChannelsInput::FavouriteRejected`] with the same `request`.
    SetServerFavourite {
        /// The channel.
        channel: ChannelId,
        /// Whether it is a favourite now.
        on: bool,
        /// Counts up with every write; an answer for another one than the write in flight of
        /// this channel (an older one, or one that already timed out) is ignored.
        request: u64,
    },
    /// The local favourites, oldest first (setting `liveFavoritenLokal`, `swiftly_settings::keys::LIVE_FAVORITEN_LOKAL`). [`ChannelsVm`] already
    /// wrote them to its store.
    SaveLocalFavourites(Vec<ChannelId>),
    /// The hidden channels (setting `liveVersteckt`, `swiftly_settings::keys::LIVE_VERSTECKT`).
    SaveHidden(Vec<ChannelId>),
    /// The list order changed (setting `liveSortierung`, `swiftly_settings::keys::LIVE_SORTIERUNG`, value [`ChannelSort::key`]).
    SaveSort(ChannelSort),
    /// Tune this channel (number entry).
    Tune(ChannelId),
    /// A refused favourite change was rolled back; tell the user.
    FavouriteRolledBack(ChannelId),
    /// The typed number matches no visible channel.
    NoSuchChannel(String),
    /// Send [`ChannelsInput::Clock`] at this time.
    WakeAt(UtcMs),
}

impl Effect {
    /// The host has to store it, or it is gone at the next start.
    #[must_use]
    pub const fn is_save(&self) -> bool {
        matches!(
            self,
            Self::SaveLocalFavourites(_) | Self::SaveHidden(_) | Self::SaveSort(_)
        )
    }

    /// The sentence (catalog key) the user is told about it, in the strip every refused action uses; `None` for work
    /// without words. The surfaces only show it.
    #[must_use]
    pub const fn hint(&self) -> Option<&'static str> {
        match self {
            Self::FavouriteRolledBack(_) => Some("Das hat nicht geklappt."),
            Self::LoadCached
            | Self::FetchChannels
            | Self::FetchNowNext(_)
            | Self::FetchOnNow
            | Self::SetServerFavourite { .. }
            | Self::SaveLocalFavourites(_)
            | Self::SaveHidden(_)
            | Self::SaveSort(_)
            | Self::Tune(_)
            | Self::NoSuchChannel(_)
            | Self::WakeAt(_) => None,
        }
    }
}

/// What the list shows: the one answer a shell draws, derived from the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListView {
    /// Not opened yet.
    Idle,
    /// Loading and nothing to show yet.
    Loading,
    /// Rows (they may come from the cache while a refresh runs).
    Rows,
    /// The group has no visible channel: show the empty state.
    EmptyGroup,
    /// The server has no channel for this user.
    NoChannels,
    /// Channels exist but every one is hidden: offer [`ChannelsState::hidden_channels`] to show
    /// them again.
    AllHidden,
    /// The last refresh failed for another reason than the network; the cached rows stay.
    Stale(GuideFailure),
    /// There is no network; the cached rows stay. `since` is when the list noticed (UTC ms).
    Offline {
        /// The state clock when the load failed.
        since: UtcMs,
    },
    /// The first load after [`ListView::Offline`] worked: show "Wieder online" for a moment
    /// ([`BACK_ONLINE_MS`]), then the rows.
    BackOnline,
    /// The load failed and there is nothing cached.
    Failed(GuideFailure),
}

/// A channel for display (LT-18: logo or the fallback tile).
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelCard {
    /// The channel.
    pub id: ChannelId,
    /// The number as the server prints it.
    pub number: String,
    /// The name.
    pub name: String,
    /// The logo, when the channel has one.
    pub logo: Option<ImageRef>,
    /// Initials for the fallback tile.
    pub initials: String,
    /// Hue (0 to 359) for the fallback tile.
    pub hue: u16,
    /// Whether it is a favourite.
    pub favourite: bool,
}

/// A program for display.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramCard {
    /// The title.
    pub title: String,
    /// Start, UTC ms.
    pub start: UtcMs,
    /// End, UTC ms.
    pub end: UtcMs,
    /// The episode's own title, when the server has one.
    pub episode_title: Option<String>,
    /// "S1 · F2" in the user's language, when season and episode are known.
    pub episode_label: Option<String>,
    /// Catalogue keys of the flags that apply, in this order: "Neu", "Live", "Wiederholung", "HD".
    pub flags: Vec<&'static str>,
    /// The content rating as the server prints it.
    pub rating: Option<String>,
}

/// What a search finds: channels (row indices of the active group) and programs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchHits {
    /// Row indices (into [`ChannelsState::rows`]), best match first.
    pub channels: Vec<u32>,
    /// Programs on air now.
    pub airing: Vec<ProgramHit>,
    /// Programs that start later.
    pub later: Vec<ProgramHit>,
    /// Nothing is found so far, but the channels are still loading: "Nichts gefunden" would be wrong.
    pub waiting: bool,
}

/// One row of the channel list (LT-01).
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelRow {
    /// The channel.
    pub channel: ChannelCard,
    /// What airs now.
    pub now: Option<ProgramCard>,
    /// What airs after it.
    pub next: Option<ProgramCard>,
    /// How far into `now`, 0 to 1.
    pub progress: Option<f32>,
    /// Accessibility label: number, name, what is on (LT-26).
    pub label: String,
}

/// One card of the on-now shelf (LT-21).
#[derive(Debug, Clone, PartialEq)]
pub struct OnNowCard {
    /// The channel.
    pub channel: ChannelCard,
    /// What airs now.
    pub program: ProgramCard,
    /// How far into it, 0 to 1.
    pub progress: f32,
    /// Accessibility label.
    pub label: String,
}

/// The digits being typed (LT-15).
#[derive(Debug, Clone, PartialEq)]
pub struct EntryPart {
    /// The digits so far; empty when nothing is being typed.
    pub digits: String,
    /// The channel these digits would tune.
    pub candidate: Option<ChannelCard>,
}

/// Where the channel load stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Fetching; rows (cached or earlier) stay.
    Loading,
    Ready,
    Failed(GuideFailure),
}

/// How long the server may take to answer a favourite change before it counts as refused.
pub const FAVOURITE_DEADLINE_MS: i64 = 15_000;
/// How long after the earliest end of a shown program the host wakes the list, so the answer to "what is on now" is asked
/// for right when the program ends instead of at the next 60 s tick (a program that started before the one that ended is
/// then found at once).
const EXPIRY_SLACK_MS: i64 = 500;

/// A favourite change sent to the server and not answered yet. A channel with none is synced:
/// the server's own flag is the truth. One request per channel is in flight; toggles that come
/// meanwhile only update `then`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InFlight {
    /// The last value the server confirmed (what a refusal goes back to).
    confirmed: bool,
    /// The value of the request on the wire.
    wanted: bool,
    /// The user's latest wish when it differs from `wanted`; sent after the answer.
    then: Option<bool>,
    /// Host time (UTC ms) the request was sent.
    sent_at: UtcMs,
    /// The id of the request on the wire.
    request: u64,
}

impl InFlight {
    /// What the flag shows.
    fn shown(&self) -> bool {
        self.then.unwrap_or(self.wanted)
    }
}

/// The channels tuned last: one explicit state, changed only by [`Recent::tuned`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Recent {
    Nothing,
    One(ChannelId),
    /// `last` is playing now, `prev` is what played before it (never the same channel).
    Two {
        last: ChannelId,
        prev: ChannelId,
    },
}

impl Recent {
    fn tuned(self, id: ChannelId) -> Self {
        match self {
            Self::Nothing => Self::One(id),
            // Re-tuning the same channel changes nothing.
            Self::One(ref last) | Self::Two { ref last, .. } if *last == id => self,
            Self::One(last) | Self::Two { last, .. } => Self::Two {
                last: id,
                prev: last,
            },
        }
    }

    fn last(&self) -> Option<&ChannelId> {
        match self {
            Self::Nothing => None,
            Self::One(last) | Self::Two { last, .. } => Some(last),
        }
    }

    fn prev(&self) -> Option<&ChannelId> {
        match self {
            Self::Two { prev, .. } => Some(prev),
            _ => None,
        }
    }
}

/// Fetches in flight, so a tick does not ask twice.
#[derive(Debug, Clone, Default)]
struct Fetching {
    rows: BTreeSet<ChannelId>,
    shelf: bool,
}

/// The whole channel list state.
#[derive(Debug, Clone)]
pub struct ChannelsState {
    phase: Phase,
    mode: FavouriteMode,
    /// The channels with the local favourites and the hidden set applied.
    channels: Vec<Channel>,
    now_next: BTreeMap<ChannelId, NowNext>,
    /// Channels whose `now_next` came from the shelf fetch and so has no known `next`.
    shelf_only: BTreeSet<ChannelId>,
    /// The end time of the program the host was last asked to wake the list for.
    expiry_armed: Option<UtcMs>,
    group: String,
    favourites_first: bool,
    query: String,
    entry: NumberEntry,
    recent: Recent,
    /// Server favourite changes sent and not answered yet (channel, wanted value).
    pending: BTreeMap<ChannelId, InFlight>,
    /// The id of the newest favourite write.
    fav_requests: u64,
    at: UtcMs,
    /// Local favourites, oldest first (used in [`FavouriteMode::Local`]).
    local: Vec<ChannelId>,
    hidden: BTreeSet<ChannelId>,
    sort: ChannelSort,
    /// Set while the last load failed offline: the clock then.
    offline_since: Option<UtcMs>,
    /// When the list on screen was fetched (stored copy or server answer).
    cache_fetched: Option<UtcMs>,
    /// The "back online" notice shows until this time.
    back_online_until: Option<UtcMs>,
    /// Channels tuned, most recent first (the order of [`ChannelSort::Recent`]).
    watched: Vec<ChannelId>,
    /// A channel load of this run has ended, well or not: from then on the list is the server's word, not a guess.
    answered: bool,
    window: (u32, u32),
    fetching: Fetching,
    /// Resolves the row labels (the process-wide locale unless [`ChannelsState::with_locale`]).
    translator: Translator,
}

fn kind_of(id: &str) -> Option<GroupKind> {
    Some(match id {
        groups::ALL => GroupKind::All,
        groups::FAVOURITES => GroupKind::Favourites,
        "movies" => GroupKind::Movies,
        "sports" => GroupKind::Sports,
        "news" => GroupKind::News,
        "kids" => GroupKind::Kids,
        _ => GroupKind::ServerTag(id.strip_prefix(groups::TAG_PREFIX)?.to_owned()),
    })
}

fn synthetic_group(id: &str, kind: GroupKind) -> ChannelGroup {
    ChannelGroup {
        id: id.to_owned(),
        title_key: groups::title_key(&kind),
        kind,
        count: 0,
    }
}

fn card(c: &Channel) -> ChannelCard {
    ChannelCard {
        id: c.id.clone(),
        number: c.number.text.clone(),
        name: c.name.clone(),
        logo: c.logo.clone(),
        initials: c.fallback.initials.clone(),
        hue: c.fallback.hue,
        favourite: c.favourite,
    }
}

fn program_card(tr: &Translator, p: &Program) -> ProgramCard {
    let episode_label = match (p.season, p.episode) {
        (Some(s), Some(e)) => Some(tr.t_args(
            "S%lld · F%lld",
            &[Arg::Int(i64::from(s)), Arg::Int(i64::from(e))],
        )),
        _ => None,
    };
    let flags = [
        // l10n:keep (flag keys: the host translates `ProgramCard.flags`)
        (p.is_premiere, "Neu"),
        (p.is_live, "Live"),
        // l10n:keep (flag keys: the host translates `ProgramCard.flags`)
        (p.is_repeat, "Wiederholung"),
        (p.is_hd, "HD"),
    ]
    .into_iter()
    .filter_map(|(on, key)| on.then_some(key))
    .collect();
    ProgramCard {
        title: p.title.clone(),
        start: p.start,
        end: p.end,
        episode_title: p.episode_title.clone().filter(|t| !t.is_empty()),
        episode_label,
        flags,
        rating: p.rating.clone().filter(|r| !r.is_empty()),
    }
}

fn progress_of(p: &Program, at: UtcMs) -> f32 {
    let done = (at - p.start) as f64 / (p.end - p.start).max(1) as f64;
    done.clamp(0.0, 1.0) as f32
}

/// The a11y label of a row (LT-26): name, number, what is on and how far, in the user's language.
fn label(tr: &Translator, c: &Channel, now: Option<(&Program, f32)>) -> String {
    let name = Arg::Str(c.name.clone());
    let number = Arg::Str(c.number.text.clone());
    match now {
        Some((p, progress)) => {
            let percent = (f64::from(progress) * 100.0).round() as i64;
            tr.t_args(
                "Sender %@, Nummer %@, läuft: %@, %@",
                &[
                    name,
                    number,
                    Arg::Str(p.title.clone()),
                    Arg::Str(tr.plural("%lld Prozent", percent, &[])),
                ],
            )
        }
        None => tr.t_args("Sender %@, Nummer %@", &[name, number]),
    }
}

impl ChannelsState {
    /// A new state; nothing is loaded.
    pub fn new(mode: FavouriteMode) -> Self {
        Self::restore(mode, Vec::new(), Vec::new())
    }

    /// A new state with the persisted local favourites (oldest first) and hidden channels.
    pub fn restore(
        mode: FavouriteMode,
        favourites: Vec<ChannelId>,
        hidden: Vec<ChannelId>,
    ) -> Self {
        Self {
            phase: Phase::Idle,
            mode,
            channels: Vec::new(),
            now_next: BTreeMap::new(),
            shelf_only: BTreeSet::new(),
            expiry_armed: None,
            group: groups::ALL.to_owned(),
            favourites_first: true,
            query: String::new(),
            entry: NumberEntry::Idle,
            recent: Recent::Nothing,
            pending: BTreeMap::new(),
            fav_requests: 0,
            at: 0,
            local: favourites,
            hidden: hidden.into_iter().collect(),
            sort: ChannelSort::Number,
            watched: Vec::new(),
            offline_since: None,
            cache_fetched: None,
            back_online_until: None,
            answered: false,
            window: (0, 0),
            fetching: Fetching::default(),
            translator: Translator::new(swiftly_l10n::current_locale()),
        }
    }

    /// The same state with the labels in another language.
    #[must_use]
    pub fn with_locale(mut self, locale: Locale) -> Self {
        self.translator = Translator::new(locale);
        self
    }

    /// The same state with a persisted sort order (setting `liveSortierung`).
    #[must_use]
    pub fn with_sort(mut self, sort: ChannelSort) -> Self {
        self.sort = sort;
        self
    }

    /// The order of the list.
    pub fn sort(&self) -> ChannelSort {
        self.sort
    }

    /// The answer a shell draws.
    pub fn view(&self) -> ListView {
        match self.phase {
            Phase::Idle => ListView::Idle,
            Phase::Failed(f) if self.channels.is_empty() => ListView::Failed(f),
            Phase::Failed(GuideFailure::Offline) => ListView::Offline {
                since: self.offline_since.unwrap_or(self.at),
            },
            Phase::Failed(f) => ListView::Stale(f),
            Phase::Loading if self.channels.is_empty() => ListView::Loading,
            Phase::Loading | Phase::Ready => {
                if self.channels.is_empty() {
                    ListView::NoChannels
                } else if self.channels.iter().all(|c| c.hidden) {
                    ListView::AllHidden
                } else if matches!(self.listing(&self.group()), Listing::Empty) {
                    ListView::EmptyGroup
                } else if self.back_online_until.is_some_and(|until| self.at < until) {
                    ListView::BackOnline
                } else {
                    ListView::Rows
                }
            }
        }
    }

    /// When the list on screen was fetched, from the stored copy or the last server answer.
    pub fn cache_fetched(&self) -> Option<UtcMs> {
        self.cache_fetched
    }

    /// "Aktualisiert vor 2 Min." while the list is stale or offline and its fetch time is known.
    pub fn updated_text(&self) -> Option<String> {
        match self.view() {
            ListView::Stale(_) | ListView::Offline { .. } => self
                .cache_fetched
                .map(|f| crate::live_texts::updated_text(&self.translator, self.at, f)),
            _ => None,
        }
    }

    /// The short notice over the list: "Kein Netz" while offline, "Wieder online." for a moment
    /// after it came back; nothing otherwise.
    pub fn banner(&self) -> Option<String> {
        match self.view() {
            ListView::Offline { .. } => Some(self.translator.t("Kein Netz")),
            ListView::BackOnline => Some(self.translator.t("Wieder online.")),
            _ => None,
        }
    }

    /// The id of the active group.
    pub fn active_group(&self) -> &str {
        &self.group
    }

    /// The group chips: All, Favourites (when one exists), the categories and tags with a visible
    /// channel, and the active group even when it is empty (count 0), so the chip stays.
    pub fn groups(&self) -> Vec<ChannelGroup> {
        let mut out = groups::build_groups(&self.channels);
        if out.iter().all(|g| g.id != self.group) {
            let kind = kind_of(&self.group).unwrap_or(GroupKind::All);
            out.insert(1.min(out.len()), synthetic_group(&self.group, kind));
        }
        out
    }

    fn group(&self) -> ChannelGroup {
        self.group_by_id(&self.group)
    }

    fn group_by_id(&self, id: &str) -> ChannelGroup {
        groups::build_groups(&self.channels)
            .into_iter()
            .find(|g| g.id == id)
            .unwrap_or_else(|| synthetic_group(id, kind_of(id).unwrap_or(GroupKind::All)))
    }

    fn listing(&self, group: &ChannelGroup) -> Listing {
        groups::listing_sorted(
            &self.channels,
            group,
            self.favourites_first,
            self.sort,
            &self.watched,
        )
    }

    /// The visible channels of a group in display (and zap) order.
    fn ordered(&self, group: &ChannelGroup) -> Vec<&Channel> {
        match self.listing(group) {
            Listing::Empty => Vec::new(),
            Listing::Rows(idx) => idx
                .into_iter()
                .filter_map(|i| self.channels.get(i))
                .collect(),
        }
    }

    /// The channel ids Up and Down step through: the visible order of the active group (F-2).
    pub fn zap_order(&self) -> Vec<ChannelId> {
        self.ordered(&self.group())
            .into_iter()
            .map(|c| c.id.clone())
            .collect()
    }

    /// What airs now and next on a channel at the state's clock; a program that has ended gives
    /// way to the next one when that has started.
    fn airing(&self, id: &ChannelId) -> (Option<&Program>, Option<&Program>) {
        let Some(nn) = self.now_next.get(id) else {
            return (None, None);
        };
        let at = self.at;
        if let Some(n) = nn.now.as_ref().filter(|p| p.start <= at && at < p.end) {
            return (Some(n), nn.next.as_ref().filter(|p| p.start >= n.end));
        }
        match nn.next.as_ref() {
            Some(p) if p.start <= at && at < p.end => (Some(p), None),
            Some(p) if p.start > at => (None, Some(p)),
            _ => (None, None),
        }
    }

    fn row(&self, c: &Channel) -> ChannelRow {
        let (now, next) = self.airing(&c.id);
        let progress = now.map(|p| progress_of(p, self.at));
        ChannelRow {
            channel: card(c),
            now: now.map(|p| program_card(&self.translator, p)),
            next: next.map(|p| program_card(&self.translator, p)),
            progress,
            label: label(&self.translator, c, now.zip(progress)),
        }
    }

    /// The visible channels of the active group in display order, as the page state needs them.
    pub fn row_refs(&self) -> Vec<crate::live_page::RowRef> {
        self.ordered(&self.group())
            .into_iter()
            .map(|c| crate::live_page::RowRef {
                id: c.id.0.clone(),
                favourite: c.favourite,
            })
            .collect()
    }

    /// What the search field holds.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// `count` rows from row `start` of the active group.
    pub fn rows(&self, start: u32, count: u32) -> Vec<ChannelRow> {
        self.ordered(&self.group())
            .into_iter()
            .skip(start as usize)
            .take(count as usize)
            .map(|c| self.row(c))
            .collect()
    }

    /// The row of one channel, whatever group is chosen and however far down the list it stands: the title of what plays.
    pub fn row_of(&self, id: &ChannelId) -> Option<ChannelRow> {
        self.channel(id).map(|c| self.row(c))
    }

    /// The digits typed and the channel they would tune.
    pub fn entry(&self) -> EntryPart {
        match &self.entry {
            NumberEntry::Idle => EntryPart {
                digits: String::new(),
                candidate: None,
            },
            NumberEntry::Typing { digits, .. } => {
                let mut zap = self.zap_channels();
                let mut found = number_entry::lookup(&zap, digits);
                if found.is_none() {
                    zap = self.all_visible();
                    found = number_entry::lookup(&zap, digits);
                }
                EntryPart {
                    digits: digits.clone(),
                    candidate: zap.iter().find(|c| Some(&c.id) == found.as_ref()).map(card),
                }
            }
        }
    }

    /// Every visible channel in list order, whatever the active group.
    fn all_visible(&self) -> Vec<Channel> {
        self.ordered(&self.group_by_id(groups::ALL))
            .into_iter()
            .cloned()
            .collect()
    }

    fn zap_channels(&self) -> Vec<Channel> {
        self.ordered(&self.group()).into_iter().cloned().collect()
    }

    /// What the search text finds: channels of the active group (row indices, best match first:
    /// exact number, number prefix, name prefix, word prefix, substring) and, from the programs
    /// loaded so far, those on air now and those starting later, whatever group is chosen. Empty
    /// without a query. Hidden channels never match.
    pub fn search_hits(&self) -> SearchHits {
        if self.query.trim().is_empty() {
            return SearchHits::default();
        }
        let zap = self.zap_channels();
        let channels = swiftly_livetv::search::search(&zap, &self.query)
            .into_iter()
            .filter_map(|i| u32::try_from(i).ok())
            .collect();
        let all = self.all_visible();
        let rows: Vec<SearchRow<'_>> = all
            .iter()
            .map(|channel| SearchRow {
                channel,
                programs: self
                    .now_next
                    .get(&channel.id)
                    .into_iter()
                    .flat_map(|nn| nn.now.iter().chain(nn.next.iter()))
                    .collect(),
            })
            .collect();
        let found = search_programs(&rows, &self.query, self.at);
        let loading = self.phase == Phase::Loading && (!self.answered || self.channels.is_empty());
        let waiting = loading
            && found.airing.is_empty()
            && found.later.is_empty()
            && swiftly_livetv::search::search(&all, &self.query).is_empty();
        SearchHits {
            channels,
            airing: found.airing,
            later: found.later,
            waiting,
        }
    }

    /// The channels the search text finds in the whole list, whatever group is chosen, best match first. For a
    /// search outside the group's own rows: a group chosen on the Live TV page must not make channels
    /// disappear there. Empty without a query. Hidden channels never match.
    pub fn search_rows(&self) -> Vec<ChannelRow> {
        if self.query.trim().is_empty() {
            return Vec::new();
        }
        let all = self.all_visible();
        swiftly_livetv::search::search(&all, &self.query)
            .into_iter()
            .filter_map(|i| all.get(i))
            .map(|c| self.row(c))
            .collect()
    }

    /// The on-now shelf (LT-21): visible channels with a program airing, favourites first, then by
    /// number, at most [`SHELF_LIMIT`].
    pub fn on_now(&self) -> Vec<OnNowCard> {
        let mut channels: Vec<&Channel> = self.channels.iter().filter(|c| !c.hidden).collect();
        channels.sort_by(|a, b| a.cmp_order(b, true));
        channels
            .into_iter()
            .filter_map(|c| {
                let (now, _) = self.airing(&c.id);
                now.map(|p| {
                    let progress = progress_of(p, self.at);
                    OnNowCard {
                        channel: card(c),
                        program: program_card(&self.translator, p),
                        progress,
                        label: label(&self.translator, c, Some((p, progress))),
                    }
                })
            })
            .take(SHELF_LIMIT)
            .collect()
    }

    /// The mini channel list over the video (LT-14) for a group.
    pub fn mini_list(&self, group: &str) -> Vec<ChannelCard> {
        self.ordered(&self.group_by_id(group))
            .into_iter()
            .map(card)
            .collect()
    }

    /// Every hidden channel in number order, so a shell can list them under
    /// [`HIDDEN_TITLE_KEY`] and show one again with [`ChannelsIntent::Hide`] (`false`).
    pub fn hidden_channels(&self) -> Vec<ChannelCard> {
        let mut hidden: Vec<&Channel> = self.channels.iter().filter(|c| c.hidden).collect();
        hidden.sort_by(|a, b| a.cmp_order(b, false));
        hidden.into_iter().map(card).collect()
    }

    fn visible_card(&self, id: Option<&ChannelId>) -> Option<ChannelCard> {
        let id = id?;
        self.channels
            .iter()
            .find(|c| c.id == *id && !c.hidden)
            .map(card)
    }

    /// A channel of the server list by id (hidden ones too): what the session needs to tune and title it.
    pub fn channel(&self, id: &ChannelId) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == *id)
    }

    /// Every channel of the list in server order, hidden ones too.
    pub fn lineup(&self) -> &[Channel] {
        &self.channels
    }

    /// The channel tuned last (the one playing), when it is still visible.
    pub fn last_channel(&self) -> Option<ChannelCard> {
        self.visible_card(self.recent.last())
    }

    /// The channel that played before the current one, when it is still visible. Never the
    /// channel playing now.
    pub fn prev_channel(&self) -> Option<ChannelCard> {
        self.visible_card(self.recent.prev())
    }

    /// Server data with the local favourites and the hidden set laid over it.
    fn adopt(&mut self, mut channels: Vec<Channel>) {
        // A channel id listed twice (paged merge) keeps its first entry.
        let mut seen = BTreeSet::new();
        channels.retain(|c| seen.insert(c.id.clone()));
        for c in &mut channels {
            if self.mode == FavouriteMode::Local {
                c.favourite = self.local.contains(&c.id);
            }
            c.hidden = c.hidden || self.hidden.contains(&c.id);
            // A toggle the server has not answered yet wins over the list that landed first.
            if self.mode == FavouriteMode::Server
                && let Some(p) = self.pending.get(&c.id)
            {
                c.favourite = p.shown();
            }
        }
        self.channels = channels;
        let known = groups::build_groups(&self.channels)
            .iter()
            .any(|g| g.id == self.group);
        if self.group != groups::ALL && (kind_of(&self.group).is_none() || !known) {
            self.group = groups::ALL.to_owned();
        }
    }

    fn visible_ids(&self, first: usize, count: usize) -> Vec<ChannelId> {
        self.ordered(&self.group())
            .into_iter()
            .skip(first)
            .take(count)
            .map(|c| c.id.clone())
            .collect()
    }

    /// The best channel hits of the search. They can lie outside the group and the rows on screen, so nobody else asks for
    /// their now/next and they would say "Keine Programmdaten".
    fn found_ids(&self) -> Vec<ChannelId> {
        self.search_rows()
            .into_iter()
            .take(SEARCH_FETCH)
            .map(|r| r.channel.id)
            .collect()
    }

    /// The channel tuned last, while the server lists it. The player shows its programme, also when neither the group nor the
    /// rows on screen hold it (F-444).
    fn tuned_id(&self) -> Option<ChannelId> {
        self.recent
            .last()
            .filter(|id| self.channel(id).is_some())
            .cloned()
    }

    /// Window rows, search hits and the playing channel without fresh now/next that no fetch is already bringing.
    fn rows_to_fetch(&mut self) -> Option<Effect> {
        let (first, count) = self.window;
        let mut ids = self.visible_ids(first as usize, count as usize);
        ids.extend(self.found_ids());
        if let Some(id) = self.tuned_id().filter(|id| !ids.contains(id)) {
            ids.push(id);
        }
        self.start_fetch(ids)
    }

    /// Those of `ids` without fresh now/next that no fetch is already bringing.
    fn start_fetch(&mut self, ids: Vec<ChannelId>) -> Option<Effect> {
        let at = self.at;
        let ids: Vec<ChannelId> = ids
            .into_iter()
            .filter(|id| !self.fetching.rows.contains(id))
            .filter(|id| {
                self.shelf_only.contains(id)
                    || match self.now_next.get(id) {
                        None => true,
                        Some(nn) => match (&nn.now, &nn.next) {
                            (Some(n), _) => n.end <= at,
                            (None, Some(x)) => x.start <= at,
                            (None, None) => false,
                        },
                    }
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        self.fetching.rows.extend(ids.iter().cloned());
        Some(Effect::FetchNowNext(ids))
    }

    /// Asks the host to wake the list when the next running program ends (once per end time).
    fn expiry_wake(&mut self) -> Option<Effect> {
        let at = self.at;
        let end = self
            .now_next
            .values()
            .filter_map(|nn| nn.now.as_ref().map(|p| p.end))
            .filter(|end| *end > at)
            .min()?;
        if self.expiry_armed == Some(end) {
            return None;
        }
        self.expiry_armed = Some(end);
        Some(Effect::WakeAt(end + EXPIRY_SLACK_MS))
    }

    /// One shelf refresh when any shown program has ended.
    fn shelf_to_fetch(&mut self) -> Option<Effect> {
        let at = self.at;
        let expired = self.channels.iter().filter(|c| !c.hidden).any(|c| {
            self.now_next
                .get(&c.id)
                .and_then(|nn| nn.now.as_ref())
                .is_some_and(|p| p.end <= at)
        });
        if expired && !self.fetching.shelf {
            self.fetching.shelf = true;
            Some(Effect::FetchOnNow)
        } else {
            None
        }
    }

    fn entry_effects(&mut self, event: number_entry::Event) -> Vec<Effect> {
        let zap = self.zap_channels();
        let (next, effects) = number_entry::reduce(&self.entry, event, &zap);
        self.entry = next;
        let mut out = Vec::new();
        for e in effects {
            match e {
                number_entry::Effect::Show(_) => {
                    if let NumberEntry::Typing { since, .. } = &self.entry {
                        out.push(Effect::WakeAt(since + number_entry::TIMEOUT_MS));
                    }
                }
                number_entry::Effect::Hide => {}
                number_entry::Effect::Select(id) => out.push(Effect::Tune(id)),
                number_entry::Effect::NoSuchChannel(d) => {
                    // Not in the active group: look over all channels and switch to All.
                    match number_entry::lookup(&self.all_visible(), &d) {
                        Some(id) => {
                            self.group = groups::ALL.to_owned();
                            out.push(Effect::Tune(id));
                        }
                        None => out.push(Effect::NoSuchChannel(d)),
                    }
                }
            }
        }
        out
    }

    fn start_load(&mut self) -> Vec<Effect> {
        if self.phase == Phase::Loading {
            return Vec::new();
        }
        let first = self.phase == Phase::Idle;
        self.phase = Phase::Loading;
        if first {
            vec![Effect::LoadCached, Effect::FetchChannels]
        } else {
            vec![Effect::FetchChannels]
        }
    }

    fn intent(&mut self, intent: ChannelsIntent) -> Vec<Effect> {
        match intent {
            ChannelsIntent::Open => match self.phase {
                Phase::Idle | Phase::Failed(_) => self.start_load(),
                Phase::Loading | Phase::Ready => Vec::new(),
            },
            ChannelsIntent::Visible(false) => {
                self.entry = NumberEntry::Idle;
                Vec::new()
            }
            ChannelsIntent::InUse { on: false, .. } => Vec::new(),
            ChannelsIntent::Visible(true) | ChannelsIntent::InUse { on: true, .. } => {
                match self.phase {
                    Phase::Failed(_) => self.start_load(),
                    _ => Vec::new(),
                }
            }
            ChannelsIntent::Refresh => self.start_load(),
            ChannelsIntent::Group(id) => {
                if kind_of(&id).is_some() {
                    self.group = id;
                }
                Vec::new()
            }
            ChannelsIntent::ToggleFavourite(id) => self.toggle_favourite(&id),
            ChannelsIntent::Hide(id, on) => {
                let Some(c) = self.channels.iter_mut().find(|c| c.id == id) else {
                    return Vec::new();
                };
                c.hidden = on;
                if on {
                    self.hidden.insert(id);
                } else {
                    self.hidden.remove(&id);
                }
                vec![Effect::SaveHidden(self.hidden.iter().cloned().collect())]
            }
            ChannelsIntent::Digit(d, at) => self.entry_effects(number_entry::Event::Digit(d, at)),
            ChannelsIntent::Separator(at) => self.entry_effects(number_entry::Event::Separator(at)),
            ChannelsIntent::PreviousChannel => self
                .prev_channel()
                .map(|c| Effect::Tune(c.id))
                .into_iter()
                .collect(),
            ChannelsIntent::ClearDigits => self.entry_effects(number_entry::Event::Clear),
            ChannelsIntent::Search(q) => {
                self.query = q;
                self.rows_to_fetch().into_iter().collect()
            }
            ChannelsIntent::Found(ids) => self.start_fetch(ids).into_iter().collect(),
            ChannelsIntent::FavouritesFirst(on) => {
                self.favourites_first = on;
                Vec::new()
            }
            ChannelsIntent::Sort(sort) => {
                if self.sort == sort {
                    return Vec::new();
                }
                self.sort = sort;
                vec![Effect::SaveSort(sort)]
            }
            ChannelsIntent::Window { first, count } => {
                self.window = (first, count);
                self.rows_to_fetch().into_iter().collect()
            }
        }
    }

    fn toggle_favourite(&mut self, id: &ChannelId) -> Vec<Effect> {
        let Some(c) = self.channels.iter_mut().find(|c| c.id == *id) else {
            return Vec::new();
        };
        let on = !c.favourite;
        c.favourite = on;
        match self.mode {
            FavouriteMode::Server => match self.pending.get_mut(id) {
                Some(p) => {
                    // One request per channel: remember the wish, send it after the answer.
                    p.then = (on != p.wanted).then_some(on);
                    Vec::new()
                }
                None => {
                    let sent_at = self.at;
                    self.fav_requests += 1;
                    let request = self.fav_requests;
                    self.pending.insert(
                        id.clone(),
                        InFlight {
                            confirmed: !on,
                            wanted: on,
                            then: None,
                            sent_at,
                            request,
                        },
                    );
                    vec![
                        Effect::SetServerFavourite {
                            channel: id.clone(),
                            on,
                            request,
                        },
                        Effect::WakeAt(sent_at + FAVOURITE_DEADLINE_MS),
                    ]
                }
            },
            FavouriteMode::Local => {
                self.local.retain(|x| x != id);
                if on {
                    self.local.push(id.clone());
                }
                vec![Effect::SaveLocalFavourites(self.local.clone())]
            }
        }
    }

    fn set_flag(&mut self, id: &ChannelId, on: bool) {
        if let Some(c) = self.channels.iter_mut().find(|c| c.id == *id) {
            c.favourite = on;
        }
    }

    /// The server answered the request in flight for `id`. An answer with nothing in flight
    /// (it came after the deadline) or for another request id (a stale answer) changes nothing.
    /// `request` is `None` for the deadline, which ends whatever is in flight.
    fn favourite_answer(
        &mut self,
        id: &ChannelId,
        request: Option<u64>,
        accepted: bool,
    ) -> Vec<Effect> {
        if let Some(r) = request
            && self.pending.get(id).is_none_or(|p| p.request != r)
        {
            return Vec::new();
        }
        let Some(p) = self.pending.remove(id) else {
            return Vec::new();
        };
        if !accepted {
            self.set_flag(id, p.confirmed);
            return vec![Effect::FavouriteRolledBack(id.clone())];
        }
        match p.then {
            Some(next) if next != p.wanted => {
                let sent_at = self.at;
                self.fav_requests += 1;
                let request = self.fav_requests;
                self.pending.insert(
                    id.clone(),
                    InFlight {
                        confirmed: p.wanted,
                        wanted: next,
                        then: None,
                        sent_at,
                        request,
                    },
                );
                self.set_flag(id, next);
                vec![
                    Effect::SetServerFavourite {
                        channel: id.clone(),
                        on: next,
                        request,
                    },
                    Effect::WakeAt(sent_at + FAVOURITE_DEADLINE_MS),
                ]
            }
            _ => {
                self.set_flag(id, p.wanted);
                Vec::new()
            }
        }
    }

    /// Requests with no answer after [`FAVOURITE_DEADLINE_MS`] count as refused.
    fn expire_favourites(&mut self) -> Vec<Effect> {
        let at = self.at;
        let late: Vec<ChannelId> = self
            .pending
            .iter()
            .filter(|(_, p)| at - p.sent_at >= FAVOURITE_DEADLINE_MS)
            .map(|(id, _)| id.clone())
            .collect();
        late.iter()
            .flat_map(|id| self.favourite_answer(id, None, false))
            .collect()
    }

    fn input(&mut self, input: ChannelsInput) -> Vec<Effect> {
        match input {
            ChannelsInput::Cached(channels) => {
                // Offline, the fetch can fail before the cache answers: the late cache still shows
                // (as stale rows), but never replaces rows that are already there.
                let waiting = matches!(self.phase, Phase::Loading | Phase::Failed(_));
                if waiting && self.channels.is_empty() {
                    self.adopt(channels);
                }
                Vec::new()
            }
            ChannelsInput::CacheTime(at) => {
                if self.cache_fetched.is_none() {
                    self.cache_fetched = Some(at);
                }
                Vec::new()
            }
            ChannelsInput::Loaded(channels) => {
                self.adopt(channels);
                self.answered = true;
                self.cache_fetched = Some(self.at);
                self.phase = Phase::Ready;
                self.fetching.shelf = true;
                let mut out = vec![Effect::FetchOnNow];
                if self.offline_since.take().is_some() {
                    let until = self.at + BACK_ONLINE_MS;
                    self.back_online_until = Some(until);
                    out.push(Effect::WakeAt(until));
                }
                out.extend(self.rows_to_fetch());
                out
            }
            ChannelsInput::LoadFailed(f) => {
                self.answered = true;
                self.phase = Phase::Failed(f);
                if f == GuideFailure::Offline {
                    self.offline_since.get_or_insert(self.at);
                    self.back_online_until = None;
                } else {
                    self.offline_since = None;
                }
                Vec::new()
            }
            ChannelsInput::NowNext(list) => {
                self.fetching.shelf = false;
                for nn in list {
                    self.fetching.rows.remove(&nn.channel);
                    self.shelf_only.remove(&nn.channel);
                    self.now_next.insert(nn.channel.clone(), nn);
                }
                self.expiry_wake().into_iter().collect()
            }
            ChannelsInput::OnNow(list) => {
                self.fetching.shelf = false;
                for mut nn in list {
                    match self.now_next.get(&nn.channel) {
                        // Same running program: the row's `next` is still right. The shelf knows nothing of the programs
                        // around it, so where they overlap the row's times are the right ones too.
                        Some(old)
                            if old.now.as_ref().map(|p| &p.id)
                                == nn.now.as_ref().map(|p| &p.id)
                                && !self.shelf_only.contains(&nn.channel) =>
                        {
                            nn.next = old.next.clone();
                            if let (Some(now), Some(was)) = (&mut nn.now, &old.now) {
                                now.start = was.start;
                                if let Some(next) = &nn.next {
                                    now.end = now.end.min(next.start);
                                }
                            }
                        }
                        _ => {
                            self.shelf_only.insert(nn.channel.clone());
                        }
                    }
                    self.now_next.insert(nn.channel.clone(), nn);
                }
                self.expiry_wake().into_iter().collect()
            }
            ChannelsInput::NowNextFailed => {
                self.fetching = Fetching::default();
                Vec::new()
            }
            ChannelsInput::Clock(now) => {
                self.at = now;
                if self.back_online_until.is_some_and(|until| until <= now) {
                    self.back_online_until = None;
                }
                let mut out = self.expire_favourites();
                out.extend(self.entry_effects(number_entry::Event::Tick(now)));
                out.extend(self.shelf_to_fetch());
                out.extend(self.rows_to_fetch());
                out.extend(self.expiry_wake());
                out
            }
            ChannelsInput::FavouriteConfirmed(id, r) => self.favourite_answer(&id, Some(r), true),
            ChannelsInput::FavouriteRejected(id, r) => self.favourite_answer(&id, Some(r), false),
            ChannelsInput::Tuned(id) => {
                self.watched.retain(|x| *x != id);
                self.watched.insert(0, id.clone());
                self.watched.truncate(RECENT_LIMIT);
                let recent = std::mem::replace(&mut self.recent, Recent::Nothing);
                self.recent = recent.tuned(id);
                let playing = self.tuned_id().into_iter().collect();
                self.start_fetch(playing).into_iter().collect()
            }
        }
    }
}

/// The one reducer: the next state and what the host must do.
pub fn reduce(mut state: ChannelsState, msg: Msg) -> (ChannelsState, Vec<Effect>) {
    let effects = match msg {
        Msg::Intent(i) => state.intent(i),
        Msg::Input(i) => state.input(i),
    };
    (state, effects)
}

/// What a shell reads; compared before and after a message to find the parts that moved.
#[derive(PartialEq)]
struct Snapshot {
    rows: Vec<ChannelRow>,
    hits: SearchHits,
    found: Vec<ChannelRow>,
    playing: Option<ChannelRow>,
    shelf: Vec<OnNowCard>,
    view: ListView,
    hidden: Vec<ChannelCard>,
    groups: Vec<ChannelGroup>,
    entry: EntryPart,
}

fn snapshot(s: &ChannelsState) -> Snapshot {
    Snapshot {
        rows: s.rows(0, u32::MAX),
        hits: s.search_hits(),
        found: s.search_rows(),
        playing: s.tuned_id().and_then(|id| s.row_of(&id)),
        shelf: s.on_now(),
        view: s.view(),
        hidden: s.hidden_channels(),
        groups: s.groups(),
        entry: s.entry(),
    }
}

struct Live<S> {
    state: ChannelsState,
    store: S,
}

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// The channels are fetched again when the last load is this old.
pub const REFRESH_AFTER_MS: i64 = 5 * 60_000;
/// How many of the best channel hits of a search get their now/next.
const SEARCH_FETCH: usize = 25;
/// How far behind and ahead of now the now/next fetch looks.
const NOW_NEXT_BEHIND_MS: i64 = 3 * 3_600_000;
const NOW_NEXT_AHEAD_MS: i64 = 6 * 3_600_000;

/// The provider calls the list needs, without the provider's type (its futures are not object safe).
trait Source: Send + Sync {
    fn channels(&self) -> BoxFuture<Result<Vec<Channel>, GuideFailure>>;
    fn programs(
        &self,
        ids: Vec<ChannelId>,
        from: UtcMs,
        to: UtcMs,
    ) -> BoxFuture<Result<Vec<Program>, GuideFailure>>;
    fn on_now(&self, limit: u32) -> BoxFuture<Result<Vec<Program>, GuideFailure>>;
    /// Writes one favourite; `true` when the server accepted it.
    fn set_favourite(&self, id: ChannelId, on: bool) -> BoxFuture<bool>;
}

struct ProviderSource<P>(Arc<P>);

impl<P: LiveTvProvider + 'static> Source for ProviderSource<P> {
    fn channels(&self) -> BoxFuture<Result<Vec<Channel>, GuideFailure>> {
        let p = Arc::clone(&self.0);
        Box::pin(async move { p.all_channels().await })
    }
    fn programs(
        &self,
        ids: Vec<ChannelId>,
        from: UtcMs,
        to: UtcMs,
    ) -> BoxFuture<Result<Vec<Program>, GuideFailure>> {
        let p = Arc::clone(&self.0);
        Box::pin(async move { p.programs(&ids, from, to, 0).await })
    }
    fn on_now(&self, limit: u32) -> BoxFuture<Result<Vec<Program>, GuideFailure>> {
        let p = Arc::clone(&self.0);
        Box::pin(async move { p.on_now(limit).await })
    }
    fn set_favourite(&self, id: ChannelId, on: bool) -> BoxFuture<bool> {
        let p = Arc::clone(&self.0);
        Box::pin(async move { p.set_favourite(&id, on).await.is_ok() })
    }
}

/// How the core itself runs the provider calls: the favourite write, and (after
/// [`ChannelsVm::with_loading`]) the channel load, now/next and the refresh timer.
struct Runner {
    spawner: Arc<dyn Spawner>,
    clock: Arc<dyn Clock>,
    source: Arc<dyn Source>,
    loader: Option<Loader>,
    /// The stored channel list (cold start without a network).
    cache: Option<(EpgCache, Scope)>,
}

/// The state of a list that loads itself.
struct Loader {
    sleeper: Arc<dyn Sleeper>,
    /// The id of the newest channel load; an answer for an older id is dropped.
    request: AtomicU64,
    ticking: AtomicBool,
    /// The places that show the list; `None` until one was named, then the list counts as in sight.
    places: Mutex<Option<BTreeSet<String>>>,
    /// Host time (UTC ms) the newest load started; 0 before the first one.
    loaded_at: AtomicI64,
    /// Set when the host runs the fetches ([`ChannelsVm::with_refresh_timer`]): the timer hands it the effects.
    host: Option<TimerHost>,
}

/// The place [`ChannelsIntent::Visible`] stands for.
const PAGE: &str = "";

impl Loader {
    fn use_by(&self, place: &str, on: bool) {
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let places = places.get_or_insert_default();
        if on {
            places.insert(place.to_owned());
        } else {
            places.remove(place);
        }
    }

    fn in_sight(&self) -> bool {
        self.places
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(|p| !p.is_empty())
    }
}

/// Takes the effects the refresh timer leaves for a host that runs the fetches itself.
pub type TimerHost = Arc<dyn Fn(Vec<Effect>) + Send + Sync>;

impl Runner {
    /// The core runs the channel load and now/next itself (not a host that only takes the timer).
    fn loads(&self) -> bool {
        self.loader.as_ref().is_some_and(|l| l.host.is_none())
    }

    fn now_ms(&self) -> UtcMs {
        (self.clock.now() * 1000.0) as UtcMs
    }
}

/// Stores what an [`Effect::is_save`] effect holds.
pub type Keeper = Arc<dyn Fn(&Effect) + Send + Sync>;

struct Inner<S> {
    keeper: Option<Keeper>,
    live: Mutex<Live<S>>,
    bell: Arc<Bell>,
    runner: Option<Runner>,
    /// Effects of answers that came in the background, for [`ChannelsVm::take_events`].
    events: Mutex<Vec<Effect>>,
}

impl<S: FavouriteStore + Send + 'static> Inner<S> {
    fn lock(&self) -> MutexGuard<'_, Live<S>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(self: &Arc<Self>, msg: Msg) -> Vec<Effect> {
        let (effects, moved) = self.step(msg);
        self.ring(&moved);
        self.run_writes(self.keep(effects))
    }

    /// Hands what has to be stored to the keeper; the rest stays.
    fn keep(&self, mut effects: Vec<Effect>) -> Vec<Effect> {
        if let Some(keeper) = &self.keeper {
            effects.retain(|e| {
                if e.is_save() {
                    keeper(e);
                }
                !e.is_save()
            });
        }
        effects
    }

    fn ring(&self, moved: &[usize]) {
        if !moved.is_empty() {
            self.bell.bump(moved);
        }
    }

    /// Applies the message; returns the effects and the parts that moved, the bell is still to ring.
    fn step(&self, msg: Msg) -> (Vec<Effect>, Vec<usize>) {
        let mut live = self.lock();
        let before = snapshot(&live.state);
        let (state, effects) = reduce(live.state.clone(), msg);
        // The search finds channels outside the chosen group, the group's own rows do not show those.
        let listed = live.state.channels != state.channels || live.state.now_next != state.now_next;
        let answered = live.state.answered != state.answered;
        live.state = state;
        for e in &effects {
            if let Effect::SaveLocalFavourites(ids) = e {
                let at = live.state.at;
                for old in live.store.all() {
                    if !ids.contains(&old.channel) {
                        live.store.remove(&old.channel);
                    }
                }
                for id in ids {
                    live.store.add(id.clone(), at);
                }
            }
        }
        let after = snapshot(&live.state);
        let mut moved = Vec::new();
        if before.rows != after.rows
            || before.hits != after.hits
            || before.found != after.found
            || before.playing != after.playing
            || before.shelf != after.shelf
            || listed
        {
            moved.push(0);
        }
        if before.view != after.view || before.hidden != after.hidden || answered {
            moved.push(1);
        }
        if before.groups != after.groups {
            moved.push(2);
        }
        if before.entry != after.entry {
            moved.push(3);
        }
        drop(live);
        (effects, moved)
    }

    /// Applies an answer that came in the background; what it leaves for the shell is kept for
    /// [`ChannelsVm::take_events`]. The bell rings after that, so a shell woken by it finds them; words for the user
    /// always ring, also when no part moved.
    fn feed(self: &Arc<Self>, input: ChannelsInput) {
        let (effects, mut moved) = self.step(Msg::Input(input));
        let events = self.run_writes(self.keep(effects));
        if moved.is_empty() && events.iter().any(|e| e.hint().is_some()) {
            moved.push(0);
        }
        if !events.is_empty() {
            self.events
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(events);
        }
        self.ring(&moved);
    }

    fn feed_weak(weak: &Weak<Self>, input: ChannelsInput) {
        if let Some(this) = weak.upgrade() {
            this.feed(input);
        }
    }

    /// Runs the provider calls itself when it has a provider (the favourite write; with a loader
    /// also the channel load and now/next); returns the rest for the shell.
    fn run_writes(self: &Arc<Self>, effects: Vec<Effect>) -> Vec<Effect> {
        let Some(runner) = &self.runner else {
            return effects;
        };
        let mut rest = Vec::new();
        for e in effects {
            match e {
                Effect::SetServerFavourite {
                    channel,
                    on,
                    request,
                } => {
                    let write = runner.source.set_favourite(channel.clone(), on);
                    let weak = Arc::downgrade(self);
                    runner.spawner.spawn(Box::pin(async move {
                        let input = if write.await {
                            ChannelsInput::FavouriteConfirmed(channel, request)
                        } else {
                            ChannelsInput::FavouriteRejected(channel, request)
                        };
                        Self::feed_weak(&weak, input);
                    }));
                }
                Effect::LoadCached if runner.cache.is_some() => {
                    if let Some((cache, scope)) = runner.cache.clone() {
                        let weak = Arc::downgrade(self);
                        runner.spawner.spawn(Box::pin(async move {
                            let channels = cache.channels(&scope);
                            if channels.is_empty() {
                                return;
                            }
                            if let Some(secs) = cache.channels_fetched(&scope) {
                                Self::feed_weak(
                                    &weak,
                                    ChannelsInput::CacheTime((secs * 1000.0) as UtcMs),
                                );
                            }
                            Self::feed_weak(&weak, ChannelsInput::Cached(channels));
                        }));
                    }
                }
                Effect::FetchChannels if runner.loads() => self.load(runner),
                Effect::FetchChannels => {
                    if let Some(l) = &runner.loader {
                        l.loaded_at.store(runner.now_ms(), Ordering::SeqCst);
                    }
                    rest.push(Effect::FetchChannels);
                }
                Effect::FetchNowNext(ids) if runner.loads() => {
                    let now = runner.now_ms();
                    let fetch = runner.source.programs(
                        ids.clone(),
                        now - NOW_NEXT_BEHIND_MS,
                        now + NOW_NEXT_AHEAD_MS,
                    );
                    let weak = Arc::downgrade(self);
                    runner.spawner.spawn(Box::pin(async move {
                        let input = match fetch.await {
                            Ok(programs) => ChannelsInput::NowNext(
                                ids.iter().map(|id| now_next(id, &programs, now)).collect(),
                            ),
                            Err(_) => ChannelsInput::NowNextFailed,
                        };
                        Self::feed_weak(&weak, input);
                    }));
                }
                Effect::FetchOnNow if runner.loads() => {
                    let now = runner.now_ms();
                    let fetch = runner
                        .source
                        .on_now(u32::try_from(SHELF_LIMIT * 2).unwrap_or(40));
                    let weak = Arc::downgrade(self);
                    runner.spawner.spawn(Box::pin(async move {
                        let input = match fetch.await {
                            Ok(programs) => {
                                let mut ids: Vec<ChannelId> =
                                    programs.iter().map(|p| p.channel.clone()).collect();
                                ids.sort();
                                ids.dedup();
                                ChannelsInput::OnNow(
                                    ids.iter().map(|id| now_next(id, &programs, now)).collect(),
                                )
                            }
                            Err(_) => ChannelsInput::NowNextFailed,
                        };
                        Self::feed_weak(&weak, input);
                    }));
                }
                other => rest.push(other),
            }
        }
        rest
    }

    /// Starts a channel load with a new request id; the answer is checked against the id, so a
    /// load that has been replaced never lands.
    fn load(self: &Arc<Self>, runner: &Runner) {
        let Some(loader) = &runner.loader else { return };
        let id = loader.request.fetch_add(1, Ordering::SeqCst) + 1;
        loader.loaded_at.store(runner.now_ms(), Ordering::SeqCst);
        let source = Arc::clone(&runner.source);
        let weak = Arc::downgrade(self);
        runner.spawner.spawn(Box::pin(async move {
            let current = |weak: &Weak<Self>| {
                weak.upgrade().is_some_and(|t| {
                    t.runner
                        .as_ref()
                        .and_then(|r| r.loader.as_ref())
                        .is_some_and(|l| l.request.load(Ordering::SeqCst) == id)
                })
            };
            let answer = source.channels().await;
            if !current(&weak) {
                return;
            }
            let input = match answer {
                Ok(list) => ChannelsInput::Loaded(list),
                Err(f) => ChannelsInput::LoadFailed(f),
            };
            Self::feed_weak(&weak, input);
        }));
    }

    /// One intent of the user. With a provider the core stamps the clock first where the time
    /// matters (a favourite deadline, the start of a list), and with a loader it also keeps the
    /// refresh timer running while the list is visible.
    fn intent(self: &Arc<Self>, intent: ChannelsIntent) -> Vec<Effect> {
        let Some(runner) = &self.runner else {
            return self.run(Msg::Intent(intent));
        };
        let mut out = Vec::new();
        let loader = runner.loader.as_ref();
        match &intent {
            ChannelsIntent::Visible(on) => {
                if let Some(l) = loader {
                    l.use_by(PAGE, *on);
                }
            }
            ChannelsIntent::InUse { place, on } => {
                if let Some(l) = loader {
                    l.use_by(place, *on);
                }
            }
            ChannelsIntent::Open if runner.loads() => {
                out.extend(self.run(Msg::Input(ChannelsInput::Clock(runner.now_ms()))));
            }
            // The deadline counts from the real time of the send.
            ChannelsIntent::ToggleFavourite(_) => {
                out.extend(self.run(Msg::Input(ChannelsInput::Clock(runner.now_ms()))));
            }
            _ => {}
        }
        // A refresh asked for while a load runs starts a newer load: its id wins.
        let reload = runner.loads()
            && intent == ChannelsIntent::Refresh
            && self.lock().state.phase == Phase::Loading;
        out.extend(self.run(Msg::Intent(intent)));
        if reload {
            self.load(runner);
        }
        if let Some(l) = loader
            && l.in_sight()
        {
            self.start_timer(runner);
        }
        out
    }

    /// The timer of the full minutes: moves the state's clock and starts the refresh when the data is old.
    fn start_timer(self: &Arc<Self>, runner: &Runner) {
        let Some(loader) = &runner.loader else { return };
        if loader.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(self);
        let sleeper = Arc::clone(&loader.sleeper);
        runner.spawner.spawn(Box::pin(async move {
            loop {
                let Some(wait) = weak.upgrade().and_then(|this| {
                    let runner = this.runner.as_ref()?;
                    Some(crate::guide_vm::seconds_to_next_minute(runner.now_ms()))
                }) else {
                    return;
                };
                sleeper.sleep(wait).await;
                let Some(this) = weak.upgrade() else { return };
                let Some(runner) = &this.runner else { return };
                let Some(loader) = &runner.loader else { return };
                let now = runner.now_ms();
                match &loader.host {
                    Some(host) => host(this.run(Msg::Input(ChannelsInput::Clock(now)))),
                    None => this.feed(ChannelsInput::Clock(now)),
                }
                let loaded_at = loader.loaded_at.load(Ordering::SeqCst);
                // Nothing to renew while nobody has opened the list.
                let old = loaded_at != 0 && now - loaded_at >= REFRESH_AFTER_MS;
                if old && loader.in_sight() {
                    let events = this.intent(ChannelsIntent::Refresh);
                    if let Some(host) = &loader.host {
                        host(events);
                    } else if !events.is_empty() {
                        this.events
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend(events);
                    }
                }
            }
        }));
    }
}

/// The channel list a shell holds: the state, the favourite store and a version that moves when a
/// part (see [`channels_part`]) changes.
pub struct ChannelsVm<S> {
    inner: Arc<Inner<S>>,
}

impl<S: FavouriteStore + Send + 'static> ChannelsVm<S> {
    /// A VM over a favourite store; the store's favourites are restored in
    /// [`FavouriteMode::Local`].
    pub fn new(store: S, mode: FavouriteMode) -> Self {
        Self::with_hidden(store, mode, Vec::new())
    }

    /// Labels in this language instead of the process-wide one.
    #[must_use]
    pub fn with_locale(self, locale: Locale) -> Self {
        let mut live = self.inner.lock();
        live.state = live.state.clone().with_locale(locale);
        drop(live);
        self
    }

    /// Like [`new`](Self::new) with the persisted hidden channels (setting `liveVersteckt`, `swiftly_settings::keys::LIVE_VERSTECKT`).
    pub fn with_hidden(store: S, mode: FavouriteMode, hidden: Vec<ChannelId>) -> Self {
        let favourites = store.all().into_iter().map(|f| f.channel).collect();
        Self {
            inner: Arc::new(Inner {
                keeper: None,
                live: Mutex::new(Live {
                    state: ChannelsState::restore(mode, favourites, hidden),
                    store,
                }),
                bell: Bell::new(),
                runner: None,
                events: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Everything that has to be stored goes to `keeper`, whoever sent the intent, and no longer comes back from
    /// [`Self::send`], [`Self::apply`] or [`Self::take_events`]: a caller cannot drop it. Call before the first message.
    #[must_use]
    pub fn with_keeper(mut self, keeper: Keeper) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.keeper = Some(keeper);
        }
        self
    }

    /// The core writes server favourites itself through `provider` on `spawner` and feeds the
    /// answer back; [`Effect::SetServerFavourite`] never reaches the shell. `clock` stamps the
    /// request so its 15 s deadline counts from the real send time. Call before the first message.
    #[must_use]
    pub fn with_provider<P: LiveTvProvider + 'static>(
        mut self,
        provider: Arc<P>,
        spawner: Arc<dyn Spawner>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            // The state's clock starts at 0 and only a `Clock` input moves it; a host that ticks
            // once a minute would show every program as "not started yet" until its first tick.
            let now = (clock.now() * 1000.0) as UtcMs;
            inner
                .live
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .state
                .at = now;
            // The state's clock starts at 0 and only a `Clock` input moves it; a host that ticks
            // once a minute would show every program as "not started yet" until its first tick.
            inner
                .live
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .state
                .at = (clock.now() * 1000.0) as UtcMs;
            inner.runner = Some(Runner {
                spawner,
                clock,
                source: Arc::new(ProviderSource(provider)),
                loader: None,
                cache: None,
            });
        }
        self
    }

    /// The core also loads the channels itself through the provider of
    /// [`with_provider`](Self::with_provider): every page on [`ChannelsIntent::Open`] and
    /// [`ChannelsIntent::Refresh`] (a load that has been replaced never lands), again every
    /// [`REFRESH_AFTER_MS`] while the list is visible (a 60 s timer on `sleeper`), and now/next for
    /// the rows on screen and the on-now shelf. [`Effect::FetchChannels`], [`Effect::FetchNowNext`]
    /// and [`Effect::FetchOnNow`] then never reach the shell; the shell-fed inputs keep working.
    /// Does nothing without a provider. Call before the first message.
    #[must_use]
    pub fn with_loading(self, sleeper: Arc<dyn Sleeper>) -> Self {
        self.with_loader(sleeper, None)
    }

    /// Only the timer of [`with_loading`](Self::with_loading), for a host that runs the fetches itself: once a
    /// minute the clock moves, and [`REFRESH_AFTER_MS`] after the last load the list asks again while it is
    /// visible. What has to be fetched for it goes to `host`. Does nothing without a provider. Call before the
    /// first message.
    #[must_use]
    pub fn with_refresh_timer(self, sleeper: Arc<dyn Sleeper>, host: TimerHost) -> Self {
        self.with_loader(sleeper, Some(host))
    }

    fn with_loader(mut self, sleeper: Arc<dyn Sleeper>, host: Option<TimerHost>) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner)
            && let Some(runner) = &mut inner.runner
        {
            runner.loader = Some(Loader {
                sleeper,
                request: AtomicU64::new(0),
                ticking: AtomicBool::new(false),
                places: Mutex::new(None),
                loaded_at: AtomicI64::new(0),
                host,
            });
        }
        self
    }

    /// The core reads the stored channel list of `scope` itself when the list opens
    /// ([`Effect::LoadCached`] never reaches the shell): a failed first load then shows the stored
    /// rows as stale or offline, with their fetch time. Does nothing without a provider. Call
    /// before the first message.
    #[must_use]
    pub fn with_cache(mut self, cache: EpgCache, scope: Scope) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner)
            && let Some(runner) = &mut inner.runner
        {
            runner.cache = Some((cache, scope));
        }
        self
    }

    /// The effects that came out of background answers (a refused favourite rolled back:
    /// [`Effect::FavouriteRolledBack`]); each is returned once.
    pub fn take_events(&self) -> Vec<Effect> {
        std::mem::take(
            &mut *self
                .inner
                .events
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Rings the bell for effects a host queued itself after [`Self::apply`], so the shell comes and takes them.
    pub fn announce(&self) {
        self.inner.ring(&[0]);
    }

    /// Applies an intent of the user.
    pub fn send(&self, intent: ChannelsIntent) -> Vec<Effect> {
        self.inner.intent(intent)
    }

    /// Applies what the host reports.
    pub fn apply(&self, input: ChannelsInput) -> Vec<Effect> {
        self.inner.run(Msg::Input(input))
    }

    /// The version; moves whenever a part changes.
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// Resolves when the version moves past `seen`; [`crate::Change::parts`] holds [`channels_part`] bits.
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// A copy of the state for the queries ([`ChannelsState::rows`] and the others).
    pub fn state(&self) -> ChannelsState {
        self.inner.lock().state.clone()
    }

    /// A search of its own over the whole list, beside the one the list shows (the search page of the desktop): a copy of the
    /// state with `word` as its query, for [`ChannelsState::search_rows`] and [`ChannelsState::search_hits`]. The best hits get
    /// their now/next like those of the list's search; the version moves when it is there.
    pub fn find(&self, word: &str) -> ChannelsState {
        let mut state = self.state();
        word.clone_into(&mut state.query);
        let found = state.found_ids();
        if !found.is_empty() {
            let left = self.send(ChannelsIntent::Found(found));
            self.inner
                .events
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(left);
        }
        state
    }

    /// Reads the favourite store.
    pub fn with_store<R>(&self, f: impl FnOnce(&S) -> R) -> R {
        f(&self.inner.lock().store)
    }
}

/// What the guide reads of the channel list: one state for the chips, the order, the hidden set
/// and the search, so a chip switched in the list shows in the guide and the other way round.
pub trait ChannelList: Send + Sync {
    /// A copy of the list state.
    fn snapshot(&self) -> ChannelsState;
    /// The channel ids the list shows, in display order (see [`ChannelsState::zap_order`]).
    fn zap_order(&self) -> Vec<ChannelId> {
        self.snapshot().zap_order()
    }
    /// Applies an intent to the list.
    fn send_intent(&self, intent: ChannelsIntent) -> Vec<Effect>;
}

impl<S: FavouriteStore + Send + 'static> ChannelList for ChannelsVm<S> {
    fn snapshot(&self) -> ChannelsState {
        self.state()
    }
    fn zap_order(&self) -> Vec<ChannelId> {
        self.inner.lock().state.zap_order()
    }
    fn send_intent(&self, intent: ChannelsIntent) -> Vec<Effect> {
        self.send(intent)
    }
}
