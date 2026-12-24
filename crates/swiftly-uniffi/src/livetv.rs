//! Live TV for the shells: the guide (`swiftly_vm::guide_vm`), the channel list (`channels_vm`) and the tab layout
//! (`app_tabs`) as exported objects with plain records.
//!
//! * `Core::live_tv(...)` builds a [`LiveTv`] for the signed-in account (one `LiveSource`, one guide cache). From it
//!   the shell takes [`LiveGuideVm`] and [`LiveChannelsVm`]; both have `version()` and an async `changed(seen)`.
//! * The channel list's fetches (cache read, channel list, now/next, the clock wake-ups) run inside the core; the shell
//!   only gets the effects it must act on ([`LiveChannelsEffect`]: tune, persist a setting, tell the user).
//! * Records are plain data; ids are strings; every shown text is resolved by the core or is a `*_key` of the catalogue.
//!
//! Not here yet (needs core work, see the hand-over): the live session (`LiveSessionVm`), guide filters, cell detail and
//! `Tune(CellRef)`. The live settings keys (`liveStart`, `liveFavoritenZuerst`, `liveAktiv`, `liveVersteckt`,
//! `liveFavoritenLokal`, `liveGruppe`, `liveLetzterSender`, `liveMinZellenMinuten`) are in the settings key table and
//! reach the shells through the existing settings view model.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_jellyfin::JellyfinClient;
use swiftly_l10n::{Locale, Translator};
use swiftly_livetv as lt;
use swiftly_livetv::LiveTvProvider;
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_vm::app_tabs as tabs;
use swiftly_vm::channels_vm::{self as cvm, ChannelsInput, ChannelsVm, FavouriteMode};
use swiftly_vm::guide_vm::{self as gvm, GuideVm};
use swiftly_vm::live_session_vm::{LiveIntent, LiveSessionVm, SessionStore, SpecFor, TuneFor};
use swiftly_vm::live_texts::{clock_text, hit_day_meta_text, hit_meta_text, updated_text};
use swiftly_vm::livetv_source::{LiveCommon, LiveSource};
use swiftly_vm::livetv_vm as lvm;
use swiftly_vm::{AccountRef, Change, Host, PlayerPrefs, Shared, Spawner};

pub(crate) mod page;

use crate::error::CoreError;
use crate::player::{AnyReporter, EngineAdapter, PlayerEngine, PlayerVm};
use crate::search::TokioSleeper;
use crate::stores::KeyValueStore;
use crate::transport::CoreTransport;

type Source = LiveSource<swiftly_vm::LiveAccessLog<CoreTransport>>;

// ---- bits of `Change.parts` ------------------------------------------------------------------

/// Bit of `Change.parts` of the guide: the window (origin, end, now, channel count).
#[uniffi::export]
pub fn live_guide_part_window() -> u32 {
    gvm::guide_part::WINDOW
}
/// Bit of `Change.parts` of the guide: the rows.
#[uniffi::export]
pub fn live_guide_part_rows() -> u32 {
    gvm::guide_part::ROWS
}
/// Bit of `Change.parts` of the guide: the load state.
#[uniffi::export]
pub fn live_guide_part_state() -> u32 {
    gvm::guide_part::STATE
}
/// Bit of `Change.parts` of the guide: the day picker.
#[uniffi::export]
pub fn live_guide_part_days() -> u32 {
    gvm::guide_part::DAYS
}
/// Bit of `Change.parts` of the channel list: the rows, search hits and the on-now shelf.
#[uniffi::export]
pub fn live_channels_part_rows() -> u32 {
    cvm::channels_part::ROWS
}
/// Bit of `Change.parts` of the channel list: the view state and the hidden channels.
#[uniffi::export]
pub fn live_channels_part_state() -> u32 {
    cvm::channels_part::STATE
}
/// Bit of `Change.parts` of the channel list: the groups.
#[uniffi::export]
pub fn live_channels_part_groups() -> u32 {
    cvm::channels_part::GROUPS
}
/// Bit of `Change.parts` of the channel list: the number being typed.
#[uniffi::export]
pub fn live_channels_part_entry() -> u32 {
    cvm::channels_part::ENTRY
}

// ---- shared records ----------------------------------------------------------------------------

/// Why the guide or the channel list could not load.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveFailure {
    Offline,
    Server,
    Unreadable,
    NoLiveTv,
    /// 401: the token is gone; the shell takes its signed-out path.
    SessionExpired,
    /// Emby: the guide needs a Premiere licence.
    NeedsPremiere,
}

impl From<lt::GuideFailure> for LiveFailure {
    fn from(f: lt::GuideFailure) -> Self {
        match f {
            lt::GuideFailure::Offline => Self::Offline,
            lt::GuideFailure::Server => Self::Server,
            lt::GuideFailure::Unreadable => Self::Unreadable,
            lt::GuideFailure::NoLiveTv => Self::NoLiveTv,
            lt::GuideFailure::SessionExpired => Self::SessionExpired,
            lt::GuideFailure::NeedsPremiere => Self::NeedsPremiere,
        }
    }
}

/// A server image as one complete address: the server base is resolved and the access token is in the
/// query, so the shell loads `url` as it is and never builds an address or touches a token. It contains the
/// token: never log it.
#[derive(uniffi::Record, Clone, PartialEq, Eq)]
pub struct LiveImage {
    pub url: String,
}

impl std::fmt::Debug for LiveImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveImage")
            .field("url", &swiftly_net::redact::MASK)
            .finish()
    }
}

/// Height in pixels a channel logo is asked for (the shells show it at most 60 points high).
const LIVE_LOGO_HEIGHT: i64 = 180;

impl LiveImage {
    /// The address of a provider image for this session; `None` without a session address or when the path
    /// cannot form one.
    pub(crate) fn resolve(
        image: lt::ImageRef,
        addresses: Option<&swiftly_images::ImageAddress>,
    ) -> Option<Self> {
        addresses?
            .server_image(
                &image.path,
                image.tag.as_deref(),
                swiftly_images::ImageMetric::AtMostHigh(LIVE_LOGO_HEIGHT),
            )
            .map(|u| Self { url: u.to_string() })
    }
}

/// Which server family the account is on (decides the texts of the favourites).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveServerFamily {
    Jellyfin,
    Emby,
    Plex,
}

impl From<lt::ServerFamily> for LiveServerFamily {
    fn from(f: lt::ServerFamily) -> Self {
        match f {
            lt::ServerFamily::Jellyfin => Self::Jellyfin,
            lt::ServerFamily::Emby => Self::Emby,
            lt::ServerFamily::Plex => Self::Plex,
            // The Swift side keeps three families: an Engine writes favourites back like Jellyfin.
            lt::ServerFamily::Engine => Self::Jellyfin,
        }
    }
}

/// Whether Live TV works for this user and what the guide covers.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveAvailability {
    pub enabled: bool,
    /// Number of tuners, when the server says.
    pub tuner_count: Option<u32>,
    /// First instant the server has guide data for (UTC ms); 0 when unknown.
    pub guide_first_ms: i64,
    /// Last instant the server has guide data for (UTC ms); 0 when unknown.
    pub guide_last_ms: i64,
    /// Why it could not be read.
    pub failure: Option<LiveFailure>,
}

// ---- LiveTv ------------------------------------------------------------------------------------

/// Live TV of one signed-in account.
#[derive(uniffi::Object)]
pub struct LiveTv {
    source: Arc<Source>,
    epg: EpgCache,
    scope: Scope,
    host: Host,
    locale: Locale,
    kv: Arc<dyn KeyValueStore>,
    server: String,
    /// Where the remembered "Live TV offered" answer lives: the right is the user's, not the server's (`live_offer_scope`).
    offer_scope: String,
    /// Resolves the images the server names (channel logos) into complete addresses.
    images: Option<swiftly_vm::ImageAddresses>,
    /// The queue the live player reports through (`Start`/`Progress` with the stream id).
    reporter: Arc<swiftly_vm::ReportDesk>,
}

/// The host's key-value store as the place for the remembered Live TV offer.
struct HostOfferStore<'a>(&'a dyn KeyValueStore);

impl tabs::OfferStore for HostOfferStore<'_> {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.get(key.to_owned())
    }
    fn set(&self, key: &str, value: Vec<u8>) {
        self.0.set(key.to_owned(), value);
    }
}

#[uniffi::export]
impl LiveTv {
    /// The sentence for a failed guide or list load, one text per kind (the shell shows it as it is).
    pub fn failure_text(&self, failure: LiveFailure) -> String {
        let kind = match failure {
            LiveFailure::Offline => lt::GuideFailure::Offline,
            LiveFailure::Server => lt::GuideFailure::Server,
            LiveFailure::Unreadable => lt::GuideFailure::Unreadable,
            LiveFailure::NoLiveTv => lt::GuideFailure::NoLiveTv,
            LiveFailure::SessionExpired => lt::GuideFailure::SessionExpired,
            LiveFailure::NeedsPremiere => lt::GuideFailure::NeedsPremiere,
        };
        cvm::failure_text(&Translator::new(self.locale.clone()), kind)
    }
}

impl LiveTv {
    /// Where a live channel's reports go: the real queue, so the answer to a `Start` reaches the session.
    pub(crate) fn player_reporter(&self) -> Arc<dyn swiftly_vm::Reporter> {
        Arc::clone(&self.reporter) as Arc<dyn swiftly_vm::Reporter>
    }

    pub(crate) fn build(
        transport: Arc<CoreTransport>,
        host: Host,
        account: &AccountRef,
        max_streaming_bitrate: i64,
        locale: &str,
        kv: Arc<dyn KeyValueStore>,
        log: swiftly_vm::LiveLogSink,
    ) -> Result<Arc<Self>, CoreError> {
        // Every 401/403 of a Live TV request leaves one `[LiveTV]` line (method, path, start of the answer).
        let logged = Arc::new(swiftly_vm::LiveAccessLog::new(Arc::clone(&transport), log));
        let epg = match host.cache.as_ref() {
            Some(c) => EpgCache::new(c.entity_cache().clone()),
            None => EpgCache::new(EntityCache::in_memory(CacheConfig::default()).map_err(|e| {
                CoreError::Failed {
                    message: format!("guide cache: {e:?}"),
                }
            })?),
        };
        let scope = Scope::new(&account.base_url, &account.user_id);
        let common = LiveCommon::new(Arc::clone(&host.clock), Some(epg.clone()), scope.clone());
        let source =
            if let Some(engine) = swiftly_vm::engine_live_client_for(&logged, &host, account)? {
                // A Swiftly Engine: Live TV over its own v1 API when it lists `livetv`, else over Jellyfin.
                let client: JellyfinClient<Shared<swiftly_vm::LiveAccessLog<CoreTransport>>> =
                    swiftly_vm::account_client(&logged, &host, account)?;
                let profile = live_device_profile(max_streaming_bitrate);
                let fallback = LiveSource::jellyfin(
                    Arc::new(client),
                    profile,
                    max_streaming_bitrate,
                    common.clone(),
                );
                LiveSource::engine(engine, fallback, common)
            } else if let Some(plex) = swiftly_vm::plex_client_for(&logged, &host, account)? {
                // Plex: the signed-in account is no candidate for "end the other stream".
                LiveSource::plex(plex, common).with_own_user(Some(account.user_id.clone()))
            } else {
                let client: JellyfinClient<Shared<swiftly_vm::LiveAccessLog<CoreTransport>>> =
                    swiftly_vm::account_client(&logged, &host, account)?;
                let profile = live_device_profile(max_streaming_bitrate);
                LiveSource::jellyfin(Arc::new(client), profile, max_streaming_bitrate, common)
            };
        let images = swiftly_vm::image_addresses_for(&transport, &host, account);
        let reporter = Arc::new(crate::player::report_desk(
            transport.foreign(),
            &host,
            &kv,
            account,
            &format!("{}|{}", account.base_url, account.user_id),
            0.0,
        )?);
        Ok(Arc::new(Self {
            reporter,
            source: Arc::new(source),
            epg,
            scope,
            host,
            locale: Locale::parse(locale),
            kv,
            server: account.base_url.clone(),
            offer_scope: tabs::live_offer_scope(&account.base_url, &account.user_id),
            images,
        }))
    }
}

