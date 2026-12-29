//! `LibraryVm`: the grid of a library, a collection or a genre.
//!
//! The logic is `swiftly_library::LibraryState` (what `LibraryModel.swift` decides: run tokens,
//! paging, refresh, the fill of a filtering source). This file is the driver the Swift code had
//! in `AppModel.items(from:...)`: it does the fetch a [`LibraryCommand`] asks for and feeds the
//! answer back.
//!
//! * "By name" is ordered here (`NaturalOrder`): one slim request for the whole list (cached per
//!   source, filter and account, fetched again on the first page), then each page by id.
//!   Every other order is the server's.
//! * Only the latest run writes (the state machine's run token); the state is rebuilt on an
//!   account switch and answers of the old account are dropped by the switch counter.
//! * Sort and filter are remembered per place when `remember_name` is set.
// l10n:key-fns title

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use swiftly_jellyfin::ItemsQuery;
use swiftly_library::client_ext::{
    language_index, natural_list, natural_page, title_filter_narrowed, year_options,
};
use swiftly_library::library_filter::Sorting;
use swiftly_library::library_state::{FillStep, PAGES_SIZE, Page};
use swiftly_library::{
    Facet, FilterChoice, FilterFacets, FilterSheet, KeyValue, LanguageIndex, LibraryCommand,
    LibraryFilter, LibraryState, ListFilter, Narrowing, RememberGenre, ShelfSource, SortingExt,
    YearSpan,
};
use swiftly_model::Item;
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_rules::natural_order::{NaturalCollator, NaturalOrder};

use crate::account::AccountRef;
use crate::bell::{Bell, Changed, part};
use crate::home::{Client, build_client};
use crate::host::Host;
use crate::host::Shared;
use crate::library_list::{self, LibraryList};
use crate::load_state::{Load, LoadFailure};
use crate::parts::Tile;
use crate::plex::{Plex, build_plex_client, is_plex};
use crate::tile::{Words, grid_tile, keyed_tiles, plex_grid_tile};
use swiftly_library::TitleFilter;
use swiftly_model::ItemsResponse;
use swiftly_playback::media_server::MediaServer;
use swiftly_playback::section_offering::{SectionOffering, SectionSelection};
use swiftly_plex::PlexClient;
use swiftly_rules::alphabet_index::AlphabetIndex;

/// Where the Merkliste page keeps its kind (`WatchlistModel`).
const WATCHLIST_KIND_KEY: &str = "gattung.merkliste";
/// Where it keeps its sort order (`sortierung.merkliste`, the key `LibraryState` writes for the remember name `merkliste`).
const WATCHLIST_SORT_KEY: &str = "sortierung.merkliste";

/// What the grid shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySpec {
    /// The library, collection or set of libraries.
    pub source: ShelfSource,
    /// Only titles of this genre (a genre page).
    pub genre: Option<String>,
    /// Remember sort and filter under this name (`sortierung.<name>`, `filter.<name>`).
    pub remember_name: Option<String>,
}

/// The titles of the grid, display-ready. `version` is the view model version at which the part
/// was replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct GridPart {
    /// Version of the part.
    pub version: u64,
    /// The titles in order, including the ones loaded by paging.
    pub tiles: Vec<Tile>,
    /// The count to show: the server's total, or the tiles once a plain list is complete (the server counts hidden
    /// empty series too).
    pub total: i64,
}

/// Where the grid stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryStatus {
    /// A first page is on its way and nothing is shown.
    Loading,
    /// Titles are shown.
    Ready,
    /// The server answered: nothing here.
    Empty,
    /// The server did not answer and nothing is shown.
    Offline,
    /// There is no account.
    SignedOut,
}

/// The state around the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryStatusPart {
    /// Version of the part.
    pub version: u64,
    /// The state.
    pub status: LibraryStatus,
    /// The order in use.
    pub sorting: Sorting,
    /// The direction in use: the one the user picked, else the order's own.
    pub descending: bool,
    /// The filter in use.
    pub filter: LibraryFilter,
    /// Only titles produced in these years (`None`: all years).
    pub years: Option<YearSpan>,
    /// Only titles with an audio track in this language (`None`: any).
    pub language: Option<String>,
    /// Counts up whenever what the filter sheet offers changed (years and languages arrived), so a
    /// host that watches the status re-reads [`LibraryVm::filter_sheet`].
    pub sheet_stamp: u64,
    /// There are more titles beyond the ones shown.
    pub more_available: bool,
    /// A further page is being fetched.
    pub loading_more: bool,
    /// A load run (a new order or filter, a reload) started and has not finished. Unlike
    /// `status == Loading` this is also true while titles are shown: the old grid stays until the
    /// new page arrives.
    pub refreshing: bool,
    /// Loading more failed; the view offers a retry row (`LoadMore`).
    pub load_more_failed: bool,
    /// The readable reason the last watched or watchlist change failed (`setWatched`
    /// returns it in Swift); cleared by the next change.
    pub toggle_error: Option<String>,
}

/// What the view asks for. Never blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryIntent {
    /// Load now (first appearance, pull to refresh); a standing grid keeps its size.
    Load,
    /// Another order; reloads.
    SetSorting {
        /// The order.
        sorting: Sorting,
    },
    /// Another direction for the order in use; reloads. Remembered per library next to the order.
    SetDescending {
        /// `true`: descending.
        descending: bool,
    },
    /// Another filter; reloads.
    SetFilter {
        /// The filter.
        filter: LibraryFilter,
    },
    /// Only titles produced in these years, `None` for all years; reloads.
    SetYears {
        /// The span.
        years: Option<YearSpan>,
    },
    /// Only titles with an audio track in this language, `None` for any; reloads.
    SetLanguage {
        /// The three-letter code from the sheet.
        language: Option<String>,
    },
    /// The filter sheet is about to open: fetch what it offers (years, languages) once per list.
    LoadFilterOptions,
    /// Fetch the next page now (also the retry after a failure).
    LoadMore,
    /// The host shows the tiles `first..first + count`: the ones that arrived slim (a letter jump skips the stretch
    /// before its target) get their full data, so no visible tile stays without a picture. Fetched once per title.
    Window {
        /// Position of the first visible tile.
        first: u32,
        /// How many tiles are visible.
        count: u32,
    },
    /// A tile came into view: one of the last three rows loads more.
    Visible {
        /// The tile's title id.
        id: String,
        /// Tiles per row.
        columns: u32,
    },
    /// Mark a title watched or unwatched (`AppModel.setWatched`). Like Swift there is no
    /// optimistic change: the server is asked first; on success the tile is updated and the
    /// grid reloads (a filter may now exclude it), on failure `toggle_error` says why.
    SetWatched {
        /// The title id.
        id: String,
        /// Watched or not.
        on: bool,
    },
    /// Put a title on the watchlist or take it off (`AppModel.setWatchlist`, the favourite
    /// flag); same rules as [`LibraryIntent::SetWatched`].
    SetWatchlist {
        /// The title id.
        id: String,
        /// On the watchlist or not.
        on: bool,
    },
    /// Another account (or none: signed out). Clears the grid at once.
    AccountSwitched {
        /// The new account, `None` for signed out.
        account: Option<AccountRef>,
    },
}

/// What a tile menu entry asks of the host (the app starts the download sheet, a remote play or a SyncPlay group; the
/// view model only carries the request, like `DetailEffect`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileRequest {
    /// "Laden": open the download sheet for the title.
    Load {
        /// The title id.
        id: String,
    },
    /// "Abspielen auf …": start the title on a device in reach.
    PlayOn {
        /// The title id.
        id: String,
        /// The device id.
        device: String,
    },
    /// "Gemeinsam schauen": make a SyncPlay group for the title.
    Together {
        /// The title id.
        id: String,
    },
}

/// The title menu's state: what the host offered and what is chosen.
#[derive(Default)]
struct Section {
    offering: Option<SectionOffering>,
    choice: Option<SectionSelection>,
    collections: Vec<Tile>,
    playlists: Vec<Tile>,
}

/// Of a jump's page, the last titles that are fetched in full (posters, years); the stretch before them is taken
/// from the slim whole list that the "By name" order already holds.
const JUMP_DETAIL: usize = PAGES_SIZE * 3;

