//! `HomeVm`: the home page as a view model.
//!
//! The logic is `swiftly_library::HomeState` (what `HomePageModel.swift` decides) and
//! `HomeLoader` (what is fetched). This file is the driver the Swift code had in `load`: it
//! does the I/O the state machine asks for, in the order its module documentation gives, and
//! turns the state into versioned parts.
//!
//! * `send` never blocks. `Load`/`Refresh`/`AccountSwitched` start a run on the [`Spawner`];
//!   an older run is aborted, and the state machine's run token keeps an overtaken run from
//!   writing anything.
//! * The preview of the last session is read first, so there is something to draw before the
//!   server answers (`preview` in the status part).
//! * A run that is aborted ends through [`RunGuard`], so `needs_refresh` never stays stuck.
// l10n:key-fns title

use std::borrow::Cow;
use std::collections::HashMap;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use futures_util::future::{AbortHandle, Abortable, maybe_done};
use swiftly_jellyfin::{ClientConfig, JellyfinClient, Session};
use swiftly_library::home::GenreRail;
use swiftly_library::home_state::{Fixed, HomeFinish, HomeRun, Step};
use swiftly_library::{
    HomeCommand, HomeLoader, HomeState, HomeStore, ListRules, LoadRequest, StartRail,
};
use swiftly_model::{Item, ItemKind};
use swiftly_net::{ErrorKind, HttpTransport, Priority, RequestOptions, scoped};

use crate::account::AccountRef;
use crate::bell::{Bell, Changed, part};
use crate::engine_source::EngineSource;
use crate::home_fail_fast::FailFast;
use crate::home_views::ViewsOnce;
use crate::host::{Host, Shared};
use crate::load_state::{Load, LoadFailure};
use crate::parts::{
    HomeIntent, ImageKind, ImageRef, NoticePart, Rail, RailKind, RailsPart, Status, StatusPart,
    Tile,
};
use crate::plex::{ImageAddresses, Plex, build_plex_client, is_plex};
use crate::tile::{Words, episode_line, kind_of, tile_at};
use crate::unique_keys;
use swiftly_images::{ImageAddress, ImageSelection};
use swiftly_library::home::HomePageSource;

pub use swiftly_library::home_state::HomePrefs;

/// How many tiles of a rail carry display data before the rail is reported visible. Covers the
/// first screen on a phone and on a TV.
pub const INITIAL_WINDOW: usize = 12;

pub(crate) type Client<T> = JellyfinClient<Shared<T>>;

/// Where the page comes from: the Jellyfin client or the Plex client (both are a
/// `HomePageSource`, as in Swift). The run is generic over the source.
pub(crate) enum Source<T: HttpTransport + 'static> {
    Jellyfin(Arc<Client<T>>),
    Plex(Arc<Plex<T>>),
    /// A Swiftly Engine account: its Jellyfin client (the fallback) and the v1 layer over it.
    Engine(Arc<Client<T>>, Arc<EngineSource<T>>),
}

impl<T: HttpTransport + 'static> Clone for Source<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Engine(c, e) => Self::Engine(Arc::clone(c), Arc::clone(e)),
            Self::Jellyfin(c) => Self::Jellyfin(Arc::clone(c)),
            Self::Plex(c) => Self::Plex(Arc::clone(c)),
        }
    }
}

impl<T: HttpTransport + 'static> Source<T> {
    /// The image addresses of the server (`ImageAddress` knows the Plex path scheme).
    pub(crate) fn addresses(&self) -> Option<ImageAddress> {
        match self {
            Self::Jellyfin(c) | Self::Engine(c, _) => c.current_session().map(|s| {
                ImageAddress::new(c.base_url().clone(), Some(s.access_token), c.server_kind())
            }),
            Self::Plex(c) => Some(ImageAddresses::of_plex(Arc::clone(c)).now()),
        }
    }

    /// The same, made anew at every use, for a page that keeps them. `None` without a session.
    pub(crate) fn image_addresses(&self) -> Option<ImageAddresses> {
        match self {
            Self::Plex(c) => Some(ImageAddresses::of_plex(Arc::clone(c))),
            _ => self.addresses().map(ImageAddresses::fixed),
        }
    }

    /// Waits until it is decided where a Plex server is asked; nothing to wait for elsewhere.
    pub(crate) async fn settle(&self) -> Result<(), ErrorKind> {
        match self {
            Self::Plex(c) => c
                .settle_route()
                .await
                .map_err(swiftly_plex::PlexError::into_kind),
            _ => Ok(()),
        }
    }
}

/// The source for `account`: Plex for a Plex account, else Jellyfin/Emby.
pub(crate) fn build_source<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<Source<T>, ErrorKind> {
    if is_plex(account) {
        build_plex_client(transport, host, account).map(|c| Source::Plex(Arc::new(c)))
    } else if account.server_kind == swiftly_jellyfin::ServerKind::Swiftly {
        let client = Arc::new(build_client(transport, host, account)?);
        // An address the v1 client cannot use keeps the account on the Jellyfin path.
        Ok(
            match EngineSource::new(transport, host, account, Arc::clone(&client)) {
                Ok(engine) => Source::Engine(client, Arc::new(engine)),
                Err(_) => Source::Jellyfin(client),
            },
        )
    } else {
        build_client(transport, host, account).map(|c| Source::Jellyfin(Arc::new(c)))
    }
}

struct Live<T: HttpTransport + 'static> {
    switch: u64,
    account: Option<AccountRef>,
    client: Option<Source<T>>,
    state: HomeState,
    views: Vec<Item>,
    preview: bool,
    windows: HashMap<String, usize>,
    rails: Arc<RailsPart>,
    status: Arc<StatusPart>,
    /// The hint part as published, and the hint as it stands now (`publish` makes the one the other).
    notice: Arc<NoticePart>,
    notice_seq: u64,
    notice_message: Option<String>,
    abort: Option<AbortHandle>,
    /// The run whose rows are still on their way.
    running: Option<HomeRun>,
    /// The chosen libraries and collections (`startBibliotheken`), set by the host; empty: no library rows.
    libraries: Vec<swiftly_library::start_libraries::StartLibrary>,
    /// The combined order of fixed, library and collection rows (`startReihenfolge`), set by the host; empty: the old
    /// order (fixed rows, then libraries).
    row_order: Vec<String>,
    /// The fixed rows the user switched off (`startAus`, raw values of the rows).
    hidden_rails: Vec<String>,
    /// The libraries switched off (`bibliothekenAus`), set by the host.
    libraries_off: Vec<String>,
    /// The titles downloaded to this device, set by the host; shown as the first row while the server does not answer.
    downloaded: Vec<Item>,
}

