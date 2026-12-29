//! `SeriesVm`: the page of one series (`SeriesDetailView` of the Swift app).
//!
//! * Opening: where the viewer is (`stateInSeries`: the episode in progress, else the next
//!   unwatched one, else the first), the seasons and the fresh series load together; the season
//!   shown is chosen by `SeasonSelectionRule` (hint from the episode we came from, then the
//!   state). The episodes of that season follow and everything is published at once.
//! * A failed fetch keeps what is shown (`nil` is not an empty list): the failure shows only
//!   on an empty page, with a retry.
//! * The episode list grows by 40 on request (`EpisodesSection.step`); a season switch shows
//!   the episodes seen before at once, else nothing until they arrive.
//! * Marking a season watched and the watched toggles ask the server first (series: switch at
//!   once and put back with the reason); afterwards the page reloads everything that can change.
// l10n:key-fns key with title text_plural

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use futures_util::FutureExt;
use futures_util::future::join3;
use swiftly_downloads::{DownloadItem, DownloadRules};
use swiftly_images::ImageSelection;
use swiftly_jellyfin::Watcher;
use swiftly_l10n::Arg;
use swiftly_library::SeasonSelectionRule;
use swiftly_model::Item;
use swiftly_net::{ErrorKind, HttpTransport, Url};
use swiftly_playback::playback_plan::PlaybackPlan;

use crate::account::AccountRef;
use crate::bell::{Bell, Changed, part};
use crate::detail::{CastTile, PlayAction, VersionOption, cast_tiles, play_action};
use crate::detail::{Server, clients, watcher_tile};
use crate::detail_more::WatcherTile;
use crate::detail_more::{
    MenuEntry, MenuKind, ProofPart, ProofPhase, TrailerCandidate, age_rating_text,
    trailer_candidates,
};
use crate::home::Client;
use crate::host::Host;
use crate::load_state::{Load, LoadFailure, server_silent};
use crate::parts::{ImageKind, ImageRef, Tile};
use crate::plex::Plex;
use crate::pressed_marks::PressedMarks;
use crate::reload_pause::{Answered, ReloadPause};
use crate::tile::{Words, keyed_tiles};
use crate::title_text::{
    TitleText, header_blur_hash_with_fallback, header_image_waiting, logo_image, person_image,
    progress, resume_from, similar_cleaned, still_blur_hash, without_double,
};

/// The TMDB id of an item (`ProviderIds.Tmdb`).
pub fn tmdb_of(item: &Item) -> Option<i64> {
    item.provider_ids
        .as_ref()
        .and_then(|m| m.get("Tmdb"))
        .and_then(|t| t.trim().parse().ok())
        .filter(|id| *id > 0)
}

/// How many episode rows the list grows by (`EpisodesSection.step`).
pub const EPISODES_STEP: usize = 40;
const SIMILAR_LIMIT: usize = 12;
const CAST_LIMIT: usize = 12;
const STILL_WIDTH: i64 = 640;
/// The episode picture's height limit, as the Swift row asks for it (`maxHeight: 280`).
const EPISODE_STILL_HEIGHT: i64 = 280;

/// Where the page was opened from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeriesSpec {
    /// The season of the episode we came from.
    pub start_season_id: Option<String>,
    /// The season number of that episode (the id can be missing on some servers).
    pub start_season_number: Option<i64>,
}

/// One season in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonRow {
    /// Season id.
    pub id: String,
    /// "Staffel N" for a numbered season; the server's name for specials and unnumbered seasons.
    pub name: String,
    /// Season number, if any.
    pub number: Option<i64>,
}

/// The season button always shows its chevron (see `SeasonsPart::chevron`); one value for the view model and the JSON
/// answers the Android pages read.
pub(crate) const SEASON_CHEVRON: bool = true;

/// The season picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonsPart {
    /// Version of the part.
    pub version: u64,
    /// The seasons in server order.
    pub seasons: Vec<SeasonRow>,
    /// The season shown.
    pub selected: Option<String>,
    /// The server did not answer and no seasons are known (retry offered).
    pub disturbed: bool,
    /// How many seasons the page expects: the loaded list's length, and until it arrives the count the tile or the
    /// stored copy carries. It decides the picker's chevron in frame 1, so the chevron stands from the first frame
    /// instead of appearing with the season list.
    pub expected: u32,
    /// The number of seasons is not known yet: no list, no count from the tile or the stored copy, and the page still
    /// loads. The host shows the picker's chevron anyway (most series have several seasons) with its width reserved,
    /// and takes it away without moving anything when the answer says one season.
    pub count_pending: bool,
    /// The season button shows its chevron. **Always**: the button is always a menu (a one-season series can still
    /// offer seasons to request, and every platform draws it the same), so the chevron stands from frame 1 and no
    /// answer (list, count, Seerr) ever toggles it.
    pub chevron: bool,
}

/// One episode row.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeRow {
    /// Episode id.
    pub id: String,
    /// Episode number.
    pub number: Option<i64>,
    /// The name.
    pub title: String,
    /// "S1 · F3".
    pub code: Option<String>,
    /// The description.
    pub overview: Option<String>,
    /// The community rating in the writing of the app's language ("7,5"); none without one.
    pub rating: Option<String>,
    /// "52 Min." when the runtime is a minute or more.
    pub runtime: Option<String>,
    /// "Noch 12 Min." for a started one.
    pub remaining: Option<String>,
    /// Watched share, 0 to 1.
    pub progress: Option<f32>,
    /// Watched.
    pub watched: bool,
    /// The still image.
    pub image: Option<ImageRef>,
    /// The BlurHash of the still, painted in the row's final size until the still is there.
    pub image_blur_hash: Option<String>,
    /// The server knows the episode but has no file ("Fehlende Folgen zeigen"): the row is dimmed and does not play.
    pub missing: bool,
}

/// Where the episode list stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpisodesStatus {
    /// Rows are shown (or the season list is empty too).
    Ready,
    /// The first fetch of this season runs; the area stays empty.
    Loading,
    /// The season has no episodes ("Keine Folgen in dieser Staffel").
    Empty,
    /// The fetch failed and nothing is shown (retry offered).
    Disturbed,
}

/// The episode list.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodesPart {
    /// Version of the part.
    pub version: u64,
    /// State of the list.
    pub status: EpisodesStatus,
    /// The rows shown: the first `shown` of `total`.
    pub rows: Vec<EpisodeRow>,
    /// Episodes in the season.
    pub total: usize,
    /// More rows can be shown (`SeriesIntent::MoreEpisodes`).
    pub more_available: bool,
}

/// Stars and age rating of a series (see [`SeriesVm::rating`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesRating {
    /// Community rating, e.g. 8.1.
    pub community_rating: Option<f64>,
    /// Age rating, e.g. "TV-MA"; never empty.
    pub age_rating: Option<String>,
}

/// Whether the title is on the watchlist, as far as the page knows. **The tile's mark is only a guess**: a page opens in
/// `Loading` (button there, no mark, no word) and only the fresh answer of the server, or the viewer's own toggle, says
/// `On` or `Off`. Series and film page share it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WatchlistState {
    /// Not known yet.
    #[default]
    Loading,
    /// On the watchlist.
    On,
    /// Not on the watchlist.
    Off,
}

impl WatchlistState {
    /// The state a server flag stands for.
    #[must_use]
    pub fn from_flag(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }

    /// The state a stored `UserData` stands for (`Off` when it is silent), used when the fresh answer failed.
    #[must_use]
    pub fn from_data(data: Option<&swiftly_model::UserItemData>) -> Self {
        Self::from_flag(data.and_then(|d| d.is_favorite).unwrap_or(false))
    }
}

/// The head of the page, the main button and the toggles.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesButtonPart {
    /// Version of the part.
    pub version: u64,
    /// Server id of the series.
    pub id: String,
    /// The title.
    pub title: String,
    /// Year, seasons and genre in one line.
    pub secondary_line: String,
    /// The head image.
    pub image: Option<ImageRef>,
    /// The title as a logo.
    pub logo: Option<ImageRef>,
    /// The BlurHash of the head image, for the blurred stand-in until the image itself is there.
    pub image_blur_hash: Option<String>,
    /// The pictures the tiles of this series showed so far (the landscape one first), for frame 1 of the page.
    pub tile_images: Vec<ImageRef>,
    /// Where the viewer is in the series could not be read: the button shows the last known state, the page offers a retry.
    pub state_failed: bool,
    /// The description.
    pub overview: Option<String>,
    /// "Abspielen S1 · F3", "Fortsetzen S1 · F3", "Lädt…" or "Keine Folgen".
    pub label: String,
    /// The label is final: the episode is resolved and, with none, the season load is over.
    pub label_ready: bool,
    /// The button can be pressed (it stays enabled while loading).
    pub enabled: bool,
    /// The episode behind the button.
    pub next_episode: Option<String>,
    /// "Noch 12 Min." under the button.
    pub remaining: Option<String>,
    /// Watched share of that episode.
    pub progress: Option<f32>,
    /// The series is watched.
    pub watched: bool,
    /// On the watchlist (`watchlist == On`).
    pub favorite: bool,
    /// The watchlist state; `Loading` until the fresh answer.
    pub watchlist: WatchlistState,
    /// "Gemerkt" or "Merken".
    pub favorite_caption: String,
    /// Why the last toggle failed.
    pub toggle_error: Option<String>,
    /// A one-line notice (a season marked, a failed change); `DismissMessage` clears it.
    pub message: Option<String>,
    /// The line under the title: Direct Play mark or hint of the state episode's plan, stars and
    /// age rating of the series. Hidden until that plan has answered (with or without result).
    pub proof: ProofPart,
    /// Counts the effects queued for the host; moves this part so the host looks at
    /// [`SeriesVm::take_effects`].
    pub effect_seq: u64,
}

/// What the host tells the page about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesOptions {
    /// A download button appears at all; the menu then carries the trailer entry
    /// (`moreActions`).
    pub download_button: bool,
    /// A browser can open a trailer link.
    pub can_open_web: bool,
    /// The bitrate limit sent with the playback request.
    pub max_bitrate: i64,
    /// Watching together is possible on this platform and account.
    pub together: bool,
    /// Other devices in reach (id, name) to start the state episode on.
    pub play_on: Vec<(String, String)>,
    /// The "Gesehen von" setting: the page asks the plugin who watched the series.
    pub watchers_shown: bool,
}