struct Live<T: HttpTransport + 'static> {
    /// The generation of what is on screen: bumped when the account changes and when the page is pointed at another
    /// source. Every answer of a fetch carries the generation it was asked in and is dropped when it is not the
    /// current one (u6a-2: a late answer of "All" landed in the library picked meanwhile).
    switch: u64,
    /// How many titles a letter jump wants loaded (the position of its target + 1); the next load more is sized to
    /// reach it in one request, then this is spent.
    want: usize,
    /// Titles whose full data a window already asked for (once each, so a title the server has no picture for is not
    /// asked again and again). Emptied with every new load.
    windowed: std::collections::HashSet<String>,
    /// The cache scope of the account on screen (`None`: signed out).
    scope: Option<swiftly_cache::Scope>,
    client: Option<Arc<Client<T>>>,
    /// A Plex account toggles through this client (the host builds it).
    plex: Option<Arc<PlexClient<Shared<T>>>>,
    /// A Swiftly Engine account: the v1 layer next to `client`.
    engine: Option<Arc<crate::engine_source::EngineSource<T>>>,
    state: LibraryState,
    /// The changes of the library the state knows of (`ViewCache::library_changes`).
    library_seen: u64,
    /// A timer for a whole read that is due later runs; there is never more than one.
    whole_timer: bool,
    more_running: bool,
    toggle_error: Option<String>,
    /// The reason of the last failed request of this page (reset when a load starts).
    failure: FailureNote,
    grid: Arc<GridPart>,
    status: Arc<LibraryStatusPart>,
    /// What the filter sheet offers and which list it was fetched for (`facets_for`).
    facets: FilterFacets,
    facets_for: Option<String>,
    sheet_stamp: u64,
    /// Which titles have which audio language, for the list in `facets_for`.
    languages: Option<(String, Arc<LanguageIndex>)>,
}

struct Inner<T: HttpTransport + 'static> {
    transport: Arc<T>,
    host: Host,
    words: Words,
    spec: LibrarySpec,
    /// The source in use; starts as `spec.source` and follows the title menu.
    source: Mutex<ShelfSource>,
    /// The kind pill of the Merkliste page (`None`: an ordinary grid, the source decides). Set by `set_remember_kind`.
    kind: Mutex<Option<RememberGenre>>,
    section: Mutex<Section>,
    kv: Arc<dyn KeyValue>,
    collator: Option<NaturalCollator>,
    lists: Mutex<HashMap<String, Arc<Vec<Item>>>>,
    /// The strips read back from the cache (key: `strip_key`), until the whole list answers.
    strips: Mutex<HashMap<String, AlphabetIndex>>,
    bell: Arc<Bell>,
    menu: Mutex<(crate::detail_more::MenuContext, Vec<TileRequest>)>,
    live: Mutex<Live<T>>,
}

/// The library grid view model. Cheap to clone (a handle).
pub struct LibraryVm<T: HttpTransport + 'static> {
    inner: Arc<Inner<T>>,
}

impl<T: HttpTransport + 'static> Clone for LibraryVm<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

/// The server the grid loads from: the same fetches, asked of Jellyfin/Emby or of Plex
/// (`MediaServer`; Plex turns the Jellyfin words into its own).
enum Kind<T: HttpTransport + 'static> {
    Jelly(Arc<Client<T>>),
    Plex(Arc<Plex<T>>),
    /// A Swiftly Engine account: the Jellyfin client and the v1 layer over it (the plain lists).
    Engine(Arc<Client<T>>, Arc<crate::engine_source::EngineSource<T>>),
}

/// Why the last request failed (the group), shared by the backends of one page; `None` after a success-free start.
type FailureNote = Arc<Mutex<Option<swiftly_net::ErrorTopic>>>;

/// A [`Kind`] that notes the reason of every failed request, so the page can tell unreachable from refused.
struct Backend<T: HttpTransport + 'static> {
    kind: Kind<T>,
    note: FailureNote,
}

impl<T: HttpTransport + 'static> Clone for Backend<T> {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind.clone(),
            note: Arc::clone(&self.note),
        }
    }
}

impl<T: HttpTransport + 'static> Clone for Kind<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Jelly(c) => Self::Jelly(Arc::clone(c)),
            Self::Engine(c, e) => Self::Engine(Arc::clone(c), Arc::clone(e)),
            Self::Plex(c) => Self::Plex(Arc::clone(c)),
        }
    }
}

impl<T: HttpTransport + 'static> Backend<T> {
    fn noting<R>(&self, result: Result<R, ErrorKind>) -> Result<R, ErrorKind> {
        if let Err(e) = &result {
            *self.note.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.topic());
        }
        result
    }

    fn tile(&self, item: &Item, words: &Words) -> Tile {
        self.kind.tile(item, words)
    }

    async fn items(&self, query: &ItemsQuery) -> Result<ItemsResponse, ErrorKind> {
        self.noting(self.kind.items(query).await)
    }

    async fn title_filter_narrowed(
        &self,
        source: &ShelfSource,
        filter: &ListFilter,
        languages: Option<&LanguageIndex>,
    ) -> Result<TitleFilter, ErrorKind> {
        self.noting(
            self.kind
                .title_filter_narrowed(source, filter, languages)
                .await,
        )
    }

    async fn years(&self, source: &ShelfSource) -> Result<Vec<i32>, ErrorKind> {
        self.noting(self.kind.years(source).await)
    }

    async fn language_index(&self, source: &ShelfSource) -> Result<LanguageIndex, ErrorKind> {
        self.noting(self.kind.language_index(source).await)
    }

    #[allow(clippy::too_many_arguments)] // the Swift signature, kept 1:1
    async fn remembered_items(
        &self,
        types: &[String],
        sort_by: &str,
        sort_order: &str,
        start_index: usize,
        limit: usize,
        libraries: Option<&[Item]>,
    ) -> Result<ItemsResponse, ErrorKind> {
        self.noting(
            self.kind
                .remembered_items(types, sort_by, sort_order, start_index, limit, libraries)
                .await,
        )
    }

    #[allow(clippy::too_many_arguments)] // the Swift signature, kept 1:1
    async fn natural_list(
        &self,
        collator: &NaturalCollator,
        parent_id: Option<&str>,
        sort_order: &str,
        filters: &[String],
        is_watched: Option<bool>,
        recursive: bool,
        types: &[&str],
    ) -> Result<Vec<Item>, ErrorKind> {
        self.noting(
            self.kind
                .natural_list(
                    collator, parent_id, sort_order, filters, is_watched, recursive, types,
                )
                .await,
        )
    }

    async fn natural_page(
        &self,
        list: &[Item],
        since: usize,
        count: usize,
    ) -> Result<ItemsResponse, ErrorKind> {
        self.noting(self.kind.natural_page(list, since, count).await)
    }
}

impl<T: HttpTransport + 'static> Kind<T> {
    fn tile(&self, item: &Item, words: &Words) -> Tile {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => grid_tile(item, &**c, words),
            Self::Plex(c) => plex_grid_tile(item, &**c, words),
        }
    }

    async fn items(&self, query: &ItemsQuery) -> Result<ItemsResponse, ErrorKind> {
        match self {
            Self::Engine(_, e) => e.items(query).await,
            Self::Jelly(c) => c.items(query).await,
            Self::Plex(c) => c.items_page(query).await.map_err(|e| e.into_kind()),
        }
    }

    /// The watchlist, one entry per work, paged (`rememberedItems`, `Items.swift:226-246`).
    #[allow(clippy::too_many_arguments)] // the Swift signature, kept 1:1
    async fn remembered_items(
        &self,
        types: &[String],
        sort_by: &str,
        sort_order: &str,
        start_index: usize,
        limit: usize,
        libraries: Option<&[Item]>,
    ) -> Result<ItemsResponse, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => {
                swiftly_library::client_ext::remembered_items(
                    &**c,
                    types,
                    sort_by,
                    sort_order,
                    start_index,
                    limit,
                    libraries,
                )
                .await
            }
            Self::Plex(c) => {
                MediaServer::remembered_items(
                    &**c,
                    types,
                    sort_by,
                    sort_order,
                    i64::try_from(start_index).unwrap_or(i64::MAX),
                    i64::try_from(limit).unwrap_or(i64::MAX),
                )
                .await
            }
        }
    }

    /// The title filter with the narrowing applied. Plex offers neither years nor languages, so
    /// it answers the plain status filter.
    async fn title_filter_narrowed(
        &self,
        source: &ShelfSource,
        filter: &ListFilter,
        languages: Option<&LanguageIndex>,
    ) -> Result<TitleFilter, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => {
                title_filter_narrowed(&**c, source, filter, languages).await
            }
            Self::Plex(c) => {
                MediaServer::title_filter(
                    &**c,
                    source,
                    &filter.jellyfin_filter(),
                    filter.is_watched(),
                )
                .await
            }
        }
    }

    async fn years(&self, source: &ShelfSource) -> Result<Vec<i32>, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => year_options(&**c, source).await,
            Self::Plex(_) => Err(ErrorKind::Decoding("plex: no year facet".into())),
        }
    }

    async fn language_index(&self, source: &ShelfSource) -> Result<LanguageIndex, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => language_index(&**c, source).await,
            Self::Plex(_) => Err(ErrorKind::Decoding("plex: no language facet".into())),
        }
    }

    #[allow(clippy::too_many_arguments)] // the Swift signature, kept 1:1
    async fn natural_list(
        &self,
        collator: &NaturalCollator,
        parent_id: Option<&str>,
        sort_order: &str,
        filters: &[String],
        is_watched: Option<bool>,
        recursive: bool,
        types: &[&str],
    ) -> Result<Vec<Item>, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => {
                natural_list(
                    &**c, collator, parent_id, sort_order, filters, is_watched, recursive, types,
                )
                .await
            }
            Self::Plex(c) => c
                .natural_list(
                    &ItemsQuery {
                        parent_id: parent_id.map(String::from),
                        sort_order: sort_order.into(),
                        filters: filters.to_vec(),
                        is_watched,
                        recursive,
                        include_item_types: types.iter().map(|s| (*s).into()).collect(),
                        ..ItemsQuery::default()
                    },
                    collator,
                )
                .await
                .map_err(|e| e.into_kind()),
        }
    }

    async fn natural_page(
        &self,
        list: &[Item],
        since: usize,
        count: usize,
    ) -> Result<ItemsResponse, ErrorKind> {
        match self {
            Self::Jelly(c) | Self::Engine(c, _) => natural_page(&**c, list, since, count).await,
            Self::Plex(c) => c
                .natural_page(
                    list,
                    i64::try_from(since).unwrap_or(i64::MAX),
                    i64::try_from(count).unwrap_or(i64::MAX),
                )
                .await
                .map_err(|e| e.into_kind()),
        }
    }
}