impl<T: HttpTransport + 'static> Live<T> {
    /// The rows of `run` are up, or it was cut off: unless a newer one is on its way, the page can load again.
    fn run_ended(&mut self, run: HomeRun) {
        if self.running == Some(run) {
            self.running = None;
        }
    }
}

struct Inner<T: HttpTransport + 'static> {
    transport: Arc<T>,
    host: Host,
    words: Words,
    prefs: HomePrefs,
    bell: Arc<Bell>,
    live: Mutex<Live<T>>,
}

/// The home page view model. Cheap to clone (a handle).
pub struct HomeVm<T: HttpTransport + 'static> {
    inner: Arc<Inner<T>>,
}

impl<T: HttpTransport + 'static> HomeVm<T> {
    /// Sets the chosen libraries and collections (`startBibliotheken`, per server) before a load. Kept apart from
    /// [`HomePrefs`] so the host API does not change; empty (the default) means no library rows.
    pub fn set_start_libraries(&self, choice: Vec<swiftly_library::start_libraries::StartLibrary>) {
        self.inner.live().libraries = choice;
    }

    /// The runtime selections, including the names resolved by the latest Home load.
    pub fn start_libraries(&self) -> Vec<swiftly_library::start_libraries::StartLibrary> {
        self.inner.live().libraries.clone()
    }

    /// The details line of one title (year/runtime/genre, description, stars, age rating, time left, episode
    /// name) for the focused tile: one request for the full title. Additive; `Tile` is unchanged. `None` when no
    /// server is connected or the title cannot be read.
    pub async fn tile_details(&self, id: &str) -> Option<crate::tile_details::TileDetails> {
        let client = self.inner.live().client.clone()?;
        let item = match &client {
            Source::Jellyfin(c) | Source::Engine(c, _) => c.item(id).await.ok()?,
            Source::Plex(c) => swiftly_playback::media_server::MediaServer::item(&**c, id)
                .await
                .ok()?,
        };
        let text = crate::tile_details::text_for(self.inner.host.locale.clone());
        Some(crate::tile_details::details_of(&text, &item))
    }

    /// The details of many titles with ONE request (`Ids`), for a header that reads every row up front. Titles the
    /// server does not answer for are missing; empty when no server is connected or the request fails.
    pub async fn tile_details_many(&self, ids: &[String]) -> Vec<crate::tile_details::TileDetails> {
        if ids.is_empty() {
            return Vec::new();
        }
        let Some(client) = self.inner.live().client.clone() else {
            return Vec::new();
        };
        let query = swiftly_jellyfin::ItemsQuery {
            limit: i64::try_from(ids.len()).unwrap_or(100),
            ids: ids.to_vec(),
            ..swiftly_jellyfin::ItemsQuery::default()
        };
        let answer = match &client {
            Source::Jellyfin(c) | Source::Engine(c, _) => c.items(&query).await,
            Source::Plex(c) => {
                swiftly_playback::media_server::MediaServer::items(&**c, &query).await
            }
        };
        let Ok(answer) = answer else {
            return Vec::new();
        };
        // **An episode's header shows its series' facts** (stars, age rating, year): the series come in the same
        // answer, as entries of their own, so the next start has them too (without them the header waited for the series to load over the network).
        let mut series_ids: Vec<String> = answer
            .items
            .iter()
            .filter_map(|i| i.series_id.clone())
            .filter(|s| !ids.contains(s))
            .collect();
        series_ids.sort();
        series_ids.dedup();
        let mut items = answer.items;
        if !series_ids.is_empty() {
            let query = swiftly_jellyfin::ItemsQuery {
                limit: i64::try_from(series_ids.len()).unwrap_or(100),
                ids: series_ids,
                ..swiftly_jellyfin::ItemsQuery::default()
            };
            let series = match &client {
                Source::Jellyfin(c) | Source::Engine(c, _) => c.items(&query).await,
                Source::Plex(c) => {
                    swiftly_playback::media_server::MediaServer::items(&**c, &query).await
                }
            };
            if let Ok(series) = series {
                items.extend(series.items);
            }
        }
        let text = crate::tile_details::text_for(self.inner.host.locale.clone());
        let details: Vec<_> = items
            .iter()
            .map(|i| crate::tile_details::details_of(&text, i))
            .collect();
        // Kept for the next start: the TV header has its facts in the first frame, before the server answers.
        // Facts kept before stay behind the new ones: a title's own page asks for one id and must not empty the rows'.
        let mut kept = details.clone();
        kept.extend(
            self.cached_tile_details()
                .into_iter()
                .filter(|old| !details.iter().any(|new| new.id == old.id)),
        );
        kept.truncate(TILE_DETAILS_KEPT);
        if let Some(account) = self.inner.live().account.as_ref().map(|a| a.key())
            && let Ok(bytes) = serde_json::to_vec(&kept)
        {
            self.inner
                .host
                .preview_store(&account)
                .write(TILE_DETAILS_FILE, &bytes);
        }
        details
    }

    /// The details [`tile_details_many`](Self::tile_details_many) answered for this account, the last answer first, read from the
    /// store without the network: the header's facts for the first frame after a start. Empty without an account or
    /// a stored answer.
    pub fn cached_tile_details(&self) -> Vec<crate::tile_details::TileDetails> {
        let Some(account) = self.inner.live().account.as_ref().map(|a| a.key()) else {
            return Vec::new();
        };
        self.inner
            .host
            .preview_store(&account)
            .read(TILE_DETAILS_FILE)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Sets the fixed rows that are switched off (`startAus`: raw values such as `weiterschauen`); the rails part
    /// updates at once.
    pub fn set_hidden_rails(&self, hidden: Vec<String>) {
        let mut live = self.inner.live();
        live.hidden_rails = hidden;
        self.inner.publish(&mut live);
    }

    /// Where the Seerr sections stand among the rails of the last `rails()` part, for hosts that draw their rails
    /// from the list: `(section, index to insert it at)`, in the order of the user's Home list (Settings >
    /// Darstellung > Startseite; new sections behind Continue watching and Next episode). Whether a section has anything to draw is the Seerr block's
    /// business (`SeerrHomeInfo`: the "Meine Anfragen" rail and the arrivals are empty while their switch is off).
    pub fn seerr_places(
        &self,
        form: swiftly_library::HomeForm,
    ) -> Vec<(swiftly_library::SeerrSection, usize)> {
        let live = self.inner.live();
        let order = swiftly_library::StartOrder::applicable_for(
            &live.row_order,
            self.inner.prefs.disconnected,
            &live.libraries,
            true,
            form,
        );
        let ids: Vec<&str> = live.rails.rails.iter().map(|r| r.id.as_str()).collect();
        swiftly_library::StartOrder::seerr_places(&order, &ids)
    }

    /// Sets the libraries that are switched off (`bibliothekenAus`, per server) before a load, or after the user
    /// switched one; empty (the default): every request is as before. See `swiftly_library::library_scope`.
    pub fn set_libraries_off(&self, off: Vec<String>) {
        let mut live = self.inner.live();
        live.libraries_off = off;
        self.inner.publish(&mut live);
    }

    /// Sets the stored combined row order (`startReihenfolge`: fixed raw values and `library:<id>`) before a load, or
    /// after the user moved a row; the rails part updates at once. Empty: the old order.
    pub fn set_row_order(&self, order: Vec<String>) {
        let mut live = self.inner.live();
        live.row_order = order;
        self.inner.publish(&mut live);
    }

    /// Sets the titles downloaded to this device (newest first). While the server does not answer they are the first
    /// row ("Geladen"), so a page without a connection still has something to play; with a connection the row is not
    /// shown (the download page lists them).
    pub fn set_downloaded(&self, items: Vec<Item>) {
        let mut live = self.inner.live();
        live.downloaded = items;
        self.inner.publish(&mut live);
    }
}