/// The playback profile a live channel opens with (Jellyfin and Emby): the engine profile of the
/// shells, built here so no shell sends one. A bitrate of zero or less means "no limit".
pub(crate) fn live_device_profile(max_streaming_bitrate: i64) -> serde_json::Value {
    let bitrate = if max_streaming_bitrate > 0 {
        max_streaming_bitrate
    } else {
        swiftly_playback::device_profile::DEFAULT_MAX_BITRATE
    };
    let mut profile = swiftly_playback::device_profile::DeviceProfile::for_flavour(
        swiftly_playback::device_profile::Flavour::Aether,
        bitrate,
    )
    .to_json();
    // An M3U tuner with public HLS addresses reports its container as `hls`; without this entry the server
    // refuses direct play and runs its own transcode, whose first playlist comes too late for the engine.
    if let Some(list) = profile["DirectPlayProfiles"].as_array_mut() {
        // l10n:keep (Jellyfin device profile field names and values (protocol vocabulary))
        list.push(serde_json::json!({ "Container": "hls", "Type": "Video" }));
    }
    profile
}

#[uniffi::export]
impl LiveTv {
    /// The server family of the account.
    pub fn family(&self) -> LiveServerFamily {
        self.source.family().into()
    }

    /// Whether Live TV is offered (re-read on a server switch and after sign-in; feeds `AppTabsVm`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn availability(&self) -> Result<LiveAvailability, CoreError> {
        let answer = self.source.availability().await;
        let offered = tabs::resolve_live_offer(
            &HostOfferStore(self.kv.as_ref()),
            &self.offer_scope,
            &answer.as_ref().map(|a| a.enabled).map_err(Clone::clone),
        );
        Ok(match answer {
            Ok(a) => LiveAvailability {
                enabled: offered,
                tuner_count: a.tuner.count,
                guide_first_ms: a.guide_days.0,
                guide_last_ms: a.guide_days.1,
                failure: None,
            },
            Err(f) => LiveAvailability {
                enabled: offered,
                tuner_count: None,
                guide_first_ms: 0,
                guide_last_ms: 0,
                failure: Some(f.into()),
            },
        })
    }

    /// Plex: whether the signed-in account owns the server (the owner flag of the server resource); only an
    /// owner may end another viewer's stream. Jellyfin and Emby read the admin flag themselves
    /// (`refresh_admin`).
    pub fn set_server_owner(&self, owner: bool) {
        self.source.set_admin(owner);
    }

    /// Reads the admin state of the signed-in user from a Jellyfin or Emby server; run once after sign-in.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn refresh_admin(&self) -> Result<(), CoreError> {
        self.source.refresh_admin().await;
        Ok(())
    }

    /// Live TV as ONE object: the channel list, the guide, the live session and the player they play into, wired
    /// in the core. The shell reads the parts through `channels()`, `guide()`, `session()` and `player()` and sends
    /// intents there; a tune (row, typed number, "previous", guide cell) reaches the session by itself.
    ///
    /// * `engine` is the shell's engine; the session loads each channel into it (`PlayerLoad.live`) and the player
    ///   steps to the live edge (`PlayerEngine.live_edge`). Pass the same engine object the shell gives
    ///   `PlayerVm` for normal playback (iOS and tvOS `AetherPlayerEngine`, macOS its engine): tuning then plays in
    ///   the app's own player, and `LiveTvVm::player()` is the `PlayerVm` that screen shows.
    /// * `session_id` is a new uuid per player (Plex sends it as `X-Plex-Session-Identifier`).
    /// * `tabs` are the first tab inputs; `local_favourites` and `hidden` are the settings `liveFavoritenLokal` and
    ///   `liveVersteckt`.
    /// * Set the owner flag (`set_server_owner`) or run `refresh_admin` first: it decides whether the user may end
    ///   another viewer's stream.
    pub fn live_tv_vm(
        &self,
        engine: Arc<dyn PlayerEngine>,
        prefs: PlayerPrefs,
        session_id: String,
        tabs: AppTabInputs,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Arc<LiveTvVm> {
        LiveTvVm::build(
            self,
            engine,
            prefs,
            session_id,
            tabs,
            local_favourites,
            hidden,
        )
    }

    /// The guide. Nothing loads before `LiveGuideIntent::Open`.
    pub fn guide_vm(&self) -> Arc<LiveGuideVm> {
        let vm = GuideVm::new(
            Arc::clone(&self.source),
            self.host.clone(),
            self.epg.clone(),
            self.scope.clone(),
            Arc::new(TokioSleeper),
        );
        Arc::new(LiveGuideVm::standalone(
            vm,
            Translator::new(self.locale.clone()),
        ))
    }

    /// The channel list. `local_favourites` is the setting `liveFavoritenLokal` (used on Plex), `hidden` the setting
    /// `liveVersteckt`. Nothing loads before `LiveChannelsIntent::Open`.
    pub fn channels_vm(
        &self,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Arc<LiveChannelsVm> {
        self.make_channels(local_favourites, hidden).1
    }
}

impl LiveTv {
    fn make_channels(
        &self,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> (Arc<ChannelsVm<LocalFavourites>>, Arc<LiveChannelsVm>) {
        let mode = FavouriteMode::for_family(self.source.family());
        let now = (self.host.clock.now() * 1000.0) as lt::UtcMs;
        let store = LocalFavourites::from_ids(local_favourites.into_iter().map(lt::ChannelId), now);
        let hidden = hidden.into_iter().map(lt::ChannelId).collect();
        // The core runs the fetches of this list (`drive`), so the refresh timer hands them to it.
        let core = Arc::new_cyclic(|weak: &Weak<ChannelsCore>| {
            let weak = Weak::clone(weak);
            let renew: cvm::TimerHost = Arc::new(move |effects| {
                if let Some(core) = weak.upgrade() {
                    core.hand_over(core.drive(core.route(effects)));
                }
            });
            ChannelsCore {
                vm: Arc::new(
                    ChannelsVm::with_hidden(store, mode, hidden)
                        .with_locale(self.locale.clone())
                        .with_provider(
                            Arc::clone(&self.source),
                            Arc::clone(&self.host.spawner),
                            Arc::clone(&self.host.clock),
                        )
                        .with_refresh_timer(Arc::new(TokioSleeper), renew),
                ),
                source: Arc::clone(&self.source),
                epg: self.epg.clone(),
                scope: self.scope.clone(),
                spawner: Arc::clone(&self.host.spawner),
                clock: Arc::clone(&self.host.clock),
                translator: Translator::new(self.locale.clone()),
                images: self.images.clone(),
                pending: Mutex::new(Vec::new()),
                router: OnceLock::new(),
            }
        });
        let vm = Arc::clone(&core.vm);
        let object = Arc::new(LiveChannelsVm { core });
        (vm, object)
    }
}

// ---- guide ---------------------------------------------------------------------------------------

/// The visible time range of the guide.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveGuideWindow {
    pub origin: i64,
    pub end: i64,
    pub now: i64,
    pub day_start_local: i64,
    pub tz_offset_min: i32,
}

impl From<lt::GuideWindow> for LiveGuideWindow {
    fn from(w: lt::GuideWindow) -> Self {
        Self {
            origin: w.origin,
            end: w.end,
            now: w.now,
            day_start_local: w.day_start_local,
            tz_offset_min: w.tz_offset_min,
        }
    }
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveGuideWindowPart {
    pub version: u64,
    pub window: LiveGuideWindow,
    /// How many rows the guide has.
    pub channels: u32,
    pub min_cell_minutes: u32,
}

/// What a guide cell holds.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveCellKind {
    Program {
        id: String,
    },
    Gap,
    /// Programs too short to draw one by one.
    Block {
        ids: Vec<String>,
    },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveGuideCell {
    pub start: i64,
    pub end: i64,
    /// Minutes from the window origin; neighbouring cells share the boundary exactly.
    pub start_min: u32,
    pub end_min: u32,
    pub kind: LiveCellKind,
    pub title: String,
    pub clipped_start: bool,
    pub clipped_end: bool,
    pub airing: bool,
    /// Accessibility label: title and local time range.
    pub label: String,
    /// Local start time `HH:mm` in the host zone; shells draw it as it is.
    pub start_text: String,
    /// "Noch 12 Min." of the program that is on, from the guide itself: also for a channel whose now/next has not
    /// been loaded. `None` when nothing is on.
    #[uniffi(default = None)]
    pub remaining_text: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveGuideRow {
    pub channel_id: String,
    pub index: u32,
    pub cells: Vec<LiveGuideCell>,
    /// False while the row is a skeleton.
    pub loaded: bool,
}

impl LiveGuideRow {
    /// `remaining` answers the time left of a cell whose program is on.
    fn new(
        r: lt::GuideRow,
        remaining: impl Fn(&lt::ChannelId, &lt::GuideCell) -> Option<String>,
    ) -> Self {
        let left: Vec<Option<String>> = r
            .cells
            .iter()
            .map(|c| {
                (c.airing && matches!(c.kind, lt::CellKind::Program(_)))
                    .then(|| remaining(&r.channel, c))
                    .flatten()
            })
            .collect();
        let zone = swiftly_vm::system_zone();
        Self {
            channel_id: r.channel.0,
            index: r.index,
            loaded: r.loaded,
            cells: r
                .cells
                .into_iter()
                .zip(left)
                .map(|(c, remaining_text)| LiveGuideCell {
                    remaining_text,
                    start: c.start,
                    end: c.end,
                    start_min: c.start_min,
                    end_min: c.end_min,
                    kind: match c.kind {
                        lt::CellKind::Program(id) => LiveCellKind::Program { id: id.0 },
                        lt::CellKind::Gap => LiveCellKind::Gap,
                        lt::CellKind::Block(ids) => LiveCellKind::Block {
                            ids: ids.into_iter().map(|i| i.0).collect(),
                        },
                    },
                    title: c.title,
                    clipped_start: c.clipped_start,
                    clipped_end: c.clipped_end,
                    airing: c.airing,
                    label: c.label,
                    start_text: clock_text(&*zone, c.start),
                })
                .collect(),
        }
    }
}

/// One tick of the time ruler.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveRulerTick {
    pub at: i64,
    /// Minutes from the window origin.
    pub minute: u32,
    pub local_hour: u8,
    pub local_minute: u8,
    /// Ready text in the host zone (`05:00`); shells draw it as it is.
    pub label: String,
}

/// What the guide shows (one answer for the whole screen).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveGuideState {
    Idle,
    Loading,
    Cached {
        refreshing: bool,
        fetched: i64,
    },
    Live {
        fetched: i64,
    },
    Stale {
        fetched: i64,
        failure: LiveFailure,
    },
    /// The first load failed: nothing was ever fetched, so there is no time to show ("updated 56 years ago").
    NeverUpdated {
        failure: LiveFailure,
    },
    Offline {
        has_cache: bool,
        fetched: i64,
    },
    Empty,
    NoLiveTv {
        failure: LiveFailure,
    },
}

impl From<lt::guide_state::GuideState> for LiveGuideState {
    fn from(s: lt::guide_state::GuideState) -> Self {
        use lt::guide_state::GuideState as S;
        match s {
            S::Idle => Self::Idle,
            S::Loading => Self::Loading,
            S::Cached {
                refreshing,
                fetched,
            } => Self::Cached {
                refreshing,
                fetched,
            },
            S::Live { fetched } => Self::Live { fetched },
            S::Stale {
                fetched: 0,
                failure,
            } => Self::NeverUpdated {
                failure: failure.into(),
            },
            S::Stale { fetched, failure } => Self::Stale {
                fetched,
                failure: failure.into(),
            },
            S::Offline { has_cache, fetched } => Self::Offline { has_cache, fetched },
            S::Empty => Self::Empty,
            S::NoLiveTv(f) => Self::NoLiveTv { failure: f.into() },
        }
    }
}

#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveGuideStatePart {
    pub version: u64,
    pub state: LiveGuideState,
}