impl<T: HttpTransport + 'static> Live<T> {
    /// Plex when one was given or built, else the Jellyfin/Emby client.
    fn backend(&self) -> Option<Backend<T>> {
        self.plex
            .clone()
            .map(Kind::Plex)
            .or_else(|| {
                let client = self.client.clone()?;
                Some(match self.engine.clone() {
                    Some(engine) => Kind::Engine(client, engine),
                    None => Kind::Jelly(client),
                })
            })
            .map(|kind| Backend {
                kind,
                note: Arc::clone(&self.failure),
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Load,
    More,
}

impl<T: HttpTransport + 'static> LibraryVm<T> {
    /// A view model for `account` (or signed out). Nothing is loaded until
    /// [`LibraryIntent::Load`]. `kv` holds the remembered sort and filter.
    ///
    /// # Errors
    /// [`ErrorKind::InvalidServerUrl`] if the account's address is not an http(s) address.
    pub fn new(
        transport: Arc<T>,
        host: Host,
        kv: Arc<dyn KeyValue>,
        spec: LibrarySpec,
        account: Option<AccountRef>,
    ) -> Result<Self, ErrorKind> {
        let (client, plex) = clients(&transport, &host, account.as_ref())?;
        let state = LibraryState::new(spec.remember_name.as_deref(), &*kv);
        let first_sorting = state.sorting;
        let first_descending = state.bearing(&spec.source) == "Descending";
        let live = Live {
            switch: 1,
            want: 0,
            windowed: std::collections::HashSet::new(),
            scope: account.as_ref().map(crate::cache::ViewCache::scope),
            engine: crate::detail::engine_layer(
                &transport,
                &host,
                account.as_ref(),
                client.as_ref(),
            ),
            client,
            plex,
            state,
            library_seen: 0,
            whole_timer: false,
            more_running: false,
            toggle_error: None,
            failure: FailureNote::default(),
            facets: FilterFacets::default(),
            facets_for: None,
            sheet_stamp: 0,
            languages: None,
            grid: Arc::new(GridPart {
                version: 1,
                tiles: Vec::new(),
                total: 0,
            }),
            status: Arc::new(LibraryStatusPart {
                version: 1,
                status: LibraryStatus::Loading,
                sorting: first_sorting,
                descending: first_descending,
                filter: LibraryFilter::All,
                years: None,
                language: None,
                sheet_stamp: 0,
                more_available: false,
                loading_more: false,
                refreshing: false,
                load_more_failed: false,
                toggle_error: None,
            }),
        };
        let inner = Arc::new(Inner {
            words: Words::new(host.locale.clone()),
            collator: NaturalCollator::new(host.locale.language()).ok(),
            transport,
            host,
            source: Mutex::new(spec.source.clone()),
            kind: Mutex::new(None),
            section: Mutex::new(Section::default()),
            spec,
            kv,
            lists: Mutex::new(HashMap::new()),
            strips: Mutex::new(HashMap::new()),
            bell: Bell::new(),
            menu: Mutex::new((crate::detail_more::MenuContext::default(), Vec::new())),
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

    /// An event (or the polling fallback) that marks the account's lists stale reloads the grid:
    /// the standing grid stays on screen and the fresh answer patches it.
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
                if live.scope.as_ref() != Some(scope) {
                    return true;
                }
                if live.state.running {
                    return false;
                }
            }
            Inner::start_load(&inner);
            true
        });
        cache.watch(move |change| {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            if let swiftly_cache::CacheChange::WatchlistChanged(scope) = change {
                // A page that shows the watchlist (the Merkliste, or the Merkliste filter of a list) loads again now.
                let (own, shows) = {
                    let live = inner.live();
                    (
                        live.scope.clone(),
                        inner.is_watchlist() || live.state.filter == LibraryFilter::Watchlist,
                    )
                };
                if shows && own.as_ref() == Some(scope) {
                    Inner::start_load(&inner);
                }
            }
            if let swiftly_cache::CacheChange::ListsStale(scope) = change {
                let own = inner.live().scope.clone();
                if own.as_ref() == Some(scope) {
                    pause.heard(scope);
                }
            }
            true
        });
    }

    /// A switch for lists changed (F-426). "Folgenbild in Listen": the loaded grid gets its tiles anew, without asking the
    /// server (the Merkliste can hold episodes). "Leere Serien ausblenden": the list is read again as far as it is shown and
    /// stands until the answer is there.
    fn watch_switches(&self) {
        use swiftly_model::switches::{ListSwitch, watch_lists};
        watch_lists(Arc::downgrade(&self.inner), |inner, switch| match switch {
            ListSwitch::EpisodeImages => inner.publish(&mut inner.live()),
            ListSwitch::HollowSeries => {
                inner.live().state.replace_at_next_load();
                Inner::start_load(inner);
            }
            // A series page, and the collection cards of the hosts (`StaleLists`).
            ListSwitch::MissingEpisodes | ListSwitch::LandscapeCollections => {}
        });
    }

    /// What the host knows for the tile menu: the download button, devices in reach, SyncPlay (`TileMenu.entries`).
    pub fn set_menu_context(&self, context: crate::detail_more::MenuContext) {
        if let Ok(mut m) = self.inner.menu.lock() {
            m.0 = context;
        }
    }

    /// The context set by the host (default: nothing offered).
    pub fn menu_context(&self) -> crate::detail_more::MenuContext {
        self.inner
            .menu
            .lock()
            .map(|m| m.0.clone())
            .unwrap_or_default()
    }

    /// A tile menu entry only the host can carry out; queued for [`LibraryVm::take_requests`].
    pub fn request(&self, request: TileRequest) {
        if let Ok(mut m) = self.inner.menu.lock() {
            m.1.push(request);
        }
    }

    /// The queued host requests, oldest first; the queue is emptied.
    pub fn take_requests(&self) -> Vec<TileRequest> {
        self.inner
            .menu
            .lock()
            .map(|mut m| std::mem::take(&mut m.1))
            .unwrap_or_default()
    }

    /// The host tells which libraries, collections and playlists exist for this page's kind (`model.sectionOffering`).
    /// The choice is kept when it is still offered, else "All".
    pub fn set_offering(&self, offering: SectionOffering) {
        self.take_offering(offering);
    }

    /// [`LibraryVm::set_offering`], and the grid reads from what the choice means (`LibraryView.source`): "All" is the
    /// libraries of this section, each title once, not the whole server. For a page that started from the bare
    /// section; it reloads when the source changes. (The Merkliste page keeps its own source: its kinds are fixed.)
    pub fn follow_offering(&self, offering: SectionOffering) {
        if let Some(source) = self.take_offering(offering) {
            self.reload_from(source);
        }
    }

    /// Stores the offer and the kept choice; returns the source that choice means.
    fn take_offering(&self, offering: SectionOffering) -> Option<ShelfSource> {
        let mut s = self
            .inner
            .section
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let keep = s.choice.clone().unwrap_or(SectionSelection::All);
        let choice = if offering.entries().contains(&keep) {
            keep
        } else {
            SectionSelection::All
        };
        let watchlist = self
            .inner
            .kind
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        let source = library_list::source_for(&offering, &choice).filter(|_| !watchlist);
        s.choice = Some(choice);
        s.offering = Some(offering);
        source
    }

    /// Reads the grid from `source`; nothing happens when it already does.
    fn reload_from(&self, source: ShelfSource) {
        {
            let mut current = self
                .inner
                .source
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if current.key() == source.key() {
                return;
            }
            *current = source;
        }
        // The store is foreign code: read it before the lock is taken.
        let inner = &self.inner;
        let fresh = LibraryState::new(inner.spec.remember_name.as_deref(), &*inner.kv);
        let mut live = self.inner.live();
        live.switch += 1;
        live.want = 0;
        live.state = fresh;
        live.more_running = false;
        drop(live);
        Inner::start_load(&self.inner);
    }

    /// Collection and playlist cards (title, count line as subtitle, poster) for the card lists of the title menu.
    pub fn set_cards(&self, collections: Vec<Tile>, playlists: Vec<Tile>) {
        let mut s = self
            .inner
            .section
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        s.collections = collections;
        s.playlists = playlists;
    }

    /// The title menu; `None` until [`LibraryVm::set_offering`].
    pub fn list(&self) -> Option<LibraryList> {
        let s = self
            .inner
            .section
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let offering = s.offering.as_ref()?;
        Some(library_list::library_list(
            offering,
            s.choice.as_ref().unwrap_or(&SectionSelection::All),
        ))
    }

    /// The cards of the current choice (empty unless collections or playlists are chosen).
    pub fn cards(&self) -> Vec<Tile> {
        let s = self
            .inner
            .section
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match s.choice {
            Some(SectionSelection::Collections) => s.collections.clone(),
            Some(SectionSelection::Playlists) => s.playlists.clone(),
            _ => Vec::new(),
        }
    }

    /// Picks an entry of the title menu by its key. A library or "All" reloads the grid from that source (sort and
    /// filter stay); collections and playlists only change [`LibraryVm::cards`]. Returns whether the choice changed.
    pub fn select(&self, key: &str) -> bool {
        let wish = SectionSelection::from_remember_value(Some(key));
        let source = {
            let mut s = self
                .inner
                .section
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(offering) = s.offering.clone() else {
                return false;
            };
            if !offering.entries().contains(&wish) || s.choice.as_ref() == Some(&wish) {
                return false;
            }
            s.choice = Some(wish.clone());
            library_list::source_for(&offering, &wish)
        };
        if let Some(source) = source {
            self.reload_from(source);
        }
        true
    }

    /// The kind the Merkliste page last showed (`WatchlistModel.genre`, key `gattung.merkliste`): `All` before anything
    /// was chosen.
    pub fn remembered_kind(&self) -> RememberGenre {
        RememberGenre::toward(self.inner.kv.get(WATCHLIST_KIND_KEY).as_deref())
    }

    /// Turns this grid into the Merkliste page of `kind` (movies AND series for `All`, like the Mac's
    /// `WatchlistModel`): the filter becomes the watchlist, the query asks for the kind's types over every library, and
    /// the choice is kept. Calling it again with another kind reloads; the same kind again is a no-op. Returns whether
    /// anything changed.
    pub fn set_remember_kind(&self, kind: RememberGenre) -> bool {
        let same = *self
            .inner
            .kind
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            == Some(kind);
        if same && self.inner.live().state.filter == LibraryFilter::Watchlist {
            return false;
        }
        *self
            .inner
            .kind
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(kind);
        *self
            .inner
            .source
            .lock()
            .unwrap_or_else(PoisonError::into_inner) =
            ShelfSource::new(None, kind.art(), false, &[]);
        self.inner
            .kv
            .set(WATCHLIST_KIND_KEY, kind.art().unwrap_or(""));
        let writes = Writes::default();
        {
            let mut live = self.inner.live();
            // The Merkliste reads most recently saved first until the viewer picks another order
            // (`WatchlistModel.sorting = .latest`, remembered under `sortierung.merkliste`).
            if self.inner.kv.get(WATCHLIST_SORT_KEY).is_none() {
                live.state.sorting = Sorting::Latest;
            }
            if live.state.filter != LibraryFilter::Watchlist {
                live.state.set_filter(LibraryFilter::Watchlist, &writes);
            }
            live.more_running = false;
        }
        writes.replay(&*self.inner.kv);
        Inner::start_load(&self.inner);
        true
    }

    /// The letter strip of the list on screen: the whole "By name" list when it was fetched, else the strip stored
    /// with the page cache (the last whole list's), else the loaded titles.
    pub fn alphabet(&self) -> AlphabetIndex {
        let source = self.inner.source();
        let (sorting, filter, switch, loaded, reversed) = {
            let live = self.inner.live();
            (
                live.state.sorting,
                live.state.list_filter(),
                live.switch,
                live.state.items.clone(),
                live.state.bearing(&source) != source.bearing(live.state.sorting),
            )
        };
        // A strip describes the order's own direction; with the other one it is left out.
        if reversed {
            return library_list::alphabet(&[], sorting);
        }
        if let Some(known) = self.known_strip(sorting, &filter, switch) {
            return known;
        }
        library_list::alphabet(&loaded, sorting)
    }

    /// The strip when it is known without a fetch: the whole list's, or the one remembered from the last visit.
    /// `None` while only the loaded titles could build it (a strip from the first page would be partial) and for
    /// the orders that have none. A host puts it up together with the first tiles and asks `load_alphabet` for the
    /// fresh one.
    pub fn alphabet_known(&self) -> Option<AlphabetIndex> {
        let source = self.inner.source();
        let (sorting, filter, switch, reversed) = {
            let live = self.inner.live();
            (
                live.state.sorting,
                live.state.list_filter(),
                live.switch,
                live.state.bearing(&source) != source.bearing(live.state.sorting),
            )
        };
        if sorting != Sorting::Name || reversed {
            return None;
        }
        self.known_strip(sorting, &filter, switch)
    }

    fn known_strip(
        &self,
        sorting: Sorting,
        filter: &ListFilter,
        switch: u64,
    ) -> Option<AlphabetIndex> {
        let key = self.inner.strip_key(sorting, filter, switch);
        let whole = self
            .inner
            .lists
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        if let Some(list) = whole {
            return Some(library_list::alphabet(&list, sorting));
        }
        self.inner
            .strips
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned()
    }

    /// Fetches the whole "By name" list once, so the A-Z strip covers every title and not only the loaded pages
    /// (`AppModel.indexList`). Other orders have no strip, so nothing is fetched for them. No-op without a server;
    /// a failed fetch leaves the strip on the loaded titles.
    pub async fn load_alphabet(&self) {
        let (sorting, filter, switch, backend) = {
            let live = self.inner.live();
            (
                live.state.sorting,
                live.state.list_filter(),
                live.switch,
                live.backend(),
            )
        };
        let Some(backend) = backend else { return };
        if sorting == Sorting::Name && self.inner.collator.is_some() {
            let _ = self.inner.natural(&backend, switch, &filter, false).await;
        }
    }

    /// The strip key of a loaded title (the letter, year or rating the strip lights).
    pub fn key_of(&self, id: &str, index: &AlphabetIndex) -> Option<String> {
        let live = self.inner.live();
        live.state
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| index.key(&library_list::index_item(i)))
    }

    /// Position in the list of the first title under `key`, from the strip's own entries (the whole list when it was
    /// fetched), not from the loaded tiles: those carry no sort name, so their keys differ from the strip's. The
    /// position may lie past the loaded titles (load more, ask again; compare with the grid's tile count). A letter
    /// without titles gives the next one that has some; `None` for a key past the last letter or unknown.
    ///
    /// Asking also tells the page where the viewer is heading: the next load more is sized to reach the target in one
    /// request (a title far down a big list costs one request, not one per page).
    pub fn jump_target(&self, key: &str, index: &AlphabetIndex) -> Option<usize> {
        let target = index.first_for_key(key)?;
        let mut live = self.inner.live();
        if target >= live.state.items.len() {
            live.want = live.want.max(target + 1);
        } else {
            // The target is loaded: the stretch the jump skipped arrived slim, so its tiles around the target get
            // their pictures now (u6a-5), the way a host asks for any window it shows.
            drop(live);
            Inner::fill_window(
                &self.inner,
                target.saturating_sub(JUMP_DETAIL),
                JUMP_DETAIL * 2,
            );
        }
        Some(target)
    }

    /// Makes `held` the strip of the order on screen when it is missing or belongs to another order. A host that keeps
    /// the strip it last fetched for `key_of` and `jump_target` calls this first, so a jump never depends on the host
    /// having asked for the strip before (a page can put its tiles up before the strip was ever requested, and then
    /// every key and jump answered "nothing").
    pub fn keep_strip(&self, held: &mut Option<AlphabetIndex>) {
        let sorting = self.inner.live().state.sorting;
        if held.as_ref().is_none_or(|strip| strip.sorting != sorting) {
            *held = Some(self.alphabet());
        }
    }

    /// The version of the view model; moves whenever a part is replaced.
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// The host showed `toggle_error` long enough: forget it.
    pub fn dismiss_toggle_error(&self) {
        let mut live = self.inner.live();
        if live.toggle_error.take().is_some() {
            self.inner.publish(&mut live);
        }
    }

    /// The grid part.
    pub fn grid(&self) -> Arc<GridPart> {
        Arc::clone(&self.inner.live().grid)
    }

    /// The page's shared load state (`Idle` while signed out).
    pub fn load(&self) -> Load {
        let live = self.inner.live();
        if live.backend().is_none() {
            Load::Idle
        } else {
            Inner::load_of(&live)
        }
    }

    /// Whether the server lists the title as a favourite (the "Merken" state of its menu). The core's own list, so a
    /// refused change never leaves a shell showing the wrong state.
    pub fn favourite(&self, id: &str) -> bool {
        self.inner
            .live()
            .state
            .items
            .iter()
            .any(|i| i.id == id && i.user_data.as_ref().and_then(|d| d.is_favorite) == Some(true))
    }

    /// The status part.
    pub fn status(&self) -> Arc<LibraryStatusPart> {
        Arc::clone(&self.inner.live().status)
    }

    /// Waits until the view model is newer than `seen`; names the parts that changed after it
    /// (`part::GRID`, `part::STATUS`).
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// Observers currently parked in [`LibraryVm::changed`].
    pub fn waiters(&self) -> u32 {
        self.inner.bell.waiting()
    }

    /// An intent from the view. Never blocks.
    /// Watched and watchlist toggles go to a Plex server from now on (`None`: back to the account).
    pub fn set_plex(&self, plex: Option<Arc<PlexClient<Shared<T>>>>) {
        self.inner.live().plex = plex;
    }

    fn set_narrowing(&self, narrowing: Narrowing) {
        let inner = &self.inner;
        let writes = Writes::default();
        {
            let mut live = inner.live();
            if live.state.narrowing == narrowing {
                return;
            }
            live.state.set_narrowing(narrowing, &writes);
        }
        // Remembering goes to the host's store (foreign code) after the lock is released.
        writes.replay(&*inner.kv);
        Inner::start_load(inner);
    }

    /// The filter sheet every platform draws: the rows, which are picked, what is still loading.
    /// `offered` are the status filters this page offers (the host knows whether the watchlist is
    /// on and what the kind of list allows).
    pub fn filter_sheet(&self, offered: &[LibraryFilter]) -> FilterSheet {
        let inner = &self.inner;
        let key = inner.facets_key();
        let (status, narrowing, facets, ready) = {
            let live = inner.live();
            let ready = live.facets_for.as_deref() == Some(key.as_str());
            (
                live.state.filter,
                live.state.narrowing.clone(),
                live.facets.clone(),
                ready,
            )
        };
        let facets = if !inner.supports_facets() {
            FilterFacets::default()
        } else if ready {
            facets
        } else {
            FilterFacets {
                years: Facet::Loading,
                languages: Facet::Loading,
            }
        };
        let lang = inner.host.locale.language().to_owned();
        FilterSheet::build(
            offered,
            status,
            &narrowing,
            &facets,
            &|key| inner.words.title(key),
            &|code| crate::language_names::language_name(code, &lang),
        )
    }

    /// What the filter pill shows now: the status, the year span and the language ("Ungesehen \u{b7}
    /// 2010\u{2013}2019 \u{b7} Deutsch"). Right without the sheet ever having been opened.
    pub fn pill_text(&self) -> String {
        let inner = &self.inner;
        let (status, narrowing) = {
            let live = inner.live();
            (live.state.filter, live.state.narrowing.clone())
        };
        let lang = inner.host.locale.language().to_owned();
        swiftly_library::pill_text(status, &narrowing, &|key| inner.words.title(key), &|code| {
            crate::language_names::language_name(code, &lang)
        })
    }

    /// A row of the filter sheet was picked: one call for every kind of row, so no platform maps the
    /// choice to an intent itself. Years and language are remembered per list and combine with the
    /// status filter; the list reloads.
    pub fn pick(&self, choice: FilterChoice) {
        self.send(match choice {
            FilterChoice::Status(filter) => LibraryIntent::SetFilter { filter },
            FilterChoice::Years(years) => LibraryIntent::SetYears { years },
            FilterChoice::Language(language) => LibraryIntent::SetLanguage { language },
        });
    }

    /// Sends an intent.
    pub fn send(&self, intent: LibraryIntent) {
        let inner = &self.inner;
        match intent {
            LibraryIntent::Load => {
                // A whole read of a long list is under way: it brings what this asks for.
                if !inner.live().state.reads_pieces(&inner.source()) {
                    Inner::start_load(inner);
                }
            }
            LibraryIntent::SetSorting { sorting } => {
                let writes = Writes::default();
                {
                    let mut live = inner.live();
                    if live.state.sorting == sorting {
                        return;
                    }
                    live.state.set_sorting(sorting, &writes);
                }
                // Remembering goes to the host's store (foreign code) after the lock is released.
                writes.replay(&*inner.kv);
                Inner::start_load(inner);
            }
            LibraryIntent::SetDescending { descending } => {
                let writes = Writes::default();
                {
                    let source = inner.source();
                    let mut live = inner.live();
                    if (live.state.bearing(&source) == "Descending") == descending {
                        return;
                    }
                    live.state.set_descending(Some(descending), &writes);
                }
                writes.replay(&*inner.kv);
                Inner::start_load(inner);
            }
            LibraryIntent::SetFilter { filter } => {
                let writes = Writes::default();
                {
                    let mut live = inner.live();
                    if live.state.filter == filter {
                        return;
                    }
                    live.state.set_filter(filter, &writes);
                }
                // Remembering goes to the host's store (foreign code) after the lock is released.
                writes.replay(&*inner.kv);
                Inner::start_load(inner);
            }
            LibraryIntent::SetYears { years } => {
                let narrowing = {
                    let live = inner.live();
                    Narrowing {
                        years,
                        ..live.state.narrowing.clone()
                    }
                };
                self.set_narrowing(narrowing);
            }
            LibraryIntent::SetLanguage { language } => {
                let narrowing = {
                    let live = inner.live();
                    Narrowing {
                        language: language
                            .as_deref()
                            .and_then(swiftly_library::normalize_language),
                        ..live.state.narrowing.clone()
                    }
                };
                self.set_narrowing(narrowing);
            }
            LibraryIntent::LoadFilterOptions => Inner::load_facets(inner),
            LibraryIntent::LoadMore => Inner::start_more(inner, None),
            LibraryIntent::Window { first, count } => {
                Inner::fill_window(inner, first as usize, count as usize);
            }
            LibraryIntent::Visible { id, columns } => {
                Inner::start_more(inner, Some((id, i64::from(columns))));
            }
            LibraryIntent::SetWatched { id, on } => Inner::toggle(inner, id, on, false),
            LibraryIntent::SetWatchlist { id, on } => Inner::toggle(inner, id, on, true),

            LibraryIntent::AccountSwitched { account } => Inner::switch_account(inner, account),
        }
    }
}