impl Default for SeriesOptions {
    fn default() -> Self {
        Self {
            download_button: false,
            can_open_web: false,
            max_bitrate: 1_000_000_000,
            together: false,
            play_on: Vec::new(),
            watchers_shown: false,
        }
    }
}

/// Work for the host that the page cannot do itself.
#[derive(Debug, Clone, PartialEq)]
pub enum SeriesEffect {
    /// Start an episode (from its start, or the next one).
    Play(PlayAction),
    /// Play a trailer file with this plan.
    PlayTrailer {
        /// The trailer.
        item: Box<Item>,
        /// How to open it.
        plan: Box<PlaybackPlan>,
    },
    /// Open a trailer page in the browser.
    OpenWeb(Url),
    /// A menu entry only the host can carry out (shuffle, watch together, play on a device).
    Menu(MenuKind),
    /// The watched state changed on the server (a write succeeded); other pages reload.
    StateChanged,
    /// The watchlist changed on the server (a write succeeded).
    WatchlistChanged,
}

/// Cast, extras and similar titles.
#[derive(Debug, Clone, PartialEq)]
pub struct MorePart {
    /// Version of the part.
    pub version: u64,
    /// The cast of the state episode, else of the fresh series item, else of the list entry.
    pub cast: Vec<CastTile>,
    /// Extras (specials, behind the scenes).
    pub extras: Vec<Tile>,
    /// Similar titles.
    pub similar: Vec<Tile>,
    /// Who has seen the series (plugin, switch on); empty otherwise.
    pub watchers: Vec<WatcherTile>,
    /// The similar fetch runs; the view shows placeholders, not "nothing similar".
    pub similar_loads: bool,
    /// The similar fetch failed and nothing is shown.
    pub similar_failed: bool,
    /// Something the page needs is missing because the server did not answer
    /// ([`crate::load_state::server_silent`]): the host sends `Load` again by itself, at the pace of
    /// `server_retry_after`, while this holds. Never set after a refusal: then only the retry button asks.
    pub waits_for_server: bool,
}

/// What the view asks for. Never blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesIntent {
    /// First appearance (and the retry of a failed season list).
    Load,
    /// Back from the player: only state, series and the episodes of the shown season.
    Refresh,
    /// Another season.
    SelectSeason {
        /// The season id.
        id: String,
    },
    /// Show 40 more rows.
    MoreEpisodes,
    /// Fetch the episodes of the shown season again.
    RetryEpisodes,
    /// Mark one episode watched or unwatched; the list reloads.
    SetEpisodeWatched {
        /// The episode id.
        id: String,
        /// The wanted state.
        on: bool,
    },
    /// Mark the shown season watched ("<season> als gesehen").
    MarkSeasonWatched,
    /// The series watched or unwatched.
    SetWatched {
        /// The wanted state.
        on: bool,
    },
    /// The series on the watchlist or off.
    SetWatchlist {
        /// The wanted state.
        on: bool,
    },
    /// Clear the notice.
    DismissMessage,
    /// What the host knows (settings, devices).
    Options(SeriesOptions),
    /// A press on the trailer field.
    Trailer,
    /// A pick in the More panel.
    Menu(MenuKind),
    /// Another account (or none: signed out).
    AccountSwitched {
        /// The new account, `None` for signed out.
        account: Option<AccountRef>,
    },
}

/// What a visit to the page learned of the series' structure, stored for the account so the next open shows the season
/// picker, the resume episode and the episodes of the shown season in its first frame instead of loading them again.
/// The fresh answer replaces it in the background; parts that come out equal are not redrawn.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Shape {
    pub(crate) seasons: Vec<Item>,
    pub(crate) state: Option<Item>,
    /// Season id and its episodes, for every season the page has seen.
    pub(crate) episodes: Vec<(String, Vec<Item>)>,
}

/// The kind the shape is stored under.
pub(crate) const SHAPE: &str = "series-shape";

/// The plan request of the state episode of one load. It starts as soon as the state answers (not after the
/// episode list), so a slow server adds one answer time to the badge, not the sum of three. The answer waits here
/// until the page can show it.
#[derive(Default)]
struct PlanFlight {
    /// Tells the load apart from a later one.
    token: u64,
    /// The episode the request was sent for.
    episode: Option<String>,
    bitrate: i64,
    /// The answer (`Some(None)`: answered without a plan).
    ready: Option<Option<Arc<PlaybackPlan>>>,
}

struct Live<T: HttpTransport + 'static> {
    switch: u64,
    /// The load (`PlanFlight::token`) each part of the page is from.
    state_from: Answered,
    item_from: Answered,
    seasons_from: Answered,
    plan_from: Answered,
    lists_from: Answered,
    /// The number of the last question for episodes, and the one the shown list answers.
    asked: u64,
    episodes_from: Answered,
    client: Option<Arc<Client<T>>>,
    /// A Plex account: the page asks Plex for seasons, episodes and lists.
    plex: Option<Arc<Plex<T>>>,
    state: Option<Item>,
    /// The downloaded episode the main button takes while the server names none (`DownloadRules::next_episode`).
    here: Option<Item>,
    /// The finished downloads of the series in play order, each with this device's own watch state.
    held: Vec<Item>,
    /// The last load reached no server at all (neither the state nor the series itself answered).
    away: bool,
    /// A press on the main button that came before the episode (or its versions) was known: the next publish that
    /// can decide turns it into a [`SeriesEffect::Play`], once.
    queued: bool,
    state_resolved: bool,
    seasons: Vec<Item>,
    /// Moves when a switch changes which seasons and episodes are listed: an answer asked for before is dropped.
    rule: u64,
    seasons_disturbed: bool,
    /// `seasons_disturbed` was silence, not an answer; the same for the state and the similar titles below.
    seasons_silent: bool,
    selected: Option<Item>,
    /// How often the viewer picked a season in this visit; zero: the season shown is the core's own choice (the seed's
    /// or the resume rule's) and the fresh state may move it.
    picks: u64,
    /// The fresh playback state could not be read: the seed's state stays, the page says so.
    state_failed: bool,
    state_silent: bool,
    episodes: Vec<Item>,
    /// Why the shown season has no episodes; `None` while there are some or nothing failed.
    episodes_error: Option<ErrorKind>,
    episodes_loads: bool,
    shown: usize,
    cache: HashMap<String, Vec<Item>>,
    loads: bool,
    fresh_year: Option<i64>,
    /// The cache scope of the account on screen (`None`: signed out).
    scope: Option<swiftly_cache::Scope>,
    /// Stars, age rating and description of the fresh series (list entries often lack them).
    fresh_facts: Option<(Option<f64>, Option<String>, Option<String>)>,
    /// The fresh series item, once loaded.
    fresh: Option<Item>,
    /// The episode after the state episode, once the menu resolved it.
    next_item: Option<Item>,
    /// The playback plan of the state episode (the proof row's, and the host's start).
    plan: Option<Arc<PlaybackPlan>>,
    plan_present: bool,
    /// The plan request that starts with the state answer, side by side with the seasons and the episodes.
    flight: PlanFlight,
    /// The proof line's answer of an earlier visit for the state episode, shown until the fresh plan answers.
    mark: Option<crate::proof_mark::ProofMark>,
    /// The series' own answer arrived (or failed): until then the head picture is only one the seed names.
    item_answered: bool,
    options: SeriesOptions,
    effects: Vec<SeriesEffect>,
    effect_seq: u64,
    watched: bool,
    watchlist: WatchlistState,
    /// The presses on these two, against loads that began before them.
    marks: PressedMarks,
    toggle_error: Option<String>,
    message: Option<String>,
    similar: Vec<Item>,
    similar_failed: bool,
    similar_silent: bool,
    similar_loads: bool,
    extras: Vec<Item>,
    watchers: Vec<Watcher>,
    seasons_part: Arc<SeasonsPart>,
    episodes_part: Arc<EpisodesPart>,
    button: Arc<SeriesButtonPart>,
    more: Arc<MorePart>,
}

impl<T: HttpTransport + 'static> Live<T> {
    fn server(&self) -> Option<Server<T>> {
        self.plex
            .clone()
            .map(Server::Plex)
            .or_else(|| self.client.clone().map(Server::Jelly))
    }
}

struct Inner<T: HttpTransport + 'static> {
    transport: Arc<T>,
    host: Host,
    words: Words,
    text: TitleText,
    series: Item,
    spec: SeriesSpec,
    bell: Arc<Bell>,
    live: Mutex<Live<T>>,
}

/// The series view model. Cheap to clone (a handle).
pub struct SeriesVm<T: HttpTransport + 'static> {
    inner: Arc<Inner<T>>,
}