/// How a chip of the day picker is named (the shell translates until the core resolves the text).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveDayLabel {
    Today,
    Tomorrow,
    /// 0 = Monday ... 6 = Sunday.
    Weekday {
        index: u8,
    },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveDayChip {
    /// Local midnight of the day (UTC ms); pass it to `LiveGuideIntent::Day`.
    pub day_start_utc_ms: i64,
    pub label: LiveDayLabel,
    /// The name for the day menu in the user's language: "Heute", "Morgen", then "Mi 2.12.".
    pub title: String,
    pub is_today: bool,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveGuideIntent {
    Open,
    Visible {
        on: bool,
    },
    Refresh,
    ScrollTo {
        first_row: u32,
        count: u32,
    },
    Day {
        day_start_utc_ms: i64,
    },
    JumpToNow,
    SetMinCellMinutes {
        minutes: u32,
    },
    /// The row the focus rests on now.
    Focused {
        row: u32,
    },
    /// The channel that is playing (the reopened guide starts on its row).
    Playing {
        channel_id: Option<String>,
    },
    /// Show this group of the channel list (the chip).
    Group {
        id: String,
    },
    FavouritesFirst {
        on: bool,
    },
    /// The channel list's search text.
    Search {
        text: String,
    },
}

impl From<LiveGuideIntent> for gvm::GuideIntent {
    fn from(i: LiveGuideIntent) -> Self {
        match i {
            LiveGuideIntent::Open => Self::Open,
            LiveGuideIntent::Visible { on } => Self::Visible(on),
            LiveGuideIntent::Refresh => Self::Refresh,
            LiveGuideIntent::ScrollTo { first_row, count } => Self::ScrollTo { first_row, count },
            LiveGuideIntent::Day { day_start_utc_ms } => Self::Day(day_start_utc_ms),
            LiveGuideIntent::JumpToNow => Self::JumpToNow,
            LiveGuideIntent::SetMinCellMinutes { minutes } => Self::SetMinCellMinutes(minutes),
            LiveGuideIntent::Focused { row } => Self::Focused(row),
            LiveGuideIntent::Playing { channel_id } => Self::Playing(channel_id.map(lt::ChannelId)),
            LiveGuideIntent::Group { id } => Self::Group(id),
            LiveGuideIntent::FavouritesFirst { on } => Self::FavouritesFirst(on),
            LiveGuideIntent::Search { text } => Self::Search(text),
        }
    }
}

/// The guide view model.
#[derive(uniffi::Object)]
pub struct LiveGuideVm {
    vm: GuideVm<Source>,
    /// How an intent and an activation reach the guide: straight, or through the [`LiveTvVm`] that routes a tune.
    send: Arc<dyn Fn(gvm::GuideIntent) + Send + Sync>,
    activate: Arc<dyn Fn(u32, u32) -> gvm::Activation + Send + Sync>,
    /// A group's title in the user's language (for the empty-group text).
    group_title: Arc<dyn Fn(&str) -> String + Send + Sync>,
    translator: Translator,
}

impl LiveGuideVm {
    fn standalone(vm: GuideVm<Source>, translator: Translator) -> Self {
        let (a, b) = (vm.clone(), vm.clone());
        Self {
            vm,
            send: Arc::new(move |i| a.send(i)),
            activate: Arc::new(move |r, c| b.activate(r, c)),
            group_title: Arc::new(str::to_owned),
            translator,
        }
    }
}

#[uniffi::export]
impl LiveGuideVm {
    pub fn version(&self) -> u64 {
        self.vm.version()
    }

    /// Returns at once when the view model is newer than `seen`, else waits (changes coalesce).
    /// `Change.parts` holds the `live_guide_part_*` bits.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.vm.changed(seen).await)
    }

    pub fn window(&self) -> LiveGuideWindowPart {
        let p = self.vm.window();
        LiveGuideWindowPart {
            version: p.version,
            window: p.window.into(),
            channels: p.channels,
            min_cell_minutes: p.min_cell_minutes,
        }
    }

    pub fn state(&self) -> LiveGuideStatePart {
        let p = self.vm.state();
        LiveGuideStatePart {
            version: p.version,
            state: p.state.clone().into(),
        }
    }

    pub fn days(&self) -> Vec<LiveDayChip> {
        self.vm
            .days()
            .iter()
            .map(|d| LiveDayChip {
                day_start_utc_ms: d.day_start_utc_ms,
                title: self.vm.day_title(d),
                is_today: d.is_today,
                label: match d.label {
                    gvm::DayLabel::Today => LiveDayLabel::Today,
                    gvm::DayLabel::Tomorrow => LiveDayLabel::Tomorrow,
                    gvm::DayLabel::Weekday(index) => LiveDayLabel::Weekday { index },
                },
            })
            .collect()
    }

    /// The title of the day sheet ("Tag"), in the user's language.
    pub fn day_sheet_title(&self) -> String {
        self.vm.day_sheet_title()
    }

    /// The footnote of the day sheet ("Dein Server hat Programm für 7 Tage."), in the user's language.
    pub fn day_sheet_footnote(&self) -> String {
        self.vm.day_sheet_footnote()
    }

    /// The ruler ticks of the window (every 30 minutes).
    pub fn ruler(&self) -> Vec<LiveRulerTick> {
        self.vm
            .ruler()
            .into_iter()
            .map(|t| LiveRulerTick {
                at: t.at,
                minute: t.minute,
                local_hour: t.local_hour,
                local_minute: t.local_minute,
                label: t.label(),
            })
            .collect()
    }

    /// The minute of the now line, clamped into the window.
    pub fn now_line_min(&self) -> u32 {
        self.vm.now_line_min()
    }

    /// The text of the now tag on the ruler, the local clock as `14:32`.
    pub fn now_label(&self) -> String {
        self.vm.now_label()
    }

    /// "Aktualisiert vor 2 Min." while the guide is stale (or offline with a stored copy); `None` otherwise. Read it again
    /// on the 60 s tick.
    pub fn updated_text(&self) -> Option<String> {
        self.vm.updated_text()
    }

    /// The row the focus starts on when the guide opens.
    pub fn initial_focus_row(&self) -> u32 {
        self.vm.initial_focus_row()
    }

    /// `count` rows from row `start`, read from the cache.
    pub fn rows(&self, start: u32, count: u32) -> Vec<LiveGuideRow> {
        let now = self.vm.window().window.now;
        self.vm
            .rows(start, count)
            .into_iter()
            .map(|r| {
                LiveGuideRow::new(r, |channel, cell| {
                    let end = self.vm.program_end(channel, cell);
                    swiftly_vm::live_texts::remaining_text(&self.translator, now, end)
                })
            })
            .collect()
    }

    pub fn send(&self, intent: LiveGuideIntent) {
        (self.send)(intent.into());
    }

    /// What the grid area shows: the rows, or the text of an empty group.
    pub fn body(&self) -> LiveGuideBody {
        match self.vm.body() {
            gvm::GuideBody::Grid => LiveGuideBody::Grid,
            gvm::GuideBody::EmptyGroup { group, text_key } => {
                let title = (self.group_title)(&group);
                LiveGuideBody::EmptyGroup {
                    text: self.translator.t(text_key).replace("%@", &title),
                    group,
                }
            }
        }
    }

    /// Row indexes of the channel list's search hits in the shown rows.
    pub fn search_hits(&self) -> Vec<u32> {
        self.vm.search_hits()
    }

    /// The cell of a row at an instant (UTC ms), `None` for a gap.
    pub fn cell_at(&self, row: u32, at: i64) -> Option<u32> {
        self.vm.cell_at(row, at)
    }

    /// Where the focus starts when the guide opens.
    pub fn initial_focus(&self) -> LiveFocus {
        self.vm.initial_focus().into()
    }

    /// The focus after the rows changed: follows what airs now until the person moves, then keeps its time.
    pub fn refocus(&self, row: u32, cell: u32) -> LiveFocus {
        self.vm.refocus(gvm::Focus { row, cell }).into()
    }

    /// The person's focus goes to what a row shows at an instant (UTC ms); `None` for a row without cells.
    pub fn focus_at(&self, row: u32, at: i64) -> Option<LiveFocus> {
        self.vm.focus_at(row, at).map(Into::into)
    }

    /// Where a step on the grid lands.
    pub fn neighbour(&self, row: u32, cell: u32, dir: LiveDir) -> LiveNeighbour {
        match self.vm.neighbour(row, cell, dir.into()) {
            gvm::Neighbour::Cell(f) => LiveNeighbour::Cell { focus: f.into() },
            gvm::Neighbour::Paged { row, at } => LiveNeighbour::Paged { row, at },
            gvm::Neighbour::Edge => LiveNeighbour::Edge,
        }
    }

    /// The ready lines of row `row` as a channel row shows them: `at` is `None` for the airing row ("Jetzt"), else the
    /// chosen time (UTC ms). `None` when the row does not exist.
    pub fn row_texts(&self, row: u32, at: Option<i64>) -> Option<LiveRowTexts> {
        self.vm.row_texts(row, at).map(|t| LiveRowTexts {
            range_text: t.range_text,
            after_text: t.after_text,
        })
    }

    /// What a selected cell says (title, resolved time text, genre).
    pub fn cell_detail(&self, row: u32, cell: u32) -> Option<LiveCellDetail> {
        self.vm.cell_detail(row, cell).map(Into::into)
    }

    /// OK or a tap on a cell: a program on air is tuned, another one answers with its detail.
    pub fn activate(&self, row: u32, cell: u32) -> LiveActivation {
        match (self.activate)(row, cell) {
            gvm::Activation::Tune(c) => LiveActivation::Tune { channel_id: c.0 },
            gvm::Activation::Detail(d) => LiveActivation::Detail { detail: d.into() },
            gvm::Activation::Nothing => LiveActivation::Nothing,
        }
    }
}

// ---- channel list ----------------------------------------------------------------------------------

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveChannelCard {
    pub id: String,
    pub number: String,
    pub name: String,
    pub logo: Option<LiveImage>,
    /// Initials for the fallback tile.
    pub initials: String,
    /// Hue (0 to 359) for the fallback tile.
    pub hue: u16,
    pub favourite: bool,
}