/// The id of the row of downloaded titles that shows while the server does not answer.
pub const DOWNLOADED_RAIL: &str = "downloaded";

impl<T: HttpTransport + 'static> Clone for HomeVm<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: HttpTransport + 'static> HomeVm<T> {
    /// A view model for `account` (or signed out). Nothing is loaded until [`HomeIntent::Load`].
    ///
    /// # Errors
    /// [`ErrorKind::InvalidServerUrl`] if the account's address is not an http(s) address.
    pub fn new(
        transport: Arc<T>,
        host: Host,
        prefs: HomePrefs,
        account: Option<AccountRef>,
    ) -> Result<Self, ErrorKind> {
        let client = account
            .as_ref()
            .map(|a| build_source(&transport, &host, a))
            .transpose()?;
        let bell = Bell::new();
        let words = Words::new(host.locale.clone());
        let live = Live {
            switch: 1,
            account,
            client,
            state: HomeState::new(),
            views: Vec::new(),
            preview: false,
            windows: HashMap::new(),
            rails: Arc::new(RailsPart {
                version: 1,
                rails: Vec::new(),
            }),
            status: Arc::new(StatusPart {
                version: 1,
                status: Status::Loading,
                preview: false,
                refreshing: false,
            }),
            notice: Arc::new(NoticePart {
                version: 1,
                seq: 0,
                message: None,
            }),
            notice_seq: 0,
            notice_message: None,
            abort: None,
            running: None,
            libraries: Vec::new(),
            row_order: Vec::new(),
            hidden_rails: Vec::new(),
            libraries_off: Vec::new(),
            downloaded: Vec::new(),
        };
        let inner = Arc::new(Inner {
            transport,
            host,
            words,
            prefs,
            bell,
            live: Mutex::new(live),
        });
        {
            let mut live = inner.live();
            inner.publish(&mut live);
        }
        let vm = Self { inner };
        vm.watch_cache();
        vm.watch_switches();
        Ok(vm)
    }

    /// A `LibraryChanged`/`UserDataChanged` event (or the polling fallback) for the account on
    /// screen reloads the page: the rails show the preview or the standing page meanwhile.
    fn watch_cache(&self) {
        let Some(cache) = self.inner.host.cache.clone() else {
            return;
        };
        let weak = Arc::downgrade(&self.inner);
        let page = Weak::clone(&weak);
        let pause = crate::reload_pause::ReloadPause::new(&self.inner.host, move |scope| {
            let Some(inner) = page.upgrade() else {
                return true;
            };
            {
                let live = inner.live();
                if live.account.as_ref().map(AccountRef::key).as_ref() != Some(&scope.0) {
                    return true;
                }
                if live.running.is_some() {
                    return false;
                }
            }
            Inner::start(&inner, true);
            true
        });
        cache.watch(move |change| {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            if let swiftly_cache::CacheChange::ListsStale(scope)
            | swiftly_cache::CacheChange::WatchlistChanged(scope) = change
            {
                let own = inner.live().account.as_ref().map(|a| a.key());
                if own.as_deref() != Some(scope.0.as_str()) {
                    return true;
                }
                // The user's own edit of the watchlist shows at once.
                if matches!(change, swiftly_cache::CacheChange::WatchlistChanged(_)) {
                    pause.loaded();
                    Inner::start(&inner, true);
                } else {
                    pause.heard(scope);
                }
            }
            true
        });
    }

    /// A switch for lists changed (F-426). "Folgenbild in Listen": the loaded rows get their tiles anew, without asking the
    /// server. "Leere Serien ausblenden": the page loads again and keeps its rows meanwhile.
    fn watch_switches(&self) {
        use swiftly_model::switches::{ListSwitch, watch_lists};
        watch_lists(Arc::downgrade(&self.inner), |inner, switch| match switch {
            ListSwitch::EpisodeImages => inner.publish(&mut inner.live()),
            ListSwitch::HollowSeries => Inner::start(inner, true),
            // A series page, and the collection cards of the hosts (`StaleLists`).
            ListSwitch::MissingEpisodes | ListSwitch::LandscapeCollections => {}
        });
    }

    /// The version of the view model; moves whenever a part is replaced.
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// The page's shared load state (the finer form of `status().status`).
    pub fn load(&self) -> Load {
        let live = self.inner.live();
        self.inner.load_of(&live)
    }

    /// The status part.
    pub fn status(&self) -> Arc<StatusPart> {
        Arc::clone(&self.inner.live().status)
    }

    /// Why the page is in the `Offline` status (`Trouble`): the words of its error text follow it. `Offline` (the
    /// server could not be reached) while nothing else is known.
    pub fn failure(&self) -> LoadFailure {
        let live = self.inner.live();
        match self.inner.load_of(&live) {
            Load::Failed(kind) => LoadFailure::Failed(kind),
            _ => LoadFailure::Offline,
        }
    }

