//! The home loader (Swift `HomePageLoader.swift`): the fetches that make up the home page, with
//! their fallback levels. One rule for all platforms.

use std::collections::{HashMap, HashSet};
use std::future::Future;

use futures_util::future::join_all;
use swiftly_model::Item;
use swiftly_net::{ErrorKind, ErrorTopic};

use crate::anime;
use crate::list_rules::ListRules;
use crate::start_libraries::{StartLibraries, StartLibrary, normalized_id};

/// The fetches that make up the home page (`HomePageSource`, :8-27). A trait so the loader runs
/// without a server. `None` means "the fetch failed", never "empty".
pub trait HomePageSource: Send + Sync {
    /// Started titles (`resumeItems`, throws).
    fn resume_items(&self, limit: i64)
    -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    /// Next unwatched episodes (`nextUp`, throws) with the user's rewatching and max-days
    /// choice. Required on purpose: a default that dropped the options let wrappers lose them
    /// silently (#70). A server kind without them (Plex "on deck") ignores them explicitly.
    fn next_up_with(
        &self,
        limit: i64,
        options: &NextUpOptions,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    /// Recently added titles of a library (`library` `None`: all), mixed movies and episodes.
    fn last_added(
        &self,
        library: Option<&str>,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send;
    /// New titles of a genre (`title(genre:limit:)`).
    fn title(&self, genre: &str, limit: i64) -> impl Future<Output = Option<Vec<Item>>> + Send;
    /// The account's libraries, or `None` if the fetch failed.
    fn libraries(&self) -> impl Future<Output = Option<Vec<Item>>> + Send;
    /// Current items for a batch of ids, or `None` if the fetch failed.
    fn items_by_ids(&self, _ids: &[String]) -> impl Future<Output = Option<Vec<Item>>> + Send {
        async { None }
    }
    /// New additions across all libraries, only of this kind (`Movie`, `Episode`).
    fn new_arrivals(
        &self,
        genre: &str,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send;
    /// The most recently updated series themselves (`IncludeItemTypes=Series`).
    fn new_series(
        &self,
        library: Option<&str>,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send;
    /// The newest titles of one library or collection; `None` if the fetch failed. Default: `None`.
    fn latest_title(
        &self,
        _library: &str,
        _collection: bool,
        _show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        async { None }
    }
    /// [`resume_items`](Self::resume_items) inside one library. Default: the unfiltered request (a server kind
    /// that cannot narrow it); the scope wrapper only calls this while some library is switched off.
    fn resume_items_in(
        &self,
        _library: &str,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.resume_items(limit)
    }
    /// [`next_up_with`](Self::next_up_with) inside one library. Default: the unfiltered request.
    fn next_up_in(
        &self,
        _library: &str,
        limit: i64,
        options: &NextUpOptions,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.next_up_with(limit, options)
    }
    /// [`title`](Self::title) inside one library. Default: the unfiltered request.
    fn title_in(
        &self,
        genre: &str,
        _library: &str,
        limit: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.title(genre, limit)
    }
    /// New additions of one kind (`Movie`, `Episode`) inside one library. Default: the unfiltered request.
    fn new_arrivals_in(
        &self,
        genre: &str,
        _library: &str,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.new_arrivals(genre, fetch, show_item)
    }
    /// Whether `new_arrivals` merges all libraries of a kind by time. Default: no.
    fn merges_libraries(&self) -> bool {
        false
    }
    /// The fallback log (`LogRing.shared.append`). Default: nothing.
    fn log(&self, _line: &str) {}
}

/// A genre row (`Home.GenreRail`).
#[derive(Debug, Clone, PartialEq)]
pub struct GenreRail {
    /// Genre name.
    pub name: String,
    /// Titles.
    pub items: Vec<Item>,
}

/// A chosen library or collection as a row (`Home.LibraryRail`).
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRail {
    /// Library id.
    pub id: String,
    /// Library name.
    pub name: String,
    /// Titles.
    pub items: Vec<Item>,
}

/// What is on the home page, ready before any UI sees it (`Home`, :64-91). `None` means "the
/// fetch failed", not "empty".
#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    /// Continue watching.
    pub continue_watching: Option<Vec<Item>>,
    /// Next episode.
    pub next_episode: Option<Vec<Item>>,
    /// The shared new-additions row, only if not split.
    pub recent: Option<Vec<Item>>,
    /// New movies (split).
    pub new_movies: Option<Vec<Item>>,
    /// New series (split), without the anime.
    pub new_series: Option<Vec<Item>>,
    /// New anime (split): the new series that carry the genre "Anime" or come from a library
    /// whose name contains "Anime" ([`crate::anime`]). `None` when there are no new series.
    pub new_anime: Option<Vec<Item>>,
    /// Genre rows.
    pub genre_rails: Vec<GenreRail>,
    /// Nothing arrived: no continue watching, no next up, no new items.
    pub disrupted: bool,
    /// Why the two throwing fetches (continue watching, next up) failed, the first one's reason (a 403 only when the other
    /// one has no other reason); `None` when neither failed. Lets the page tell "unreachable" from "refused" and "server error".
    pub failure: Option<swiftly_net::ErrorTopic>,
    /// The server did not answer at all (both asking rows timed out or never connected, nothing new came): the load stopped
    /// early, and whatever else waits on the same server can stop too.
    pub unanswered: bool,
}

/// How "next episode" is asked: Jellyfin Web's two settings (`enableRewatchingInNextUp`,
/// `maxDaysForNextUp`). The default asks the old way, without either.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NextUpOptions {
    /// Include series whose last episode was watched again (`EnableRewatching`).
    pub rewatching: bool,
    /// Series not watched since then drop out (`NextUpDateCutoff`, an ISO timestamp).
    pub cutoff: Option<String>,
}

/// `HomeLoader.LoadRequest` (:100-130).
#[derive(Debug, Clone, PartialEq)]
pub struct LoadRequest {
    /// New movies and new series separately (`newAccessDisconnected`).
    pub disconnected: bool,
    /// Chosen movie library.
    pub film_library: Option<String>,
    /// Chosen series library.
    pub series_library: Option<String>,
    /// `None` if genres are shown as chips on top; then there are no rows.
    pub genres: Option<Vec<String>>,
    /// What was last in "continue watching".
    pub until_from_continue_watching: Vec<Item>,
    /// How "next episode" is asked.
    pub next_up: NextUpOptions,
}

impl LoadRequest {
    /// `init(disconnected:...)`: the section choice also stores "All", "Collections" and
    /// "Playlists" under the library name; none of them is a library (:106-113).
    pub fn new(disconnected: bool) -> Self {
        Self {
            disconnected,
            film_library: None,
            series_library: None,
            genres: None,
            until_from_continue_watching: Vec::new(),
            next_up: NextUpOptions::default(),
        }
    }
    /// Sets the movie library, dropping the pseudo values.
    #[must_use]
    pub fn film_library(mut self, stored: Option<&str>) -> Self {
        self.film_library = library(stored);
        self
    }
    /// Sets the series library, dropping the pseudo values.
    #[must_use]
    pub fn series_library(mut self, stored: Option<&str>) -> Self {
        self.series_library = library(stored);
        self
    }
}

fn library(stored: Option<&str>) -> Option<String> {
    stored
        .filter(|s| !["", "alle", "sammlungen", "wiedergabelisten"].contains(s))
        .map(String::from)
}

/// `HomeLoader` namespace.
pub struct HomeLoader;

const SHOW: i64 = 24;
const FETCH: i64 = 200;

fn count_text(list: &Option<Vec<Item>>) -> String {
    list.as_ref().map_or_else(
        || "did not come through".to_string(),
        |l| format!("{} titles", l.len()),
    )
}

impl HomeLoader {
    /// The genre rows on their own, fetched all at once; the order comes from `names`, empty
    /// ones drop out, without duplicates (:141-155).
    pub async fn genre_rails(source: &impl HomePageSource, names: &[String]) -> Vec<GenreRail> {
        let fetched = join_all(names.iter().map(|n| source.title(n, 24))).await;
        names
            .iter()
            .zip(fetched)
            .filter_map(|(name, title)| {
                let title = title.filter(|t| !t.is_empty())?;
                Some(GenreRail {
                    name: name.clone(),
                    items: ListRules::without_double_titles(&title),
                })
            })
            .collect()
    }

    /// [`genre_rails`](Self::genre_rails) for a library scope (plain with `All`).
    pub async fn genre_rails_scoped(
        source: &impl HomePageSource,
        names: &[String],
        scope: &crate::library_scope::LibraryScope,
    ) -> Vec<GenreRail> {
        match scope {
            crate::library_scope::LibraryScope::All => Self::genre_rails(source, names).await,
            crate::library_scope::LibraryScope::Only { .. } => {
                let scoped = crate::library_scope::Scoped::new(source, scope);
                Self::genre_rails(&scoped, names).await
            }
        }
    }

    /// Resolves the current selections with one batched request. Missing items and libraries of books or photos
    /// (chosen in an older version) drop out; an empty
    /// server name never replaces a known runtime name. Ids, kinds and order stay unchanged.
    pub async fn resolve_libraries(
        source: &impl HomePageSource,
        choice: &[StartLibrary],
    ) -> Option<Vec<StartLibrary>> {
        let choice = StartLibraries::clean(choice);
        if choice.is_empty() {
            return Some(Vec::new());
        }
        let ids: Vec<String> = choice.iter().map(|library| library.id.clone()).collect();
        let fetched = source.items_by_ids(&ids).await?;
        let by_id: HashMap<String, Item> = fetched
            .into_iter()
            .map(|item| (normalized_id(&item.id), item))
            .collect();
        Some(
            choice
                .iter()
                .filter_map(|library| {
                    let item = by_id
                        .get(&normalized_id(&library.id))
                        .filter(|item| !item.is_books_or_photos())?;
                    let name = if item.name.is_empty() {
                        library.name.clone()
                    } else {
                        item.name.clone()
                    };
                    (!name.is_empty())
                        .then(|| StartLibrary::new(&library.id, &name, library.collection))
                })
                .collect(),
        )
    }

    /// The chosen libraries as rows, all at once, in the chosen order; a failed or empty one
    /// drops out silently (:165-182).
    pub async fn library_rails(
        source: &impl HomePageSource,
        choice: &[StartLibrary],
    ) -> Vec<LibraryRail> {
        let mut resolved = choice.to_vec();
        Self::library_rails_resolved(source, &mut resolved).await
    }

    /// [`HomeLoader::library_rails`] that also updates the caller's runtime selection with the
    /// resolved names. A failed lookup keeps the previous runtime names as a fallback.
    pub async fn library_rails_resolved(
        source: &impl HomePageSource,
        choice: &mut Vec<StartLibrary>,
    ) -> Vec<LibraryRail> {
        let cleaned = StartLibraries::clean(choice);
        *choice = Self::resolve_libraries(source, &cleaned)
            .await
            .unwrap_or(cleaned);
        let fetched = join_all(
            choice
                .iter()
                .map(|w| source.latest_title(&w.id, w.collection, SHOW)),
        )
        .await;
        choice
            .iter()
            .zip(fetched)
            .filter_map(|(w, title)| {
                if w.name.is_empty() {
                    return None;
                }
                let title = title.filter(|t| !t.is_empty())?;
                Some(LibraryRail {
                    id: w.id.clone(),
                    name: w.name.clone(),
                    items: ListRules::without_double(&title),
                })
            })
            .collect()
    }

    /// Splits the new-series list into series and anime ([`crate::anime`]). Only asks the server
    /// for the library list when the row is split and has titles; a library named "Anime" is
    /// asked for its own newest series so a title outside the first page still shows.
    async fn split_anime(
        source: &impl HomePageSource,
        wish: &LoadRequest,
        list: Option<Vec<Item>>,
    ) -> (Option<Vec<Item>>, Option<Vec<Item>>) {
        let Some(items) = list.filter(|_| wish.disconnected) else {
            return (None, None);
        };
        let tv: Vec<Item> = source
            .libraries()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|l| {
                l.collection_type.as_deref() == Some("tvshows")
                    && anime::is_anime_library_name(&l.name)
            })
            .collect();
        if let Some(chosen) = wish.series_library.as_deref() {
            // One library chosen: its name decides for the whole row.
            let all = tv.iter().any(|l| l.id == chosen);
            let (series, anime) = anime::split_new_series(items, &HashSet::new(), all);
            return (Some(series), Some(anime));
        }
        let mut extra: Vec<Item> = Vec::new();
        let mut from_library: HashSet<String> = HashSet::new();
        for fetched in join_all(tv.iter().map(|l| source.new_series(Some(&l.id), SHOW))).await {
            for i in fetched.unwrap_or_default() {
                from_library.insert(i.id.clone());
                extra.push(i);
            }
        }
        let (series, mut anime) = anime::split_new_series(items, &from_library, false);
        let have: HashSet<String> = anime.iter().map(|i| i.id.clone()).collect();
        anime.extend(extra.into_iter().filter(|i| !have.contains(&i.id)));
        (Some(series), Some(anime))
    }

    /// A split new-additions row: the library first, never silently empty (:207-246).
    async fn new_row(
        source: &impl HomePageSource,
        library: Option<&str>,
        art: &str,
    ) -> Option<Vec<Item>> {
        if art != "tvshows" {
            let fetched = Self::new_levels(source, library, art).await;
            if art != "movies" {
                return fetched;
            }
            return fetched.map(|f| {
                f.into_iter()
                    // Only movies belong in the movie row: no collection, video, episode or series
                    // that a mixed fallback brings along.
                    .filter(|i| i.type_.as_deref() == Some("Movie"))
                    .collect()
            });
        }
        // The series row asks for series, not libraries.
        if let Some(lib) = library
            && let Some(fetched) = source
                .new_series(Some(lib), SHOW)
                .await
                .filter(|f| !f.is_empty())
        {
            return Some(fetched);
        }
        let series_list = source.new_series(None, SHOW).await;
        if let Some(list) = series_list.as_ref().filter(|l| !l.is_empty()) {
            source.log(&format!(
                "Startseite: Neu tvshows: series query (Series, DateLastContentAdded), {} titles",
                list.len()
            ));
            return series_list;
        }
        let rung = if series_list.is_none() {
            "did not come through"
        } else {
            "empty"
        };
        let rest = Self::new_levels(source, library, art).await.map(|r| {
            r.into_iter()
                .filter(|i| i.type_.as_deref() != Some("Movie"))
                .collect::<Vec<_>>()
        });
        source.log(&format!(
            "Startseite: Neu tvshows: series query {rung}; fallback over libraries and episodes without movies: {}",
            count_text(&rest)
        ));
        rest
    }

    /// The library levels of a split row (`newLevels`, :248-295).
    async fn new_levels(
        source: &impl HomePageSource,
        library: Option<&str>,
        art: &str,
    ) -> Option<Vec<Item>> {
        let reason: String;
        if let Some(lib) = library {
            let fetched = source.last_added(Some(lib), FETCH, SHOW).await;
            if let Some(f) = fetched.as_ref().filter(|f| !f.is_empty()) {
                return Some(f.clone());
            }
            reason = if fetched.is_none() {
                "fetching the chosen library did not come through".into()
            } else {
                "gewaehlte Bibliothek ohne Neuzugaenge".into()
            };
        } else if let Some(all) = source.libraries().await {
            let matches: Vec<&Item> = all
                .iter()
                .filter(|i| {
                    i.collection_type
                        .as_deref()
                        .map(str::to_lowercase)
                        .as_deref()
                        == Some(art)
                })
                .collect();
            // Several libraries of the kind and none chosen: all of them, merged.
            if matches.len() > 1
                && art == "movies"
                && source.merges_libraries()
                && let Some(every) = source
                    .new_arrivals("Movie", FETCH, SHOW)
                    .await
                    .filter(|e| !e.is_empty())
            {
                return Some(every);
            }
            let mut empty = 0;
            for candidate in &matches {
                if let Some(fetched) = source.last_added(Some(&candidate.id), FETCH, SHOW).await {
                    if !fetched.is_empty() {
                        return Some(fetched);
                    }
                    empty += 1;
                }
            }
            reason = if matches.is_empty() {
                let kinds: Vec<&str> = all
                    .iter()
                    .map(|i| i.collection_type.as_deref().unwrap_or("none"))
                    .collect();
                format!(
                    "no library of this kind ({} libraries: {})",
                    all.len(),
                    kinds.join(",")
                )
            } else {
                format!(
                    "{} libraries of this kind, {empty} empty, the rest out of reach",
                    matches.len()
                )
            };
        } else {
            reason = "library list not readable".into();
        }
        let genre = if art == "movies" { "Movie" } else { "Episode" };
        let only_genre = source.new_arrivals(genre, FETCH, SHOW).await;
        if let Some(og) = only_genre.as_ref().filter(|g| !g.is_empty()) {
            source.log(&format!(
                "Startseite: Neu {art}: {reason}; fallback without a library ({genre}), {} titles",
                og.len()
            ));
            return only_genre;
        }
        let mixed = source.last_added(None, FETCH, SHOW).await;
        let level1 = if only_genre.is_none() {
            "did not come through"
        } else {
            "empty"
        };
        source.log(&format!(
            "Startseite: Neu {art}: {reason}; fallback {genre} {level1}; mixed as in 1.0.4: {}",
            count_text(&mixed)
        ));
        mixed.or(only_genre)
    }

    /// [`load`](Self::load) for a library scope: with `All` exactly the plain load (the same requests), with `Only`
    /// the library-bound rows ask every library that is on, see [`crate::library_scope`].
    pub async fn load_scoped(
        source: &impl HomePageSource,
        wish: &LoadRequest,
        scope: &crate::library_scope::LibraryScope,
    ) -> Home {
        match scope {
            crate::library_scope::LibraryScope::All => Self::load(source, wish).await,
            crate::library_scope::LibraryScope::Only { .. } => {
                let scoped = crate::library_scope::Scoped::new(source, scope);
                Self::load(&scoped, wish).await
            }
        }
    }

    /// Loads the home page (`load(from:_:)`, :297-330). The five first fetches run side by
    /// side; the genre rows are fetched afterwards from `wish.genres`.
    pub async fn load(source: &impl HomePageSource, wish: &LoadRequest) -> Home {
        let disconnected = wish.disconnected;
        let asking = futures_util::future::join(async { source.resume_items(20).await }, async {
            source.next_up_with(20, &wish.next_up).await
        });
        let new_rows = futures_util::future::join3(
            async {
                if disconnected {
                    None
                } else {
                    source.last_added(None, FETCH, SHOW).await
                }
            },
            async {
                if disconnected {
                    Self::new_row(source, wish.film_library.as_deref(), "movies").await
                } else {
                    None
                }
            },
            async {
                if disconnected {
                    Self::new_row(source, wish.series_library.as_deref(), "tvshows").await
                } else {
                    None
                }
            },
        );
        // **A server that does not answer ends the load here.** When both rows that ask the server failed on the way (no
        // answer, not a refusal), the new rows are not waited for: on a silent server their requests queue behind every other
        // request to the same host and each waits out the timeout, so the page stayed "loading" for well over a minute.
        let unanswered = |r: &Result<Vec<Item>, ErrorKind>| {
            matches!(r, Err(ErrorKind::Network { .. } | ErrorKind::Transport(_)))
        };
        let (begun, next, shared, movies, series_list) = {
            futures_util::pin_mut!(asking, new_rows);
            match futures_util::future::select(asking, new_rows).await {
                futures_util::future::Either::Left(((begun, next), new_rows)) => {
                    if unanswered(&begun) && unanswered(&next) {
                        (begun, next, None, None, None)
                    } else {
                        let (shared, movies, series_list) = new_rows.await;
                        (begun, next, shared, movies, series_list)
                    }
                }
                futures_util::future::Either::Right(((shared, movies, series_list), asking)) => {
                    let (begun, next) = asking.await;
                    (begun, next, shared, movies, series_list)
                }
            }
        };

        // A 403 is the reason only when nothing else went wrong: it takes the rows off the page (`HomeState::refused`), and a
        // server that is just stumbling must not.
        let failures = [&begun, &next].map(|r| r.as_ref().err().map(swiftly_net::ErrorKind::topic));
        let failure = failures
            .into_iter()
            .flatten()
            .find(|topic| *topic != ErrorTopic::Forbidden)
            .or(failures.into_iter().flatten().next());
        // Nothing came at all: the genre rows and the anime split would each wait out the timeout once more.
        if unanswered(&begun)
            && unanswered(&next)
            && shared.is_none()
            && movies.is_none()
            && series_list.is_none()
        {
            return Home {
                continue_watching: None,
                next_episode: None,
                recent: None,
                new_movies: None,
                new_series: None,
                new_anime: None,
                genre_rails: Vec::new(),
                disrupted: true,
                failure,
                unanswered: true,
            };
        }
        let (begun, next) = (begun.ok(), next.ok());

        let already_present: HashSet<&str> = begun
            .as_ref()
            .unwrap_or(&wish.until_from_continue_watching)
            .iter()
            .map(|i| i.id.as_str())
            .collect();
        let next_filtered = next.as_ref().map(|n| {
            n.iter()
                .filter(|i| !already_present.contains(i.id.as_str()))
                .cloned()
                .collect::<Vec<_>>()
        });
        // One card per series across both rows: a series can come back as an old watched episode
        // with leftover progress in Continue and its newest one in Next Up.
        let (begun, next_filtered) = match (begun, next_filtered) {
            (Some(b), Some(n)) => {
                let (b, n) = ListRules::one_card_per_series(&b, &n);
                (Some(b), Some(n))
            }
            (None, Some(n)) => {
                let (_, n) = ListRules::one_card_per_series(&wish.until_from_continue_watching, &n);
                (None, Some(n))
            }
            (Some(b), None) => (Some(ListRules::one_card_per_series(&b, &[]).0), None),
            (None, None) => (None, None),
        };

        let rails = Self::genre_rails(source, wish.genres.as_deref().unwrap_or(&[])).await;

        let new_present = if disconnected {
            movies.is_some() || series_list.is_some()
        } else {
            shared.is_some()
        };
        let (series_list, anime_list) = Self::split_anime(source, wish, series_list).await;
        let dedupe = |l: &Option<Vec<Item>>| l.as_ref().map(|l| ListRules::without_double(l));
        Home {
            continue_watching: dedupe(&begun),
            next_episode: dedupe(&next_filtered),
            recent: dedupe(&shared),
            new_movies: dedupe(&movies),
            new_series: dedupe(&series_list),
            new_anime: dedupe(&anime_list),
            genre_rails: rails,
            disrupted: begun.is_none() && next_filtered.is_none() && !new_present,
            failure,
            unanswered: false,
        }
    }
}

/// A scripted source for tests: the Swift test `Source` structs.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Mirrors `HomePageLoaderTests.Source` (and the `StartLibrariesTests.Source`).
    #[derive(Default)]
    pub struct Source {
        pub proceed: Option<Vec<Item>>,
        pub next: Option<Vec<Item>>,
        pub new: HashMap<String, Vec<Item>>,
        pub genres: HashMap<String, Vec<Item>>,
        pub review: Option<Vec<Item>>,
        pub typed: HashMap<String, Vec<Item>>,
        pub series_list: HashMap<String, Vec<Item>>,
        pub latest: HashMap<String, Vec<Item>>,
        pub by_ids: Option<Vec<Item>>,
        pub id_requests: Mutex<Vec<Vec<String>>>,
        pub log: Mutex<Vec<String>>,
        /// The throwing fetches fail as a server that does not answer (a timeout), not as a cancelled call.
        pub unanswered: bool,
    }