impl LiveChannelCard {
    fn new(c: cvm::ChannelCard, addresses: Option<&swiftly_images::ImageAddress>) -> Self {
        Self {
            id: c.id.0,
            number: c.number,
            name: c.name,
            logo: c.logo.and_then(|l| LiveImage::resolve(l, addresses)),
            initials: c.initials,
            hue: c.hue,
            favourite: c.favourite,
        }
    }
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveProgramCard {
    pub title: String,
    pub start: i64,
    pub end: i64,
    /// The episode's own title, when the server has one.
    pub episode_title: Option<String>,
    /// "S1 · F2" in the user's language, when season and episode are known.
    pub episode_label: Option<String>,
    /// Catalogue keys of the flags that apply ("Neu", "Live", "Wiederholung", "HD").
    pub flags: Vec<String>,
    /// The content rating as the server prints it.
    pub rating: Option<String>,
}

impl From<cvm::ProgramCard> for LiveProgramCard {
    fn from(p: cvm::ProgramCard) -> Self {
        Self {
            title: p.title,
            start: p.start,
            end: p.end,
            episode_title: p.episode_title,
            episode_label: p.episode_label,
            flags: p.flags.into_iter().map(str::to_owned).collect(),
            rating: p.rating,
        }
    }
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveChannelRow {
    pub channel: LiveChannelCard,
    pub now: Option<LiveProgramCard>,
    pub next: Option<LiveProgramCard>,
    pub progress: Option<f32>,
    /// Accessibility label: number, name, what is on.
    pub label: String,
    /// "Noch 12 Min." for the running program, resolved in the user's language; the shell never formats it.
    pub remaining_text: Option<String>,
    /// "Danach 20:15 Titel" or "Danach keine Daten" while a program airs; `None` when nothing airs.
    pub after_text: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveOnNowCard {
    pub channel: LiveChannelCard,
    pub program: LiveProgramCard,
    pub progress: f32,
    pub label: String,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveEntryPart {
    pub digits: String,
    /// The channel these digits would tune.
    pub candidate: Option<LiveChannelCard>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveChannelGroup {
    pub id: String,
    /// Key of the catalogue; the core resolves it for the shell's language.
    pub title_key: String,
    /// The title in the user's language (the shell shows this one).
    pub title: String,
    pub count: u32,
}

/// What the list shows (one answer a shell draws).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveListView {
    Idle,
    Loading,
    Rows,
    EmptyGroup,
    NoChannels,
    /// Channels exist but every one is hidden: offer `hidden_channels()`.
    AllHidden,
    /// The last refresh failed; the cached rows stay.
    Stale {
        failure: LiveFailure,
    },
    /// There is no network; the cached rows stay. `since` is when the list noticed (UTC ms).
    Offline {
        since: i64,
    },
    /// The first load after `Offline` worked: show "Wieder online." for a moment, then the rows.
    BackOnline,
    /// The load failed and there is nothing cached.
    Failed {
        failure: LiveFailure,
    },
}

impl From<cvm::ListView> for LiveListView {
    fn from(v: cvm::ListView) -> Self {
        match v {
            cvm::ListView::Idle => Self::Idle,
            cvm::ListView::Loading => Self::Loading,
            cvm::ListView::Rows => Self::Rows,
            cvm::ListView::EmptyGroup => Self::EmptyGroup,
            cvm::ListView::NoChannels => Self::NoChannels,
            cvm::ListView::AllHidden => Self::AllHidden,
            cvm::ListView::Stale(f) => Self::Stale { failure: f.into() },
            cvm::ListView::Offline { since } => Self::Offline { since },
            cvm::ListView::BackOnline => Self::BackOnline,
            cvm::ListView::Failed(f) => Self::Failed { failure: f.into() },
        }
    }
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveChannelsIntent {
    Open,
    Visible {
        on: bool,
    },
    /// A place that shows channels ("home", "search", "page") is in sight or gone; the list loads again every five
    /// minutes while any of them is. `Visible` is one more place.
    InUse {
        place: String,
        on: bool,
    },
    Refresh,
    /// A group id (`all`, `favourites`, `movies`, `sports`, `news`, `kids`, `tag:<name>`).
    Group {
        id: String,
    },
    ToggleFavourite {
        channel_id: String,
    },
    Hide {
        channel_id: String,
        hidden: bool,
    },
    /// A digit key (0 to 9) and the time it was pressed at (UTC ms).
    Digit {
        digit: u8,
        at_ms: i64,
    },
    /// The separator key (".").
    Separator {
        at_ms: i64,
    },
    ClearDigits,
    /// Tune the channel before the current one.
    PreviousChannel,
    /// The search text; empty means no search.
    Search {
        text: String,
    },
    FavouritesFirst {
        on: bool,
    },
    /// The list order: the key of the setting `liveSortierung` ("nummer", "name", "zuletzt").
    Sort {
        key: String,
    },
    /// The rows on screen.
    Window {
        first: u32,
        count: u32,
    },
}

impl From<LiveChannelsIntent> for cvm::ChannelsIntent {
    fn from(i: LiveChannelsIntent) -> Self {
        use LiveChannelsIntent as I;
        match i {
            I::Open => Self::Open,
            I::Visible { on } => Self::Visible(on),
            I::InUse { place, on } => Self::InUse { place, on },
            I::Refresh => Self::Refresh,
            I::Group { id } => Self::Group(id),
            I::ToggleFavourite { channel_id } => Self::ToggleFavourite(lt::ChannelId(channel_id)),
            I::Hide { channel_id, hidden } => Self::Hide(lt::ChannelId(channel_id), hidden),
            I::Digit { digit, at_ms } => Self::Digit(digit, at_ms),
            I::Separator { at_ms } => Self::Separator(at_ms),
            I::ClearDigits => Self::ClearDigits,
            I::PreviousChannel => Self::PreviousChannel,
            I::Search { text } => Self::Search(text),
            I::FavouritesFirst { on } => Self::FavouritesFirst(on),
            I::Sort { key } => Self::Sort(lt::groups::ChannelSort::from_key(&key)),
            I::Window { first, count } => Self::Window { first, count },
        }
    }
}

/// What the shell must do after an intent. Fetches are not here: the core runs them.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveChannelsEffect {
    /// Tune this channel (number entry).
    Tune { channel_id: String },
    /// Write the setting `liveFavoritenLokal` (oldest first).
    SaveLocalFavourites { channel_ids: Vec<String> },
    /// Write the setting `liveVersteckt`.
    SaveHidden { channel_ids: Vec<String> },
    /// A refused favourite change was rolled back; show `message` in the strip every refused action uses.
    FavouriteRolledBack { channel_id: String, message: String },
    /// Write the setting `liveSortierung`.
    SaveSort { key: String },
    /// The typed number matches no visible channel.
    NoSuchChannel { number: String },
}

/// The channel list's state, the favourite store and the work the core does for it.
struct ChannelsCore {
    vm: Arc<ChannelsVm<LocalFavourites>>,
    source: Arc<Source>,
    epg: EpgCache,
    scope: Scope,
    spawner: Arc<dyn Spawner>,
    clock: Arc<dyn swiftly_vm::Clock>,
    translator: Translator,
    /// Resolves channel logos into complete addresses.
    images: Option<swiftly_vm::ImageAddresses>,
    /// What the shell has to do or store, for `take_effects`.
    pending: Mutex<Vec<LiveChannelsEffect>>,
    /// Set when the list belongs to a [`LiveTvVm`]: a tune goes to its session, not to the shell.
    router: OnceLock<Router>,
}

type Router = Arc<dyn Fn(Vec<cvm::Effect>) -> Vec<cvm::Effect> + Send + Sync>;

/// Hours of guide asked around now for a now/next answer.
const NOW_NEXT_BEHIND_MS: i64 = 3 * 3_600_000;
const NOW_NEXT_AHEAD_MS: i64 = 6 * 3_600_000;

impl ChannelsCore {
    fn card(&self, c: cvm::ChannelCard) -> LiveChannelCard {
        let addresses = self.images.as_ref().map(swiftly_vm::ImageAddresses::now);
        LiveChannelCard::new(c, addresses.as_ref())
    }

    fn route(&self, effects: Vec<cvm::Effect>) -> Vec<cvm::Effect> {
        match self.router.get() {
            Some(r) => r(effects),
            None => effects,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn now_ms(&self) -> i64 {
        (self.clock.now() * 1000.0) as i64
    }

    /// Runs the fetches itself; returns what is left for the shell.
    fn drive(self: &Arc<Self>, effects: Vec<cvm::Effect>) -> Vec<LiveChannelsEffect> {
        let mut shell = Vec::new();
        for e in effects {
            let hint = e.hint();
            match e {
                cvm::Effect::LoadCached => {
                    let this = Arc::clone(self);
                    self.spawn(async move {
                        let cached = this.epg.channels(&this.scope);
                        if !cached.is_empty() {
                            if let Some(secs) = this.epg.channels_fetched(&this.scope) {
                                this.feed(ChannelsInput::CacheTime((secs * 1000.0) as i64));
                            }
                            this.feed(ChannelsInput::Cached(cached));
                        }
                    });
                }
                cvm::Effect::FetchChannels => {
                    let this = Arc::clone(self);
                    self.spawn(async move {
                        let input = match this.source.refresh_channels().await {
                            Ok(list) => ChannelsInput::Loaded(list),
                            Err(f) => ChannelsInput::LoadFailed(f),
                        };
                        this.feed(input);
                    });
                }
                cvm::Effect::FetchNowNext(ids) => {
                    let this = Arc::clone(self);
                    self.spawn(async move {
                        let now = this.now_ms();
                        let input = match this
                            .source
                            .programs(&ids, now - NOW_NEXT_BEHIND_MS, now + NOW_NEXT_AHEAD_MS, 0)
                            .await
                        {
                            Ok(programs) => ChannelsInput::NowNext(
                                ids.iter()
                                    .map(|id| lt::now_next::now_next(id, &programs, now))
                                    .collect(),
                            ),
                            Err(_) => ChannelsInput::NowNextFailed,
                        };
                        this.feed(input);
                    });
                }
                cvm::Effect::FetchOnNow => {
                    let this = Arc::clone(self);
                    self.spawn(async move {
                        let now = this.now_ms();
                        let limit = u32::try_from(cvm::SHELF_LIMIT).unwrap_or(20);
                        let input = match this.source.on_now(limit).await {
                            // One answer per channel, by the same rule as the rows: two programs may overlap.
                            Ok(programs) => {
                                let mut ids: Vec<lt::ChannelId> =
                                    programs.iter().map(|p| p.channel.clone()).collect();
                                ids.sort();
                                ids.dedup();
                                ChannelsInput::OnNow(
                                    ids.iter()
                                        .map(|id| lt::now_next::now_next(id, &programs, now))
                                        .collect(),
                                )
                            }
                            Err(_) => ChannelsInput::NowNextFailed,
                        };
                        this.feed(input);
                    });
                }
                cvm::Effect::WakeAt(at) => {
                    let this = Arc::clone(self);
                    self.spawn(async move {
                        let wait = u64::try_from((at - this.now_ms()).max(0)).unwrap_or(0);
                        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                        let now = this.now_ms();
                        this.feed(ChannelsInput::Clock(now));
                    });
                }
                // The provider writes server favourites itself (`with_provider`).
                cvm::Effect::SetServerFavourite { .. } => {}
                cvm::Effect::Tune(id) => shell.push(LiveChannelsEffect::Tune { channel_id: id.0 }),
                cvm::Effect::SaveLocalFavourites(ids) => {
                    shell.push(LiveChannelsEffect::SaveLocalFavourites {
                        channel_ids: ids.into_iter().map(|i| i.0).collect(),
                    });
                }
                cvm::Effect::SaveHidden(ids) => shell.push(LiveChannelsEffect::SaveHidden {
                    channel_ids: ids.into_iter().map(|i| i.0).collect(),
                }),
                cvm::Effect::SaveSort(sort) => shell.push(LiveChannelsEffect::SaveSort {
                    key: sort.key().to_owned(),
                }),
                cvm::Effect::FavouriteRolledBack(id) => {
                    shell.push(LiveChannelsEffect::FavouriteRolledBack {
                        channel_id: id.0,
                        message: self.translator.t(hint.unwrap_or_default()),
                    });
                }
                cvm::Effect::NoSuchChannel(number) => {
                    shell.push(LiveChannelsEffect::NoSuchChannel { number });
                }
            }
        }
        shell
    }

    /// An answer of a background task: applied, and what it leaves for the shell is queued.
    fn feed(self: &Arc<Self>, input: ChannelsInput) {
        let effects = self.route(self.vm.apply(input));
        self.hand_over(self.drive(effects));
    }

    /// Queues what the shell has to do for `take_effects`, the one way out: a return value could be dropped unseen.
    fn hand_over(&self, shell: Vec<LiveChannelsEffect>) {
        if !shell.is_empty() {
            self.pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(shell);
            // The bell rang before the effects were queued: ring again, or a shell that reads at once misses them.
            self.vm.announce();
        }
    }

    fn spawn(&self, task: impl std::future::Future<Output = ()> + Send + 'static) {
        self.spawner.spawn(Box::pin(task));
    }
}

/// The channel list view model.
#[derive(uniffi::Object)]
pub struct LiveChannelsVm {
    core: Arc<ChannelsCore>,
}

#[cfg(test)]
impl LiveChannelsVm {
    /// The server's channel list arrived (tests only: the real list comes from the provider).
    pub(crate) fn loaded_for_test(&self, channels: Vec<lt::Channel>) {
        self.core.feed(ChannelsInput::Loaded(channels));
    }
}

#[uniffi::export]
impl LiveChannelsVm {
    pub fn version(&self) -> u64 {
        self.core.vm.version()
    }

    /// Returns at once when the view model is newer than `seen`, else waits (changes coalesce).
    /// `Change.parts` holds the `live_channels_part_*` bits.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.core.vm.changed(seen).await)
    }

    /// Applies an intent. What the shell has to do or store for it waits in [`Self::take_effects`].
    pub fn send(&self, intent: LiveChannelsIntent) {
        let effects = self.core.route(self.core.vm.send(intent.into()));
        self.core.hand_over(self.core.drive(effects));
    }

    /// The host clock tick (every 60 s while the screen is on): moves progress bars and the typing pause.
    pub fn tick(&self) {
        self.core.feed(ChannelsInput::Clock(self.core.now_ms()));
    }

    /// What the shell has to do or store: lists to save, a refused favourite, a number typed that has no channel. Each is
    /// returned once. Call it after `changed`, and right after `send` where the answer must not wait.
    pub fn take_effects(&self) -> Vec<LiveChannelsEffect> {
        let mut out = std::mem::take(
            &mut *self
                .core
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for e in self.core.vm.take_events() {
            out.extend(self.core.drive(self.core.route(vec![e])));
        }
        out
    }

    pub fn view(&self) -> LiveListView {
        self.core.vm.state().view().into()
    }

    /// When the list on screen was fetched (unix ms): the stored copy or the last server answer.
    pub fn fetched(&self) -> Option<i64> {
        self.core.vm.state().cache_fetched()
    }

    /// "Aktualisiert vor 2 Min." while the list is stale or offline and its fetch time is known;
    /// nothing otherwise.
    pub fn updated_text(&self) -> Option<String> {
        let state = self.core.vm.state();
        if !matches!(
            state.view(),
            cvm::ListView::Stale(_) | cvm::ListView::Offline { .. }
        ) {
            return None;
        }
        state
            .cache_fetched()
            .map(|f| updated_text(&self.core.translator, self.core.now_ms(), f))
    }

    pub fn active_group(&self) -> String {
        self.core.vm.state().active_group().to_owned()
    }

    pub fn groups(&self) -> Vec<LiveChannelGroup> {
        self.core
            .vm
            .state()
            .groups()
            .into_iter()
            .map(|g| LiveChannelGroup {
                id: g.id,
                title: self.core.translator.t(&g.title_key),
                title_key: g.title_key,
                count: g.count,
            })
            .collect()
    }

    /// `count` rows of the list from row `start`.
    pub fn rows(&self, start: u32, count: u32) -> Vec<LiveChannelRow> {
        let now = self.core.now_ms();
        self.core
            .vm
            .state()
            .rows(start, count)
            .into_iter()
            .map(|r| self.core.row_of(r, now))
            .collect()
    }

    /// The row of one channel, whatever group is chosen: what the player shows about the channel it plays.
    pub fn row_of(&self, channel_id: String) -> Option<LiveChannelRow> {
        let row = self.core.vm.state().row_of(&lt::ChannelId(channel_id))?;
        Some(self.core.row_of(row, self.core.now_ms()))
    }

    pub fn entry(&self) -> LiveEntryPart {
        let e = self.core.vm.state().entry();
        LiveEntryPart {
            digits: e.digits,
            candidate: e.candidate.map(|c| self.core.card(c)),
        }
    }

    /// Row indexes of the search hits.
    pub fn search_hits(&self) -> Vec<u32> {
        self.core.vm.state().search_hits().channels
    }

    /// The channels the search finds in the whole list, whatever group is chosen, best match first.
    pub fn search_rows(&self) -> Vec<LiveChannelRow> {
        let now = self.core.now_ms();
        self.core
            .vm
            .state()
            .search_rows()
            .into_iter()
            .map(|r| self.core.row_of(r, now))
            .collect()
    }

    /// The search result of the list: channel rows, programs on air now, programs that start later.
    pub fn search(&self) -> LiveSearchHits {
        let state = self.core.vm.state();
        let h = state.search_hits();
        let now = self.core.now_ms();
        let zone = swiftly_vm::system_zone();
        let make = |hit: swiftly_livetv::search::ProgramHit, airing: bool| {
            let name = state
                .channel(&hit.channel)
                .map(|c| c.name.as_str())
                .unwrap_or_default();
            let (start, end) = (hit.program.start, hit.program.end);
            LiveProgramHit {
                meta_text: hit_meta_text(
                    &self.core.translator,
                    &*zone,
                    name,
                    start,
                    end,
                    now,
                    airing,
                ),
                day_meta_text: hit_day_meta_text(
                    &self.core.translator,
                    &*zone,
                    name,
                    start,
                    end,
                    now,
                    airing,
                ),
                start_text: clock_text(&*zone, start),
                channel_id: hit.channel.0,
                title: hit.program.title,
                episode_title: hit.program.episode_title,
                start,
                end,
            }
        };
        LiveSearchHits {
            channels: h.channels,
            airing: h.airing.into_iter().map(|x| make(x, true)).collect(),
            later: h.later.into_iter().map(|x| make(x, false)).collect(),
            waiting: h.waiting,
        }
    }

    /// The on-now shelf (home page and list header).
    pub fn on_now(&self) -> Vec<LiveOnNowCard> {
        self.core
            .vm
            .state()
            .on_now()
            .into_iter()
            .map(|c| LiveOnNowCard {
                channel: self.core.card(c.channel),
                program: c.program.into(),
                progress: c.progress,
                label: c.label,
            })
            .collect()
    }

    /// Channel ids in zap order (up/down in the player).
    pub fn zap_order(&self) -> Vec<String> {
        self.core
            .vm
            .state()
            .zap_order()
            .into_iter()
            .map(|c| c.0)
            .collect()
    }

    /// The channels of a group for the player's list.
    pub fn mini_list(&self, group: String) -> Vec<LiveChannelCard> {
        self.core
            .vm
            .state()
            .mini_list(&group)
            .into_iter()
            .map(|c| self.core.card(c))
            .collect()
    }

    /// The channels the user hid (edit page).
    pub fn hidden_channels(&self) -> Vec<LiveChannelCard> {
        self.core
            .vm
            .state()
            .hidden_channels()
            .into_iter()
            .map(|c| self.core.card(c))
            .collect()
    }

    /// The channel tuned last.
    pub fn last_channel(&self) -> Option<LiveChannelCard> {
        self.core
            .vm
            .state()
            .last_channel()
            .map(|c| self.core.card(c))
    }

    /// The channel before the current one ("Zurück zu X").
    pub fn previous_channel(&self) -> Option<LiveChannelCard> {
        self.core
            .vm
            .state()
            .prev_channel()
            .map(|c| self.core.card(c))
    }

    /// A channel was tuned (feeds `last_channel` and `previous_channel`).
    pub fn tuned(&self, channel_id: String) {
        self.core
            .feed(ChannelsInput::Tuned(lt::ChannelId(channel_id)));
    }

    /// Whether favourites live on the server (Jellyfin, Emby) or on this device (Plex): decides the edit page text.
    pub fn favourites_on_server(&self) -> bool {
        self.core.source.family() != lt::ServerFamily::Plex
    }
}

// ---- tabs ----------------------------------------------------------------------------------------------

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppTab {
    Start,
    Movies,
    Series,
    Watchlist,
    Downloads,
    LiveTv,
    Search,
    Profile,
}

impl From<tabs::AppTab> for AppTab {
    fn from(t: tabs::AppTab) -> Self {
        match t {
            tabs::AppTab::Start => Self::Start,
            tabs::AppTab::Movies => Self::Movies,
            tabs::AppTab::Series => Self::Series,
            tabs::AppTab::Watchlist => Self::Watchlist,
            tabs::AppTab::Downloads => Self::Downloads,
            tabs::AppTab::LiveTv => Self::LiveTv,
            tabs::AppTab::Search => Self::Search,
            tabs::AppTab::Profile => Self::Profile,
        }
    }
}

impl From<AppTab> for tabs::AppTab {
    fn from(t: AppTab) -> Self {
        match t {
            AppTab::Start => Self::Start,
            AppTab::Movies => Self::Movies,
            AppTab::Series => Self::Series,
            AppTab::Watchlist => Self::Watchlist,
            AppTab::Downloads => Self::Downloads,
            AppTab::LiveTv => Self::LiveTv,
            AppTab::Search => Self::Search,
            AppTab::Profile => Self::Profile,
        }
    }
}

/// Which tab set is in use and where the download count shows.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppTabLayout {
    /// The Downloads tab carries the count.
    Standard { downloads_badge: Option<u32> },
    /// Live TV in the Downloads slot, the count on the profile picture.
    WithLiveTv { profile_badge: Option<u32> },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct AppTabInputs {
    pub live_available: bool,
    pub live_enabled: bool,
    pub wide: bool,
    pub watchlist: bool,
    pub downloads_on: bool,
    pub hidden: Vec<AppTab>,
    pub active_downloads: u32,
}

impl From<AppTabInputs> for tabs::TabInputs {
    fn from(i: AppTabInputs) -> Self {
        Self {
            live_available: i.live_available,
            live_enabled: i.live_enabled,
            wide: i.wide,
            watchlist: i.watchlist,
            downloads_on: i.downloads_on,
            hidden: i
                .hidden
                .into_iter()
                .map(Into::into)
                .collect::<BTreeSet<_>>(),
            active_downloads: tabs::ActiveDownloads(i.active_downloads),
        }
    }
}

impl From<&tabs::TabInputs> for AppTabInputs {
    fn from(i: &tabs::TabInputs) -> Self {
        Self {
            live_available: i.live_available,
            live_enabled: i.live_enabled,
            wide: i.wide,
            watchlist: i.watchlist,
            downloads_on: i.downloads_on,
            hidden: i.hidden.iter().copied().map(Into::into).collect(),
            active_downloads: i.active_downloads.0,
        }
    }
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum AppTabsIntent {
    LiveAvailability {
        on: bool,
    },
    /// The setting `liveAktiv`.
    LiveEnabled {
        on: bool,
    },
    Wide {
        on: bool,
    },
    Watchlist {
        on: bool,
    },
    DownloadsOn {
        on: bool,
    },
    /// The hidden tabs, replaced as a whole.
    Hidden {
        tabs: Vec<AppTab>,
    },
    /// Titles queued or loading (`StoragePart::active` of the downloads view model).
    ActiveDownloads {
        count: u32,
    },
    Select {
        tab: AppTab,
    },
}

impl From<AppTabsIntent> for tabs::TabsIntent {
    fn from(i: AppTabsIntent) -> Self {
        match i {
            AppTabsIntent::LiveAvailability { on } => Self::LiveAvailability(on),
            AppTabsIntent::LiveEnabled { on } => Self::LiveEnabled(on),
            AppTabsIntent::Wide { on } => Self::Wide(on),
            AppTabsIntent::Watchlist { on } => Self::Watchlist(on),
            AppTabsIntent::DownloadsOn { on } => Self::DownloadsOn(on),
            AppTabsIntent::Hidden { tabs } => {
                Self::Hidden(tabs.into_iter().map(Into::into).collect())
            }
            AppTabsIntent::ActiveDownloads { count } => {
                Self::ActiveDownloads(tabs::ActiveDownloads(count))
            }
            AppTabsIntent::Select { tab } => Self::Select(tab.into()),
        }
    }
}

/// The app's tab layout as one state. The shell feeds the inputs and draws `tabs()`.
#[derive(uniffi::Object)]
pub struct AppTabsVm {
    state: Mutex<tabs::AppTabsState>,
    version: tokio::sync::watch::Sender<u64>,
}

#[uniffi::export]
impl AppTabsVm {
    #[uniffi::constructor]
    pub fn new(inputs: AppTabInputs) -> Arc<Self> {
        let (version, _) = tokio::sync::watch::channel(1);
        Arc::new(Self {
            state: Mutex::new(tabs::AppTabsState::new(inputs.into())),
            version,
        })
    }

    pub fn version(&self) -> u64 {
        *self.version.borrow()
    }

    /// Returns the version once it is newer than `seen` (at once when it already is).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<u64, CoreError> {
        let mut rx = self.version.subscribe();
        loop {
            let v = *rx.borrow_and_update();
            if v > seen || rx.changed().await.is_err() {
                return Ok(v.max(*rx.borrow()));
            }
        }
    }

    pub fn tabs(&self) -> Vec<AppTab> {
        self.locked().tabs().into_iter().map(Into::into).collect()
    }

    pub fn layout(&self) -> AppTabLayout {
        match self.locked().layout() {
            tabs::TabLayout::Standard { downloads_badge } => {
                AppTabLayout::Standard { downloads_badge }
            }
            tabs::TabLayout::WithLiveTv { profile_badge } => {
                AppTabLayout::WithLiveTv { profile_badge }
            }
        }
    }

    pub fn selected(&self) -> AppTab {
        self.locked().selected().into()
    }

    pub fn inputs(&self) -> AppTabInputs {
        AppTabInputs::from(self.locked().inputs())
    }

    pub fn send(&self, intent: AppTabsIntent) {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let next = tabs::reduce(guard.clone(), intent.into());
        if *guard != next {
            *guard = next;
            drop(guard);
            self.version.send_modify(|v| *v += 1);
        }
    }
}

impl AppTabsVm {
    fn locked(&self) -> std::sync::MutexGuard<'_, tabs::AppTabsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

// ---- guide: focus, detail, activation, body -------------------------------------------------------------

/// A direction on the grid.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveDir {
    Up,
    Down,
    Left,
    Right,
}

impl From<LiveDir> for gvm::Dir {
    fn from(d: LiveDir) -> Self {
        match d {
            LiveDir::Up => Self::Up,
            LiveDir::Down => Self::Down,
            LiveDir::Left => Self::Left,
            LiveDir::Right => Self::Right,
        }
    }
}

/// A cell of the grid: the row among the shown rows, the cell in that row.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveFocus {
    pub row: u32,
    pub cell: u32,
}

impl From<gvm::Focus> for LiveFocus {
    fn from(f: gvm::Focus) -> Self {
        Self {
            row: f.row,
            cell: f.cell,
        }
    }
}

/// Where a step on the grid lands.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveNeighbour {
    Cell {
        focus: LiveFocus,
    },
    /// The step crossed the window edge and the guide switched day: focus `cell_at(row, at)` once the rows are there.
    Paged {
        row: u32,
        at: i64,
    },
    /// Nothing there.
    Edge,
}

/// The ready lines of a channel row of the guide at a chosen time (or now).
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveRowTexts {
    /// For a chosen time: "seit 20:15, bis 21:45" when the program started before it, else "20:15–21:45".
    /// `None` for the airing row and when nothing airs.
    pub range_text: Option<String>,
    /// "Danach 21:45 Titel" or "Danach keine Daten" (airing row); for a chosen time only when a next program
    /// exists. `None` when nothing airs.
    pub after_text: Option<String>,
}

/// What a selected cell says. `time_text` is resolved in the user's language and zone.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveCellDetail {
    pub channel_id: String,
    pub title: String,
    pub episode_title: Option<String>,
    pub time_text: String,
    /// "20:15–21:45".
    pub time_range: String,
    /// "noch 55 Min." in lower case for mid-line use; only while the program airs.
    pub remaining_inline: Option<String>,
    pub genre: Option<String>,
    /// The program's description, when the server sent one.
    pub overview: Option<String>,
    pub airing: bool,
    /// "Sport \u{b7} 45 Min. \u{b7} in 1 Std. 5 Min." (genre, length, time until it starts, or time left).
    pub meta_text: String,
    /// The button that tunes the channel: "Das Erste einschalten".
    pub tune_label: String,
}

impl From<gvm::CellDetail> for LiveCellDetail {
    fn from(d: gvm::CellDetail) -> Self {
        Self {
            channel_id: d.channel.0,
            title: d.title,
            episode_title: d.episode_title,
            time_text: d.time_text,
            time_range: d.time_range,
            remaining_inline: d.remaining_inline,
            genre: d.genre,
            overview: d.overview,
            airing: d.airing,
            meta_text: d.meta_text,
            tune_label: d.tune_label,
        }
    }
}

/// What OK or a tap on a cell did.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // a uniffi enum: its shape is the foreign API, one short-lived value per tap
pub enum LiveActivation {
    /// The program airs now: the channel is tuned (the core already told the session).
    Tune {
        channel_id: String,
    },
    /// A program that has not started or has ended: show its detail.
    Detail {
        detail: LiveCellDetail,
    },
    Nothing,
}

/// What the grid area shows.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveGuideBody {
    Grid,
    /// The chosen group has no visible channel; `text` is resolved (the group's title is in it).
    EmptyGroup {
        group: String,
        text: String,
    },
}

/// A program that matched the search.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveProgramHit {
    pub channel_id: String,
    pub title: String,
    pub episode_title: Option<String>,
    pub start: i64,
    pub end: i64,
    /// Local start time `HH:mm` in the host zone.
    pub start_text: String,
    /// The line under the hit, ready: "Das Erste \u{b7} l\u{e4}uft \u{b7} noch 12 Min." (airing) or
    /// "Das Erste \u{b7} 20:15\u{2013}21:45" (later).
    pub meta_text: String,
    /// The line under the hit where the start time has its own column (TV): "Das Erste \u{b7} l\u{e4}uft \u{b7} noch 12 Min."
    /// (airing) or "Das Erste \u{b7} heute" / "Das Erste \u{b7} morgen" (later).
    pub day_meta_text: String,
}

/// The search of the channel list.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveSearchHits {
    /// Row indexes, best match first.
    pub channels: Vec<u32>,
    /// Programs on air now.
    pub airing: Vec<LiveProgramHit>,
    /// Programs that start later.
    pub later: Vec<LiveProgramHit>,
    /// Nothing is found so far, but the channels are still loading: do not say "Nichts gefunden" yet.
    #[uniffi(default = false)]
    pub waiting: bool,
}