    /// The rails part.
    pub fn rails(&self) -> Arc<RailsPart> {
        Arc::clone(&self.inner.live().rails)
    }

    /// The pictures of the first screen's rows (Continue Watching, Next Up, newest series), `per_rail` tiles each, so
    /// a cold start can load them before the first frame (roadmap SP-022).
    pub fn launch_pictures(&self, per_rail: usize) -> Vec<ImageRef> {
        crate::home_launch::launch_pictures(&self.inner.live().rails.rails, per_rail)
    }

    /// The hint part: a refused removal raises one (see [`HomeIntent::RemoveFromContinue`]).
    pub fn notice(&self) -> Arc<NoticePart> {
        Arc::clone(&self.inner.live().notice)
    }

    /// Whether a removal from "Continue watching" still waits for the server's answer. The answer shows as a hint
    /// (refusal) or lets the rows follow the server (yes); a host that sleeps between frames keeps frames coming
    /// meanwhile.
    pub fn removal_pending(&self) -> bool {
        self.inner.live().state.removal_pending()
    }

    /// Display data for `count` titles of a rail from `start` on (beyond the window).
    pub fn tiles(&self, rail: &str, start: usize, count: usize) -> Vec<Tile> {
        let live = self.inner.live();
        let Some(client) = live.client.as_ref() else {
            return Vec::new();
        };
        let Some((kind, items)) = rail_items(&live, &self.inner.prefs, rail) else {
            return Vec::new();
        };
        // Keys are made over the whole rail, so a repeat keeps the same key whichever window shows it.
        let keys = unique_keys(items.iter().map(|i| i.id.clone()).collect());
        items
            .iter()
            .zip(keys)
            .skip(start)
            .take(count)
            .map(|(i, key)| Tile {
                row_key: key,
                ..rail_tile(rail, i, kind, client.addresses(), &self.inner.words)
            })
            .collect()
    }

    /// The wide picture of a title on the page for the head that follows the focus (the TV's
    /// home page): the landscape chain at `width`, else the page-head chain at 1200 (the same two
    /// steps as the Swift `landscapeImageURL(width:) ?? headerImageURL`). `None` when the title
    /// is not on the page or the server has no wide picture for it; the host then searches on.
    pub fn hero_image(&self, id: &str, width: u32) -> Option<ImageRef> {
        let live = self.inner.live();
        let client = live.client.as_ref()?;
        let addresses = client.addresses()?;
        let item = all_rails(&live, &self.inner.prefs)
            .into_iter()
            .find_map(|rail| rail.4.iter().find(|item| item.id == id).cloned())?;
        let item = &item;
        let url = ImageSelection::landscape(item, &addresses, i64::from(width))
            .map(|hit| hit.url)
            .or_else(|| ImageSelection::header(item, &addresses, 1200))?;
        Some(ImageRef {
            address: url.into(),
            kind: ImageKind::Backdrop,
            wanted_width: width,
            wanted_height: width * 9 / 16,
        })
    }

    /// Waits until the view model is newer than `seen` (at once if it already is). The answer
    /// names the parts that changed after `seen`.
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// Observers currently parked in [`HomeVm::changed`].
    pub fn waiters(&self) -> u32 {
        self.inner.bell.waiting()
    }

    /// An intent from the view. Never blocks.
    pub fn send(&self, intent: HomeIntent) {
        let inner = &self.inner;
        match intent {
            HomeIntent::Load => Inner::start(inner, true),
            HomeIntent::Refresh => Inner::start(inner, false),
            HomeIntent::AccountSwitched { account } => Inner::switch_account(inner, account),
            HomeIntent::Visible { rail } => inner.visible(&rail),
            HomeIntent::RemoveFromContinue { item_id } => {
                Inner::remove_from_continue(inner, item_id);
            }
            HomeIntent::DismissNotice => inner.dismiss_notice(),
        }
    }
}

/// The tile of a title in a row of the page. "Geladen" is a poster row like a library, but a tap plays the file: its episodes
/// say which one they are, as in "Weiterschauen" (F-437).
fn rail_tile(
    rail: &str,
    item: &Item,
    kind: RailKind,
    addresses: Option<ImageAddress>,
    words: &Words,
) -> Tile {
    let mut tile = tile_at(item, kind, addresses, words);
    if rail == DOWNLOADED_RAIL && item.kind() == ItemKind::Episode {
        tile.subtitle = Some(episode_line(item, words));
    }
    tile
}

/// The rail ids and items as the current state has them (the same rule as [`Inner::publish`]).
fn rail_items<'a, T: HttpTransport + 'static>(
    live: &'a Live<T>,
    prefs: &HomePrefs,
    id: &str,
) -> Option<(RailKind, Cow<'a, [Item]>)> {
    all_rails(live, prefs)
        .into_iter()
        .find(|r| r.0 == id)
        .map(|r| (r.3, r.4))
}

/// The id of the new anime rail (not a settings row of its own: it follows the new series row).
pub(crate) const ANIME_RAIL: &str = "neueAnime";

/// The German catalog key of its heading.
pub(crate) const ANIME_TITLE: &str = "Zuletzt hinzugefügte Anime";

type RailSource<'a> = (String, &'static str, String, RailKind, Cow<'a, [Item]>);

/// The page's limit is for the automatic rows only: at most `max` of them, from the front. A row the user chose (a genre,
/// a library, a collection) always shows and never counts.
fn limit_automatic(rails: &mut Vec<RailSource<'_>>, max: usize) {
    let mut automatic = 0;
    rails.retain(|r| {
        if r.0.starts_with("genre:") || r.0.starts_with("library:") {
            return true;
        }
        automatic += 1;
        automatic <= max
    });
}