impl<T: HttpTransport + 'static> Inner<T> {
    /// `IncludeItemTypes` of the grid: the kind of the Merkliste page when there is one (movies AND series for "All"),
    /// else the section's.
    fn types(&self) -> Vec<&'static str> {
        match *self.kind.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(kind) => kind.types(),
            None => self.source().types(),
        }
    }

    /// Whether the query descends into folders; the Merkliste always does (its kinds are fixed).
    fn recursive(&self) -> bool {
        self.kind
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
            || self.source().recursive()
    }

    /// Whether this grid is the Merkliste page (`set_remember_kind` was called).
    fn is_watchlist(&self) -> bool {
        self.kind
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    fn source(&self) -> ShelfSource {
        self.source
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What the sheet's choices belong to: list, genre, account.
    fn facets_key(&self) -> String {
        let switch = self.live().switch;
        format!(
            "{}|{}|{switch}",
            self.source().key(),
            self.spec.genre.as_deref().unwrap_or("")
        )
    }

    /// Years and languages are offered for a Jellyfin or Emby library list; not for Plex (no
    /// verified mapping), a collection, a genre page or the Merkliste.
    fn supports_facets_of(&self, live: &Live<T>) -> bool {
        let source = self.source();
        live.client.is_some()
            && live.plex.is_none()
            && !source.collection
            && self.spec.genre.is_none()
            && !self.is_watchlist()
    }

    fn supports_facets(&self) -> bool {
        let live = self.live();
        self.supports_facets_of(&live)
    }

    /// The years and languages the sheet offers, fetched once per list and account.
    fn load_facets(self: &Arc<Self>) {
        let key = self.facets_key();
        let (backend, switch) = {
            let mut live = self.live();
            let Some(backend) = live.backend() else {
                return;
            };
            if !self.supports_facets_of(&live) {
                return;
            }
            let failed = matches!(live.facets.languages, Facet::Failed)
                || matches!(live.facets.years, Facet::Failed);
            if live.facets_for.as_deref() == Some(key.as_str()) && !failed {
                return;
            }
            live.facets = FilterFacets {
                years: Facet::Loading,
                languages: Facet::Loading,
            };
            live.facets_for = Some(key.clone());
            live.sheet_stamp += 1;
            self.publish(&mut live);
            (backend, live.switch)
        };
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let source = inner.source();
            let years = backend.years(&source).await;
            {
                let mut live = inner.live();
                if live.switch != switch || live.facets_for.as_deref() != Some(key.as_str()) {
                    return;
                }
                live.facets.years = years.map_or(Facet::Failed, Facet::Ready);
                live.sheet_stamp += 1;
                inner.publish(&mut live);
            }
            let index = backend.language_index(&source).await;
            let mut live = inner.live();
            if live.switch != switch || live.facets_for.as_deref() != Some(key.as_str()) {
                return;
            }
            live.facets.languages = match index {
                Ok(index) => {
                    let list = index.languages();
                    live.languages = Some((key, Arc::new(index)));
                    Facet::Ready(list)
                }
                Err(_) => Facet::Failed,
            };
            live.sheet_stamp += 1;
            inner.publish(&mut live);
        }));
    }

    /// The language index of this list: the one the sheet fetched, else one scan now.
    async fn language_index_for(
        &self,
        client: &Backend<T>,
        switch: u64,
    ) -> Option<Arc<LanguageIndex>> {
        let key = self.facets_key();
        if let Some((for_key, index)) = &self.live().languages
            && *for_key == key
        {
            return Some(Arc::clone(index));
        }
        let index = Arc::new(client.language_index(&self.source()).await.ok()?);
        let mut live = self.live();
        if live.switch == switch {
            live.languages = Some((key, Arc::clone(&index)));
        }
        Some(index)
    }

    fn live(&self) -> MutexGuard<'_, Live<T>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The shared load state from the facts the page holds.
    fn load_of(live: &Live<T>) -> Load {
        let s = &live.state;
        Load::from_facts(
            s.loads,
            !s.items.is_empty(),
            (s.disrupted && s.items.is_empty()).then(|| {
                let note = *live.failure.lock().unwrap_or_else(PoisonError::into_inner);
                note.map_or(LoadFailure::Offline, LoadFailure::from_topic)
            }),
        )
    }

    fn publish(&self, live: &mut Live<T>) {
        let s = &live.state;
        let backend = live.backend();
        let tiles: Vec<Tile> = backend.as_ref().map_or_else(Vec::new, |backend| {
            keyed_tiles(
                s.items
                    .iter()
                    .map(|i| backend.tile(i, &self.words))
                    .collect(),
            )
        });
        let total = s.shown_total(&self.source());
        let load = Self::load_of(live);
        let status = if backend.is_none() {
            LibraryStatus::SignedOut
        } else {
            match load {
                Load::Idle | Load::Loading | Load::Refreshing => LibraryStatus::Loading,
                Load::Loaded => LibraryStatus::Ready,
                Load::Empty => LibraryStatus::Empty,
                Load::Failed(_) | Load::Offline => LibraryStatus::Offline,
            }
        };
        let rest = (
            status,
            s.sorting,
            s.bearing(&self.source()) == "Descending",
            s.filter,
            (
                s.narrowing.years,
                s.narrowing.language.clone(),
                live.sheet_stamp,
            ),
            backend.is_some() && s.still_more_present(),
            live.more_running,
            backend.is_some() && s.running,
            s.load_more_failed,
            live.toggle_error.clone(),
        );
        let old = &live.status;
        let status_changed = rest
            != (
                old.status,
                old.sorting,
                old.descending,
                old.filter,
                (old.years, old.language.clone(), old.sheet_stamp),
                old.more_available,
                old.loading_more,
                old.refreshing,
                old.load_more_failed,
                old.toggle_error.clone(),
            );
        let grid_changed = tiles != live.grid.tiles || total != live.grid.total;
        if !grid_changed && !status_changed {
            return;
        }
        let mut changed = Vec::new();
        if grid_changed {
            changed.push(0);
        }
        if status_changed {
            changed.push(1);
        }
        let version = self.bell.bump(&changed);
        if grid_changed {
            live.grid = Arc::new(GridPart {
                version,
                tiles,
                total,
            });
        }
        if status_changed {
            let (
                status,
                sorting,
                descending,
                filter,
                (years, language, sheet_stamp),
                more_available,
                loading_more,
                refreshing,
                load_more_failed,
                toggle_error,
            ) = rest;
            live.status = Arc::new(LibraryStatusPart {
                version,
                status,
                sorting,
                descending,
                filter,
                years,
                language,
                sheet_stamp,
                more_available,
                loading_more,
                refreshing,
                load_more_failed,
                toggle_error,
            });
        }
        const { assert!(part::GRID == 1 << 0 && part::STATUS == 1 << 1) };
    }

    fn start_load(self: &Arc<Self>) {
        let mut live = self.live();
        let Some(client) = live.backend() else {
            self.publish(&mut live);
            return;
        };
        let switch = live.switch;
        live.want = 0;
        live.toggle_error = None;
        live.windowed.clear();
        *live.failure.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let source = self.source();
        let changes = match (&self.host.cache, &live.scope) {
            (Some(cache), Some(scope)) => cache.library_changes(scope),
            _ => 0,
        };
        if std::mem::replace(&mut live.library_seen, changes) != changes {
            live.state.library_changed();
        }
        let left = live.state.whole_read_due(&source, self.host.clock.now());
        let later = left.filter(|_| !std::mem::replace(&mut live.whole_timer, true));
        let start = live.state.begin_load(switch, false, Some(&source));
        self.publish(&mut live);
        drop(live);
        self.spawn_drive(Mode::Load, switch, client, start.command);
        if let Some(seconds) = later {
            self.read_whole_later(seconds);
        }
    }

    /// Makes up for the whole read a change of the library asked for too soon after the last one. A page that is closed
    /// meanwhile is not kept.
    fn read_whole_later(self: &Arc<Self>, seconds: f64) {
        let page = Arc::downgrade(self);
        self.host.spawner.spawn(Box::pin(async move {
            let mut rest = seconds;
            loop {
                let wait = crate::timer::sleep()(std::time::Duration::from_secs_f64(rest));
                wait.await;
                let Some(inner) = page.upgrade() else {
                    return;
                };
                let busy = {
                    let mut live = inner.live();
                    let owed = live.state.owes_whole_read();
                    let busy = owed && live.state.running;
                    live.whole_timer = busy;
                    if !owed {
                        return;
                    }
                    busy
                };
                if !busy {
                    Inner::start_load(&inner);
                    return;
                }
                rest = 1.0;
            }
        }));
    }

    /// Fetches the full data of the slim titles in `first..first + count` (u6a-5) and puts them in place by id.
    fn fill_window(self: &Arc<Self>, first: usize, count: usize) {
        let mut live = self.live();
        let Some(client) = live.backend() else {
            return;
        };
        let end = first.saturating_add(count).min(live.state.items.len());
        let slim: Vec<Item> = live
            .state
            .items
            .get(first..end)
            .unwrap_or_default()
            .iter()
            .filter(|i| i.image_tags.as_ref().is_none_or(HashMap::is_empty))
            .filter(|i| !live.windowed.contains(&i.id))
            .cloned()
            .collect();
        if slim.is_empty() {
            return;
        }
        for item in &slim {
            live.windowed.insert(item.id.clone());
        }
        let switch = live.switch;
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let Ok(full) = client.natural_page(&slim, 0, slim.len()).await else {
                return;
            };
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            let mut by_id: HashMap<String, Item> =
                full.items.into_iter().map(|i| (i.id.clone(), i)).collect();
            for item in &mut live.state.items {
                if let Some(better) = by_id.remove(&item.id) {
                    *item = better;
                }
            }
            inner.publish(&mut live);
        }));
    }

    fn start_more(self: &Arc<Self>, trigger: Option<(String, i64)>) {
        let mut live = self.live();
        let Some(client) = live.backend() else {
            return;
        };
        if let Some((id, columns)) = trigger
            && !live.state.solves_load_more_out(&id, columns)
        {
            return;
        }
        let switch = live.switch;
        let count =
            swiftly_library::library_state::jump_page_count(live.want, live.state.items.len());
        let Some(command) = live.state.begin_load_more(switch, &self.source(), count) else {
            return;
        };
        live.more_running = true;
        self.publish(&mut live);
        drop(live);
        self.spawn_drive(Mode::More, switch, client, Some(command));
    }

    /// `setWatched` / `setWatchlist`: ask the server, then show the result.
    fn toggle(self: &Arc<Self>, id: String, on: bool, watchlist: bool) {
        let mut live = self.live();
        let plex = live.plex.clone();
        let client = live.client.clone();
        if plex.is_none() && client.is_none() {
            return;
        }
        live.toggle_error = None;
        let switch = live.switch;
        self.publish(&mut live);
        drop(live);
        let inner = Arc::clone(self);
        self.host.spawner.spawn(Box::pin(async move {
            let done = match (&plex, &client) {
                // Plex: the watchlist is the favourite rating (`PlexClient.setFavorite`).
                (Some(plex), _) if watchlist => {
                    plex.set_favorite(&id, on).await.map_err(|e| e.into_kind())
                }
                (Some(plex), _) => plex
                    .set_watched_key(&id, on)
                    .await
                    .map_err(|e| e.into_kind()),
                (None, Some(client)) if watchlist => client.set_watchlist(&id, on).await,
                (None, Some(client)) => client.set_watched(&id, on).await,
                (None, None) => return,
            };
            let mut live = inner.live();
            if live.switch != switch {
                return;
            }
            match done {
                Err(e) => live.toggle_error = Some(inner.words.error(&e)),
                Ok(()) => {
                    for item in live.state.items.iter_mut().filter(|i| i.id == id) {
                        let data = item.user_data.get_or_insert_with(Default::default);
                        if watchlist {
                            data.is_favorite = Some(on);
                        } else {
                            data.played = Some(on);
                        }
                    }
                }
            }
            let ok = live.toggle_error.is_none();
            let scope = live.scope.clone();
            let shows = inner.is_watchlist() || live.state.filter == LibraryFilter::Watchlist;
            inner.publish(&mut live);
            drop(live);
            // The server has the new state: every page that shows the watchlist (this one too) loads again, whatever
            // page the toggle came from. Without a cache to tell them, this page reloads itself.
            let told = match (&inner.host.cache, scope) {
                (Some(cache), Some(scope)) if ok && watchlist => {
                    cache.watchlist_changed(&scope);
                    true
                }
                _ => false,
            };
            if ok && !(told && shows) {
                Inner::start_load(&inner);
            }
        }));
    }

    fn switch_account(self: &Arc<Self>, account: Option<AccountRef>) {
        // The store is foreign code: read it before the lock is taken.
        let fresh = LibraryState::new(self.spec.remember_name.as_deref(), &*self.kv);
        {
            let mut live = self.live();
            live.switch += 1;
            live.scope = account.as_ref().map(crate::cache::ViewCache::scope);
            (live.client, live.plex) =
                clients(&self.transport, &self.host, account.as_ref()).unwrap_or((None, None));
            live.engine = crate::detail::engine_layer(
                &self.transport,
                &self.host,
                account.as_ref(),
                live.client.as_ref(),
            );
            // A fresh state: a stale page of the old account can no longer reach it.
            live.state = fresh;
            live.more_running = false;
            live.toggle_error = None;
            live.facets = FilterFacets::default();
            live.facets_for = None;
            live.languages = None;
            live.sheet_stamp += 1;
            self.lists
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }
        self.start_load();
    }

    fn spawn_drive(
        self: &Arc<Self>,
        mode: Mode,
        switch: u64,
        client: Backend<T>,
        command: Option<LibraryCommand>,
    ) {
        let inner = Arc::clone(self);
        let lost = Arc::clone(self);
        self.host.spawn_guarded(
            Box::pin(async move {
                inner.drive(mode, switch, &client, command).await;
            }),
            // A panic in the fetch is a failed load ("Erneut versuchen"), not tiles that never fill.
            move || {
                let mut live = lost.live();
                if live.switch != switch {
                    return;
                }
                live.state.loads = false;
                live.state.running = false;
                live.state.disrupted = true;
                // A load can have gone on to a next page (`goes_on`).
                if mode == Mode::More || live.more_running {
                    live.state.more_lost();
                }
                live.more_running = false;
                *live.failure.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(swiftly_net::ErrorTopic::Server);
                lost.publish(&mut live);
            },
        );
    }

    /// Does the fetches the state machine asks for until it asks for none.
    async fn drive(
        &self,
        mut mode: Mode,
        switch: u64,
        client: &Backend<T>,
        mut command: Option<LibraryCommand>,
    ) {
        let source = &self.source();
        while let Some(current) = command.take() {
            match current {
                LibraryCommand::FetchTitleFilter { run, filter } => {
                    let wants_language = filter.narrowing.language.is_some();
                    let languages = if wants_language {
                        self.language_index_for(client, switch).await
                    } else {
                        None
                    };
                    let fetched = if wants_language && languages.is_none() {
                        None
                    } else {
                        client
                            .title_filter_narrowed(source, &filter, languages.as_deref())
                            .await
                            .ok()
                    };
                    let mut live = self.live();
                    if live.switch != switch {
                        return;
                    }
                    command = live.state.title_filter_loaded(run, source, fetched, false);
                    self.publish(&mut live);
                }
                LibraryCommand::FetchPage {
                    run,
                    sorting,
                    descending,
                    filter,
                    since,
                    count,
                } => {
                    // The first page of an unfiltered grid paints from the cache before the fetch
                    // and is stored after it (stale-while-revalidate).
                    let sifts = self.live().state.sifts(source);
                    let remembered = (mode == Mode::Load && since == 0 && !sifts)
                        .then(|| self.remember(switch, sorting, descending, &filter, count))
                        .flatten();
                    // The stored copy this load put on screen. The answer is compared with it and not with what the store
                    // holds by then: another load of the same list may have stored the new answer in between, and the
                    // old titles stayed until the next start (F-379).
                    let mut painted: Option<Page> = None;
                    if let Some(memory) = &remembered
                        && let Some(cached) = memory.read()
                    {
                        // The strip stored with the page goes up in the same publish as the tiles.
                        let strip = (sorting == Sorting::Name)
                            .then(|| self.remember(switch, sorting, descending, &filter, 0))
                            .flatten()
                            .and_then(|slot| slot.read_strip());
                        let mut live = self.live();
                        if live.switch != switch {
                            return;
                        }
                        // Only an empty grid paints from the cache; a standing one is newer. A stored page whose
                        // titles were all hidden says nothing about the list: the page keeps loading (F-598).
                        let hidden = cached.items.is_empty() && cached.total > 0;
                        // Nor does it for a list that was read before and has no title: its answer comes in pieces.
                        let read = live.state.stands_for(source);
                        if live.state.items.is_empty() && !hidden && !read {
                            if let Some(strip) = strip {
                                self.strips
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .insert(self.strip_key(sorting, &filter, switch), strip);
                            }
                            painted = Some(cached.clone());
                            live.state.page_loaded(run, source, Some(cached), false);
                            self.publish(&mut live);
                        }
                    }
                    let page = self
                        .fetch_page(client, switch, sorting, descending, &filter, since, count)
                        .await;
                    if let (Some(memory), Some(page)) = (&remembered, &page) {
                        memory.write(page);
                    }
                    let mut live = self.live();
                    if live.switch != switch {
                        return;
                    }
                    if page.is_none() && mode == Mode::Load && !live.state.items.is_empty() {
                        // A refresh that failed keeps the list on screen, and says so (the host shows `toggle_error`).
                        live.toggle_error = Some(
                            self.words
                                .title("Keine Verbindung. Versuch es gleich noch mal."),
                        );
                    }
                    if painted.is_some() && painted == page {
                        // Same answer as the painted copy: nothing to patch, nothing to redraw.
                    } else if live.state.sifts(source) {
                        if let FillStep::Fetch(next) = live.state.fill_page(run, page, false) {
                            command = Some(next);
                        }
                    } else if mode == Mode::Load {
                        command = live.state.page_loaded(run, source, page, false);
                    } else {
                        live.state.more_page_arrived(run, page, false);
                    }
                    // Too little of the page can be shown: the next one comes along, in the same publish, so an empty
                    // list says "loading" until something is there (F-598).
                    if command.is_none()
                        && let Some(next) = live.state.goes_on(switch, source)
                    {
                        mode = Mode::More;
                        live.more_running = true;
                        command = Some(next);
                    }
                    self.publish(&mut live);
                }
            }
        }
        if mode == Mode::More {
            let mut live = self.live();
            if live.switch == switch {
                live.more_running = false;
                self.publish(&mut live);
            }
        }
    }

    /// The cache slot of the first page for this order and filter, if there is a cache and an
    /// account. The ticket is taken now, so an answer that outlives a logout is not stored.
    fn remember(
        &self,
        switch: u64,
        sorting: Sorting,
        descending: Option<bool>,
        filter: &ListFilter,
        count: usize,
    ) -> Option<Remembered> {
        let cache = self.host.cache.clone()?;
        let scope = {
            let live = self.live();
            if live.switch != switch {
                return None;
            }
            live.scope.clone()?
        };
        let source = self.source();
        let natural = sorting == Sorting::Name && self.collator.is_some();
        let key = format!(
            "lib|{}|{}|{}|{}|{}|{count}",
            source.key(),
            self.spec.genre.as_deref().unwrap_or(""),
            if natural {
                "natural"
            } else {
                sorting.input_field()
            },
            source.bearing_in(sorting, descending),
            filter.raw_value(),
        );
        Some(Remembered {
            ticket: cache.ticket(&scope),
            cache,
            scope,
            key,
        })
    }

    /// One page in the given order (`AppModel.items(from:sorting:filter:since:count:)`).
    #[allow(clippy::too_many_arguments)] // mirrors the Swift call it ports, one query value each
    async fn fetch_page(
        &self,
        client: &Backend<T>,
        switch: u64,
        sorting: Sorting,
        descending: Option<bool>,
        filter: &ListFilter,
        since: usize,
        count: usize,
    ) -> Option<Page> {
        let source = &self.source();
        if self.is_watchlist() {
            // The Merkliste page: one entry per work and paged by works, like the Mac's `AppModel.remembered`. It
            // always asks in the server's own sort field (no natural list). The desktop keeps no list of the
            // account's libraries, so it passes none (the Mac's `views.isEmpty ? nil : views`): the merge fetches
            // `UserViews` itself, and only when a work really appears twice.
            let types: Vec<String> = self.types().into_iter().map(String::from).collect();
            let answer = client
                .remembered_items(
                    &types,
                    sorting.input_field(),
                    match descending {
                        Some(true) => "Descending",
                        Some(false) => "Ascending",
                        None => sorting.bearing(),
                    },
                    since,
                    count,
                    None,
                )
                .await
                .ok()?;
            return Some(Page {
                items: answer.items,
                total: answer.total_record_count,
                delivered: answer.delivered,
            });
        }
        if sorting == Sorting::Name && self.collator.is_some() {
            let held = self.natural(client, switch, filter, since == 0).await?;
            // The held list is ascending; the other direction reads it from the end.
            let list: Arc<Vec<Item>> = if descending == Some(true) {
                Arc::new(held.iter().rev().cloned().collect())
            } else {
                held
            };
            // A jump far down: the stretch before the last few pages comes slim from the held list, only the end
            // (where the target is) is fetched in full.
            let end = (since + count).min(list.len());
            let tail = if count > JUMP_DETAIL {
                end.saturating_sub(JUMP_DETAIL).max(since)
            } else {
                since
            };
            let gap: Vec<Item> = list.get(since..tail).unwrap_or_default().to_vec();
            let page = client
                .natural_page(&list, tail, count - (tail - since))
                .await
                .ok()?;
            let delivered = gap.len() + page.delivered;
            let mut items = gap;
            items.extend(page.items);
            return Some(Page {
                items,
                total: page.total_record_count,
                delivered,
            });
        }
        let answer = client
            .items(&ItemsQuery {
                parent_id: source.parent.clone(),
                limit: i64::try_from(count).unwrap_or(i64::MAX),
                start_index: i64::try_from(since).unwrap_or(i64::MAX),
                sort_by: sorting.input_field().into(),
                sort_order: source.bearing_in(sorting, descending).into(),
                filters: filter.jellyfin_filter(),
                is_watched: filter.is_watched(),
                years: filter.years(),
                recursive: self.recursive() || self.spec.genre.is_some(),
                include_item_types: self.types().iter().map(|t| (*t).to_owned()).collect(),
                genres: self.spec.genre.iter().cloned().collect(),
                ..ItemsQuery::default()
            })
            .await
            .ok()?;
        Some(Page {
            items: answer.items,
            total: answer.total_record_count,
            delivered: answer.delivered,
        })
    }

    /// Where the whole list of an order is kept: "By name" under the natural list's key, the others next to it.
    fn strip_key(&self, sorting: Sorting, filter: &ListFilter, switch: u64) -> String {
        let base = format!(
            "{}|{}|{}|{switch}",
            self.source().key(),
            self.spec.genre.as_deref().unwrap_or(""),
            filter.raw_value()
        );
        if sorting == Sorting::Name {
            base
        } else {
            format!("{base}|{}", sorting.input_field())
        }
    }

    /// The whole list in "By name" order, slim; kept per source, filter and account.
    async fn natural(
        &self,
        client: &Backend<T>,
        switch: u64,
        filter: &ListFilter,
        fresh: bool,
    ) -> Option<Arc<Vec<Item>>> {
        let source = &self.source();
        let key = format!(
            "{}|{}|{}|{switch}",
            source.key(),
            self.spec.genre.as_deref().unwrap_or(""),
            filter.raw_value()
        );
        if !fresh
            && let Some(list) = self
                .lists
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key)
        {
            return Some(Arc::clone(list));
        }
        let collator = self.collator.as_ref()?;
        let types = self.types();
        let slot = self.remember(switch, Sorting::Name, None, filter, 0);
        let list = if let Some(genre) = &self.spec.genre {
            let answer = client
                .items(&ItemsQuery {
                    parent_id: source.parent.clone(),
                    sort_by: Sorting::Name.input_field().into(),
                    sort_order: source.bearing(Sorting::Name).into(),
                    filters: filter.jellyfin_filter(),
                    is_watched: filter.is_watched(),
                    years: filter.years(),
                    recursive: true,
                    include_item_types: types.iter().map(|t| (*t).to_owned()).collect(),
                    genres: vec![genre.clone()],
                    slim: true,
                    ..ItemsQuery::default()
                })
                .await
                .ok()?;
            NaturalOrder::sorted(answer.items, collator, |i| {
                (i.name.as_str(), i.sort_name.as_deref())
            })
        } else {
            client
                .natural_list(
                    collator,
                    source.parent.as_deref(),
                    source.bearing(Sorting::Name),
                    &filter.jellyfin_filter(),
                    filter.is_watched(),
                    self.recursive(),
                    &types,
                )
                .await
                .ok()?
        };
        let mut list = list;
        // The whole list is asked without years; the span is cut here (a title without a year is out).
        if let Some(span) = filter.narrowing.years {
            list.retain(|i| i.production_year.is_some_and(|y| span.contains(y)));
        }
        let list = Arc::new(list);
        if let Some(slot) = slot {
            slot.write_strip(&StripRow::of(&library_list::alphabet(&list, Sorting::Name)));
        }
        self.lists
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, Arc::clone(&list));
        Some(list)
    }
}