// ---- the facade ------------------------------------------------------------------------------------------

/// "Aktualisiert vor 2 Min." for a guide fetched at `fetched_ms` (unix ms), seen at `now_ms`, resolved in `locale`'s language;
/// the shell never formats it.
#[uniffi::export]
pub fn live_updated_text(locale: String, now_ms: i64, fetched_ms: i64) -> String {
    updated_text(&Translator::new(Locale::parse(&locale)), now_ms, fetched_ms)
}

/// Bit of `Change.parts` of [`LiveTvVm`]: a busy tuner appeared, changed or went.
#[uniffi::export]
pub fn live_tv_part_busy() -> u32 {
    lvm::part::BUSY
}

/// Bit of `Change.parts` of [`LiveTvVm`]: the tab layout.
#[uniffi::export]
pub fn live_tv_part_tabs() -> u32 {
    lvm::part::TABS
}

/// Why a tune did not work.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveTuneFailure {
    /// `can_end`: the user may end the holder's stream (see `LiveTvVm::state().busy`).
    TunerBusy {
        holder: Option<String>,
        can_end: bool,
    },
    SourceDown,
    NotFound,
    /// 403: this account may not watch this channel.
    Denied,
    /// 401: the token is gone.
    SessionExpired,
    Timeout,
    Server {
        status: u16,
    },
    Offline,
    Stale,
}

