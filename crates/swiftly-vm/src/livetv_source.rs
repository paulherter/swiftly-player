//! One server's Live TV for the view models: [`LiveSource`] implements [`LiveTvProvider`] over the
//! Jellyfin/Emby and Plex client calls and keeps the guide in the [`EpgCache`].
//!
//! The cache rules (CORE-PLAN section 3):
//! * every refresh takes a new generation ([`EpgCache::begin_refresh`]) and hands the ticket back with
//!   each write, so an older answer cannot overwrite a newer one;
//! * the channel list is written BEFORE any program: the cache evicts programs of channels that are
//!   not in the channel table (`NOT IN`), so programs written first would be the first to go;
//! * a read is served from the cache while every 30-minute slot of the window is fresh (15 minutes);
//!   otherwise the guide is fetched, stored and read back, and a failed fetch still answers from the
//!   cache (stale, with the failure named);
//! * an empty channel list never reaches the server (`channelIds=` empty would ask for every
//!   channel's programs).

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::stream::{self, StreamExt};
use swiftly_cache::{EpgCache, EpgTicket, PutOutcome, Scope};
use swiftly_engine_client::EngineClient;
use swiftly_jellyfin::{JellyfinClient, ServerKind};
use swiftly_livetv::provider::every_page_after;
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, CloseVia, EndFailure, FavOrigin,
    GuideFailure, GuideScope, HolderCandidate, LiveStreamHandle, LiveTvProvider, PAGE_SIZE, Page,
    Program, ProgramId, ServerFamily, SessionIds, TuneFailure, TuneRef, UtcMs,
};
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_playback::endpoints::PlaybackEndpoints;
use swiftly_plex::livetv::{PlexLiveTv, apply_grid_names};
use swiftly_plex::{PlexClient, PlexError};

use crate::host::{Clock, Shared};

/// How many pages of the channel list are on their way at once: a long list on a slow server without flooding it.
const PAGES_AT_ONCE: usize = 4;
/// Most channel pages one list walks (a guard against a server that reports an absurd total).
const MAX_PAGES: usize = 200;

/// One fetch of the whole channel list: `None` until it answered. Who holds the lock fetches, the others wait for it; a
/// fetch that is dropped half way leaves `None`, and the next one in line fetches.
type ListFetch = futures_util::lock::Mutex<Option<Result<Vec<Channel>, GuideFailure>>>;

/// What every source shares: the clock, the guide cache (if the host has one) and the account scope.
#[derive(Clone)]
pub struct LiveCommon {
    clock: Arc<dyn Clock>,
    epg: Option<EpgCache>,
    scope: Scope,
    closed: Arc<ClosedStreams>,
    /// Whether the signed-in user is an administrator (A14): only then may the other stream be ended. `None`: nobody
    /// said so yet, the server is asked when a tuner is busy.
    admin: Arc<Mutex<Option<bool>>>,
    /// Plex: the signed-in account id, so its own other players are no candidates.
    own_user: Option<String>,
    /// The channel list that is on its way (F-42): the channel rows and the guide open together and share it.
    list_fetch: Arc<Mutex<Option<Arc<ListFetch>>>>,
}

/// How many closed handles are remembered (a zap closes one per channel change).
const CLOSED_MEMORY: usize = 256;

/// The handles that were closed, so a second close of the same open sends nothing.
#[derive(Default)]
struct ClosedStreams {
    ids: Mutex<VecDeque<String>>,
}

impl ClosedStreams {
    /// Remembers `close`; `false` when it was closed before. The oldest entry makes room at the bound.
    fn mark(&self, close: &CloseRef) -> bool {
        let id = match close {
            // The server gives every open of one channel the same live stream id (it counts consumers); the play
            // session is what tells two opens apart. Keyed by the id alone, the second open of a channel was never closed.
            CloseRef::Jellyfin {
                live_stream_id,
                play_session_id,
                ..
            } => format!("jf:{live_stream_id}:{play_session_id}"),
            CloseRef::Plex { transcode_uuid, .. } => format!("plex:{transcode_uuid}"),
            CloseRef::Engine { stream_id } => format!("engine:{stream_id}"),
        };
        let mut ids = locked(&self.ids);
        if ids.contains(&id) {
            return false;
        }
        if ids.len() >= CLOSED_MEMORY {
            ids.pop_front();
        }
        ids.push_back(id);
        true
    }
}