/// Every non-empty rail: id, title key, title text (server names only), kind, items.
fn all_rails<'a, T: HttpTransport + 'static>(
    live: &'a Live<T>,
    prefs: &HomePrefs,
) -> Vec<RailSource<'a>> {
    if live.client.is_none() {
        return Vec::new();
    }
    let s = &live.state;
    // Refused: no rows, the downloads neither, so every host shows its whole-page words as without a remembered page.
    if s.refused() {
        return Vec::new();
    }
    // "Weiterschauen" and "Nächste Folge" are personal: shown whenever they have a title, never folded away.
    // Only the discovery rows (recent, new movies, new series) follow the three-title rule and, on a small server,
    // fold into one row; thin rows with the same few titles would only repeat them.
    let mut small = swiftly_library::small_library(&[&s.recent, &s.new_movies, &s.new_series]);
    let mut rails: Vec<RailSource<'a>> = Vec::new();
    let merged = prefs.one_row
        && !live
            .hidden_rails
            .iter()
            .any(|h| h == StartRail::ContinueWatching.raw_value());
    for rail in StartRail::ALL
        .into_iter()
        .filter(|r| r.fits(prefs.disconnected))
    {
        let personal = matches!(rail, StartRail::ContinueWatching | StartRail::NextEpisode);
        let items: Cow<'a, [Item]> = match rail {
            // One row: the resume items, then the next episodes of the other series. The Next Up row is then
            // empty, unless the user hid the Continue Watching row (the next episodes must not vanish with it).
            StartRail::ContinueWatching if merged => {
                Cow::Owned(ListRules::one_row(&s.continue_watching, &s.next_episode))
            }
            StartRail::NextEpisode if merged => Cow::Borrowed(&[]),
            StartRail::ContinueWatching => Cow::Borrowed(&s.continue_watching),
            StartRail::NextEpisode => Cow::Borrowed(&s.next_episode),
            StartRail::NewMovies => Cow::Borrowed(&s.new_movies),
            StartRail::NewSeries => Cow::Borrowed(&s.new_series),
            StartRail::NewArrivals => Cow::Borrowed(&s.recent),
        };
        if personal {
            if !items.is_empty() {
                rails.push((
                    rail.raw_value().to_owned(),
                    rail.rails_title(),
                    String::new(),
                    kind_of(rail),
                    items,
                ));
            }
        } else if small.is_some() {
            // The one small-library row takes the place of the first discovery row.
            if let Some((all, key)) = small.take() {
                rails.push((
                    swiftly_library::SMALL_RAIL_ID.to_owned(),
                    key,
                    String::new(),
                    kind_of(StartRail::NewArrivals),
                    Cow::Owned(all),
                ));
            }
        } else if swiftly_library::rail_shows(items.len()) {
            rails.push((
                rail.raw_value().to_owned(),
                rail.rails_title(),
                String::new(),
                kind_of(rail),
                items,
            ));
        }
        // The new anime row sits right behind the new series row, shown only when it has titles.
        if rail == StartRail::NewSeries && !s.new_anime.is_empty() {
            rails.push((
                ANIME_RAIL.to_owned(),
                ANIME_TITLE,
                String::new(),
                RailKind::NewAnime,
                Cow::Borrowed(&s.new_anime),
            ));
        }
    }
    // The fixed rows the user switched off are not shown (the Mac's `HomeView.fixedRails`); the anime row follows
    // the new series row's switch.
    rails.retain(|r| {
        let own = if r.0 == ANIME_RAIL {
            StartRail::NewSeries.raw_value()
        } else {
            r.0.as_str()
        };
        !live.hidden_rails.iter().any(|h| h == own)
    });
    // The chosen libraries and collections, in the chosen order, before the genre rows. They reuse the genre kind so
    // the host API does not change; the id starts with `library:` (`Rail::is_library`).
    let scope = swiftly_library::LibraryScope::from_off(&live.views, &live.libraries_off);
    for lib in s.library_rails_for(&live.libraries) {
        // A pinned library that is switched off is hidden; it stays stored and comes back when switched on.
        if swiftly_library::chosen_rail_shows(lib.items.len()) && scope.shows(&lib.id) {
            rails.push((
                format!("library:{}", lib.id),
                "",
                lib.name.clone(),
                RailKind::Genre,
                Cow::Borrowed(&lib.items[..]),
            ));
        }
    }
    if !live.row_order.is_empty() {
        // Fixed and library rows in the one stored order; genre rows (added below) stay last.
        let order = swiftly_library::StartOrder::applicable(
            &live.row_order,
            prefs.disconnected,
            &live.libraries,
        );
        // The anime row takes the place of the new series row (the sort is stable, so it stays right behind it).
        rails.sort_by_key(|r| {
            let own = if r.0 == ANIME_RAIL {
                StartRail::NewSeries.raw_value()
            } else {
                r.0.as_str()
            };
            swiftly_library::StartOrder::rank(&order, own)
        });
    }
    if !prefs.chips_shown() {
        for genre in s
            .genre_rails
            .iter()
            .filter(|g| swiftly_library::chosen_rail_shows(g.items.len()))
        {
            rails.push((
                format!("genre:{}", genre.name),
                "",
                genre.name.clone(),
                RailKind::Genre,
                Cow::Borrowed(&genre.items[..]),
            ));
        }
    }
    limit_automatic(&mut rails, swiftly_library::MAX_RAILS);
    // No connection: the downloaded titles come first, they are the ones that play now.
    if s.disrupted && !live.downloaded.is_empty() {
        rails.insert(
            0,
            (
                DOWNLOADED_RAIL.to_owned(),
                // l10n:keep (rail title key: the host translates it)
                "Geladen",
                String::new(),
                RailKind::Genre,
                Cow::Borrowed(&live.downloaded[..]),
            ),
        );
    }
    rails
}