impl From<&lt::TuneFailure> for LiveTuneFailure {
    fn from(f: &lt::TuneFailure) -> Self {
        match f {
            lt::TuneFailure::TunerBusy { holder, can_end } => Self::TunerBusy {
                holder: holder.clone(),
                can_end: *can_end,
            },
            lt::TuneFailure::SourceDown => Self::SourceDown,
            lt::TuneFailure::NotFound => Self::NotFound,
            lt::TuneFailure::Denied => Self::Denied,
            lt::TuneFailure::SessionExpired => Self::SessionExpired,
            lt::TuneFailure::Timeout => Self::Timeout,
            lt::TuneFailure::Server(status) => Self::Server { status: *status },
            lt::TuneFailure::Offline => Self::Offline,
            lt::TuneFailure::Stale => Self::Stale,
        }
    }
}

impl From<&LiveTuneFailure> for lt::TuneFailure {
    fn from(f: &LiveTuneFailure) -> Self {
        match f {
            LiveTuneFailure::TunerBusy { holder, can_end } => Self::TunerBusy {
                holder: holder.clone(),
                can_end: *can_end,
            },
            LiveTuneFailure::SourceDown => Self::SourceDown,
            LiveTuneFailure::NotFound => Self::NotFound,
            LiveTuneFailure::Denied => Self::Denied,
            LiveTuneFailure::SessionExpired => Self::SessionExpired,
            LiveTuneFailure::Timeout => Self::Timeout,
            LiveTuneFailure::Server { status } => Self::Server(*status),
            LiveTuneFailure::Offline => Self::Offline,
            LiveTuneFailure::Stale => Self::Stale,
        }
    }
}

/// The words for a failed tune, in the user's language.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveTuneFailureText {
    /// One short line.
    pub text: String,
    /// A second line (who holds the tuner), when there is one.
    pub detail: Option<String>,
}

/// How far back the playing stream can be stepped.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSeek {
    None,
    SinceTuneIn,
    Window { seconds: u32 },
}

/// What the live session is doing.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LivePhase {
    Idle,
    /// The user is zapping; the previous channel keeps playing until the pause ends.
    Selecting {
        channel_id: String,
    },
    Opening {
        channel_id: String,
    },
    Playing {
        channel_id: String,
        seek: LiveSeek,
    },
    Retuning {
        channel_id: String,
        attempt: u8,
    },
    Failed {
        channel_id: String,
        failure: LiveTuneFailure,
    },
    Closing,
}

/// A thing the session wants the shell to show once.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LiveNotice {
    /// Show logo and title of this channel at once (from the list).
    ShowInfoBar {
        channel_id: String,
    },
    TuneFailed {
        channel_id: String,
        failure: LiveTuneFailure,
    },
    Retuning {
        channel_id: String,
        attempt: u8,
    },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveSessionPart {
    pub version: u64,
    pub phase: LivePhase,
    /// Notices since the start, oldest first.
    pub notices: Vec<LiveNotice>,
    /// The channel that played last.
    pub tuned: Option<String>,
    /// A channel is tuned but no picture is up yet: show the spinner (the phase is `Playing` from the open).
    pub waiting_for_picture: bool,
}

/// What the shell sends the session (a tune goes through the channel list, the guide or `LiveTvVm::select`).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSessionIntent {
    /// Try the failed channel again.
    Retry,
    /// Leave: stop the engine and close the stream.
    Stop,
    /// The screen is (not) visible; never closes anything.
    Visible { on: bool },
    /// The app is (not) in the background; never closes anything.
    Background { on: bool },
    /// The first frame is up.
    FirstFrame,
    /// Channel up: the previous channel of the list, the last one after the first.
    ZapUp,
    /// Channel down: the next channel of the list, the first one after the last.
    ZapDown,
}

impl LiveSessionIntent {
    /// The session's own intent; `None` for a zap, which the facade turns into a tune.
    fn session_intent(self) -> Option<LiveIntent> {
        Some(match self {
            Self::ZapUp | Self::ZapDown => return None,
            Self::Retry => LiveIntent::Retry,
            Self::Stop => LiveIntent::Stop,
            Self::Visible { on } => LiveIntent::Visible(on),
            Self::Background { on } => LiveIntent::Background(on),
            Self::FirstFrame => LiveIntent::EngineFirstFrame,
        })
    }
}

/// Another viewer's session that may hold the tuner.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveBusyCandidate {
    pub session_id: String,
    pub user: Option<String>,
    pub device: Option<String>,
    pub channel: Option<String>,
}

/// A busy tuner the user may free.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveBusy {
    /// The channel that could not be tuned.
    pub channel_id: String,
    /// Never empty; the shell lists them when there are several (`LiveTvVm::end_session`).
    pub candidates: Vec<LiveBusyCandidate>,
    /// Ending the chosen session is running.
    pub ending: bool,
    /// Why the last end did not work, already in the user's language.
    pub failure_text: Option<String>,
}

/// The tab bar.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveTabs {
    pub tabs: Vec<AppTab>,
    /// Where the download count shows.
    pub layout: AppTabLayout,
    pub selected: AppTab,
}