impl LiveCommon {
    /// `epg: None` fetches without storing (a host without a cache).
    pub fn new(clock: Arc<dyn Clock>, epg: Option<EpgCache>, scope: Scope) -> Self {
        Self {
            clock,
            epg,
            scope,
            closed: Arc::default(),
            admin: Arc::default(),
            own_user: None,
            list_fetch: Arc::default(),
        }
    }

    /// Whether the signed-in user is a server administrator. Default: not known, the server is asked.
    #[must_use]
    pub fn with_admin(self, admin: bool) -> Self {
        *locked(&self.admin) = Some(admin);
        self
    }

    /// Plex: the signed-in account's id.
    #[must_use]
    pub fn with_own_user(mut self, id: Option<String>) -> Self {
        self.own_user = id;
        self
    }

    fn known_admin(&self) -> Option<bool> {
        *locked(&self.admin)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn now_ms(&self) -> UtcMs {
        (self.clock.now() * 1000.0) as UtcMs
    }
}

/// A Jellyfin or Emby server.
pub struct JellyfinLive<T: HttpTransport + 'static> {
    client: Arc<JellyfinClient<Shared<T>>>,
    /// The device profile sent with an open, as JSON.
    profile: serde_json::Value,
    max_streaming_bitrate: i64,
    common: LiveCommon,
}

/// A Plex server. The DVR (`PlexLiveTv`) is read once and kept; the channel list too, because
/// Plex has no paging and the core pages it locally.
pub struct PlexLive<T: HttpTransport + 'static> {
    client: Arc<PlexClient<Shared<T>>>,
    tv: Mutex<Option<PlexLiveTv>>,
    list: Mutex<Option<Vec<Channel>>>,
    common: LiveCommon,
}

/// A Swiftly Engine, over its own v1 Live TV API. The channel list is read once and kept (the
/// core pages it locally, like Plex), and favourites are written into it as they change.
pub struct EngineLive<T: HttpTransport + 'static> {
    client: Arc<EngineClient<Shared<T>>>,
    /// The Jellyfin Live TV of the same account, used while the Engine does not list `livetv`.
    fallback: Box<LiveSource<T>>,
    /// `Some(true)`: the Engine lists `livetv` (asked once); `None`: not asked yet.
    v1: Mutex<Option<bool>>,
    list: Mutex<Option<Vec<Channel>>>,
    common: LiveCommon,
}

/// The Live TV of the signed-in server.
pub enum LiveSource<T: HttpTransport + 'static> {
    /// Jellyfin or Emby.
    Jellyfin(JellyfinLive<T>),
    /// Plex.
    Plex(PlexLive<T>),
    /// A Swiftly Engine (v1).
    Engine(EngineLive<T>),
}

/// What a guide read answers.
#[derive(Debug, Clone, PartialEq)]
pub struct GuideRead {
    /// The programs of the window, by channel then start.
    pub programs: Vec<Program>,
    /// Nothing was fetched for this answer (all slots fresh) or the fetch failed and the cache answered.
    pub from_cache: bool,
    /// Why the fetch failed, when it did.
    pub failure: Option<GuideFailure>,
}

/// A guide fetch: the programs, and whether the cache took all of them.
struct Fetched {
    programs: Vec<Program>,
    stored: bool,
}