impl<T: HttpTransport + 'static> Clone for SeriesVm<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: HttpTransport + 'static> SeriesVm<T> {
    /// A view model for `series` (the list entry) and `account` (or signed out). Nothing is
    /// loaded until [`SeriesIntent::Load`].
    ///
    /// # Errors
    /// [`ErrorKind::InvalidServerUrl`] if the account's address is not an http(s) address.
    pub fn new(
        transport: Arc<T>,
        host: Host,
        series: Item,
        spec: SeriesSpec,
        account: Option<AccountRef>,
    ) -> Result<Self, ErrorKind> {
        let (client, plex) = clients(&transport, &host, account.as_ref())?;
        // The page opens complete from what the list answer and an earlier visit stored (see `crate::seed`).
        let scope = account.as_ref().map(crate::cache::ViewCache::scope);
        let series = crate::seed::from_store(series, host.cache.as_ref(), scope.as_ref());
        let shape: Option<Shape> = host
            .cache
            .as_ref()
            .zip(scope.as_ref())
            .and_then(|(cache, scope)| cache.read_json(scope, SHAPE, &series.id));
        let data = series.user_data.clone();
        let mut live = Live {
            switch: 1,
            state_from: Answered::default(),
            item_from: Answered::default(),
            seasons_from: Answered::default(),
            plan_from: Answered::default(),
            lists_from: Answered::default(),
            episodes_from: Answered::default(),
            asked: 0,
            client,
            plex,
            state: None,
            here: None,
            held: Vec::new(),
            away: false,
            state_resolved: false,
            seasons: Vec::new(),
            rule: 0,
            seasons_disturbed: false,
            seasons_silent: false,
            selected: None,
            picks: 0,
            state_failed: false,
            state_silent: false,
            queued: false,
            episodes: Vec::new(),
            episodes_error: None,
            episodes_loads: true,
            shown: EPISODES_STEP,
            cache: HashMap::new(),
            loads: true,
            fresh_year: None,
            scope,
            fresh_facts: None,
            fresh: None,
            next_item: None,
            plan: None,
            plan_present: false,
            flight: PlanFlight::default(),
            mark: None,
            item_answered: false,
            options: SeriesOptions::default(),
            effects: Vec::new(),
            effect_seq: 0,
            watched: data.as_ref().and_then(|d| d.played).unwrap_or(false),
            watchlist: WatchlistState::Loading,
            marks: PressedMarks::default(),
            toggle_error: None,
            message: None,
            similar: Vec::new(),
            similar_failed: false,
            similar_silent: false,
            similar_loads: true,
            extras: Vec::new(),
            watchers: Vec::new(),
            seasons_part: Arc::new(SeasonsPart {
                version: 1,
                seasons: Vec::new(),
                selected: None,
                disturbed: false,
                expected: u32::try_from(series.child_count.unwrap_or(0).max(0)).unwrap_or(0),
                count_pending: series.child_count.unwrap_or(0) <= 0,
                chevron: SEASON_CHEVRON,
            }),
            episodes_part: Arc::new(EpisodesPart {
                version: 1,
                status: EpisodesStatus::Loading,
                rows: Vec::new(),
                total: 0,
                more_available: false,
            }),
            button: Arc::new(SeriesButtonPart {
                version: 1,
                id: String::new(),
                title: String::new(),
                secondary_line: String::new(),
                image: None,
                logo: None,
                image_blur_hash: None,
                tile_images: Vec::new(),
                state_failed: false,
                overview: None,
                label: String::new(),
                label_ready: false,
                enabled: true,
                next_episode: None,
                remaining: None,
                progress: None,
                watched: false,
                favorite: false,
                watchlist: WatchlistState::Loading,
                favorite_caption: String::new(),
                toggle_error: None,
                message: None,
                proof: ProofPart {
                    phase: ProofPhase::Waiting,
                    visible: false,
                    direct_play: false,
                    hint: None,
                    rating: None,
                    age_rating: None,
                },
                effect_seq: 0,
            }),
            more: Arc::new(MorePart {
                version: 1,
                cast: Vec::new(),
                extras: Vec::new(),
                similar: Vec::new(),
                watchers: Vec::new(),
                similar_loads: true,
                similar_failed: false,
                waits_for_server: false,
            }),
        };
        if let Some(shape) = shape {
            // Seasons, the resume episode and the shown season's episodes stand in frame 1.
            live.seasons = shape.seasons;
            live.state = shape.state;
            let mark = live
                .state
                .as_ref()
                .zip(host.cache.as_ref().zip(live.scope.as_ref()))
                .and_then(|(state, (cache, scope))| {
                    crate::proof_mark::read(cache, scope, &state.id)
                });
            live.mark = mark;
            live.state_resolved = true;
            live.cache = shape.episodes.into_iter().collect();
            live.selected = SeasonSelectionRule::choose(
                &live.seasons,
                spec.start_season_id.as_deref(),
                spec.start_season_number,
                live.state.as_ref(),
            )
            .cloned();
            if let Some(list) = live
                .selected
                .as_ref()
                .and_then(|season| live.cache.get(&season.id))
                .cloned()
            {
                live.episodes = list;
                live.episodes_loads = false;
                live.loads = false;
            }
        }
        let inner = Arc::new(Inner {
            words: Words::new(host.locale.clone()),
            text: TitleText::new(host.locale.clone()),
            transport,
            host,
            series,
            spec,
            bell: Bell::new(),
            live: Mutex::new(live),
        });
        {
            let mut live = inner.live();
            inner.publish(&mut live, true);
        }
        let vm = Self { inner };
        vm.watch_cache();
        vm.watch_switches();
        Ok(vm)
    }

    /// "Fehlende Folgen zeigen" or "Leere Serien ausblenden" changed (F-426): both decide which seasons and episodes the server
    /// answers with, so the page is read again; it keeps what it shows until then.
    fn watch_switches(&self) {
        use swiftly_model::switches::{ListSwitch, watch_lists};
        watch_lists(Arc::downgrade(&self.inner), |inner, switch| match switch {
            ListSwitch::MissingEpisodes | ListSwitch::HollowSeries => {
                inner.live().rule += 1;
                Inner::start_load(inner, false);
            }
            ListSwitch::EpisodeImages | ListSwitch::LandscapeCollections => {}
        });
    }

    /// An event of the account (or the polling fallback) fetches the title again (`reload_pause`).
    fn watch_cache(&self) {
        let Some(cache) = self.inner.host.cache.clone() else {
            return;
        };
        let weak = Arc::downgrade(&self.inner);
        let page = Weak::clone(&weak);
        let pause = ReloadPause::new(&self.inner.host, move |scope| {
            let Some(inner) = page.upgrade() else {
                return true;
            };
            let own = inner.live().scope.clone();
            if own.as_ref() == Some(scope) {
                Inner::start_load(&inner, true);
            }
            true
        });
        cache.watch(move |change| {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            // The titles an event names come right after this (`ItemsChanged`): one message, one load.
            if let swiftly_cache::CacheChange::ListsStale(scope) = change {
                let own = inner.live().scope.clone();
                if own.as_ref() == Some(scope) {
                    pause.heard(scope);
                }
            }
            true
        });
    }

    /// The version of the view model; moves whenever a part is replaced.
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// The season picker.
    pub fn seasons(&self) -> Arc<SeasonsPart> {
        Arc::clone(&self.inner.live().seasons_part)
    }

    /// The episode list's shared load state (the finer form of `episodes().status`).
    pub fn load(&self) -> Load {
        Inner::load_of(&self.inner.live())
    }

    /// The episode list.
    pub fn episodes(&self) -> Arc<EpisodesPart> {
        Arc::clone(&self.inner.live().episodes_part)
    }

    /// The head, the main button and the toggles.
    pub fn button(&self) -> Arc<SeriesButtonPart> {
        Arc::clone(&self.inner.live().button)
    }

    /// Cast, extras and similar titles.
    pub fn more(&self) -> Arc<MorePart> {
        Arc::clone(&self.inner.live().more)
    }

    /// Waits until the view model is newer than `seen`; names the parts that changed after it
    /// (`part::SERIES_*`).
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// Observers currently parked in [`SeriesVm::changed`].
    pub fn waiters(&self) -> u32 {
        self.inner.bell.waiting()
    }

    /// What the main button does: the episode the server sees the viewer at, from its resume
    /// point. `Wait` while that episode is not known or its versions are not known yet.
    ///
    /// A press that gets `Wait` is held (one flag, no second start): the core sends it back as a
    /// [`SeriesEffect::Play`] when the episode and its versions are known, so no host drops it or keeps its own.
    pub fn play_next(&self, pick: Option<&str>) -> PlayAction {
        let mut live = self.inner.live();
        let action = Self::press(&live, pick);
        if action == PlayAction::Wait && pick.is_none() {
            live.queued = true;
        }
        action
    }

    /// Stars and age rating of the series page, from the full series item (list entries often carry
    /// neither; `SeriesView.swift:484`). The same wording as `DetailVm`'s hero: one decimal, comma.
    pub fn rating(&self) -> SeriesRating {
        let live = self.inner.live();
        self.inner.rating_of(&live)
    }