/// What the facade itself shows (the parts have their own objects).
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveTvPart {
    pub version: u64,
    pub busy: Option<LiveBusy>,
    pub tabs: LiveTabs,
}

type Facade = lvm::LiveTvVm<Source, EngineAdapter, AnyReporter, LocalFavourites>;

/// The last channel and the streams left open, per server, in the host's key-value store.
struct KvSessionStore {
    kv: Arc<dyn KeyValueStore>,
    server: String,
}

impl KvSessionStore {
    fn key(&self, name: &str) -> String {
        format!("liveSession.{name}.{}", self.server)
    }
    fn read(&self, name: &str) -> Option<String> {
        String::from_utf8(self.kv.get(self.key(name))?).ok()
    }
    fn write(&self, name: &str, value: Option<String>) {
        match value {
            Some(v) => self.kv.set(self.key(name), v.into_bytes()),
            None => self.kv.remove(self.key(name)),
        }
    }
}

impl SessionStore for KvSessionStore {
    fn last(&self) -> Option<String> {
        self.read("last")
    }
    fn set_last(&self, value: Option<String>) {
        self.write("last", value);
    }
    fn open(&self) -> Option<String> {
        self.read("open")
    }
    fn set_open(&self, value: Option<String>) {
        self.write("open", value);
    }
}

/// Live TV as one object: channel list, guide, live session and player. See `LiveTv::live_tv_vm`.
#[derive(uniffi::Object)]
pub struct LiveTvVm {
    facade: Facade,
    channels: Arc<LiveChannelsVm>,
    guide: Arc<LiveGuideVm>,
    player: Arc<PlayerVm>,
    translator: Translator,
    /// "Übergeben an …" of the channel on air (`swiftly_vm::live_handoff`).
    handoff: Mutex<swiftly_vm::LiveHandoffState>,
}

impl LiveTvVm {
    fn build(
        tv: &LiveTv,
        engine: Arc<dyn PlayerEngine>,
        prefs: PlayerPrefs,
        session_id: String,
        tabs: AppTabInputs,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Arc<Self> {
        let (channels_vm, channels) = tv.make_channels(local_favourites, hidden);
        let (player_vm, player) =
            PlayerVm::build_live(&tv.host, &tv.kv, prefs, engine, tv.player_reporter());
        let tune: TuneFor = {
            let list = Arc::clone(&channels_vm);
            Arc::new(move |id| list.state().channel(id).map(|c| c.tune.clone()))
        };
        let spec: SpecFor = {
            let list = Arc::clone(&channels_vm);
            Arc::new(move |h| {
                let title = list
                    .state()
                    .channel(&h.channel)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                swiftly_vm::PlayerSpec {
                    item_id: h.channel.0.clone(),
                    title,
                    plan: swiftly_jellyfin::ReportPlan {
                        play_session_id: None,
                        media_source_id: None,
                        method: match h.method {
                            lt::PlayMethod::DirectPlay => swiftly_jellyfin::PlayMethod::DirectPlay,
                            lt::PlayMethod::Transcode { .. } => {
                                swiftly_jellyfin::PlayMethod::Transcode
                            }
                        },
                    },
                    request: swiftly_playback::player_state::EngineRequest {
                        item_id: h.channel.0.clone(),
                        streams: h.tracks.clone(),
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
            })
        };
        let session = LiveSessionVm::new(
            Arc::clone(&tv.source),
            tv.host.clone(),
            Arc::new(TokioSleeper),
            Arc::clone(&player_vm),
            Arc::new(KvSessionStore {
                kv: Arc::clone(&tv.kv),
                server: tv.server.clone(),
            }),
            lt::SessionIds { session_id },
            tune,
            spec,
        );
        let guide = GuideVm::new(
            Arc::clone(&tv.source),
            tv.host.clone(),
            tv.epg.clone(),
            tv.scope.clone(),
            Arc::new(TokioSleeper),
        );
        let facade = lvm::LiveTvVm::new(
            Arc::clone(&tv.source),
            tv.host.clone(),
            Arc::clone(&channels_vm),
            guide.clone(),
            session,
            player_vm,
            tabs.into(),
        );
        let translator = Translator::new(tv.locale.clone());
        {
            let f = facade.clone();
            let _ = channels
                .core
                .router
                .set(Arc::new(move |e| f.route_effects(e)));
        }
        // The channel watched last survives the process in the session store; the channel list only learns of tunes made
        // while it lives. Hand it the stored one, so the guide opens on that channel after a restart too.
        let stored_last = KvSessionStore {
            kv: Arc::clone(&tv.kv),
            server: tv.server.clone(),
        }
        .last()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| v.get("last").and_then(|id| id.as_str()).map(str::to_owned));
        if let Some(id) = stored_last {
            channels.core.feed(ChannelsInput::Tuned(lt::ChannelId(id)));
        }
        let guide_object = {
            let (send, activate) = (facade.clone(), facade.clone());
            let list = Arc::clone(&channels_vm);
            let names = translator.clone();
            Arc::new(LiveGuideVm {
                vm: guide,
                send: Arc::new(move |i| send.send_guide(i)),
                activate: Arc::new(move |r, c| activate.activate(r, c)),
                group_title: Arc::new(move |id| {
                    list.state()
                        .groups()
                        .into_iter()
                        .find(|g| g.id == id)
                        .map_or_else(|| id.to_owned(), |g| names.t(&g.title_key))
                }),
                translator: translator.clone(),
            })
        };
        Arc::new(Self {
            facade,
            channels,
            guide: guide_object,
            player,
            translator,
            handoff: Mutex::new(swiftly_vm::LiveHandoffState::Unavailable),
        })
    }
}

fn session_part(p: &swiftly_vm::live_session_vm::LiveSessionPart) -> LiveSessionPart {
    use lt::live_session::Phase;
    let phase = match &p.phase {
        Phase::Idle => LivePhase::Idle,
        Phase::Selecting { channel, .. } => LivePhase::Selecting {
            channel_id: channel.0.clone(),
        },
        Phase::Opening { attempt, .. } => LivePhase::Opening {
            channel_id: attempt.channel.0.clone(),
        },
        Phase::Playing(pl) => LivePhase::Playing {
            channel_id: pl.handle.channel.0.clone(),
            seek: match pl.handle.seekable {
                lt::SeekInfo::None => LiveSeek::None,
                lt::SeekInfo::SinceTuneIn => LiveSeek::SinceTuneIn,
                lt::SeekInfo::Window { seconds } => LiveSeek::Window { seconds },
            },
        },
        Phase::Retuning {
            attempt, number, ..
        } => LivePhase::Retuning {
            channel_id: attempt.channel.0.clone(),
            attempt: *number,
        },
        Phase::Failed { channel, cause, .. } => LivePhase::Failed {
            channel_id: channel.0.clone(),
            failure: cause.into(),
        },
        Phase::Closing { .. } => LivePhase::Closing,
    };
    LiveSessionPart {
        version: p.version,
        phase,
        notices: p
            .notices
            .iter()
            .map(|n| match n {
                lt::live_session::SessionNotice::ShowInfoBar(c) => LiveNotice::ShowInfoBar {
                    channel_id: c.0.clone(),
                },
                lt::live_session::SessionNotice::TuneFailed { channel, cause } => {
                    LiveNotice::TuneFailed {
                        channel_id: channel.0.clone(),
                        failure: cause.into(),
                    }
                }
                lt::live_session::SessionNotice::Retuning { channel, attempt } => {
                    LiveNotice::Retuning {
                        channel_id: channel.0.clone(),
                        attempt: *attempt,
                    }
                }
            })
            .collect(),
        tuned: p.tuned.as_ref().map(|c| c.0.clone()),
        waiting_for_picture: p.waiting_for_picture,
    }
}

/// Where the hand-over of the channel on air stands ("Übergeben an …").
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LiveHandoffPart {
    /// The channel on air cannot be handed over (Plex, nothing tuned): the shell hides the action.
    Unavailable,
    /// Can be handed over; nothing running.
    Idle,
    /// This device (takeover session id) is taking the channel over.
    Handing { device_id: String },
    /// The device was told to play the channel.
    Sent { name: String },
    /// The device could not be told; `reason` is a sentence for the user.
    Failed { reason: String },
}

impl From<swiftly_vm::LiveHandoffState> for LiveHandoffPart {
    fn from(s: swiftly_vm::LiveHandoffState) -> Self {
        use swiftly_vm::LiveHandoffState as S;
        match s {
            S::Unavailable => Self::Unavailable,
            S::Idle => Self::Idle,
            S::Handing { device_id } => Self::Handing { device_id },
            S::Sent { name } => Self::Sent { name },
            S::Failed { reason } => Self::Failed { reason },
        }
    }
}

impl LiveTvVm {
    /// The channel on air and the kind of server it comes through.
    fn on_air(&self) -> Option<(lt::ChannelId, swiftly_vm::LiveHandoffSource)> {
        let id = self.facade.session().state().tuned.clone()?;
        let tune = self.facade.channels().state().channel(&id)?.tune.clone();
        Some((id, swiftly_vm::LiveHandoffSource::of(&tune)))
    }

    /// The one place that moves the hand-over state.
    fn handoff_step(
        &self,
        event: swiftly_vm::LiveHandoffEvent,
    ) -> (
        swiftly_vm::LiveHandoffState,
        Option<swiftly_vm::LiveHandoffEffect>,
    ) {
        let mut g = self.handoff.lock().unwrap_or_else(PoisonError::into_inner);
        let (next, effect) = swiftly_vm::live_handoff_next(&g, event);
        *g = next.clone();
        (next, effect)
    }

    fn handoff_synced(&self) -> swiftly_vm::LiveHandoffState {
        let source = self.on_air().map(|(_, s)| s);
        self.handoff_step(swiftly_vm::LiveHandoffEvent::Tuned(source))
            .0
    }
}

#[uniffi::export]
impl LiveTvVm {
    /// The hand-over of the channel on air. `Unavailable`: show no "Übergeben an …" for it.
    pub fn handoff_state(&self) -> LiveHandoffPart {
        self.handoff_synced().into()
    }

    /// The result (`Sent`, `Failed`) was seen: back to `Idle`.
    pub fn dismiss_handoff(&self) {
        self.handoff_step(swiftly_vm::LiveHandoffEvent::Dismiss);
    }

    /// The device list of the player's "Übergeben an …" level, with the device being handed to marked busy.
    pub fn handoff_menu_input(
        &self,
        devices: Vec<crate::player_menus::PlayerMenuHandoffDevice>,
    ) -> crate::player_menus::PlayerMenuHandoffInput {
        use crate::player_menus::PlayerMenuHandoffInput as I;
        match self.handoff_synced() {
            swiftly_vm::LiveHandoffState::Handing { device_id } => I::Handing {
                devices,
                busy: device_id,
            },
            _ => I::Devices { devices },
        }
    }

    /// Hands the channel on air to another device (a `PlayerMenuAction::Handoff(id)` of the live player): sets
    /// `Handing` at once (read `handoff_state`), asks the server, and answers `Sent` or `Failed`. Nothing happens
    /// when no channel can be handed over or another hand-over runs. No position goes out.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn hand_over(
        &self,
        calls: Arc<crate::takeover_calls::TakeoverCalls>,
        device_id: String,
        name: String,
    ) -> Result<LiveHandoffPart, CoreError> {
        let _ = self.handoff_synced();
        let Some((channel, _)) = self.on_air() else {
            return Ok(self.handoff_synced().into());
        };
        let (_, effect) = self.handoff_step(swiftly_vm::LiveHandoffEvent::Choose {
            channel_id: channel.0,
            device_id,
        });
        let Some(swiftly_vm::LiveHandoffEffect::Deliver {
            channel_id,
            device_id,
        }) = effect
        else {
            return Ok(self.handoff_synced().into());
        };
        let event = match calls.play_live(&channel_id, &device_id, &name).await {
            Ok(name) => swiftly_vm::LiveHandoffEvent::Delivered { name },
            Err(reason) => swiftly_vm::LiveHandoffEvent::Refused { reason },
        };
        let result: LiveHandoffPart = self.handoff_step(event).0.into();
        self.close_after_handoff(&result);
        Ok(result)
    }
}

#[uniffi::export]
impl LiveTvVm {
    /// The version of the facade's own part (busy tuner, tabs).
    pub fn version(&self) -> u64 {
        self.facade.version()
    }