/// Cache kind of the letter strip stored beside the first page.
const STRIP: &str = "strip";

/// The strip of the "By name" order as it is stored.
#[derive(serde::Serialize, serde::Deserialize)]
struct StripRow {
    /// Key, position of the first title, label, gap.
    entries: Vec<(String, usize, String, bool)>,
    count: usize,
    monthly: bool,
}

impl StripRow {
    fn of(index: &AlphabetIndex) -> Self {
        Self {
            entries: index
                .entries
                .iter()
                .map(|e| (e.letter.clone(), e.first, e.label.clone(), e.gap))
                .collect(),
            count: index.count,
            monthly: index.monthly,
        }
    }

    fn into_index(self) -> AlphabetIndex {
        AlphabetIndex {
            entries: self
                .entries
                .into_iter()
                .map(|(letter, first, label, gap)| {
                    swiftly_rules::alphabet_index::Entry::new(&letter, first, Some(&label), gap)
                })
                .collect(),
            count: self.count,
            sorting: swiftly_rules::alphabet_index::Sorting::Name,
            monthly: self.monthly,
        }
    }
}

/// One cache slot: where the first page of a grid is read from and written to.
struct Remembered {
    cache: crate::cache::ViewCache,
    scope: swiftly_cache::Scope,
    ticket: swiftly_cache::Ticket,
    key: String,
}