fn locked<V>(m: &Mutex<V>) -> std::sync::MutexGuard<'_, V> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: HttpTransport + 'static> LiveSource<T> {
    /// A source over a signed-in Jellyfin or Emby client.
    pub fn jellyfin(
        client: Arc<JellyfinClient<Shared<T>>>,
        profile: serde_json::Value,
        max_streaming_bitrate: i64,
        common: LiveCommon,
    ) -> Self {
        Self::Jellyfin(JellyfinLive {
            client,
            profile,
            max_streaming_bitrate,
            common,
        })
    }

    /// A source over a Plex client.
    pub fn plex(client: Arc<PlexClient<Shared<T>>>, common: LiveCommon) -> Self {
        Self::Plex(PlexLive {
            client,
            tv: Mutex::new(None),
            list: Mutex::new(None),
            common,
        })
    }

    /// A source over the v1 client of a Swiftly Engine account.
    pub fn engine(
        client: Arc<EngineClient<Shared<T>>>,
        fallback: LiveSource<T>,
        common: LiveCommon,
    ) -> Self {
        Self::Engine(EngineLive {
            client,
            fallback: Box::new(fallback),
            v1: Mutex::new(None),
            list: Mutex::new(None),
            common,
        })
    }

    /// The source that answers now: an Engine that does not list `livetv` in `/system` features
    /// (or has not been asked yet) answers through its Jellyfin Live TV, as before.
    fn current(&self) -> &Self {
        match self {
            Self::Engine(e) if *locked(&e.v1) != Some(true) => &e.fallback,
            _ => self,
        }
    }

    /// [`Self::current`] after asking the Engine once. A failed question is not remembered.
    async fn resolved(&self) -> &Self {
        if let Self::Engine(e) = self {
            let known = *locked(&e.v1);
            if known.is_none()
                && let Ok(system) = e.client.system().await
            {
                *locked(&e.v1) = Some(swiftly_engine_client::livetv::lists_live_tv(&system));
            }
        }
        self.current()
    }

    /// The same source with the admin state of the signed-in user (A14).
    #[must_use]
    pub fn with_admin(self, admin: bool) -> Self {
        self.set_admin(admin);
        self
    }

    /// Sets the admin state on a source that is already shared (Plex: the owner flag of the server
    /// resource, known after the source was built).
    pub fn set_admin(&self, admin: bool) {
        *locked(&self.common().admin) = Some(admin);
    }

    /// Reads the admin state from the server: Jellyfin and Emby `Policy.IsAdministrator` of the
    /// signed-in user. Plex has no such call on the server: the host may pass the owner flag of the
    /// server resource through [`Self::with_admin`], else the session list tells (see `candidates`).
    /// No host has to call it: a busy tuner asks by itself while the state is not known.
    pub async fn refresh_admin(&self) {
        if let Self::Jellyfin(j) = self.resolved().await {
            let gift = PlaybackEndpoints::account_defaults(&*j.client).await;
            if let Some(admin) = gift.and_then(|g| g.is_administrator) {
                self.set_admin(admin);
            }
        }
    }

    /// The Plex account id, see [`LiveCommon::with_own_user`].
    #[must_use]
    pub fn with_own_user(mut self, id: Option<String>) -> Self {
        match &mut self {
            Self::Jellyfin(j) => j.common.own_user = id,
            Self::Plex(p) => p.common.own_user = id,
            Self::Engine(e) => e.common.own_user = id,
        }
        self
    }

    /// A busy tuner may be ended by an administrator when some other viewer's live session
    /// exists to end. A non-admin sends no request at all.
    async fn can_end(&self, failure: TuneFailure) -> TuneFailure {
        match failure {
            TuneFailure::TunerBusy { holder, .. } => TuneFailure::TunerBusy {
                holder,
                can_end: !self.candidates().await.is_empty(),
            },
            other => other,
        }
    }

    async fn candidates(&self) -> Vec<HolderCandidate> {
        if !self.may_be_admin().await {
            return Vec::new();
        }
        match self.resolved().await {
            // The Engine has no tuners: a stream is never held against another viewer.
            Self::Engine(_) => Vec::new(),
            Self::Jellyfin(j) => j
                .client
                .livetv_holder_candidates()
                .await
                .unwrap_or_default(),
            Self::Plex(p) => {
                let list = p
                    .client
                    .live_holder_candidates(p.common.own_user.as_deref())
                    .await;
                // Only the owner may read the list, so its answer is the owner flag nobody passed.
                if self.common().known_admin().is_none() {
                    match &list {
                        Ok(_) => self.set_admin(true),
                        Err(PlexError::Request(ErrorKind::Http {
                            status: 401 | 403, ..
                        })) => self.set_admin(false),
                        // No answer to this question: the next busy tuner asks again.
                        Err(_) => {}
                    }
                }
                list.unwrap_or_default()
            }
        }
    }

    /// The admin state, asked for once when nobody passed it. Plex stays open here: its session list answers.
    async fn may_be_admin(&self) -> bool {
        if self.common().known_admin().is_none() {
            self.refresh_admin().await;
        }
        self.common()
            .known_admin()
            .unwrap_or(matches!(self, Self::Plex(_)))
    }

    fn common(&self) -> &LiveCommon {
        match self {
            Self::Jellyfin(j) => &j.common,
            Self::Plex(p) => &p.common,
            Self::Engine(e) => &e.common,
        }
    }

    // ---- Plex helpers ------------------------------------------------------------------

    async fn plex_tv(p: &PlexLive<T>) -> Result<PlexLiveTv, GuideFailure> {
        if let Some(tv) = locked(&p.tv).clone() {
            return Ok(tv);
        }
        let tv = p.client.live_tv().await?;
        *locked(&p.tv) = Some(tv.clone());
        Ok(tv)
    }

    // ---- refresh and read-through ------------------------------------------------------

    /// Every page of the channel list. The first one says how many channels there are; the rest is asked for
    /// [`PAGES_AT_ONCE`] at a time and put together in the server's order. A failing page fails the list.
    async fn fetch_list(&self) -> Result<Vec<Channel>, GuideFailure> {
        let first = self.channels(Page::from(0)).await?;
        let mut list = first.channels;
        let full = list.len() == PAGE_SIZE as usize;
        let total = match first.total {
            Some(total) if full => total,
            None if !full => return Ok(list),
            Some(total) if list.is_empty() || total as usize <= list.len() => return Ok(list),
            // Without a total, or from a server that gives fewer than asked, only the answer before says where the
            // next page starts.
            _ => return every_page_after(self, list).await,
        };
        let starts = (PAGE_SIZE..total)
            .step_by(PAGE_SIZE as usize)
            .take(MAX_PAGES);
        let mut pages = stream::iter(starts.map(|start| self.channels(Page::from(start))))
            .buffered(PAGES_AT_ONCE);
        while let Some(page) = pages.next().await {
            list.extend(page?.channels);
        }
        Ok(list)
    }

    /// The whole channel list: joins the fetch that is on its way, else starts one. An answer is not kept, so the
    /// next caller after it asks the server again.
    async fn list_once(&self) -> Result<Vec<Channel>, GuideFailure> {
        let slot = &self.common().list_fetch;
        let fetch = Arc::clone(locked(slot).get_or_insert_with(Arc::default));
        let mut answer = fetch.lock().await;
        if let Some(answer) = &*answer {
            return answer.clone();
        }
        let list = self.fetch_list().await;
        *answer = Some(list.clone());
        let mut slot = locked(slot);
        if slot.as_ref().is_some_and(|f| Arc::ptr_eq(f, &fetch)) {
            *slot = None;
        }
        list
    }

    /// Fetches the whole channel list (every page) and stores it. Returns the list; on a failure
    /// the caller reads the cache.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the first failing page.
    pub async fn refresh_channels(&self) -> Result<Vec<Channel>, GuideFailure> {
        // The ticket is taken BEFORE the fetch: the order of the tickets is the order the refreshes
        // started in, so a guide refresh that began meanwhile is the newer one and is never dropped.
        let common = self.common();
        let ticket = common
            .epg
            .as_ref()
            .map(|epg| epg.begin_refresh(&common.scope));
        let list = self.list_once().await?;
        if let (Some(epg), Some(ticket)) = (&common.epg, &ticket) {
            // A cache that cannot store (or an older ticket) is not a failed refresh: the list is still good.
            let _ = epg.put_channels(ticket, &list);
        }
        Ok(list)
    }

    /// Fetches the guide of `[from, to)` for `channels` and stores it, channel list first. A
    /// per-channel server is asked in pages of [`PAGE_SIZE`] channels; Plex once for the whole
    /// lineup. An empty `channels` returns at once.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the failing call; nothing of a failed refresh is stored.
    pub async fn refresh_guide(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
    ) -> Result<Vec<Program>, GuideFailure> {
        self.fetch_guide(channels, from, to)
            .await
            .map(|fetched| fetched.programs)
    }

    /// [`Self::refresh_guide`] that also says whether every write went into the cache.
    async fn fetch_guide(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
    ) -> Result<Fetched, GuideFailure> {
        if channels.is_empty() {
            return Ok(Fetched {
                programs: Vec::new(),
                stored: true,
            });
        }
        let common = self.common();
        // Channels before programs: the cache evicts programs of channels it does not know.
        if let Some(epg) = &common.epg
            && epg.channels(&common.scope).is_empty()
        {
            self.refresh_channels().await?;
        }
        let ticket = common
            .epg
            .as_ref()
            .map(|epg| epg.begin_refresh(&common.scope));
        match self.resolved().await {
            Self::Jellyfin(_) => {
                let mut all = Vec::new();
                let mut stored = true;
                for chunk in channels.chunks(PAGE_SIZE as usize) {
                    let part = self
                        .programs(
                            chunk,
                            from,
                            to,
                            ticket.as_ref().map_or(0, EpgTicket::generation),
                        )
                        .await?;
                    stored &= self.store_programs(ticket.as_ref(), chunk, from, to, &part);
                    all.extend(part);
                }
                Ok(Fetched {
                    programs: all,
                    stored,
                })
            }
            Self::Engine(e) => {
                let programs = e.client.live_grid(from, to).await?;
                // The Engine's guide answers for the whole line-up: every cached channel is marked loaded.
                let everyone: Vec<ChannelId> = common
                    .epg
                    .as_ref()
                    .map(|epg| {
                        epg.channels(&common.scope)
                            .into_iter()
                            .map(|c| c.id)
                            .collect()
                    })
                    .filter(|v: &Vec<ChannelId>| !v.is_empty())
                    .unwrap_or_else(|| channels.to_vec());
                let stored = self.store_programs(ticket.as_ref(), &everyone, from, to, &programs);
                Ok(Fetched {
                    programs: programs
                        .into_iter()
                        .filter(|p| channels.contains(&p.channel))
                        .collect(),
                    stored,
                })
            }
            Self::Plex(p) => {
                let tv = Self::plex_tv(p).await?;
                let window = p.client.live_grid(&tv, from, to).await?;
                // The grid names channels the lineup left without a name; the improved list is
                // stored before the programs.
                if let (Some(epg), Some(ticket)) = (&common.epg, ticket.as_ref()) {
                    let mut known = epg.channels(&common.scope);
                    let before = known.clone();
                    apply_grid_names(&mut known, &window.channel_titles);
                    if known != before {
                        let _ = epg.put_channels(ticket, &known);
                    }
                }
                // The grid answers for the whole lineup: every cached channel is marked loaded.
                let everyone: Vec<ChannelId> = common
                    .epg
                    .as_ref()
                    .map(|epg| {
                        epg.channels(&common.scope)
                            .into_iter()
                            .map(|c| c.id)
                            .collect()
                    })
                    .filter(|v: &Vec<ChannelId>| !v.is_empty())
                    .unwrap_or_else(|| channels.to_vec());
                let stored =
                    self.store_programs(ticket.as_ref(), &everyone, from, to, &window.programs);
                Ok(Fetched {
                    programs: window
                        .programs
                        .into_iter()
                        .filter(|p| channels.contains(&p.channel))
                        .collect(),
                    stored,
                })
            }
        }
    }

    /// Whether the cache took the programs. `false` for a newer refresh, an offline cache or a
    /// storage error: the programs were fetched all the same, the caller still has them.
    fn store_programs(
        &self,
        ticket: Option<&EpgTicket>,
        request: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        programs: &[Program],
    ) -> bool {
        let common = self.common();
        match (&common.epg, ticket) {
            (Some(epg), Some(ticket)) => matches!(
                epg.put_programs(ticket, request, from, to, programs),
                Ok(PutOutcome::Stored)
            ),
            _ => false,
        }
    }

    /// The guide of `[from, to)`: from the cache while every slot of the window is fresh, else
    /// fetched, stored and read back. A failed fetch answers from the cache and names the failure.
    pub async fn guide(&self, channels: &[ChannelId], from: UtcMs, to: UtcMs) -> GuideRead {
        let common = self.common();
        if channels.is_empty() {
            return GuideRead {
                programs: Vec::new(),
                from_cache: true,
                failure: None,
            };
        }
        let cached = || {
            common
                .epg
                .as_ref()
                .map(|epg| epg.programs(&common.scope, channels, from, to))
                .unwrap_or_default()
        };
        if let Some(epg) = &common.epg {
            let slots = epg.slot_state(&common.scope, channels, from, to);
            if !slots.is_empty() && slots.iter().all(|s| s.fresh) {
                return GuideRead {
                    programs: cached(),
                    from_cache: true,
                    failure: None,
                };
            }
        }
        match self.fetch_guide(channels, from, to).await {
            Ok(fetched) => GuideRead {
                // Read back what was stored; when a write was not taken (a newer refresh, an
                // offline cache) the cache does not hold the answer, so the fetched programs go out.
                programs: if fetched.stored {
                    cached()
                } else {
                    fetched.programs
                },
                from_cache: false,
                failure: None,
            },
            Err(failure) => GuideRead {
                programs: cached(),
                from_cache: true,
                failure: Some(failure),
            },
        }
    }
}