    /// Returns at once when the facade's part is newer than `seen`, else waits. `Change.parts` holds
    /// `live_tv_part_*` bits.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.facade.changed(seen).await)
    }

    /// The busy tuner and the tabs.
    pub fn tune_failure_text(&self, failure: LiveTuneFailure) -> LiveTuneFailureText {
        // After a refused `end_session` the second line says so; `LiveTvPart::busy` changes with it.
        let t = self
            .facade
            .tune_failure_text(&self.translator, &lt::TuneFailure::from(&failure));
        LiveTuneFailureText {
            text: t.text,
            detail: t.detail,
        }
    }

    pub fn state(&self) -> LiveTvPart {
        let p = self.facade.state();
        LiveTvPart {
            version: p.version,
            busy: p.busy.map(|b| LiveBusy {
                channel_id: b.channel.0,
                candidates: b
                    .candidates
                    .into_iter()
                    .map(|c| LiveBusyCandidate {
                        session_id: c.session_id,
                        user: c.user,
                        device: c.device,
                        channel: c.channel,
                    })
                    .collect(),
                ending: b.ending,
                failure_text: b.failure.map(|f| self.translator.t(f.text_key())),
            }),
            tabs: LiveTabs {
                tabs: p.tabs.tabs.into_iter().map(Into::into).collect(),
                layout: match p.tabs.layout {
                    tabs::TabLayout::Standard { downloads_badge } => {
                        AppTabLayout::Standard { downloads_badge }
                    }
                    tabs::TabLayout::WithLiveTv { profile_badge } => {
                        AppTabLayout::WithLiveTv { profile_badge }
                    }
                },
                selected: p.tabs.selected.into(),
            },
        }
    }

    /// The channel list (its tunes reach the session by themselves).
    pub fn channels(&self) -> Arc<LiveChannelsVm> {
        Arc::clone(&self.channels)
    }

    /// The guide (activating a cell that airs now tunes it).
    pub fn guide(&self) -> Arc<LiveGuideVm> {
        Arc::clone(&self.guide)
    }

    /// The player the session plays into: the hand-off to the player screen (`PlayerLoad.live`, `live_edge`).
    pub fn player(&self) -> Arc<PlayerVm> {
        Arc::clone(&self.player)
    }

    /// The version of the live session.
    pub fn session_version(&self) -> u64 {
        self.facade.session().version()
    }

    /// Returns at once when the session is newer than `seen`, else waits.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn session_changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.facade.session().changed(seen).await)
    }

    /// What the session is doing.
    pub fn session(&self) -> LiveSessionPart {
        session_part(&self.facade.session().state())
    }

    /// Tunes a channel.
    pub fn select(&self, channel_id: String) {
        self.facade.select(lt::ChannelId(channel_id));
    }

    pub fn send_session(&self, intent: LiveSessionIntent) {
        match intent {
            LiveSessionIntent::ZapUp => self.facade.zap(-1),
            LiveSessionIntent::ZapDown => self.facade.zap(1),
            other => {
                if let Some(i) = other.session_intent() {
                    self.facade.send_session(i);
                }
            }
        }
    }

    /// Switches the audio or subtitle track of the playing channel (server indexes).
    pub fn change_tracks(&self, audio: Option<i64>, subtitle: Option<i64>) {
        self.facade.change_tracks(audio, subtitle);
    }

    /// Ends the other viewer's session (one of `LiveBusy.candidates`) and tunes the channel again, once.
    pub fn end_session(&self, session_id: String) {
        self.facade.end_session(&session_id);
    }

    /// A change of the tab inputs or the selection.
    pub fn send_tabs(&self, intent: AppTabsIntent) {
        self.facade.send_tabs(intent.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_vm::live_texts::remaining_text;

    /// F-250: the running program says its time left from the guide alone, without a loaded now/next of the channel.
    #[test]
    fn a_running_guide_cell_carries_its_own_time_left() {
        let min = 60_000;
        let cell = |start: i64, end: i64, airing: bool| lt::GuideCell {
            start: start * min,
            end: end * min,
            start_min: 0,
            end_min: 30,
            kind: lt::CellKind::Program(lt::ProgramId("p".into())),
            title: "Feature".into(),
            clipped_start: false,
            clipped_end: false,
            airing,
            label: String::new(),
        };
        let row = lt::GuideRow {
            channel: lt::ChannelId("c107".into()),
            index: 106,
            cells: vec![
                cell(0, 30, true),
                cell(30, 60, false),
                lt::GuideCell {
                    kind: lt::CellKind::Gap,
                    ..cell(0, 30, true)
                },
            ],
            loaded: true,
        };
        let words = Translator::new(swiftly_l10n::Locale::parse("de"));
        let shown = LiveGuideRow::new(row, |_, c| remaining_text(&words, 18 * min, c.end));
        let texts: Vec<_> = shown
            .cells
            .iter()
            .map(|c| c.remaining_text.as_deref())
            .collect();
        assert_eq!(texts, [Some("Noch 12 Min."), None, None]);
    }

    #[test]
    fn a_failed_first_load_is_never_updated_not_epoch_zero() {
        use lt::guide_state::GuideState as S;
        let failure = lt::GuideFailure::Server;
        let never = LiveGuideState::from(S::Stale {
            fetched: 0,
            failure,
        });
        assert!(
            matches!(never, LiveGuideState::NeverUpdated { .. }),
            "{never:?}"
        );
        let old = LiveGuideState::from(S::Stale {
            fetched: 5_000,
            failure,
        });
        assert!(
            matches!(old, LiveGuideState::Stale { fetched: 5_000, .. }),
            "{old:?}"
        );
    }

    fn inputs() -> AppTabInputs {
        AppTabInputs {
            live_available: false,
            live_enabled: true,
            wide: false,
            watchlist: true,
            downloads_on: true,
            hidden: vec![],
            active_downloads: 0,
        }
    }

    #[test]
    fn the_core_builds_the_live_device_profile_itself() {
        let p = live_device_profile(0);
        assert_eq!(p["Name"], "Swiftly (VLC)");
        assert!(
            p["DirectPlayProfiles"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );
        assert!(
            p["DirectPlayProfiles"]
                .as_array()
                .is_some_and(|a| a.iter().any(|e| e["Container"] == "hls"))
        );
        assert_eq!(
            p["MaxStreamingBitrate"],
            swiftly_playback::device_profile::DEFAULT_MAX_BITRATE
        );
        assert_eq!(
            live_device_profile(8_000_000)["MaxStreamingBitrate"],
            8_000_000
        );
    }

    #[test]
    fn the_remaining_time_is_resolved_in_the_core() {
        let de = Translator::new(Locale::parse("de"));
        assert_eq!(
            remaining_text(&de, 0, 55 * 60_000 - 1).as_deref(),
            Some("Noch 55 Min.")
        );
        assert_eq!(remaining_text(&de, 10, 10), None);
        let en = Translator::new(Locale::parse("en"));
        assert_ne!(
            remaining_text(&en, 0, 60_000),
            remaining_text(&de, 0, 60_000)
        );
    }

    #[test]
    fn the_guide_age_is_resolved_in_the_core() {
        assert_eq!(
            live_updated_text("de".into(), 0, 0),
            "Aktualisiert gerade eben"
        );
        assert_eq!(
            live_updated_text("de".into(), 5 * 60_000, 3 * 60_000),
            "Aktualisiert vor 2 Min."
        );
        assert_eq!(
            live_updated_text("de".into(), 3 * 3_600_000, 0),
            "Aktualisiert vor 3 Std."
        );
        assert_ne!(
            live_updated_text("en".into(), 5 * 60_000, 3 * 60_000),
            live_updated_text("de".into(), 5 * 60_000, 3 * 60_000)
        );
    }

    #[test]
    fn a_zap_is_not_a_session_intent() {
        assert!(LiveSessionIntent::ZapUp.session_intent().is_none());
        assert!(LiveSessionIntent::ZapDown.session_intent().is_none());
        assert!(LiveSessionIntent::Retry.session_intent().is_some());
    }

    #[test]
    fn live_tv_takes_the_downloads_slot_and_the_badge_moves() {
        let vm = AppTabsVm::new(inputs());
        assert!(vm.tabs().contains(&AppTab::Downloads));
        assert!(!vm.tabs().contains(&AppTab::LiveTv));
        let v0 = vm.version();
        vm.send(AppTabsIntent::LiveAvailability { on: true });
        vm.send(AppTabsIntent::ActiveDownloads { count: 3 });
        assert!(vm.version() > v0);
        assert!(vm.tabs().contains(&AppTab::LiveTv));
        assert!(!vm.tabs().contains(&AppTab::Downloads));
        assert_eq!(
            vm.layout(),
            AppTabLayout::WithLiveTv {
                profile_badge: Some(3)
            }
        );
    }

    #[test]
    fn unchanged_intent_keeps_the_version() {
        let vm = AppTabsVm::new(inputs());
        let v = vm.version();
        vm.send(AppTabsIntent::Wide { on: false });
        assert_eq!(vm.version(), v);
    }

    #[test]
    fn changed_returns_at_once_when_newer() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let vm = AppTabsVm::new(inputs());
        vm.send(AppTabsIntent::Select {
            tab: AppTab::Movies,
        });
        let seen = 1;
        assert!(rt.block_on(vm.changed(seen)).unwrap() > seen);
    }

    #[test]
    fn live_settings_keys_are_in_the_table() {
        for key in [
            "liveStart",
            "liveFavoritenZuerst",
            "liveAktiv",
            "liveVersteckt",
            "liveFavoritenLokal",
            "liveGruppe",
            "liveLetzterSender",
            "liveMinZellenMinuten",
        ] {
            assert!(
                swiftly_settings::keys::ALL.iter().any(|k| k.name == key),
                "{key}"
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod live_image_tests {
    use super::*;
    use swiftly_images::{ImageAddress, Url};
    use swiftly_jellyfin::ServerKind;

    fn addresses(kind: ServerKind) -> ImageAddress {
        ImageAddress::new(
            Url::parse("https://media.example/").unwrap(),
            Some("secret".into()),
            kind,
        )
    }

    fn image(path: &str, tag: Option<&str>) -> lt::ImageRef {
        lt::ImageRef {
            path: path.into(),
            tag: tag.map(Into::into),
        }
    }

    #[test]
    fn jellyfin_logo_is_a_ready_url_with_token() {
        let a = addresses(ServerKind::Jellyfin);
        let i = LiveImage::resolve(image("Items/c1/Images/Primary", Some("fp")), Some(&a)).unwrap();
        assert!(
            i.url
                .starts_with("https://media.example/Items/c1/Images/Primary?tag=fp&"),
            "{}",
            i.url
        );
        assert!(i.url.contains("maxHeight=180"));
        assert!(i.url.ends_with("ApiKey=secret"));
    }

    #[test]
    fn plex_logo_is_a_ready_url_with_the_plex_token() {
        let a = addresses(ServerKind::Plex);
        let i = LiveImage::resolve(image("/library/metadata/7/thumb/1", None), Some(&a)).unwrap();
        assert!(
            i.url
                .starts_with("https://media.example/photo/:/transcode?url="),
            "{}",
            i.url
        );
        assert!(i.url.ends_with("X-Plex-Token=secret"), "{}", i.url);
    }

    #[test]
    fn without_a_session_address_there_is_no_image() {
        assert_eq!(
            LiveImage::resolve(image("Items/c1/Images/Primary", None), None),
            None
        );
    }

    #[test]
    fn debug_never_shows_the_token() {
        let a = addresses(ServerKind::Jellyfin);
        let i = LiveImage::resolve(image("Items/c1/Images/Primary", None), Some(&a)).unwrap();
        assert!(!format!("{i:?}").contains("secret"));
    }
}