impl Remembered {
    fn read(&self) -> Option<Page> {
        let page = self.cache.read_page(&self.scope, &self.key)?;
        let total = page.total.and_then(|t| i64::try_from(t).ok())?;
        Some(Page {
            // The store keeps no more than the tiles; the fresh answer sets the count right.
            delivered: page.items.len(),
            items: page.items,
            total,
        })
    }

    /// The strip stored next to the page (same key, kind "strip").
    fn read_strip(&self) -> Option<AlphabetIndex> {
        let row: StripRow = self.cache.read_json(&self.scope, STRIP, &self.key)?;
        Some(row.into_index())
    }

    fn write_strip(&self, row: &StripRow) {
        self.cache.write_json(&self.ticket, STRIP, &self.key, row);
    }

    /// Stores the answer; `true` if it differs from what was stored.
    fn write(&self, page: &Page) -> bool {
        let total = u64::try_from(page.total).ok();
        self.cache
            .write_page(&self.ticket, &self.key, &page.items, total)
    }
}

/// The clients of an account: a Plex account gets the Plex one, every other the Jellyfin one.
type Clients<T> = (Option<Arc<Client<T>>>, Option<Arc<Plex<T>>>);

/// Writes collected under the lock and handed to the host store after it.
#[derive(Default)]
struct Writes(Mutex<Vec<(String, String)>>);

impl KeyValue for Writes {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
    fn set(&self, key: &str, value: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((key.to_owned(), value.to_owned()));
    }
}

impl Writes {
    fn replay(&self, store: &dyn KeyValue) {
        let all = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        for (key, value) in all {
            store.set(&key, &value);
        }
    }
}

fn clients<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: Option<&AccountRef>,
) -> Result<Clients<T>, ErrorKind> {
    match account {
        None => Ok((None, None)),
        Some(a) if is_plex(a) => Ok((None, Some(Arc::new(build_plex_client(transport, host, a)?)))),
        Some(a) => Ok((Some(Arc::new(build_client(transport, host, a)?)), None)),
    }
}