    /// The series' directors for the line under the description (`DetailHero.overview`: `title.direction`): the fresh
    /// series item's, else the opened entry's.
    pub fn directors(&self) -> Vec<String> {
        let live = self.inner.live();
        let from = |item: &Item| {
            item.direction()
                .iter()
                .map(|d| (*d).to_owned())
                .collect::<Vec<_>>()
        };
        live.fresh
            .as_ref()
            .map(from)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| from(&self.inner.series))
    }

    /// The playback plan of the state (next) episode, fetched for the proof row; `None` until
    /// answered or when there is none. Starting with it saves the request on press.
    pub fn plan(&self) -> Option<Arc<PlaybackPlan>> {
        self.inner.live().plan.clone()
    }

    /// The TMDB id of the series (the fresh item's, else the opened entry's): what Seerr needs for
    /// season states, similar titles, problems and deleting.
    pub fn tmdb_id(&self) -> Option<i64> {
        let live = self.inner.live();
        live.fresh
            .as_ref()
            .and_then(tmdb_of)
            .or_else(|| tmdb_of(&self.inner.series))
    }

    /// The host's work queued since the last call.
    pub fn take_effects(&self) -> Vec<SeriesEffect> {
        std::mem::take(&mut self.inner.live().effects)
    }

    /// The raw item for the host's play seam, as the server's JSON (what the host's `Item`
    /// decodes). `None` id: the series, fresh when loaded. `Some(id)`: the episode or season with
    /// that id from the lists on screen or remembered, else the state or next episode; an entry
    /// that carries `MediaSources` wins over one that does not.
    pub fn item_json(&self, id: Option<&str>) -> Option<String> {
        let live = self.inner.live();
        let item = match id {
            None => return self.series_json(&live),
            Some(id) if id == self.inner.series.id => return self.series_json(&live),
            Some(id) => {
                let all = live
                    .episodes
                    .iter()
                    .chain(live.cache.values().flatten())
                    .chain(live.state.iter())
                    .chain(live.next_item.iter())
                    .chain(live.here.iter())
                    .chain(live.seasons.iter())
                    .chain(live.selected.iter())
                    .filter(|e| e.id == id);
                all.clone()
                    .find(|e| e.media_sources.is_some())
                    .or_else(|| all.clone().next())?
            }
        };
        serde_json::to_string(item).ok()
    }

    /// The series as the host reads it: the fresh answer, completed by the seed (the entry and the stored copy of an
    /// earlier visit) where the answer is silent, so a field the page already shows never drops while it reloads.
    fn series_json(&self, live: &Live<T>) -> Option<String> {
        let item = match live.fresh.as_ref() {
            Some(fresh) => crate::seed::seeded(fresh.clone(), Some(self.inner.series.clone())),
            None => self.inner.series.clone(),
        };
        serde_json::to_string(&item).ok()
    }

    /// The entries of the More panel (`moreActions`, `TitleActions.forSeries`).
    pub fn more_menu(&self) -> Vec<MenuEntry> {
        let live = self.inner.live();
        crate::detail_more::more_entries(
            &self.inner.text,
            &crate::detail_more::MoreFacts {
                series: true,
                plan_known: live.state.is_some(),
                begun: false,
                cx: crate::detail_more::MenuContext {
                    download_button: live.options.download_button,
                    together: live.options.together,
                    play_on: live.options.play_on.clone(),
                    ..Default::default()
                },
            },
        )
    }

    /// What a tap on an episode row does.
    pub fn play_episode(&self, id: &str, pick: Option<&str>) -> PlayAction {
        let live = self.inner.live();
        match live.episodes.iter().find(|e| e.id == id).cloned() {
            // A placeholder has no file: a press does nothing.
            Some(episode) if episode.is_missing_placeholder() => PlayAction::Wait,
            Some(episode) => Self::action(&live, &episode, pick),
            None => PlayAction::Wait,
        }
    }

    /// The versions of the main button's episode for the long press on it (see
    /// [`crate::detail::DetailVm::versions`]): empty with one version or while its versions are not known.
    pub fn versions_next(&self) -> Vec<VersionOption> {
        let live = self.inner.live();
        Inner::up_next(&live)
            .filter(|(_, file)| !file)
            .map(|(episode, _)| self.versions_for(&live, episode))
            .unwrap_or_default()
    }

    /// The versions of one episode row, for the long press on it.
    pub fn versions_of(&self, id: &str) -> Vec<VersionOption> {
        let live = self.inner.live();
        live.episodes
            .iter()
            .find(|e| e.id == id)
            .map(|episode| self.versions_for(&live, episode))
            .unwrap_or_default()
    }

    fn versions_for(&self, live: &Live<T>, episode: &Item) -> Vec<VersionOption> {
        let full = Self::full_episode(live, episode);
        VersionOption::list(
            full.media_sources.as_deref().unwrap_or_default(),
            &self.inner.words,
            self.inner.text.locale().language(),
            // Only the state episode has a plan; the other rows are marked by the sources' own rule.
            live.plan
                .as_deref()
                .filter(|p| p.item_id.as_deref() == Some(episode.id.as_str()))
                .and_then(|p| p.media_source_id.as_deref()),
        )
    }

    /// The episode with its sources: a neighbour entry carries none, the episode list may.
    fn full_episode<'a>(live: &'a Live<T>, episode: &'a Item) -> &'a Item {
        live.episodes
            .iter()
            .find(|e| e.id == episode.id && e.media_sources.is_some())
            .unwrap_or(episode)
    }

    /// What this device holds of the series, for a page the server gives no episode for: the main button then names and plays
    /// the first finished episode not yet watched ([`DownloadRules::next_episode`]). `entries` may hold other titles too; the
    /// host hands them over again whenever they change.
    pub fn set_downloads(&self, entries: &[DownloadItem]) {
        let own: Vec<DownloadItem> =
            DownloadRules::episodes_here(entries, &self.inner.series.id, None)
                .into_iter()
                .cloned()
                .collect();
        let as_held = |entry: &DownloadItem| {
            let mut item = entry.as_item();
            let since = entry.point_ticks.filter(|t| !entry.watched && *t > 0);
            item.user_data = Some(swiftly_model::UserItemData {
                played: Some(entry.watched),
                playback_position_ticks: since,
                ..Default::default()
            });
            item
        };
        let here = DownloadRules::next_episode(&own).map(as_held);
        let held: Vec<Item> = own.iter().map(as_held).collect();
        let mut live = self.inner.live();
        if live.here != here || live.held != held {
            live.here = here;
            live.held = held;
            self.inner.publish(&mut live, false);
        }
    }

    /// The main button's press: the episode the server sees the viewer at, else the downloaded one.
    fn press(live: &Live<T>, pick: Option<&str>) -> PlayAction {
        match Inner::up_next(live) {
            // The file on this device: no version to choose, nothing to ask the server for.
            Some((episode, true)) => PlayAction::Start {
                item_id: episode.id.clone(),
                since: resume_from(episode).unwrap_or(0.0),
                source_id: None,
            },
            Some((episode, false)) => Self::action(live, episode, pick),
            None => PlayAction::Wait,
        }
    }

    /// An episode known only from a list that carries no `MediaSources` (the next-up entry) takes its
    /// sources from the episode list when that has it; while the list still loads the button is gray
    /// (`Wait`), and only a failed list lets a press resolve the episode (`Resolve`), as `DetailVm`
    /// does for a movie.
    fn action(live: &Live<T>, episode: &Item, pick: Option<&str>) -> PlayAction {
        let since = resume_from(episode).unwrap_or(0.0);
        let full = Self::full_episode(live, episode).clone();
        if let Some(source) = pick {
            return PlayAction::Start {
                item_id: episode.id.clone(),
                since,
                source_id: Some(source.to_owned()),
            };
        }
        if full.media_sources.is_none() && live.episodes_loads {
            return PlayAction::Wait;
        }
        // One rule for every press: it starts the default version (the others are `versions_next` and
        // `versions_of`). Nothing is remembered between presses (the player's own next episode keeps the
        // version that plays, in the player).
        play_action(&full, false, since)
    }

    /// An intent from the view. Never blocks.
    pub fn send(&self, intent: SeriesIntent) {
        let inner = &self.inner;
        match intent {
            SeriesIntent::Load => {
                // A page that already holds a complete, undisturbed load is entered again (the host's page
                // appeared once more): it refreshes in place (state, series, shown season) and keeps every part
                // it shows; only a page that never finished, or failed somewhere, loads from the start.
                let loaded = {
                    let live = inner.live();
                    !live.loads
                        && live.item_answered
                        && !live.seasons.is_empty()
                        && !live.seasons_disturbed
                        && live.episodes_error.is_none()
                        && !live.similar_failed
                };
                Inner::start_load(inner, loaded);
            }
            SeriesIntent::Refresh => Inner::start_load(inner, true),
            SeriesIntent::SelectSeason { id } => Inner::select_season(inner, &id),
            SeriesIntent::MoreEpisodes => {
                let mut live = inner.live();
                live.shown += EPISODES_STEP;
                inner.publish(&mut live, false);
            }
            SeriesIntent::RetryEpisodes => {
                let mut live = inner.live();
                live.episodes_loads = true;
                inner.publish(&mut live, false);
                drop(live);
                Inner::start_episodes(inner);
            }
            SeriesIntent::SetEpisodeWatched { id, on } => Inner::episode_watched(inner, id, on),
            SeriesIntent::MarkSeasonWatched => Inner::mark_season(inner),
            SeriesIntent::SetWatched { on } => Inner::toggle(inner, on, false),
            SeriesIntent::SetWatchlist { on } => Inner::toggle(inner, on, true),
            SeriesIntent::DismissMessage => {
                let mut live = inner.live();
                live.message = None;
                inner.publish(&mut live, false);
            }
            SeriesIntent::Options(options) => {
                let mut live = inner.live();
                live.options = options;
                inner.publish(&mut live, false);
            }
            SeriesIntent::Trailer => Inner::trailer(inner),
            SeriesIntent::Menu(kind) => Inner::menu(inner, kind),
            SeriesIntent::AccountSwitched { account } => Inner::switch_account(inner, account),
        }
    }
}