impl<T: HttpTransport + 'static> Inner<T> {
    fn live(&self) -> MutexGuard<'_, Live<T>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Recomputes both parts; replaces the ones whose content changed and rings the bell once.
    fn publish(&self, live: &mut Live<T>) {
        let mut rails = Vec::new();
        if let Some(client) = live.client.as_ref() {
            for (id, key, name, kind, items) in all_rails(live, &self.prefs) {
                let window = live.windows.get(&id).copied().unwrap_or(INITIAL_WINDOW);
                rails.push(Rail {
                    title: if key.is_empty() {
                        name
                    } else {
                        self.words.title(key)
                    },
                    title_key: key.to_owned(),
                    count: u32::try_from(items.len()).unwrap_or(u32::MAX),
                    ids: items.iter().map(|i| i.id.clone()).collect(),
                    tiles: {
                        let keys = unique_keys(items.iter().map(|i| i.id.clone()).collect());
                        items
                            .iter()
                            .zip(keys)
                            .take(window)
                            .map(|(i, key)| Tile {
                                row_key: key,
                                ..rail_tile(&id, i, kind, client.addresses(), &self.words)
                            })
                            .collect()
                    },
                    kind,
                    id,
                });
            }
        }
        let status = self.status_of(live);
        let refreshing = live.state.loaded && !live.preview && self.running(live);
        let mut changed = Vec::new();
        if rails != live.rails.rails {
            changed.push(0);
        }
        if (status, live.preview, refreshing)
            != (
                live.status.status,
                live.status.preview,
                live.status.refreshing,
            )
        {
            changed.push(1);
        }
        if (live.notice.seq, &live.notice.message) != (live.notice_seq, &live.notice_message) {
            changed.push(2);
        }
        if changed.is_empty() {
            return;
        }
        let version = self.bell.bump(&changed);
        if changed.contains(&2) {
            live.notice = Arc::new(NoticePart {
                version,
                seq: live.notice_seq,
                message: live.notice_message.clone(),
            });
        }
        if changed.contains(&0) {
            live.rails = Arc::new(RailsPart { version, rails });
        }
        if changed.contains(&1) {
            live.status = Arc::new(StatusPart {
                version,
                status,
                preview: live.preview,
                refreshing,
            });
        }
        const {
            assert!(part::RAILS == 1 << 0 && part::STATUS == 1 << 1 && part::NOTICE == 1 << 2);
        };
    }

    /// A run is in flight (`runningRuns > 0`).
    fn running(&self, live: &Live<T>) -> bool {
        !live.state.needs_refresh(f64::MAX)
    }

    /// The shared load state of the page (`Idle` while signed out).
    fn load_of(&self, live: &Live<T>) -> Load {
        if live.client.is_none() {
            return Load::Idle;
        }
        let s = &live.state;
        Load::from_facts(
            self.running(live),
            s.loaded && !s.disrupted && (!self.running(live) || !live.preview),
            s.disrupted.then(|| {
                s.failure
                    .map_or(LoadFailure::Offline, LoadFailure::from_topic)
            }),
        )
    }

    fn status_of(&self, live: &Live<T>) -> Status {
        if live.client.is_none() {
            return Status::SignedOut;
        }
        match self.load_of(live) {
            Load::Offline | Load::Failed(_) => Status::Offline,
            Load::Loaded | Load::Refreshing => Status::Ready,
            Load::Idle | Load::Loading | Load::Empty => Status::Loading,
        }
    }

    fn visible(&self, rail: &str) {
        let mut live = self.live();
        let count = all_rails(&live, &self.prefs)
            .into_iter()
            .find(|r| r.0 == rail)
            .map(|r| r.4.len());
        if let Some(count) = count {
            let window = live.windows.get(rail).copied().unwrap_or(INITIAL_WINDOW);
            if count > window {
                live.windows.insert(rail.to_owned(), count);
                self.publish(&mut live);
            }
        }
    }

    /// **"Remove from Continue Watching".** The title leaves the row in the one state transition
    /// (`HomeState::remove_from_continue`) and the rails part is published before anything is asked of the server; the
    /// request then runs on the host's spawner. A refusal puts the title back at its old place and raises one hint in
    /// the same update; an answer for an account that is no longer on screen is dropped. A success changes no row:
    /// the lists of the account are marked stale (the cache tells every screen, this page included) so what the
    /// server now says shows up, for example the title in the next-episode row.
    fn remove_from_continue(self: &Arc<Self>, id: String) {
        let mut live = self.live();
        let Some(client) = live.client.clone() else {
            return;
        };
        // Plex's "remove from continue watching" also takes the title out of On Deck, the next-episode row.
        let also_next = matches!(client, Source::Plex(_));
        let next_only = !live.state.in_continue(&id);
        if !live.state.remove_from_continue(&id, also_next) {
            return;
        }
        // A next-episode title of the one-row Home: Jellyfin has no "remove from Next Up", so it is hidden here
        // for the session and no request goes out (Plex's On Deck takes the request as usual).
        if next_only && !also_next {
            self.publish(&mut live);
            return;
        }
        let switch = live.switch;
        let account = live.account.clone();
        self.publish(&mut live);
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let answer = match &client {
                Source::Jellyfin(c) | Source::Engine(c, _) => c.point_back_set(&id).await,
                Source::Plex(c) => {
                    swiftly_playback::media_server::MediaServer::point_back_set(&**c, &id).await
                }
            };
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            match answer {
                Ok(()) => {
                    live.state.removal_confirmed(&id);
                    drop(live);
                    // Outside the lock: the cache calls the watchers, this page's included.
                    if let (Some(cache), Some(account)) = (inner.host.cache.as_ref(), account) {
                        cache.lists_changed(&account);
                    }
                }
                Err(_) => {
                    live.state.removal_failed(&id);
                    live.notice_seq += 1;
                    live.notice_message =
                        Some(inner.words.title("Das Entfernen hat nicht geklappt."));
                    inner.publish(&mut live);
                }
            }
        }));
    }

    /// The host showed the hint.
    fn dismiss_notice(&self) {
        let mut live = self.live();
        live.notice_message = None;
        self.publish(&mut live);
    }

    /// `Load` forces a run, `Refresh` only starts one when the rows are 30 s old (`needsRefresh`).
    fn start(self: &Arc<Self>, force: bool) {
        let mut live = self.live();
        if live.client.is_none() {
            self.publish(&mut live);
            return;
        }
        if !force && !live.state.needs_refresh(self.host.clock.now()) {
            return;
        }
        self.begin_run(&mut live);
    }

    fn switch_account(self: &Arc<Self>, account: Option<AccountRef>) {
        let mut live = self.live();
        live.switch += 1;
        if let Some(handle) = live.abort.take() {
            handle.abort();
        }
        live.views.clear();
        live.preview = false;
        live.windows.clear();
        let client = account
            .as_ref()
            .and_then(|a| build_source(&self.transport, &self.host, a).ok());
        live.account = account.filter(|_| client.is_some());
        live.client = client;
        if live.client.is_some() {
            self.begin_run(&mut live);
        } else {
            self.publish(&mut live);
        }
    }

    /// Starts a run; the page is wiped synchronously if the account changed (`begin`).
    fn begin_run(self: &Arc<Self>, live: &mut Live<T>) {
        let (Some(account), Some(client)) = (live.account.clone(), live.client.clone()) else {
            return;
        };
        if let Some(old) = live.abort.take() {
            old.abort();
        }
        let key = account.key();
        let switch = live.switch;
        let (run, commands) = live.state.begin(switch, Some(&key));
        let guard = RunGuard {
            inner: Arc::clone(self),
            run,
            armed: true,
        };
        let (handle, registration) = AbortHandle::new_pair();
        live.abort = Some(handle);
        live.running = Some(run);
        self.publish(live);
        let inner = Arc::clone(self);
        // The whole run, what it asks after the rows included, sends each call once (`one_try`).
        self.host
            .spawner
            .spawn(Box::pin(scoped(one_try(), async move {
                let mut guard = guard;
                let page = Arc::clone(&inner);
                let ctx = RunCtx {
                    inner,
                    run,
                    switch,
                    client,
                    key,
                };
                let source = ctx.client.clone();
                let offering = crate::offered::Whose::new(&ctx.key, &ctx.inner.host);
                if Abortable::new(ctx.drive(commands), registration)
                    .await
                    .is_ok()
                {
                    guard.armed = false;
                    page.live().run_ended(run);
                    // The rows are up: ask what the account offers around its titles (its collections) while nobody
                    // waits, so the first detail page finds it ready (`HomePageModel` -> `offeringLoad`).
                    // Not when the server did not answer: there is nothing to ask it, and the page says so already.
                    if page.live().state.disrupted {
                        return;
                    }
                    let server = match source {
                        Source::Jellyfin(c) | Source::Engine(c, _) => {
                            crate::detail::Server::Jelly(c)
                        }
                        Source::Plex(c) => crate::detail::Server::Plex(c),
                    };
                    server.refresh_offering(&offering).await;
                }
            })));
    }
}