    impl Source {
        fn missing(&self) -> ErrorKind {
            if self.unanswered {
                ErrorKind::Network { code: -1001 }
            } else {
                ErrorKind::Cancelled
            }
        }
        pub fn base() -> Self {
            Self {
                proceed: Some(vec![]),
                next: Some(vec![]),
                review: Some(vec![]),
                ..Self::default()
            }
        }
        pub fn lines(&self) -> String {
            self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
        }
    }

    impl HomePageSource for Source {
        async fn resume_items(&self, _limit: i64) -> Result<Vec<Item>, ErrorKind> {
            self.proceed.clone().ok_or_else(|| self.missing())
        }
        async fn next_up_with(
            &self,
            _limit: i64,
            _options: &NextUpOptions,
        ) -> Result<Vec<Item>, ErrorKind> {
            self.next.clone().ok_or_else(|| self.missing())
        }
        async fn last_added(&self, library: Option<&str>, _f: i64, _s: i64) -> Option<Vec<Item>> {
            self.new.get(library.unwrap_or("")).cloned()
        }
        async fn title(&self, genre: &str, _limit: i64) -> Option<Vec<Item>> {
            self.genres.get(genre).cloned()
        }
        async fn libraries(&self) -> Option<Vec<Item>> {
            self.review.clone()
        }
        async fn items_by_ids(&self, ids: &[String]) -> Option<Vec<Item>> {
            if let Ok(mut requests) = self.id_requests.lock() {
                requests.push(ids.to_vec());
            }
            self.by_ids.clone()
        }
        async fn new_arrivals(&self, genre: &str, _f: i64, _s: i64) -> Option<Vec<Item>> {
            self.typed.get(genre).cloned().or_else(|| {
                self.new.get("").map(|l| {
                    l.iter()
                        .filter(|i| i.type_.as_deref() == Some(genre))
                        .cloned()
                        .collect()
                })
            })
        }
        async fn new_series(&self, library: Option<&str>, _s: i64) -> Option<Vec<Item>> {
            self.series_list.get(library.unwrap_or("")).cloned()
        }
        async fn latest_title(&self, library: &str, _c: bool, _s: i64) -> Option<Vec<Item>> {
            self.latest.get(library).cloned()
        }
        fn log(&self, line: &str) {
            if let Ok(mut l) = self.log.lock() {
                l.push(line.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Source;
    use super::*;
    use futures_executor::block_on;
    use std::collections::HashMap;

    fn t(id: &str) -> Item {
        Item::new(id, id, None)
    }
    fn film(id: &str) -> Item {
        Item::new(id, id, Some("Movie"))
    }
    fn episode(id: &str) -> Item {
        Item::new(id, id, Some("Episode"))
    }
    fn lib(id: &str, name: &str, kind: Option<&str>) -> Item {
        Item {
            collection_type: kind.map(Into::into),
            ..Item::new(id, name, None)
        }
    }
    fn ids(v: &Option<Vec<Item>>) -> Option<Vec<&str>> {
        v.as_ref()
            .map(|l| l.iter().map(|i| i.id.as_str()).collect())
    }
    fn map(pairs: &[(&str, Vec<Item>)]) -> HashMap<String, Vec<Item>> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect()
    }
    fn over_all() -> Vec<Item> {
        vec![film("f1"), episode("e1"), film("f2"), episode("e2")]
    }
    fn run(q: &Source, wish: &LoadRequest) -> Home {
        block_on(HomeLoader::load(q, wish))
    }

    #[test]
    fn next_without_started() {
        let q = Source {
            proceed: Some(vec![t("a")]),
            next: Some(vec![t("a"), t("b")]),
            ..Source::base()
        };
        assert_eq!(
            ids(&run(&q, &LoadRequest::new(false)).next_episode),
            Some(vec!["b"])
        );
    }
    fn ep(id: &str, series: &str, season: i64, n: i64, played: bool, ticks: i64) -> Item {
        Item {
            series_id: Some(series.into()),
            parent_index_number: Some(season),
            index_number: Some(n),
            user_data: Some(swiftly_model::UserItemData {
                played: Some(played),
                playback_position_ticks: Some(ticks),
                ..Default::default()
            }),
            ..Item::new(id, id, Some("Episode"))
        }
    }

    // S2E1..E4 watched, E5 new; E1 still carries leftover progress. Whatever the rewatching setting
    // asks the server, the home page shows the series once, as E5.
    #[test]
    fn one_card_per_series_the_new_episode_wins_over_a_watched_one_with_progress() {
        let e1_left_over = ep("e1", "dex", 2, 1, true, 5_000_000);
        let e5 = ep("e5", "dex", 2, 5, false, 0);
        let q = Source {
            proceed: Some(vec![e1_left_over, film("m")]),
            next: Some(vec![e5]),
            ..Source::base()
        };
        for rewatching in [false, true] {
            let mut wish = LoadRequest::new(false);
            wish.next_up.rewatching = rewatching;
            let h = run(&q, &wish);
            assert_eq!(
                ids(&h.continue_watching),
                Some(vec!["m"]),
                "rewatching {rewatching}"
            );
            assert_eq!(
                ids(&h.next_episode),
                Some(vec!["e5"]),
                "rewatching {rewatching}"
            );
        }
    }

    #[test]
    fn a_series_with_an_episode_in_progress_shows_only_that_one() {
        let q = Source {
            proceed: Some(vec![ep("e5", "dex", 2, 5, false, 9_000_000)]),
            next: Some(vec![ep("e6", "dex", 2, 6, false, 0), film("m")]),
            ..Source::base()
        };
        let h = run(&q, &LoadRequest::new(false));
        assert_eq!(ids(&h.continue_watching), Some(vec!["e5"]));
        assert_eq!(ids(&h.next_episode), Some(vec!["m"]));
    }

    #[test]
    fn a_watched_resume_episode_without_a_next_one_stays() {
        let q = Source {
            proceed: Some(vec![ep("e1", "dex", 2, 1, true, 5_000_000)]),
            ..Source::base()
        };
        let h = run(&q, &LoadRequest::new(false));
        assert_eq!(ids(&h.continue_watching), Some(vec!["e1"]));
    }

    #[test]
    fn next_against_previous_state() {
        let q = Source {
            proceed: None,
            next: Some(vec![t("a"), t("b")]),
            ..Source::base()
        };
        let mut wish = LoadRequest::new(false);
        wish.until_from_continue_watching = vec![t("a")];
        let s = run(&q, &wish);
        assert_eq!(s.continue_watching, None);
        assert_eq!(ids(&s.next_episode), Some(vec!["b"]));
    }
    #[test]
    fn disconnected_per_library_shared_one_row() {
        let q = Source {
            new: map(&[
                ("", vec![t("x")]),
                ("filme", vec![film("f")]),
                ("serien", vec![episode("s")]),
            ]),
            ..Source::base()
        };
        let d = run(
            &q,
            &LoadRequest::new(true)
                .film_library(Some("filme"))
                .series_library(Some("serien")),
        );
        assert_eq!(d.recent, None);
        assert_eq!(ids(&d.new_movies), Some(vec!["f"]));
        assert_eq!(ids(&d.new_series), Some(vec!["s"]));
        let g = run(&q, &LoadRequest::new(false));
        assert_eq!(ids(&g.recent), Some(vec!["x"]));
        assert!(g.new_movies.is_none() && g.new_series.is_none());
    }
    #[test]
    fn movie_row_takes_only_movies() {
        let mixed = vec![
            film("f1"),
            Item::new("box", "Box", Some("BoxSet")),
            episode("e1"),
            Item::new("ser", "Serie", Some("Series")),
            Item::new("vid", "Video", Some("Video")),
            t("unknown"),
            film("f2"),
        ];
        let q = Source {
            new: map(&[("filme", mixed)]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true).film_library(Some("filme")));
        assert_eq!(ids(&s.new_movies), Some(vec!["f1", "f2"]));
    }
    #[test]
    fn disconnected_without_id_first_library_of_the_kind() {
        let q = Source {
            new: map(&[
                ("", vec![t("film")]),
                ("filme", vec![film("f")]),
                ("serien", vec![episode("s")]),
                ("mix", vec![t("m")]),
            ]),
            review: Some(vec![
                lib("mix", "Gemischt", None),
                lib("filme", "Filme", Some("movies")),
                lib("serien", "Serien", Some("tvshows")),
            ]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f"]));
        assert_eq!(ids(&s.new_series), Some(vec!["s"]));
    }
    #[test]
    fn only_mixed_libraries_fall_back_per_kind() {
        let q = Source {
            new: map(&[
                ("", over_all()),
                ("a", vec![film("x")]),
                ("b", vec![episode("y")]),
            ]),
            review: Some(vec![
                lib("a", "Medien", None),
                lib("b", "Mediathek", Some("mixed")),
            ]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f1", "f2"]));
        assert_eq!(ids(&s.new_series), Some(vec!["e1", "e2"]));
    }
    #[test]
    fn only_movie_library_series_fall_back_to_episodes() {
        let q = Source {
            new: map(&[("", over_all()), ("filme", vec![film("f")])]),
            review: Some(vec![lib("filme", "Filme", Some("movies"))]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f"]));
        assert_eq!(ids(&s.new_series), Some(vec!["e1", "e2"]));
    }
    #[test]
    fn multiple_of_a_kind_first_empty_next_with_news() {
        let q = Source {
            new: map(&[
                ("", over_all()),
                ("leer", vec![]),
                ("filme2", vec![film("g")]),
                ("serien", vec![episode("s")]),
            ]),
            review: Some(vec![
                lib("leer", "4K", Some("movies")),
                lib("filme2", "Films", Some("movies")),
                lib("serien", "Séries", Some("tvshows")),
            ]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["g"]));
        assert_eq!(ids(&s.new_series), Some(vec!["s"]));
    }
    #[test]
    fn collection_type_spelling_is_recognised() {
        let q = Source {
            new: map(&[
                ("", over_all()),
                ("filme", vec![film("f")]),
                ("serien", vec![episode("s")]),
            ]),
            review: Some(vec![
                lib("filme", "Filme", Some("Movies")),
                lib("serien", "Serien", Some("TvShows")),
            ]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f"]));
        assert_eq!(ids(&s.new_series), Some(vec!["s"]));
    }
    #[test]
    fn selected_empty_or_unreachable_falls_back() {
        let q = Source {
            new: map(&[("", over_all()), ("filme", vec![])]),
            ..Source::base()
        };
        let s = run(
            &q,
            &LoadRequest::new(true)
                .film_library(Some("filme"))
                .series_library(Some("weg")),
        );
        assert_eq!(ids(&s.new_movies), Some(vec!["f1", "f2"]));
        assert_eq!(ids(&s.new_series), Some(vec!["e1", "e2"]));
    }
    #[test]
    fn libraries_unreadable_falls_back_nothing_gives_none() {
        let q = Source {
            new: map(&[("", over_all())]),
            review: None,
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f1", "f2"]));
        assert_eq!(ids(&s.new_series), Some(vec!["e1", "e2"]));
        let distance = Source {
            review: None,
            ..Source::base()
        };
        let w = run(&distance, &LoadRequest::new(true));
        assert!(w.new_movies.is_none() && w.new_series.is_none());
    }
    #[test]
    fn movies_displace_episodes_series_asks_only_episodes() {
        let movies: Vec<Item> = (1..=24).map(|i| film(&format!("f{i}"))).collect();
        let q = Source {
            new: map(&[("", movies)]),
            review: Some(vec![
                lib("a", "Filme", Some("movies")),
                lib("b", "Serien", None),
            ]),
            typed: map(&[("Episode", vec![episode("e1")])]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true).film_library(Some("a")));
        assert_eq!(ids(&s.new_series), Some(vec!["e1"]));
    }
    #[test]
    fn no_episodes_recognised_falls_back_like_1_0_4() {
        let mixed = vec![film("f1"), Item::new("v1", "v1", Some("Video"))];
        let q = Source {
            new: map(&[("", mixed)]),
            review: Some(vec![lib("m", "Alles", Some("mixed"))]),
            typed: map(&[("Episode", vec![])]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_movies), Some(vec!["f1"]));
        // Never movies under "New series", not even in the last fallback.
        assert_eq!(ids(&s.new_series), Some(vec!["v1"]));
    }
    #[test]
    fn selected_movie_library_allows_only_movies_in_server_order() {
        let mixed = vec![
            film("f1"),
            Item::new("collection", "Sammlung", Some("BoxSet")),
            episode("e1"),
            Item::new("series", "Serie", Some("Series")),
            Item::new("season", "Staffel", Some("Season")),
            Item::new("video", "Video", Some("Video")),
            t("unknown"),
            film("f2"),
        ];
        let q = Source {
            new: map(&[("filme", mixed)]),
            ..Source::base()
        };
        let home = run(&q, &LoadRequest::new(true).film_library(Some("filme")));
        assert_eq!(ids(&home.new_movies), Some(vec!["f1", "f2"]));
    }

    #[test]
    fn mixed_movie_fallback_also_excludes_collections() {
        let q = Source {
            new: map(&[
                ("filme", vec![]),
                (
                    "",
                    vec![
                        Item::new("collection", "Sammlung", Some("BoxSet")),
                        film("f1"),
                        Item::new("video", "Video", Some("Video")),
                        film("f2"),
                    ],
                ),
            ]),
            typed: map(&[("Movie", vec![])]),
            ..Source::base()
        };
        let home = run(&q, &LoadRequest::new(true).film_library(Some("filme")));
        assert_eq!(ids(&home.new_movies), Some(vec!["f1", "f2"]));
    }

    #[test]
    fn series_query_carries_the_row() {
        let movies: Vec<Item> = (1..=24).map(|i| film(&format!("f{i}"))).collect();
        let mut all = movies;
        all.push(episode("e1"));
        let q = Source {
            new: map(&[("", all)]),
            review: Some(vec![
                lib("a", "Filme", Some("movies")),
                lib("b", "Serien", None),
            ]),
            typed: map(&[("Episode", vec![])]),
            series_list: map(&[("", vec![Item::new("s1", "s1", Some("Series"))])]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true).film_library(Some("a")));
        assert_eq!(ids(&s.new_series), Some(vec!["s1"]));
        assert!(
            s.new_movies
                .iter()
                .flatten()
                .all(|i| i.type_.as_deref() == Some("Movie"))
        );
        assert!(q.lines().contains("Neu tvshows: series query"));
    }
    #[test]
    fn series_row_never_shows_movies() {
        let q = Source {
            new: map(&[("", vec![film("f1"), film("f2")])]),
            review: None,
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(s.new_series.as_ref().map(Vec::len), Some(0));
        assert_eq!(ids(&s.new_movies), Some(vec!["f1", "f2"]));
    }
    #[test]
    fn grouped_answer_is_not_filtered_away() {
        let series = Item::new("s1", "Serie", Some("Series"));
        let q = Source {
            new: map(&[("", vec![film("f1"), series.clone()])]),
            review: Some(vec![lib("b", "Serien", None)]),
            typed: map(&[("Episode", vec![series])]),
            ..Source::base()
        };
        let s = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&s.new_series), Some(vec!["s1"]));
    }
    #[test]
    fn fallback_is_logged_with_reason() {
        let q = Source {
            new: map(&[("", over_all())]),
            review: Some(vec![lib("a", "Medien", None)]),
            ..Source::base()
        };
        run(&q, &LoadRequest::new(true));
        let rows = q.lines();
        assert!(rows.contains("Neu movies: no library of this kind"));
        assert!(rows.contains("Neu tvshows: no library of this kind"));
    }
    #[test]
    fn nothing_arrived_is_disrupted_one_row_is_enough() {
        let nothing = Source {
            proceed: None,
            next: None,
            review: Some(vec![]),
            ..Source::default()
        };
        assert!(run(&nothing, &LoadRequest::new(false)).disrupted);
        let something = Source {
            proceed: None,
            next: None,
            new: map(&[("", vec![])]),
            ..Source::default()
        };
        assert!(!run(&something, &LoadRequest::new(false)).disrupted);
    }
    #[test]
    fn a_server_that_does_not_answer_ends_the_load_before_the_genre_rows() {
        let mut wish = LoadRequest::new(false);
        wish.genres = Some(vec!["Drama".into()]);
        let silent = Source {
            unanswered: true,
            genres: map(&[("Drama", vec![t("d1")])]),
            ..Source::default()
        };
        let home = run(&silent, &wish);
        assert!(home.disrupted);
        assert!(
            home.genre_rails.is_empty(),
            "the genre rows are not asked of a silent server"
        );
        assert!(home.unanswered);
        // The new row is not waited for once both asking rows went unanswered.
        let silent_with_new = Source {
            unanswered: true,
            new: map(&[("", vec![t("n1")])]),
            ..Source::default()
        };
        assert!(run(&silent_with_new, &LoadRequest::new(false)).unanswered);
        // A refusal or a cancelled call still loads the rest, as before.
        let cancelled = Source {
            genres: map(&[("Drama", vec![t("d1")])]),
            ..Source::default()
        };
        assert_eq!(run(&cancelled, &wish).genre_rails.len(), 1);
    }
    #[test]
    fn genre_rails_in_chosen_order_empty_drop_no_doubles() {
        let q = Source {
            genres: map(&[
                ("Drama", vec![t("d"), t("d")]),
                ("Horror", vec![]),
                ("Komödie", vec![t("k")]),
            ]),
            ..Source::base()
        };
        let mut wish = LoadRequest::new(false);
        wish.genres = Some(
            ["Komödie", "Horror", "Drama", "Fehlt"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        );
        let s = run(&q, &wish);
        assert_eq!(
            s.genre_rails
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["Komödie", "Drama"]
        );
        assert_eq!(
            s.genre_rails[1]
                .items
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["d"]
        );
    }
    #[test]
    fn chips_give_no_genre_rails() {
        let q = Source {
            genres: map(&[("Drama", vec![t("d")])]),
            ..Source::base()
        };
        assert!(run(&q, &LoadRequest::new(false)).genre_rails.is_empty());
    }
    #[test]
    fn library_pseudo_values_are_dropped() {
        for pseudo in ["", "alle", "sammlungen", "wiedergabelisten"] {
            assert_eq!(
                LoadRequest::new(true)
                    .film_library(Some(pseudo))
                    .film_library,
                None
            );
        }
        assert_eq!(
            LoadRequest::new(true)
                .film_library(Some("x"))
                .film_library
                .as_deref(),
            Some("x")
        );
    }
    #[test]
    fn library_rails_in_chosen_order_gone_and_empty_drop() {
        let q = Source {
            latest: map(&[("a", vec![t("1"), t("1"), t("2")]), ("c", vec![])]),
            ..Source::base()
        };
        let w = [
            StartLibrary::new("c", "leer", false),
            StartLibrary::new("a", "A", false),
            StartLibrary::new("weg", "gelöscht", false),
        ];
        let r = block_on(HomeLoader::library_rails(&q, &w));
        assert_eq!(r.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(
            r[0].items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["1", "2"]
        );
    }

    #[test]
    fn library_rails_resolve_current_names_in_one_batch() {
        let q = Source {
            latest: map(&[("a-b", vec![t("1")]), ("c1", vec![t("2")])]),
            by_ids: Some(vec![
                Item::new("C1", "Neue Sammlung", Some("BoxSet")),
                Item::new("A-B", "Neue Filme", Some("CollectionFolder")),
            ]),
            ..Source::base()
        };
        let mut choice = vec![
            StartLibrary::new("c1", "Alte Sammlung", true),
            StartLibrary::new("a-b", "Alte Filme", false),
        ];
        let rails = block_on(HomeLoader::library_rails_resolved(&q, &mut choice));
        assert_eq!(
            rails
                .iter()
                .map(|rail| (rail.id.as_str(), rail.name.as_str()))
                .collect::<Vec<_>>(),
            [("c1", "Neue Sammlung"), ("a-b", "Neue Filme")]
        );
        assert_eq!(choice[0].item().name, "Neue Sammlung");
        assert!(choice[0].collection);
        assert!(!choice[1].collection);
        assert_eq!(
            q.id_requests.lock().map(|requests| requests.clone()).ok(),
            Some(vec![vec!["c1".to_string(), "a-b".to_string()]])
        );
    }

    #[test]
    fn a_chosen_library_of_books_or_photos_drops_out_mixed_and_home_videos_stay() {
        let kinds = [
            ("mixed", None),
            ("home", Some("homevideos")),
            ("books", Some("books")),
            ("photos", Some("Photos")),
        ];
        let q = Source {
            latest: map(&kinds.map(|(id, _)| (id, vec![t("1")]))),
            by_ids: Some(
                kinds
                    .iter()
                    .map(|(id, kind)| {
                        let mut item = Item::new(*id, *id, Some("CollectionFolder"));
                        item.collection_type = kind.map(Into::into);
                        item
                    })
                    .collect(),
            ),
            ..Source::base()
        };
        let mut choice: Vec<StartLibrary> = kinds
            .iter()
            .map(|(id, _)| StartLibrary::new(id, "", false))
            .collect();
        let rails = block_on(HomeLoader::library_rails_resolved(&q, &mut choice));
        assert_eq!(
            rails.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["mixed", "home"]
        );
        assert_eq!(choice.len(), 2);
    }

    #[test]
    fn failed_name_lookup_uses_only_a_known_runtime_name() {
        let q = Source {
            latest: map(&[("known", vec![t("1")]), ("cold", vec![t("2")])]),
            by_ids: None,
            ..Source::base()
        };
        let choice = [
            StartLibrary::new("known", "Schon aufgelöst", false),
            StartLibrary::new("cold", "", true),
        ];
        let rails = block_on(HomeLoader::library_rails(&q, &choice));
        assert_eq!(rails.len(), 1);
        assert_eq!(rails[0].name, "Schon aufgelöst");
    }

    #[test]
    fn missing_item_drops_out_without_moving_the_other_rows() {
        let q = Source {
            latest: map(&[("a", vec![t("1")]), ("b", vec![t("2")])]),
            by_ids: Some(vec![Item::new("b", "B aktuell", None)]),
            ..Source::base()
        };
        let choice = [
            StartLibrary::new("a", "A alt", false),
            StartLibrary::new("b", "B alt", false),
        ];
        let rails = block_on(HomeLoader::library_rails(&q, &choice));
        assert_eq!(rails.len(), 1);
        assert_eq!(
            (rails[0].id.as_str(), rails[0].name.as_str()),
            ("b", "B aktuell")
        );
    }

    #[test]
    fn an_empty_server_name_does_not_replace_a_known_name() {
        let q = Source {
            latest: map(&[("a", vec![t("1")])]),
            by_ids: Some(vec![Item::new("a", "", None)]),
            ..Source::base()
        };
        let choice = [StartLibrary::new("a", "Bekannt", false)];
        let rails = block_on(HomeLoader::library_rails(&q, &choice));
        assert_eq!(rails[0].name, "Bekannt");
    }

    fn show(id: &str, genres: &[&str]) -> Item {
        Item {
            genres: (!genres.is_empty()).then(|| genres.iter().map(|g| (*g).to_owned()).collect()),
            ..Item::new(id, id, Some("Series"))
        }
    }

    #[test]
    fn new_series_split_off_the_anime_by_genre() {
        let mut q = Source::base();
        q.series_list = map(&[(
            "",
            vec![
                show("s1", &["Drama"]),
                show("a1", &["anime"]),
                show("s2", &[]),
            ],
        )]);
        let h = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&h.new_series), Some(vec!["s1", "s2"]));
        assert_eq!(ids(&h.new_anime), Some(vec!["a1"]));
    }

    #[test]
    fn a_library_named_anime_fills_the_anime_row_with_its_own_newest() {
        let mut q = Source::base();
        q.review = Some(vec![
            lib("l1", "Serien", Some("tvshows")),
            lib("l2", "Anime Sammlung", Some("tvshows")),
        ]);
        q.series_list = map(&[
            ("", vec![show("s1", &["Drama"]), show("x1", &[])]),
            ("l2", vec![show("x1", &[]), show("x2", &[])]),
        ]);
        let h = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&h.new_series), Some(vec!["s1"]));
        assert_eq!(ids(&h.new_anime), Some(vec!["x1", "x2"]));
    }

    #[test]
    fn a_chosen_anime_library_makes_the_whole_row_anime() {
        let mut q = Source::base();
        q.review = Some(vec![lib("l2", "ANIME", Some("tvshows"))]);
        q.series_list = map(&[("l2", vec![show("x1", &[])])]);
        let h = run(&q, &LoadRequest::new(true).series_library(Some("l2")));
        assert_eq!(ids(&h.new_series), Some(vec![]));
        assert_eq!(ids(&h.new_anime), Some(vec!["x1"]));
    }

    #[test]
    fn without_anime_the_anime_row_is_empty_and_not_split_it_is_absent() {
        let mut q = Source::base();
        q.series_list = map(&[("", vec![show("s1", &["Drama"])])]);
        let h = run(&q, &LoadRequest::new(true));
        assert_eq!(ids(&h.new_series), Some(vec!["s1"]));
        assert_eq!(ids(&h.new_anime), Some(vec![]));
        assert!(run(&q, &LoadRequest::new(false)).new_anime.is_none());
    }
}