impl<T: HttpTransport + 'static> Inner<T> {
    /// The plan of the state episode: shown, and the proof line's answer kept for the next visit.
    fn set_plan(
        &self,
        live: &mut Live<T>,
        episode: &str,
        bitrate: i64,
        planned: Option<Arc<PlaybackPlan>>,
        load: u64,
    ) {
        live.plan_from.by(load);
        live.plan = planned;
        live.plan_present = true;
        if let (Some((cache, scope)), Some(plan)) = (
            self.host.cache.as_ref().zip(live.scope.as_ref()),
            live.plan.as_deref(),
        ) {
            let ticket = cache.ticket(scope);
            crate::proof_mark::write(cache, &ticket, episode, bitrate, plan, String::new());
        }
    }

    /// Takes the answer of the early plan request into the page unless the page still shows another episode's state.
    /// `true`: the page changed (the caller publishes).
    fn take_flight(&self, live: &mut Live<T>) -> bool {
        let Some(episode) = live.flight.episode.clone() else {
            return false;
        };
        // A page without a state yet (nothing stored) takes the answer at once; one that stands on a stored state
        // of another episode waits until the load swaps the fresh state in.
        if live.state.as_ref().is_some_and(|s| s.id != episode) {
            return false;
        }
        let Some(planned) = live.flight.ready.take() else {
            return false;
        };
        let bitrate = live.flight.bitrate;
        self.set_plan(live, &episode, bitrate, planned, live.flight.token);
        true
    }

    fn live(&self) -> MutexGuard<'_, Live<T>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stars and age rating: the opened entry's, else the fresh series' (see [`SeriesVm::rating`]).
    fn rating_of(&self, live: &Live<T>) -> SeriesRating {
        let own = &self.series;
        let fresh = live.fresh_facts.as_ref();
        SeriesRating {
            community_rating: own.community_rating.or_else(|| fresh.and_then(|f| f.0)),
            age_rating: own
                .official_rating
                .clone()
                .filter(|r| !r.is_empty())
                .or_else(|| fresh.and_then(|f| f.1.clone())),
        }
    }

    fn queue(&self, live: &mut Live<T>, effect: SeriesEffect) {
        live.effects.push(effect);
        live.effect_seq += 1;
        self.publish(live, false);
    }

    fn say(&self, live: &mut Live<T>, text: String) {
        live.message = Some(text);
        self.publish(live, false);
    }

    /// Year, seasons and genre in one line (`SeriesDetailView.secondaryLine`).
    fn secondary_line(&self, live: &Live<T>) -> String {
        let mut parts = Vec::new();
        if let Some(year) = self.series.production_year.or(live.fresh_year) {
            parts.push(year.to_string());
        }
        // Not `childCount` once the seasons are loaded: it means different things per query. One season is "1 Staffel"
        // like any count, not the season's own name: the line is the one Start showed, and the name made it change
        // under the eye after the page opened.
        if let Some(count) = if live.seasons.is_empty() {
            self.series.child_count
        } else {
            i64::try_from(live.seasons.len()).ok()
        } {
            parts.push(self.text_plural("%lld Staffeln", count));
        }
        // A list entry (a home tile) often comes without genres; the fresh series has them.
        let genres = self
            .series
            .genres
            .as_ref()
            .filter(|g| !g.is_empty())
            .or_else(|| {
                live.fresh
                    .as_ref()
                    .and_then(|f| f.genres.as_ref())
                    .filter(|g| !g.is_empty())
            });
        if let Some(genres) = genres {
            parts.push(
                genres
                    .iter()
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        parts.join(" · ")
    }

    /// "Staffel N" for every numbered season, the server's name only for specials and unnumbered ones. Jellyfin passes
    /// TMDB's season titles ("Only Murders in London" for season 6), which read as another show; the play button already
    /// says "S6", so the picker says "Staffel 6" on every platform.
    fn season_name(&self, server_name: &str, number: Option<i64>) -> String {
        match number {
            Some(n) if n > 0 => self.text_plural("Staffel %lld", n),
            _ => server_name.to_string(),
        }
    }

    fn text_plural(&self, key: &str, n: i64) -> String {
        use swiftly_model::Localizer;
        self.words.text(key, &[n])
    }

    fn episode_row(
        &self,
        episode: &Item,
        addr: Option<&swiftly_images::ImageAddress>,
    ) -> EpisodeRow {
        EpisodeRow {
            id: episode.id.clone(),
            number: episode.index_number,
            title: episode.name.clone(),
            code: episode.episode_code_with(&self.words),
            overview: episode.overview.clone().filter(|o| !o.is_empty()),
            rating: episode
                .community_rating
                .filter(|r| *r > 0.0)
                .map(|r| crate::rating_text(r, self.text.locale().language())),
            runtime: self.text.runtime_line(episode.runtime_seconds()),
            remaining: self.text.remaining(episode),
            progress: progress(episode),
            watched: episode.is_watched(),
            missing: episode.is_missing_placeholder(),
            image_blur_hash: still_blur_hash(episode),
            image: addr.and_then(|a| {
                // An episode row shows the episode's OWN picture (Swift: `imageURL(for: episode)`);
                // the landscape chain would give the series backdrop for every row. Plex keeps the
                // chain, because its pictures are named by path.
                let url = if a.kind == swiftly_jellyfin::ServerKind::Plex {
                    ImageSelection::landscape(episode, a, STILL_WIDTH).map(|hit| hit.url)
                } else {
                    // Without its own still the row takes the series thumb, then the series
                    // backdrop, as Jellyfin web does; only steps whose tag proves the image exists.
                    let metric = swiftly_images::ImageMetric::AtMostHigh(EPISODE_STILL_HEIGHT);
                    let series = episode.series_id.as_deref();
                    let own = episode
                        .image_tags
                        .as_ref()
                        .and_then(|t| t.get("Primary"))
                        .map(|mark| {
                            (
                                episode.id.as_str(),
                                swiftly_images::ImageKind::Poster,
                                mark.as_str(),
                            )
                        });
                    let thumb = episode
                        .parent_thumb_item_id
                        .as_deref()
                        .or(series)
                        .zip(episode.parent_thumb_image_tag.as_deref())
                        .map(|(id, mark)| (id, swiftly_images::ImageKind::Preview, mark));
                    let backdrop = episode
                        .parent_backdrop_item_id
                        .as_deref()
                        .or(series)
                        .zip(
                            episode
                                .parent_backdrop_image_tags
                                .as_ref()
                                .and_then(|t| t.first())
                                .map(String::as_str),
                        )
                        .map(|(id, mark)| (id, swiftly_images::ImageKind::Background, mark));
                    own.or(thumb)
                        .or(backdrop)
                        .and_then(|(id, kind, mark)| a.construct(id, kind, Some(mark), metric))
                }?;
                Some(ImageRef {
                    address: url.into(),
                    kind: ImageKind::Backdrop,
                    wanted_width: 640,
                    wanted_height: 360,
                })
            }),
        }
    }

    /// The shared load state of the episode list.
    fn load_of(live: &Live<T>) -> Load {
        Load::from_facts(
            live.episodes_loads && live.episodes_error.is_none(),
            !live.episodes.is_empty(),
            live.episodes_error.as_ref().map(LoadFailure::from_error),
        )
    }

    /// The episode behind the main button, and whether it is the file on this device. It is the server's; once the load is over
    /// without one, the downloaded one. With no server in reach an episode remembered from an earlier visit counts only when
    /// its file is here and not yet watched, else the downloaded one stands in for it.
    fn up_next(live: &Live<T>) -> Option<(&Item, bool)> {
        let file = |item| (item, true);
        match live.state.as_ref() {
            Some(known) if live.away => {
                let same = live.held.iter().find(|e| {
                    e.id == known.id
                        && !e.user_data.as_ref().and_then(|d| d.played).unwrap_or(false)
                });
                same.or(live.here.as_ref())
                    .map(file)
                    .or(Some((known, false)))
            }
            Some(known) => Some((known, false)),
            None => live
                .here
                .as_ref()
                .filter(|_| live.state_resolved && !live.loads)
                .map(file),
        }
    }

    /// Rebuilds the parts and moves the version for the ones that differ.
    fn publish(&self, live: &mut Live<T>, first: bool) {
        // A press that waited for the episode starts it now, once (the host sees it as an effect).
        if live.queued {
            let action = SeriesVm::<T>::press(live, None);
            if action != PlayAction::Wait {
                live.queued = false;
                live.effects.push(SeriesEffect::Play(action));
                live.effect_seq += 1;
            }
        }
        let server = live.server();
        let addr = server.as_ref().and_then(Server::addresses);
        let seasons = SeasonsPart {
            version: live.seasons_part.version,
            seasons: live
                .seasons
                .iter()
                .map(|s| SeasonRow {
                    id: s.id.clone(),
                    name: self.season_name(&s.name, s.index_number),
                    number: s.index_number,
                })
                .collect(),
            selected: live.selected.as_ref().map(|s| s.id.clone()),
            disturbed: live.seasons_disturbed && live.seasons.is_empty(),
            expected: if live.seasons.is_empty() {
                u32::try_from(self.series.child_count.unwrap_or(0).max(0)).unwrap_or(0)
            } else {
                u32::try_from(live.seasons.len()).unwrap_or(u32::MAX)
            },
            count_pending: live.seasons.is_empty()
                && self.series.child_count.unwrap_or(0) <= 0
                && live.loads
                && !live.seasons_disturbed,
            chevron: SEASON_CHEVRON,
        };
        let load = Self::load_of(live);
        let status = match load {
            _ if live.episodes_error.is_some() => EpisodesStatus::Disturbed,
            Load::Failed(_) | Load::Offline => EpisodesStatus::Disturbed,
            Load::Loading | Load::Idle => EpisodesStatus::Loading,
            Load::Empty if !live.seasons.is_empty() && !live.loads => EpisodesStatus::Empty,
            Load::Empty | Load::Loaded | Load::Refreshing => EpisodesStatus::Ready,
        };
        let episodes = EpisodesPart {
            version: live.episodes_part.version,
            status,
            rows: live
                .episodes
                .iter()
                .take(live.shown)
                .map(|e| self.episode_row(e, addr.as_ref()))
                .collect(),
            total: live.episodes.len(),
            more_available: live.episodes.len() > live.shown,
        };
        let loading_label = live.loads || !live.state_resolved;
        let state = Self::up_next(live).map(|(episode, _)| episode);
        let mark = live
            .mark
            .as_ref()
            .filter(|m| state.is_some_and(|s| m.usable(&s.id, live.options.max_bitrate, None)));
        let shown = crate::proof_mark::shown(live.plan.as_deref(), live.plan_present, mark);
        let rating = self.rating_of(live);
        let button = SeriesButtonPart {
            version: live.button.version,
            id: self.series.id.clone(),
            title: self.series.name.clone(),
            secondary_line: self.secondary_line(live),
            // The fresh title knows the head picture's marks (a list entry from a tile often does not), so the page
            // asks for the picture its next visit will already find in the picture memory, not the poster of the tile.
            image: addr.as_ref().and_then(|a| {
                header_image_waiting(
                    live.fresh.as_ref().unwrap_or(&self.series),
                    live.state.as_ref(),
                    a,
                    live.item_answered,
                )
            }),
            logo: addr
                .as_ref()
                .and_then(|a| logo_image(live.fresh.as_ref().unwrap_or(&self.series), a)),
            image_blur_hash: header_blur_hash_with_fallback(
                live.fresh.as_ref().unwrap_or(&self.series),
                live.state.as_ref(),
                addr.as_ref(),
            ),
            tile_images: crate::seed::head_stand_ins(&self.series.id),
            state_failed: live.state_failed,
            overview: self
                .series
                .overview
                .clone()
                .filter(|o| !o.is_empty())
                .or_else(|| live.fresh_facts.as_ref().and_then(|f| f.2.clone())),
            label: self.text.series_button(state, loading_label),
            label_ready: live.state_resolved && (state.is_some() || !live.loads),
            enabled: (server.is_some() || state.is_some())
                && !(state.is_none() && live.state_resolved && !live.loads),
            next_episode: state.map(|s| s.id.clone()),
            remaining: state.and_then(|s| self.text.resume_slot(s)),
            progress: state.and_then(progress),
            watched: live.watched,
            favorite: live.watchlist == WatchlistState::On,
            watchlist: live.watchlist,
            favorite_caption: self
                .text
                .watchlist_caption(live.watchlist == WatchlistState::On),
            toggle_error: live.toggle_error.clone(),
            message: live.message.clone(),
            proof: ProofPart {
                // The answer of an earlier visit stands in for the plan from frame 1.
                phase: if live.plan_present || mark.is_some() {
                    ProofPhase::Settled
                } else {
                    ProofPhase::Waiting
                },
                visible: live.plan_present || mark.is_some(),
                direct_play: shown.0,
                hint: shown.1,
                rating: rating
                    .community_rating
                    .map(|r| crate::rating_text(r, self.text.locale().language())),
                age_rating: age_rating_text(&self.text, rating.age_rating),
            },
            effect_seq: live.effect_seq,
        };
        // The resume episode's people, else the fresh series item's (the list entry usually carries none), else the entry's.
        let folks: Vec<_> = state
            .map(Item::actors)
            .filter(|a| !a.is_empty())
            .or_else(|| {
                live.fresh
                    .as_ref()
                    .map(Item::actors)
                    .filter(|a| !a.is_empty())
            })
            .unwrap_or_else(|| self.series.actors());
        let more = MorePart {
            version: live.more.version,
            cast: cast_tiles(folks, CAST_LIMIT, |p| {
                addr.as_ref()
                    .and_then(|a| person_image(&p.id, p.primary_image_tag.as_deref(), a))
            }),
            extras: server.as_ref().map_or_else(Vec::new, |c| {
                keyed_tiles(live.extras.iter().map(|i| c.tile(i, &self.words)).collect())
            }),
            similar: server.as_ref().map_or_else(Vec::new, |c| {
                keyed_tiles(
                    live.similar
                        .iter()
                        .map(|i| c.tile(i, &self.words))
                        .collect(),
                )
            }),
            watchers: live
                .watchers
                .iter()
                .map(|w| watcher_tile(w, &self.words, addr.as_ref()))
                .collect(),
            similar_loads: live.similar_loads,
            similar_failed: live.similar_failed,
            waits_for_server: (live.state_failed && live.state_silent)
                || (live.seasons_disturbed && live.seasons_silent && live.seasons.is_empty())
                || live.episodes_error.as_ref().is_some_and(server_silent)
                || (live.similar_failed && live.similar_silent),
        };
        let changed = [
            first || seasons != *live.seasons_part,
            first || episodes != *live.episodes_part,
            first || button != *live.button,
            first || more != *live.more,
        ];
        if !changed.iter().any(|c| *c) {
            return;
        }
        let indices: Vec<usize> = (0..4).filter(|i| changed[*i]).collect();
        let version = self.bell.bump(&indices);
        if changed[0] {
            live.seasons_part = Arc::new(SeasonsPart { version, ..seasons });
        }
        if changed[1] {
            live.episodes_part = Arc::new(EpisodesPart {
                version,
                ..episodes
            });
        }
        if changed[2] {
            live.button = Arc::new(SeriesButtonPart { version, ..button });
        }
        if changed[3] {
            live.more = Arc::new(MorePart { version, ..more });
        }
        const {
            assert!(
                part::SERIES_SEASONS == 1 << 0
                    && part::SERIES_EPISODES == 1 << 1
                    && part::SERIES_BUTTON == 1 << 2
                    && part::SERIES_MORE == 1 << 3
            );
        }
    }

    /// `load(postPlayback:)`. With `post` only the state, the series and the episodes of the
    /// shown season; seasons and similar titles do not change while watching.
    fn start_load(self: &Arc<Self>, post: bool) {
        let mut live = self.live();
        let Some(client) = live.server() else {
            self.publish(&mut live, false);
            return;
        };
        let switch = live.switch;
        live.flight = PlanFlight {
            token: live.flight.token + 1,
            ..PlanFlight::default()
        };
        let token = live.flight.token;
        let rule = live.rule;
        // The facts of the series (rating, overview, year) paint from the stored copy of an
        // earlier visit; seasons, state and episodes still come from the server only.
        let remembered = self
            .host
            .cache
            .clone()
            .zip(live.scope.clone())
            .map(|(cache, scope)| {
                let ticket = cache.ticket(&scope);
                (cache, scope, ticket)
            });
        if let Some((cache, scope, _)) = &remembered
            && !post
            && live.fresh_facts.is_none()
            && let Some(stored) = cache.read_title(scope, &self.series.id)
        {
            live.fresh_year = stored.production_year;
            live.fresh_facts = Some((
                stored.community_rating,
                stored.official_rating.clone().filter(|r| !r.is_empty()),
                stored.overview.clone().filter(|o| !o.is_empty()),
            ));
            self.publish(&mut live, false);
        }
        let jelly = live.client.clone();
        drop(live);
        let inner = Arc::clone(self);
        let c = client.clone();
        // One state request, read by the page's load and by the plan request that follows it at once.
        let state_answer = {
            let c = c.clone();
            let id = self.series.id.clone();
            async move { c.state_in_series_checked(&id).await }
                .boxed()
                .shared()
        };
        {
            let inner = Arc::clone(self);
            let c = c.clone();
            let state_answer = state_answer.clone();
            self.host.spawner.spawn(Box::pin(async move {
                let Ok(Some(episode)) = state_answer.await else {
                    return;
                };
                let bitrate = {
                    let mut live = inner.live();
                    if live.switch != switch || live.flight.token != token {
                        return;
                    }
                    live.flight.episode = Some(episode.id.clone());
                    live.flight.bitrate = live.options.max_bitrate;
                    live.flight.bitrate
                };
                let planned = c.plan(&episode.id, bitrate, None).await.ok().flatten();
                let mut live = inner.live();
                if live.switch != switch || live.flight.token != token {
                    return;
                }
                live.flight.ready = Some(planned.map(Arc::new));
                if inner.take_flight(&mut live) {
                    inner.publish(&mut live, false);
                }
            }));
        }
        self.host.spawner.spawn(Box::pin(async move {
            let id = inner.series.id.clone();
            let (state, seasons, fresh) = join3(
                state_answer,
                async {
                    if post {
                        None
                    } else {
                        Some(c.seasons(&id).await)
                    }
                },
                c.item(&id),
            )
            .await;
            let (seasons_now, state_now, state_error, kept, picks, seen, asked) = {
                let mut live = inner.live();
                if live.switch != switch || live.rule != rule {
                    return;
                }
                let seasons_now = match &seasons {
                    Some(Ok(list)) if !live.seasons_from.after(token) => list.clone(),
                    _ => live.seasons.clone(),
                };
                // A failed answer is no answer: the seed's state stays (it would read as "no episodes" otherwise). Nor is
                // one that a later load has overtaken.
                let (state_now, state_error) = match state {
                    Ok(state) if !live.state_from.after(token) => (state, None),
                    Ok(_) => (live.state.clone(), None),
                    Err(e) => (live.state.clone(), Some(e)),
                };
                // The season the viewer picked in this visit, or the one a refresh after playback shows, stays while
                // it exists. Otherwise (the seed's season included) the resume rule picks from the fresh facts, so
                // progress made on another device and a deleted season are followed.
                let kept = (post || live.picks > 0)
                    .then(|| live.selected.clone())
                    .flatten()
                    .filter(|s| seasons_now.iter().any(|n| n.id == s.id));
                live.asked += 1;
                let seen = live.selected.as_ref().map(|s| s.id.clone());
                let (picks, asked) = (live.picks, live.asked);
                (
                    seasons_now,
                    state_now,
                    state_error,
                    kept,
                    picks,
                    seen,
                    asked,
                )
            };
            let choice = kept.or_else(|| {
                SeasonSelectionRule::choose(
                    &seasons_now,
                    inner.spec.start_season_id.as_deref(),
                    inner.spec.start_season_number,
                    state_now.as_ref(),
                )
                .cloned()
            });
            let fetched = c
                .episodes(&id, choice.as_ref().map(|s| s.id.as_str()))
                .await;
            let (again, wanted) = {
                let mut live = inner.live();
                if live.switch != switch || live.rule != rule {
                    return;
                }
                // Another load may have answered since; each part of the page keeps the latest answer.
                let overtaken = live.state_from.after(token);
                if !overtaken {
                    if state_error.is_none() {
                        live.state_from.by(token);
                        live.state = state_now;
                    }
                    live.state_failed = state_error.is_some();
                    live.state_silent = state_error.as_ref().is_some_and(server_silent);
                    live.away = live.state_failed && fresh.is_err();
                }
                // A refresh after playback asks for no seasons, so an older full load still brings them.
                match seasons {
                    Some(Ok(list)) if !live.seasons_from.after(token) => {
                        live.seasons_from.by(token);
                        live.seasons = list;
                        live.seasons_disturbed = false;
                        live.seasons_silent = false;
                    }
                    Some(Err(e)) if !live.seasons_from.after(token) => {
                        live.seasons_disturbed = true;
                        live.seasons_silent = server_silent(&e);
                    }
                    _ => {}
                }
                live.state_resolved = true;
                // Someone who picked a season meanwhile keeps that list.
                // What stands there is older than something a load has heard of: the episodes are asked for once more.
                let mut again = false;
                if live.picks == picks {
                    let shown = live.selected.as_ref().map(|s| s.id.clone());
                    let stands = shown
                        .as_ref()
                        .is_some_and(|id| live.seasons.iter().any(|s| s.id == *id));
                    let wanted = choice.as_ref().map(|s| s.id.clone());
                    // The season another load chose since stays, too.
                    let takes = shown == seen && !(overtaken && stands);
                    let moved = takes && shown != wanted;
                    if takes {
                        if moved {
                            // The seed's season was not the one to show: its rows go, the new season's remembered rows
                            // (or nothing until they arrive) take their place.
                            live.episodes = choice
                                .as_ref()
                                .and_then(|s| live.cache.get(&s.id))
                                .cloned()
                                .unwrap_or_default();
                            live.shown = EPISODES_STEP;
                        }
                        live.selected = choice;
                    }
                    let late = live.episodes_from.after(asked);
                    let same = live.selected.as_ref().map(|s| &s.id) == wanted.as_ref();
                    // A season that comes up now has no list yet: an old one is better than none until the next answer.
                    if same && (moved || !late) {
                        Self::accept(&mut live, fetched, asked);
                    }
                    again = if same { moved && late } else { !late };
                }
                live.loads = false;
                live.item_answered = true;
                // The fresh answer failed: the page falls back to what the list knew rather than stay unknown.
                if live.watchlist == WatchlistState::Loading {
                    live.watchlist = WatchlistState::from_data(inner.series.user_data.as_ref());
                }
                // No state episode, no plan: the proof row shows at once, without the badge.
                if live.state.is_none() {
                    live.plan = None;
                    live.plan_present = true;
                }
                if let Ok(mut item) = fresh
                    && !live.item_from.after(token)
                {
                    live.item_from.by(token);
                    let (watched, on_list) = live.marks.over(&mut item, token);
                    live.watched = watched;
                    live.watchlist = WatchlistState::from_flag(on_list);
                    if let Some((cache, _, ticket)) = &remembered {
                        cache.write_title(ticket, &item);
                    }
                    live.fresh = Some(item.clone());
                    // An answer that is silent on a fact keeps the one the page shows (stored copy of an earlier visit).
                    let kept = live.fresh_facts.take().unwrap_or_default();
                    live.fresh_year = item.production_year.or(live.fresh_year);
                    live.fresh_facts = Some((
                        item.community_rating.or(kept.0),
                        item.official_rating
                            .clone()
                            .filter(|r| !r.is_empty())
                            .or(kept.1),
                        item.overview.clone().filter(|o| !o.is_empty()).or(kept.2),
                    ));
                }
                inner.take_flight(&mut live);
                inner.publish(&mut live, false);
                // A failed state answer is never stored: the next visit's first frame must not be built from it.
                if let Some((cache, _, ticket)) = &remembered
                    && !live.state_failed
                {
                    cache.write_json(ticket, SHAPE, &inner.series.id, &Self::shape_of(&live));
                }
                // The plan of the state episode runs after the page is shown (`fetchPlan`); the row
                // fades in once it answered, with or without a result.
                // The plan request of the state answer is under way (or done): nothing to start here.
                let plan_of = live
                    .state
                    .as_ref()
                    .filter(|s| !overtaken && live.flight.episode.as_deref() != Some(s.id.as_str()))
                    .map(|s| (s.id.clone(), live.options.max_bitrate));
                (again, plan_of)
            };
            if again {
                inner.start_episodes();
            }
            let Some((episode, bitrate)) = wanted else {
                return;
            };
            let planned = c.plan(&episode, bitrate, None).await.ok().flatten();
            let mut live = inner.live();
            if live.switch != switch
                || live.plan_from.after(token)
                || live.state.as_ref().map(|s| &s.id) != Some(&episode)
            {
                return;
            }
            inner.set_plan(&mut live, &episode, bitrate, planned.map(Arc::new), token);
            inner.publish(&mut live, false);
        }));
        if !post {
            let inner = Arc::clone(self);
            self.host.spawner.spawn(Box::pin(async move {
                let own = inner.series.clone();
                let watchers_on = inner.live().options.watchers_shown;
                let (similar, extras, watchers) = join3(
                    client.similar(&own.id, i64::try_from(SIMILAR_LIMIT).unwrap_or(12)),
                    client.extras(&own.id),
                    // Plex keeps no list of who watched a title.
                    async {
                        match &jelly {
                            Some(j) if watchers_on => j.watchers(&own.id).await.unwrap_or_default(),
                            _ => Vec::new(),
                        }
                    },
                )
                .await;
                let mut live = inner.live();
                if live.switch != switch || live.lists_from.after(token) {
                    return;
                }
                if similar.is_ok() {
                    live.lists_from.by(token);
                }
                if let Ok(list) = extras {
                    live.extras = without_double(&list);
                }
                live.watchers = watchers;
                live.similar_loads = false;
                live.similar_failed = similar.is_err() && live.similar.is_empty();
                live.similar_silent = similar.as_ref().is_err_and(server_silent);
                if let Ok(raw) = similar {
                    live.similar = without_double(&similar_cleaned(&raw, &own, SIMILAR_LIMIT));
                }
                inner.publish(&mut live, false);
            }));
        }
    }

    /// What the page knows of the series' structure, for the next visit's first frame.
    fn shape_of(live: &Live<T>) -> Shape {
        Shape {
            seasons: live.seasons.clone(),
            state: live.state.clone(),
            episodes: live
                .cache
                .iter()
                .map(|(id, list)| (id.clone(), list.clone()))
                .collect(),
        }
    }

    /// `episodesAccept`: a failure keeps the list; only an empty page shows it.
    fn accept(live: &mut Live<T>, fetched: Result<Vec<Item>, ErrorKind>, asked: u64) {
        live.episodes_loads = false;
        live.episodes_error = None;
        let fetched = match fetched {
            Ok(list) => list,
            Err(e) => {
                live.episodes_error = live.episodes.is_empty().then_some(e);
                return;
            }
        };
        live.episodes_from.by(asked);
        if let Some(id) = live.selected.as_ref().map(|s| s.id.clone()) {
            live.cache.insert(id, fetched.clone());
        }
        live.episodes = fetched;
    }

    /// `seasonSwitch`: what was seen before shows at once, else nothing until it arrives.
    fn select_season(self: &Arc<Self>, id: &str) {
        let mut live = self.live();
        let Some(season) = live.seasons.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        let remembered = live.cache.get(id).cloned();
        live.episodes_loads = remembered.is_none();
        live.episodes = remembered.unwrap_or_default();
        live.selected = Some(season);
        live.picks += 1;
        live.shown = EPISODES_STEP;
        live.episodes_error = None;
        self.publish(&mut live, false);
        drop(live);
        self.start_episodes();
    }

    /// `episodesLoad`: the episodes of the shown season; an answer for a season that is no
    /// longer shown is dropped.
    fn start_episodes(self: &Arc<Self>) {
        let mut live = self.live();
        let Some(client) = live.server() else {
            return;
        };
        let (switch, rule) = (live.switch, live.rule);
        live.asked += 1;
        let asked = live.asked;
        let of = live.selected.as_ref().map(|s| s.id.clone());
        let remembered = self
            .host
            .cache
            .clone()
            .zip(live.scope.clone())
            .map(|(cache, scope)| {
                let ticket = cache.ticket(&scope);
                (cache, ticket)
            });
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let fetched = client.episodes(&inner.series.id, of.as_deref()).await;
            let mut live = inner.live();
            if live.switch != switch
                || live.rule != rule
                || live.episodes_from.after(asked)
                || live.selected.as_ref().map(|s| &s.id) != of.as_ref()
            {
                return;
            }
            Self::accept(&mut live, fetched, asked);
            inner.publish(&mut live, false);
            if let Some((cache, ticket)) = &remembered {
                cache.write_json(ticket, SHAPE, &inner.series.id, &Self::shape_of(&live));
            }
        }));
    }

    fn episode_watched(self: &Arc<Self>, id: String, on: bool) {
        let live = self.live();
        let Some(client) = live.server() else {
            return;
        };
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let done = client.set_flag(&id, on, false).await;
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            live.cache.clear();
            match done {
                Err(e) => {
                    live.message = Some(inner.words.error(&e));
                    inner.publish(&mut live, false);
                }
                Ok(()) => {
                    live.episodes_loads = live.episodes.is_empty();
                    inner.queue(&mut live, SeriesEffect::StateChanged);
                    drop(live);
                    inner.start_episodes();
                }
            }
        }));
    }

    /// "<season> als gesehen": ask, say so, load everything that can change.
    fn mark_season(self: &Arc<Self>) {
        let live = self.live();
        let (Some(client), Some(season)) = (live.server(), live.selected.clone()) else {
            return;
        };
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let done = client.set_flag(&season.id, true, false).await;
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            live.cache.clear();
            match done {
                Err(e) => {
                    live.message = Some(inner.words.error(&e));
                    inner.publish(&mut live, false);
                }
                Ok(()) => {
                    live.message = Some(
                        inner
                            .text
                            .with("%@ ist als gesehen vermerkt.", &[Arg::Str(season.name)]),
                    );
                    inner.queue(&mut live, SeriesEffect::StateChanged);
                    drop(live);
                    Inner::start_load(&inner, true);
                }
            }
        }));
    }

    /// Switch at once, ask the server, put it back with the reason if it says no.
    fn toggle(self: &Arc<Self>, on: bool, watchlist: bool) {
        let mut live = self.live();
        let Some(client) = live.server() else {
            live.toggle_error = Some(self.words.title("Nicht angemeldet."));
            self.publish(&mut live, false);
            return;
        };
        live.toggle_error = None;
        let shown = match (watchlist, live.watchlist) {
            (false, _) => live.watched,
            (true, WatchlistState::Loading) => !on,
            (true, state) => state == WatchlistState::On,
        };
        let press = live.marks.of(watchlist).pressed(on, shown);
        if watchlist {
            live.watchlist = WatchlistState::from_flag(on);
        } else {
            live.watched = on;
        }
        let switch = live.switch;
        self.publish(&mut live, false);
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let id = inner.series.id.clone();
            let done = if watchlist {
                client.set_flag(&id, on, true).await
            } else {
                client.set_flag(&id, on, false).await
            };
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            let load = live.flight.token;
            let mark = live.marks.of(watchlist);
            let shows = match &done {
                Ok(()) => mark.taken(press, on, load),
                Err(_) => mark.refused(press),
            };
            let server = mark.server();
            if watchlist && let Some(fresh) = live.fresh.as_mut() {
                fresh.user_data.get_or_insert_default().is_favorite = Some(server);
            }
            match shows {
                Some(on) if watchlist => live.watchlist = WatchlistState::from_flag(on),
                Some(on) => live.watched = on,
                None => {}
            }
            if let Err(e) = done {
                live.toggle_error = Some(inner.words.error(&e));
                live.message = live.toggle_error.clone();
                inner.publish(&mut live, false);
            } else {
                if !watchlist {
                    live.cache.clear();
                }
                // The write reached the server: other pages reload on this.
                let effect = if watchlist {
                    SeriesEffect::WatchlistChanged
                } else {
                    SeriesEffect::StateChanged
                };
                inner.queue(&mut live, effect);
                let scope = live.scope.clone();
                drop(live);
                if let (true, Some(cache), Some(scope)) = (watchlist, &inner.host.cache, scope) {
                    cache.watchlist_changed(&scope);
                }
            }
        }));
    }

    /// A pick in the More panel.
    fn menu(self: &Arc<Self>, kind: MenuKind) {
        match kind {
            MenuKind::Play | MenuKind::PlayFromStart | MenuKind::PlayEpisodeFromStart => {
                let mut live = self.live();
                let action = SeriesVm::<T>::press(&live, None);
                let action = if kind == MenuKind::Play {
                    action
                } else {
                    from_start(action)
                };
                self.queue(&mut live, SeriesEffect::Play(action));
            }
            MenuKind::NextEpisode => self.next_episode(),
            MenuKind::MarkSeasonWatched { .. } => Self::mark_season(self),
            MenuKind::MarkWatched => Self::toggle(self, true, false),
            MenuKind::MarkUnwatched => Self::toggle(self, false, false),
            MenuKind::RefreshMetadata => self.refresh_metadata(),
            MenuKind::Trailer => Self::trailer(self),
            other => {
                let mut live = self.live();
                self.queue(&mut live, SeriesEffect::Menu(other));
            }
        }
    }

    /// "Nächste Folge abspielen": the episode after the state episode, from its start; nothing
    /// after it says so (`episodePost`).
    fn next_episode(self: &Arc<Self>) {
        let live = self.live();
        let (Some(client), Some(state)) = (live.server(), live.state.clone()) else {
            return;
        };
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let next = client.episode_post(&state.id, &inner.series.id).await;
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            let Some(next) = next else {
                let text = inner.text.key("Danach kommt nichts mehr.");
                inner.say(&mut live, text);
                return;
            };
            // The episode list may carry its sources; the neighbour entry does not.
            let full = live
                .episodes
                .iter()
                .find(|e| e.id == next.id && e.media_sources.is_some())
                .unwrap_or(&next);
            let action = crate::detail::play_action(full, false, 0.0);
            live.next_item = Some(next);
            inner.queue(&mut live, SeriesEffect::Play(action));
        }));
    }

    /// Server trailers first, then the linked one; the first that gets a plan plays. Only when
    /// nothing is left to try does a failed plan say so (as `DetailVm`).
    fn trailer(self: &Arc<Self>) {
        let live = self.live();
        let Some(client) = live.server() else {
            drop(live);
            let mut live = self.live();
            self.say(&mut live, self.words.title("Nicht angemeldet."));
            return;
        };
        let current = live.fresh.clone().unwrap_or_else(|| self.series.clone());
        let (bitrate, web) = (live.options.max_bitrate, live.options.can_open_web);
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let files = client.trailers(&current.id).await.unwrap_or_default();
            let candidates = trailer_candidates(&files, current.remote_trailers.as_deref(), web);
            let last = candidates.len().saturating_sub(1);
            let mut tried = false;
            let mut outcome: Option<SeriesEffect> = None;
            let mut failure: Option<String> = None;
            for (index, candidate) in candidates.into_iter().enumerate() {
                match candidate {
                    TrailerCandidate::File(film) => {
                        tried = true;
                        match client.plan(&film.id, bitrate, None).await {
                            Ok(Some(plan)) => {
                                outcome = Some(SeriesEffect::PlayTrailer {
                                    item: film,
                                    plan: Box::new(plan),
                                });
                                break;
                            }
                            Ok(None) => {}
                            Err(e) if index == last => failure = Some(inner.words.error(&e)),
                            Err(_) => {}
                        }
                    }
                    TrailerCandidate::Web(url) => {
                        outcome = Some(SeriesEffect::OpenWeb(url));
                        break;
                    }
                }
            }
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            match outcome {
                Some(effect) => inner.queue(&mut live, effect),
                None if !tried => {
                    let text = inner.text.key("Für diesen Titel liegt kein Trailer vor.");
                    inner.say(&mut live, text);
                }
                None => {
                    if let Some(text) = failure {
                        inner.say(&mut live, text);
                    }
                }
            }
        }));
    }

    /// "Metadaten neu einlesen" (`AppModel.metadataRefresh`).
    fn refresh_metadata(self: &Arc<Self>) {
        let live = self.live();
        let Some(client) = live.server() else {
            drop(live);
            let mut live = self.live();
            self.say(&mut live, self.words.title("Nicht angemeldet."));
            return;
        };
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let done = client.metadata_refresh(&inner.series.id).await;
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            let text = match done {
                Ok(()) => inner.text.key("Der Server liest die Metadaten neu ein."),
                Err(e) => inner.words.error(&e),
            };
            inner.say(&mut live, text);
        }));
    }

    fn switch_account(self: &Arc<Self>, account: Option<AccountRef>) {
        {
            let mut live = self.live();
            live.switch += 1;
            live.scope = account.as_ref().map(crate::cache::ViewCache::scope);
            (live.client, live.plex) = account
                .as_ref()
                .and_then(|a| clients(&self.transport, &self.host, Some(a)).ok())
                .unwrap_or((None, None));
            live.here = None;
            live.held.clear();
            live.away = false;
            live.state = None;
            live.queued = false;
            live.state_resolved = false;
            live.seasons.clear();
            live.seasons_disturbed = false;
            live.seasons_silent = false;
            live.selected = None;
            live.picks = 0;
            live.state_failed = false;
            live.state_silent = false;
            live.episodes.clear();
            live.episodes_error = None;
            live.episodes_loads = true;
            live.shown = EPISODES_STEP;
            live.cache.clear();
            live.loads = true;
            live.fresh = None;
            live.item_answered = false;
            live.next_item = None;
            live.plan = None;
            live.plan_present = false;
            live.mark = None;
            live.effects.clear();
            live.toggle_error = None;
            live.message = None;
            live.similar.clear();
            live.similar_failed = false;
            live.similar_silent = false;
            live.similar_loads = true;
            live.extras.clear();
            live.watchers.clear();
            let data = self.series.user_data.clone();
            live.watched = data.as_ref().and_then(|d| d.played).unwrap_or(false);
            live.watchlist = WatchlistState::Loading;
            live.marks = PressedMarks::default();
            self.publish(&mut live, false);
        }
        self.start_load(false);
    }
}