// The trait's `impl Future + Send` signatures are kept spelled out so the `Send` bound stays visible.
#[allow(clippy::manual_async_fn)]
impl<T: HttpTransport + 'static> LiveTvProvider for LiveSource<T> {
    fn family(&self) -> ServerFamily {
        match self.current() {
            Self::Jellyfin(j) if j.client.server_kind() == ServerKind::Emby => ServerFamily::Emby,
            Self::Jellyfin(_) => ServerFamily::Jellyfin,
            Self::Plex(_) => ServerFamily::Plex,
            Self::Engine(_) => ServerFamily::Engine,
        }
    }

    fn guide_scope(&self) -> GuideScope {
        match self.current() {
            Self::Jellyfin(_) => GuideScope::PerChannel,
            Self::Plex(_) => swiftly_plex::livetv::GUIDE_SCOPE,
            // One window answers every channel, like Plex.
            Self::Engine(_) => GuideScope::Global,
        }
    }

    fn availability(&self) -> impl Future<Output = Result<Availability, GuideFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_availability().await,
                Self::Engine(e) => e.client.live_availability(e.common.now_ms()).await,
                Self::Plex(p) => {
                    // The DVR is read afresh: availability is re-read on a server switch.
                    *locked(&p.tv) = None;
                    Ok(Self::plex_tv(p).await?.availability(p.common.now_ms()))
                }
            }
        }
    }

    fn channels(
        &self,
        page: Page,
    ) -> impl Future<Output = Result<ChannelPage, GuideFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_channels(page.start, page.limit).await,
                Self::Engine(e) => {
                    let known = if page.start == 0 {
                        None
                    } else {
                        locked(&e.list).clone()
                    };
                    let all = if let Some(all) = known {
                        all
                    } else {
                        let all = e.client.live_all_channels().await?;
                        *locked(&e.list) = Some(all.clone());
                        all
                    };
                    let from = (page.start as usize).min(all.len());
                    let to = from.saturating_add(page.limit as usize).min(all.len());
                    Ok(ChannelPage {
                        total: u32::try_from(all.len()).ok(),
                        channels: all[from..to].to_vec(),
                        start: page.start,
                    })
                }
                Self::Plex(p) => {
                    let known = if page.start == 0 {
                        None
                    } else {
                        locked(&p.list).clone()
                    };
                    let all = if let Some(all) = known {
                        all
                    } else {
                        let tv = Self::plex_tv(p).await?;
                        let all = p.client.live_channels(&tv).await?;
                        *locked(&p.list) = Some(all.clone());
                        all
                    };
                    let from = (page.start as usize).min(all.len());
                    let to = from.saturating_add(page.limit as usize).min(all.len());
                    Ok(ChannelPage {
                        total: u32::try_from(all.len()).ok(),
                        channels: all[from..to].to_vec(),
                        start: page.start,
                    })
                }
            }
        }
    }

    fn all_channels(&self) -> impl Future<Output = Result<Vec<Channel>, GuideFailure>> + Send {
        self.list_once()
    }

    fn programs(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        _generation: u64,
    ) -> impl Future<Output = Result<Vec<Program>, GuideFailure>> + Send {
        async move {
            if channels.is_empty() {
                return Ok(Vec::new());
            }
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_programs(channels, from, to).await,
                Self::Engine(e) => Ok(e
                    .client
                    .live_grid(from, to)
                    .await?
                    .into_iter()
                    .filter(|x| channels.contains(&x.channel))
                    .collect()),
                Self::Plex(p) => {
                    let tv = Self::plex_tv(p).await?;
                    let window = p.client.live_grid(&tv, from, to).await?;
                    Ok(window
                        .programs
                        .into_iter()
                        .filter(|x| channels.contains(&x.channel))
                        .collect())
                }
            }
        }
    }

    fn program_detail(
        &self,
        id: &ProgramId,
    ) -> impl Future<Output = Result<Program, GuideFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_program(&id.0).await,
                Self::Engine(e) => e.client.live_program_detail(id).await,
                Self::Plex(p) => {
                    let tv = Self::plex_tv(p).await?;
                    p.client.live_program_detail(&tv, id).await
                }
            }
        }
    }

    fn on_now(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Program>, GuideFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_on_now(limit).await,
                Self::Engine(e) => e.client.live_on_now(limit).await,
                Self::Plex(p) => {
                    let tv = Self::plex_tv(p).await?;
                    p.client.live_on_now(&tv, limit).await
                }
            }
        }
    }

    fn set_favourite(
        &self,
        channel: &ChannelId,
        on: bool,
    ) -> impl Future<Output = Result<FavOrigin, GuideFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j.client.livetv_set_favourite(channel, on).await,
                Self::Plex(_) => Ok(FavOrigin::Local),
                Self::Engine(e) => {
                    let origin = e.client.live_favourite(channel, on).await?;
                    // The kept list follows, so a later page read does not show the old mark.
                    if let Some(list) = locked(&e.list).as_mut()
                        && let Some(c) = list.iter_mut().find(|c| &c.id == channel)
                    {
                        c.favourite = on;
                    }
                    Ok(origin)
                }
            }
        }
    }

    fn open(
        &self,
        tune: &TuneRef,
        generation: u64,
        session: &SessionIds,
    ) -> impl Future<Output = Result<LiveStreamHandle, TuneFailure>> + Send {
        async move {
            match (self.resolved().await, tune) {
                (Self::Jellyfin(j), TuneRef::Jellyfin { item_id }) => match j
                    .client
                    .open_live_stream(
                        &ChannelId(item_id.clone()),
                        &j.profile,
                        j.max_streaming_bitrate,
                        generation,
                    )
                    .await
                {
                    Ok(h) => Ok(h),
                    Err(e) => Err(self.can_end(e.failure).await),
                },
                (Self::Plex(p), TuneRef::Plex { .. }) => match p
                    .client
                    .live_open(tune, generation, &session.session_id)
                    .await
                {
                    Ok(h) => Ok(h),
                    Err(e) => Err(self.can_end(e).await),
                },
                (Self::Engine(e), TuneRef::Engine { .. }) => {
                    e.client.live_open(tune, generation).await
                }
                // A channel of the other family: this server does not know it.
                _ => Err(TuneFailure::NotFound),
            }
        }
    }

    fn change_tracks(
        &self,
        handle: &LiveStreamHandle,
        audio: Option<i64>,
        subtitle: Option<i64>,
    ) -> impl Future<Output = Result<LiveStreamHandle, TuneFailure>> + Send {
        async move {
            match self.resolved().await {
                Self::Jellyfin(j) => j
                    .client
                    .change_live_tracks(
                        handle,
                        &j.profile,
                        j.max_streaming_bitrate,
                        audio,
                        subtitle,
                    )
                    .await
                    .map_err(|e| e.failure),
                // Plex fixes the tracks in the tune: a change is a new tune. So does the Engine: it passes
                // the station's stream through, which has no tracks of its own to pick.
                Self::Plex(_) | Self::Engine(_) => Err(TuneFailure::Stale),
            }
        }
    }

    fn busy_candidates(&self) -> impl Future<Output = Vec<HolderCandidate>> + Send {
        self.candidates()
    }

    fn end_session(&self, session_id: &str) -> impl Future<Output = Result<(), EndFailure>> + Send {
        let session_id = session_id.to_owned();
        async move {
            // Only an administrator may stop someone else's stream.
            if !self.may_be_admin().await {
                return Err(EndFailure::NotOnThisServer);
            }
            match self.resolved().await {
                Self::Engine(_) => Err(EndFailure::NotOnThisServer),
                Self::Jellyfin(j) => j
                    .client
                    .livetv_end_session(&session_id)
                    .await
                    .map_err(|_| EndFailure::Failed),
                Self::Plex(p) => {
                    p.client
                        .live_end_session(&session_id)
                        .await
                        .map_err(|e| match e {
                            PlexError::Request(ErrorKind::Http {
                                status: 400..=499, ..
                            }) => EndFailure::NotOnThisServer,
                            _ => EndFailure::Failed,
                        })
                }
            }
        }
    }

    fn close(&self, close: &CloseRef, via: CloseVia) -> impl Future<Output = ()> + Send {
        async move {
            // Marked before the request goes out, so a second call (even a concurrent one) sends nothing.
            if !self.common().closed.mark(close) {
                return;
            }
            match self.resolved().await {
                Self::Jellyfin(j) => {
                    let _ = match via {
                        // A live stream has no position: the report carries zero ticks.
                        CloseVia::Stopped => j.client.report_live_stopped(close, 0).await,
                        CloseVia::LiveStreams => j.client.close_live_stream(close).await,
                    };
                }
                Self::Plex(p) => {
                    let _ = p.client.live_close(close).await;
                }
                Self::Engine(e) => e.client.live_close(close).await,
            }
        }
    }
}