/// The requests of a home run: sent once, ahead of background work (the page is showing). A refused server is not asked
/// three times by the network layer (1.5 s to 2 s per refused connect on Apple and Windows); the retry is the page's own
/// ("try again", a refresh), and `home_fail_fast` ends the run at the first call that did not get through.
fn one_try() -> RequestOptions {
    RequestOptions {
        retry: false,
        ..RequestOptions::with_priority(Priority::Visible)
    }
}

pub(crate) fn build_client<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<Client<T>, ErrorKind> {
    if let Some(cache) = &host.cache {
        cache.note_client(account);
    }
    let config = ClientConfig::new(&account.device_id, &host.device_name, &host.client_version)
        .lean_tiles(true)
        .kind(account.server_kind);
    let client = JellyfinClient::new(Shared(Arc::clone(transport)), &account.base_url, config)?;
    client.set_session(Some(Session {
        access_token: account.token.clone(),
        user_id: account.user_id.clone(),
        user_name: String::new(),
        server_url: account.base_url.clone(),
        kind: account.server_kind,
    }));
    Ok(client)
}

/// Ends a run that was dropped before it finished (aborted by a newer run, an account switch or
/// the host), so `running_runs` goes back down. A wrong account makes the state machine stop
/// the run, which is the one thing it does on `end`.
struct RunGuard<T: HttpTransport + 'static> {
    inner: Arc<Inner<T>>,
    run: HomeRun,
    armed: bool,
}

impl<T: HttpTransport + 'static> Drop for RunGuard<T> {
    fn drop(&mut self) {
        if self.armed {
            let mut live = self.inner.live();
            live.run_ended(self.run);
            let _ = live.state.views_ready(self.run, u64::MAX, true, true);
            self.inner.publish(&mut live);
        }
    }
}

struct RunCtx<T: HttpTransport + 'static> {
    inner: Arc<Inner<T>>,
    run: HomeRun,
    switch: u64,
    client: Source<T>,
    key: String,
}