/// Series warmed at once from one list answer.
const WARM_LIMIT: usize = 6;

/// Series being warmed right now, `account scope|series id`, so a second list answer does not ask twice.
fn warming() -> &'static Mutex<std::collections::HashSet<String>> {
    static SET: std::sync::OnceLock<Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    SET.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// Asks what a series page asks first (its seasons, where the viewer is, the episodes of the season it opens on) for the
/// series among `items` that have no stored shape yet, and stores the answer as the shape. A page of a series nobody
/// opened before then stands complete in frame 1 (season picker, resume episode, episode rows), like a second visit.
/// Called with the titles a list on screen shows (the Home rows); at most [`WARM_LIMIT`] per call, never one already
/// stored or on its way, and a visit that stored its own shape meanwhile is not overwritten.
pub(crate) fn warm<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
    items: &[Item],
) {
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<String> = items
        .iter()
        .filter(|i| i.type_.as_deref() == Some("Series") && seen.insert(i.id.clone()))
        .map(|i| i.id.clone())
        .collect();
    warm_ids(transport, host, account, &ids);
}

/// [`warm`] for series known by id: the series of a tile that is being pressed (a series tile itself, or an episode
/// tile, which names its series), so the page that opens a moment later finds its seasons and episodes stored. Ids
/// that are stored or already on their way are skipped, so pressing a warmed tile costs nothing.
pub fn warm_ids<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
    ids: &[String],
) {
    let Some(cache) = host.cache.clone() else {
        return;
    };
    let scope = crate::cache::ViewCache::scope(account);
    let Ok((jelly, plex)) = clients(transport, host, Some(account)) else {
        return;
    };
    let Some(server) = plex.map(Server::Plex).or_else(|| jelly.map(Server::Jelly)) else {
        return;
    };
    let wanted: Vec<String> = ids
        .iter()
        .filter(|id| !id.is_empty() && cache.read_json::<Shape>(&scope, SHAPE, id).is_none())
        .take(WARM_LIMIT)
        .cloned()
        .collect();
    for id in wanted {
        let key = format!("{}|{id}", scope.0);
        if !warming()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone())
        {
            continue;
        }
        let (cache, scope, server) = (cache.clone(), scope.clone(), server.clone());
        host.spawner.spawn(Box::pin(async move {
            let ticket = cache.ticket(&scope);
            let (state, seasons) = futures_util::future::join(
                server.state_in_series_checked(&id),
                server.seasons(&id),
            )
            .await;
            if let (Ok(state), Ok(seasons)) = (state, seasons) {
                let choice =
                    SeasonSelectionRule::choose(&seasons, None, None, state.as_ref()).cloned();
                if let Ok(episodes) = server
                    .episodes(&id, choice.as_ref().map(|s| s.id.as_str()))
                    .await
                    && cache.read_json::<Shape>(&scope, SHAPE, &id).is_none()
                {
                    let shape = Shape {
                        seasons,
                        state,
                        episodes: choice.map(|s| (s.id, episodes)).into_iter().collect(),
                    };
                    cache.write_json(&ticket, SHAPE, &id, &shape);
                    // The proof line of the episode the page will offer, so the first open has it too.
                    if let Some(state) = &shape.state {
                        crate::proof_mark::remember(
                            &server,
                            &cache,
                            &ticket,
                            &state.id,
                            crate::detail::DetailOptions::default().max_bitrate,
                        )
                        .await;
                    }
                }
            }
            warming()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&key);
        }));
    }
}

/// The same action, from the beginning.
fn from_start(action: PlayAction) -> PlayAction {
    match action {
        PlayAction::Start {
            item_id, source_id, ..
        } => PlayAction::Start {
            item_id,
            since: 0.0,
            source_id,
        },
        PlayAction::Resolve { item_id, .. } => PlayAction::Resolve {
            item_id,
            since: 0.0,
        },
        PlayAction::Wait => PlayAction::Wait,
    }
}

#[cfg(test)]
mod tmdb_tests {
    use super::*;

    #[test]
    fn the_tmdb_id_comes_from_the_provider_ids() {
        let item: Item = serde_json::from_str(
            r#"{"Id":"rs1","Name":"K","ProviderIds":{"Tmdb":"7777","Imdb":"tt1"}}"#,
        )
        .expect("item");
        assert_eq!(tmdb_of(&item), Some(7777));
        let none: Item = serde_json::from_str(r#"{"Id":"x","Name":"X"}"#).expect("item");
        assert_eq!(tmdb_of(&none), None);
        let bad: Item =
            serde_json::from_str(r#"{"Id":"x","Name":"X","ProviderIds":{"Tmdb":"abc"}}"#)
                .expect("item");
        assert_eq!(tmdb_of(&bad), None);
    }
}