impl<T: HttpTransport + 'static> RunCtx<T> {
    /// One load run, step by step as the module documentation of `HomeState` lists them.
    async fn drive(self, commands: Vec<HomeCommand>) {
        match self.client.clone() {
            Source::Jellyfin(c) => self.drive_with(&*c, commands).await,
            Source::Plex(c) => self.drive_with(&*c, commands).await,
            Source::Engine(_, e) => self.drive_with(&*e, commands).await,
        }
    }

    /// The run against any page source.
    async fn drive_with(&self, client: &impl HomePageSource, commands: Vec<HomeCommand>) {
        // After the first call that does not get through, the rest of the run is not sent (`home_fail_fast`).
        let client = &FailFast::new(client);
        let (inner, run) = (&self.inner, self.run);
        let prefs = &inner.prefs;

        // 1. The preview of the last session, only while nothing is shown.
        if commands
            .iter()
            .any(|c| matches!(c, HomeCommand::ReadStore { .. }))
        {
            let stored = HomeStore::load(&*inner.host.preview_store(&self.key), &self.key);
            let mut live = inner.live();
            let switch = live.switch;
            match live.state.store_read(run, switch, stored.as_ref(), prefs) {
                Step::Stop => return inner.publish(&mut live),
                Step::Continue(commands) => {
                    for command in commands {
                        if let HomeCommand::AdoptLibraries(views) = command {
                            live.views = views;
                            live.preview = true;
                        }
                    }
                }
            }
            inner.publish(&mut live);
        }

        // 2. The libraries: wait for them when none are known, else fetch alongside.
        let views_command = {
            let live = inner.live();
            live.state.views_command(live.views.is_empty())
        };
        // With none known the request goes out together with the rows (step 3), not ahead of them.
        let wait_views = matches!(views_command, Some(HomeCommand::LoadViews { wait: true }));
        if let Some(HomeCommand::LoadViews { wait: false }) = views_command {
            let again = RunCtx {
                inner: Arc::clone(&self.inner),
                run,
                switch: self.switch,
                client: self.client.clone(),
                key: String::new(),
            };
            inner
                .host
                .spawner
                .spawn(Box::pin(scoped(one_try(), async move {
                    match again.client.clone() {
                        Source::Jellyfin(c) => again.load_views(&*c).await,
                        Source::Plex(c) => again.load_views(&*c).await,
                        Source::Engine(_, e) => again.load_views(&*e).await,
                    }
                })));
        }
        {
            let mut live = inner.live();
            let switch = live.switch;
            if live.state.views_ready(run, switch, true, false) == Step::Stop {
                return inner.publish(&mut live);
            }
        }

        // 3. Fixed rows, with the genre rows fetched alongside (`async let genres`).
        // The ticket is taken before the fetch: an answer that outlives a sign-out is not written back.
        let ticket = {
            let live = inner.live();
            match (inner.host.cache.as_ref(), live.account.as_ref()) {
                (Some(cache), Some(account)) => Some((
                    cache.clone(),
                    cache.ticket(&crate::cache::ViewCache::scope(account)),
                )),
                _ => None,
            }
        };
        let (wish, names) = {
            let live = inner.live();
            let mut wish = LoadRequest::new(prefs.disconnected);
            wish.until_from_continue_watching = live.state.continue_watching.clone();
            wish.next_up = prefs.next_up_options(inner.host.clock.now());
            (wish, prefs.start_genres.clone())
        };
        let off = inner.live().libraries_off.clone();
        let known_views = inner.live().views.clone();
        let views = ViewsOnce::new(client, known_views);
        // With nothing switched off nothing waits and every request is the plain one.
        let scope = if off.is_empty() {
            swiftly_library::LibraryScope::All
        } else {
            match views.libraries().await {
                Some(all) => swiftly_library::LibraryScope::from_off(&all, &off),
                None => swiftly_library::LibraryScope::All,
            }
        };
        let choice: Vec<_> = inner
            .live()
            .libraries
            .iter()
            .filter(|l| scope.shows(&l.id))
            .cloned()
            .collect();
        let mut library_rows = pin!(maybe_done(async move {
            if choice.is_empty() {
                (Vec::new(), choice)
            } else {
                let mut resolved = choice;
                let rails = HomeLoader::library_rails_resolved(client, &mut resolved).await;
                (rails, resolved)
            }
        }));
        let chips = prefs.chips_shown();
        let mut genres = pin!(maybe_done(async {
            if chips || names.is_empty() {
                Vec::<GenreRail>::new()
            } else {
                HomeLoader::genre_rails_scoped(client, &names, &scope).await
            }
        }));
        // The libraries are asked once: from the snapshot when it had them, else in the same wave as the rows.
        let mut views_load = pin!(maybe_done(async {
            if wait_views {
                self.load_views(&views).await;
            }
        }));
        let mut load = pin!(HomeLoader::load_scoped(&views, &wish, &scope));
        let home = std::future::poll_fn(|cx| {
            let _ = genres.as_mut().poll(cx);
            let _ = library_rows.as_mut().poll(cx);
            let _ = views_load.as_mut().poll(cx);
            load.as_mut().poll(cx)
        })
        .await;
        views_load.as_mut().await;
        let fixed = {
            let mut live = inner.live();
            let (switch, now) = (live.switch, inner.host.clock.now());
            let fixed =
                live.state
                    .fixed_rows_arrived(run, switch, false, prefs.disconnected, home, now);
            match fixed {
                Fixed::Stop | Fixed::AwaitLater => inner.publish(&mut live),
                Fixed::AwaitFirst => {}
            }
            fixed
        };
        if fixed == Fixed::Stop {
            return;
        }
        genres.as_mut().await;
        let fresh = genres.as_mut().take_output().unwrap_or_default();
        library_rows.as_mut().await;
        let choice_empty = inner.live().libraries.is_empty();
        let (fresh_libraries, resolved_choice) =
            library_rows.as_mut().take_output().unwrap_or_default();

        // 4. The end of the run: first appearance in one go, or the standing page's tail.
        let mut guard = inner.live();
        let live = &mut *guard;
        for current in &mut live.libraries {
            if let Some(resolved) = resolved_choice.iter().find(|resolved| {
                swiftly_library::start_libraries::normalized_id(&resolved.id)
                    == swiftly_library::start_libraries::normalized_id(&current.id)
            }) {
                current.name = resolved.name.clone();
            }
        }
        let switch = live.switch;
        let finish = HomeFinish {
            account_key: Some(&self.key),
            views: &live.views,
        };
        let step = if fixed == Fixed::AwaitFirst {
            let now = inner.host.clock.now();
            live.state.first_extras_ready(
                run,
                switch,
                false,
                prefs.disconnected,
                fresh,
                fresh_libraries,
                now,
                &finish,
            )
        } else if live.state.genres_ready(run, switch, fresh, chips) == Step::Stop {
            Step::Stop
        } else {
            live.state
                .libraries_ready(run, switch, fresh_libraries, choice_empty, &finish)
        };
        let mut writes = Vec::new();
        if let Step::Continue(commands) = step {
            for command in commands {
                if let HomeCommand::WriteStore { account, store } = command {
                    writes.push((account, store));
                }
            }
            if !live.state.disrupted {
                live.preview = false;
            }
        }
        // What the rows said of their titles is the seed of a page opened from one of their tiles (description, genres,
        // picture tags and BlurHashes in its first frame). Not what a page without a server shows.
        let noted: Vec<Item> = if live.state.disrupted {
            Vec::new()
        } else {
            all_rails(live, &inner.prefs)
                .into_iter()
                .flat_map(|rail| rail.4.into_owned())
                .collect()
        };
        inner.publish(live);
        drop(guard);
        // The snapshot goes to the host's store (foreign code) after the lock is released.
        for (account, store) in writes {
            store.save(&*inner.host.preview_store(&account), &account);
        }
        if let Some((cache, ticket)) = ticket {
            cache.note_tiles(&ticket, &noted);
            // The series the rows show are asked ahead (seasons, state, first episodes): a page opened from one of
            // their tiles has its season picker and episode rows in frame 1 (recipe step 5, "tile visible").
            let account = inner.live().account.clone();
            if let Some(account) = account {
                crate::series::warm(&inner.transport, &inner.host, &account, &noted);
                crate::proof_mark::warm(&inner.transport, &inner.host, &account, &noted);
            }
        }
    }

    /// `model.loadViews()`: the account's libraries, kept for the snapshot.
    async fn load_views(&self, source: &impl HomePageSource) {
        let fetched = source.libraries().await;
        let mut live = self.inner.live();
        if live.switch == self.switch
            && let Some(views) = fetched
        {
            live.views = views;
        }
    }
}

/// A signed-in client for an account over a shared transport, for screens that load their own
/// lists (person page, playlists).
pub fn account_client<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<JellyfinClient<Shared<T>>, ErrorKind> {
    build_client(transport, host, account)
}

/// Where [`HomeVm::tile_details_many`] keeps its answers for the next start.
const TILE_DETAILS_FILE: &str = "tile-details.json";
/// How many titles stay in that file, the newest answers first (the rows of one Home page and their series).
const TILE_DETAILS_KEPT: usize = 400;
