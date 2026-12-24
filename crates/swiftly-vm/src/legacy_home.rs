#![allow(missing_docs)]
//! The home page as the old Android facade (`Kern.home`) answered it: one finished JSON document
//! with German keys, rails with all their tiles, built from the same loader and the same text
//! rules as the view model. The Android adapter returns this string to the unchanged Compose
//! code; a parity test compares it with the Swift facade's answer on the fixture server.

use std::sync::Arc;

use serde::Serialize;
use swiftly_images::{ImageAddress, ImageSelection};
use swiftly_library::library_filter::SortingExt;
use swiftly_library::start_libraries::StartLibraries;
use swiftly_library::{HomeLoader, HomePageSource, LoadRequest, StartRail, StartRailsEpisode};
use swiftly_model::{Item, ItemKind};
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_rules::display_rules::{TileMark, tile_mark};

use crate::account::AccountRef;
use crate::home::{ANIME_RAIL, ANIME_TITLE, Source, build_source};
use crate::host::Host;
use crate::load_state::{FailKind, Load, LoadFailure};
use crate::parts::{ImageKind, ImageRef};
use crate::plex::ImageAddresses;
use crate::tile::Words;
use crate::title_text::{TitleText, resume_from};

/// What `Kern.home` was given.
#[derive(Debug, Clone, Default)]
pub struct LegacyHomeArgs {
    pub disconnected: bool,
    /// The stored rail order (names).
    pub stored: Vec<String>,
    /// The hidden rails (names).
    pub from: Vec<String>,
    pub film_library: String,
    pub series_library: String,
    pub genres: Vec<String>,
    /// The stored choice "genres as chips above the rows". Read it through [`LegacyHomeArgs::chips_shown`], never
    /// directly: a TV ignores it.
    pub as_chips: bool,
    /// The device is a TV (Apple TV, Android TV; see `swiftly_library::home_state::set_device_is_tv`).
    pub tv: bool,
    /// The stored choice of own library rows (JSON of `StartLibraries`).
    pub libraries: Vec<u8>,
    /// The libraries switched off (`bibliothekenAus`): their rows and the rows asked of every library leave them out
    /// ([`swiftly_library::LibraryScope`], the rule the Start page of the Apple apps uses). Empty: as before.
    pub libraries_off: Vec<String>,
    /// Setting `naechsteWiederschauen` off: leave rewatched series out of "next episode".
    pub next_up_skip_rewatched: bool,
    /// Setting `naechsteMaxTage`; `None` = Jellyfin Web's 365.
    pub next_up_max_days: Option<i64>,
    /// Setting `weiterschauenEineReihe`: Continue Watching and Next Up as one row (the rule of `HomePrefs::one_row`).
    pub one_row: bool,
    /// The titles downloaded to this device, newest first, each as the server's own item JSON (bad ones are skipped).
    /// While the server does not answer they are the first row ("Geladen"), as in `HomeVm::set_downloaded`.
    pub downloaded: Vec<String>,
}

impl LegacyHomeArgs {
    /// Whether the genres are drawn as chips: the stored choice, never on a TV.
    pub fn chips_shown(&self) -> bool {
        swiftly_library::home_state::effective_genre_chips(self.tv, self.as_chips)
    }

    /// The genres whose rows the page asks for: all of them unless chips are shown.
    fn genre_rows_wanted(&self) -> Option<Vec<String>> {
        (!self.chips_shown()).then(|| self.genres.clone())
    }
}

/// `TileResponse`.
#[derive(Debug, Serialize, PartialEq)]
pub struct LegacyTile {
    pub id: String,
    /// Unique within its rail (set when the rails are put together); the shells key the rail on it.
    #[serde(rename = "row_key")]
    pub row_key: String,
    pub name: String,
    #[serde(rename = "typ")]
    pub kind: String,
    #[serde(rename = "unterzeile", skip_serializing_if = "Option::is_none")]
    pub subline: Option<String>,
    #[serde(rename = "plakat", skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(rename = "quer", skip_serializing_if = "Option::is_none")]
    pub landscape: Option<String>,
    #[serde(rename = "fortschritt", skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
    #[serde(rename = "marke", skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(rename = "markenzahl")]
    pub mark_count: i64,
    #[serde(rename = "angabenzeile", skip_serializing_if = "Option::is_none")]
    pub details_row: Option<String>,
    #[serde(rename = "restzeit", skip_serializing_if = "Option::is_none")]
    pub remaining_time: Option<String>,
    #[serde(rename = "weiterschauenzeile", skip_serializing_if = "Option::is_none")]
    pub continue_watching_row: Option<String>,
    #[serde(rename = "gesehen")]
    pub watched: bool,
    #[serde(rename = "folgenname", skip_serializing_if = "Option::is_none")]
    pub episode_name: Option<String>,
    #[serde(rename = "laufzeitSekunden", skip_serializing_if = "Option::is_none")]
    pub runtime_seconds: Option<f64>,
    #[serde(rename = "positionSekunden", skip_serializing_if = "Option::is_none")]
    pub position_seconds: Option<f64>,
    #[serde(rename = "bewertung", skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(rename = "freigabe", skip_serializing_if = "Option::is_none")]
    pub sharing: Option<String>,
    #[serde(rename = "beschreibung", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "kulisse", skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
}

/// `RailsResponse`.
#[derive(Debug, Serialize, PartialEq)]
pub struct LegacyRail {
    /// The row id in the combined Home order (`StartOrder`): the fixed row's raw value or `library:<id>`; empty for a genre row.
    #[serde(rename = "kennung")]
    pub id: String,
    #[serde(rename = "titelSchluessel", skip_serializing_if = "Option::is_none")]
    pub title_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "quer")]
    pub landscape: bool,
    #[serde(rename = "kacheln")]
    pub tiles: Vec<LegacyTile>,
    #[serde(rename = "bibliothek", skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    #[serde(rename = "sammlung")]
    pub collection: bool,
    #[serde(rename = "sprungArt", skip_serializing_if = "Option::is_none")]
    pub jump_art: Option<String>,
    #[serde(rename = "sprungSortierung", skip_serializing_if = "Option::is_none")]
    pub jump_sorting: Option<String>,
}

/// `HomeResponse`.
#[derive(Debug, Serialize, PartialEq)]
pub struct LegacyHome {
    #[serde(rename = "reihen")]
    pub rails: Vec<LegacyRail>,
    #[serde(rename = "gestoert")]
    pub disrupted: bool,
    /// The page's one load state after this answer, in the words the Compose pages read (see [`home_load`]):
    /// `inhalt`, `leer`, `offline` or `fehler`. A page that gets `offline` or `fehler` with no rows shows the
    /// error state with a retry; a page that renders only `reihen` shows nothing at all.
    #[serde(rename = "zustand")]
    pub load: &'static str,
    /// Why the page is disrupted: `offline`, `server`, `abgelehnt`, `verwehrt` or `unlesbar`; absent while it is not.
    #[serde(rename = "ausfall", skip_serializing_if = "Option::is_none")]
    pub failure: Option<&'static str>,
}

/// The shared [`Load`] of one finished Home answer, as the two words of [`LegacyHome::load`] and
/// [`LegacyHome::failure`]. The decision lives in [`Load::from_facts`]; this only names the result for Kotlin.
#[must_use]
pub fn home_load(
    disrupted: bool,
    failure: Option<swiftly_net::ErrorTopic>,
    has_rows: bool,
) -> (&'static str, Option<&'static str>) {
    let failure = disrupted.then(|| failure.map_or(LoadFailure::Offline, LoadFailure::from_topic));
    match Load::from_facts(false, has_rows, failure) {
        Load::Offline => ("offline", Some("offline")),
        Load::Failed(FailKind::Server) => ("fehler", Some("server")),
        Load::Failed(FailKind::Denied) => ("fehler", Some("abgelehnt")),
        Load::Failed(FailKind::Forbidden) => ("fehler", Some("verwehrt")),
        Load::Failed(FailKind::Unreadable) => ("fehler", Some("unlesbar")),
        Load::Empty => ("leer", None),
        Load::Idle | Load::Loading | Load::Refreshing | Load::Loaded => ("inhalt", None),
    }
}

/// `Kern.tile(_:newAccess:withMark:_:)`.
pub fn legacy_tile(
    item: &Item,
    new_access: bool,
    with_mark: bool,
    addresses: &ImageAddress,
    words: &Words,
    text: &TitleText,
) -> LegacyTile {
    let (mark, count) = if with_mark {
        match tile_mark(
            item.type_.as_deref(),
            item.child_count,
            item.user_data.as_ref().and_then(|d| d.played),
            item.user_data.as_ref().and_then(|d| d.unplayed_item_count),
        ) {
            Some(TileMark::Watched) => (Some("gesehen".to_owned()), 0),
            Some(TileMark::Opened(n)) => (Some("offen".to_owned()), n),
            Some(TileMark::Seasons(n)) => (Some("staffeln".to_owned()), n),
            None => (None, 0),
        }
    } else {
        (None, 0)
    };
    let runtime = item.runtime_seconds();
    let mut details: Vec<String> = Vec::new();
    if item.kind() == ItemKind::Episode
        && let Some(code) = item.episode_code_with(words)
    {
        details.push(code);
    }
    if let Some(year) = item.production_year {
        details.push(year.to_string());
    }
    if let Some(line) = text.runtime_line(runtime) {
        details.push(line);
    }
    let episode = item.kind() == ItemKind::Episode;
    LegacyTile {
        id: item.id.clone(),
        row_key: item.id.clone(),
        name: item
            .series_name
            .clone()
            .unwrap_or_else(|| item.name.clone()),
        kind: item.type_.clone().unwrap_or_default(),
        subline: if new_access {
            item.new_arrivals_row_with(words)
        } else {
            item.episode_code_with(words)
        },
        poster: ImageSelection::portrait(item, addresses, 480).map(|u| u.to_string()),
        landscape: ImageSelection::landscape(item, addresses, 600).map(|l| l.url.to_string()),
        progress: item.watched_share(),
        mark,
        mark_count: count,
        details_row: (!details.is_empty()).then(|| details.join(" · ")),
        remaining_time: text.remaining(item),
        continue_watching_row: words.continue_row(item, context_line(item, text)),
        watched: item.is_watched(),
        episode_name: episode.then(|| item.name.clone()),
        runtime_seconds: runtime,
        position_seconds: resume_from(item),
        rating: item.community_rating,
        sharing: item.official_rating.clone(),
        description: item.overview.clone(),
        backdrop: backdrop(item, addresses),
    }
}

/// `Item.contextLine` for a movie: the year (the row builder only reads it for movies).
fn context_line(item: &Item, _text: &TitleText) -> Option<String> {
    item.production_year.map(|y| y.to_string())
}

/// `Kern.backdrop(_:episode:addresses:)` with no episode.
fn backdrop(item: &Item, addresses: &ImageAddress) -> Option<String> {
    ImageSelection::landscape(item, addresses, 1600)
        .map(|l| l.url)
        .or_else(|| ImageSelection::header_with_fallback(item, None, addresses, 1200))
        .map(|u| u.to_string())
}

/// The picture each tile shows is the head picture of the page it opens, in frame 1 (`crate::seed`): one per tile, the
/// kind the rail draws (a landscape rail the backdrop, the others the poster).
fn note_pictures(items: &[Item], tiles: &[LegacyTile], landscape: bool) {
    for (item, tile) in items.iter().zip(tiles) {
        let image = if landscape {
            tile.landscape.clone().map(|address| ImageRef {
                address,
                kind: ImageKind::Backdrop,
                wanted_width: 600,
                wanted_height: 338,
            })
        } else {
            tile.poster.clone().map(|address| ImageRef {
                address,
                kind: ImageKind::Poster,
                wanted_width: 320,
                wanted_height: 480,
            })
        };
        let Some(image) = image else { continue };
        crate::seed::note_tile_image(&item.id, &image);
        if let (Some(series), ImageKind::Poster) = (&item.series_id, image.kind) {
            crate::seed::note_tile_image(series, &image);
        }
    }
}

async fn home_with(
    client: &impl HomePageSource,
    addresses: &ImageAddresses,
    args: &LegacyHomeArgs,
    host: &Host,
) -> (LegacyHome, Vec<Item>) {
    let mut shown: Vec<Item> = Vec::new();
    let words = Words::new(host.locale.clone());
    let text = TitleText::new(host.locale.clone());
    // With nothing switched off nothing is asked extra; else the libraries are asked once for the scope.
    let scope = if args.libraries_off.is_empty() {
        swiftly_library::LibraryScope::All
    } else {
        match client.libraries().await {
            Some(all) => swiftly_library::LibraryScope::from_off(&all, &args.libraries_off),
            None => swiftly_library::LibraryScope::All,
        }
    };
    let mut choice: Vec<_> = StartLibraries::read(Some(&args.libraries))
        .into_iter()
        .filter(|l| scope.shows(&l.id))
        .collect();
    let library_rails = async {
        if choice.is_empty() {
            Vec::new()
        } else {
            HomeLoader::library_rails_resolved(client, &mut choice).await
        }
    };
    let none_if_empty = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let mut wish = LoadRequest::new(args.disconnected)
        .film_library(none_if_empty(&args.film_library).as_deref())
        .series_library(none_if_empty(&args.series_library).as_deref());
    wish.genres = args.genre_rows_wanted();
    wish.next_up = swiftly_library::home_state::HomePrefs {
        next_up_skip_rewatched: args.next_up_skip_rewatched,
        next_up_max_days: args.next_up_max_days,
        ..swiftly_library::home_state::HomePrefs::default()
    }
    .next_up_options(host.clock.now());
    // Both at once; when the server did not answer the main rows, the library rows (one request after another, each waiting
    // out the timeout) are dropped, so the page can say "no answer" instead of loading on.
    let (library_state, state) = {
        let main = HomeLoader::load_scoped(client, &wish, &scope);
        futures_util::pin_mut!(library_rails, main);
        match futures_util::future::select(library_rails, main).await {
            futures_util::future::Either::Left((rows, main)) => (rows, main.await),
            futures_util::future::Either::Right((state, _)) if state.unanswered => {
                (Vec::new(), state)
            }
            futures_util::future::Either::Right((state, rows)) => (rows.await, state),
        }
    };

    // After the answers: only now it is decided where a Plex server is asked.
    let addresses = &addresses.now();
    let hidden: std::collections::HashSet<String> = args.from.iter().cloned().collect();
    let mut rails: Vec<LegacyRail> = Vec::new();
    // One row: the resume items, then the next episodes of the other series; the Next Up row is then empty, unless
    // the Continue Watching row is hidden (the next episodes must not vanish with it).
    let merged = args.one_row && !hidden.contains(StartRail::ContinueWatching.raw_value());
    let merged_row: Option<Vec<Item>> = merged.then(|| {
        swiftly_library::ListRules::one_row(
            state.continue_watching.as_deref().unwrap_or_default(),
            state.next_episode.as_deref().unwrap_or_default(),
        )
    });
    for rail in StartRailsEpisode::visible(&args.stored, &hidden, args.disconnected) {
        let (landscape, new, mark, items) = match rail {
            StartRail::ContinueWatching if merged => (true, false, false, &merged_row),
            StartRail::NextEpisode if merged => (false, false, false, &None),
            StartRail::ContinueWatching => (true, false, false, &state.continue_watching),
            StartRail::NextEpisode => (false, false, false, &state.next_episode),
            StartRail::NewArrivals => (false, true, true, &state.recent),
            StartRail::NewMovies => (false, true, true, &state.new_movies),
            StartRail::NewSeries => (false, true, true, &state.new_series),
        };
        // The new anime row follows the new series row (same switch, same library jump), hidden when empty.
        let mut entries = vec![(rail.raw_value(), rail.rails_title(), items)];
        if rail == StartRail::NewSeries {
            entries.push((ANIME_RAIL, ANIME_TITLE, &state.new_anime));
        }
        for (id, title_key, items) in entries {
            let Some(items) = items.as_ref().filter(|i| !i.is_empty()) else {
                continue;
            };
            let jump = rail.library_jump();
            let mut tiles: Vec<LegacyTile> = items
                .iter()
                .map(|i| legacy_tile(i, new, mark, addresses, &words, &text))
                .collect();
            if rail == StartRail::ContinueWatching {
                // A film whose time left is unknown still says its year, like the home tile of the VM (`build_tile`: the year
                // is the subtitle of everything but an episode); an episode keeps its code in `subline`.
                for (tile, item) in tiles.iter_mut().zip(items.iter()) {
                    if item.kind() != ItemKind::Episode && tile.continue_watching_row.is_none() {
                        tile.continue_watching_row = context_line(item, &text);
                    }
                }
            }
            note_pictures(items, &tiles, landscape);
            shown.extend(items.iter().cloned());
            rails.push(LegacyRail {
                id: id.to_owned(),
                title_key: Some(title_key.to_owned()),
                name: None,
                landscape,
                tiles,
                library: None,
                collection: false,
                jump_art: jump.map(|j| j.art.to_owned()),
                jump_sorting: jump.map(|j| j.sorting.raw_value().to_owned()),
            });
        }
    }
    for w in &choice {
        let Some(r) = library_state.iter().find(|r| r.id == w.id) else {
            continue;
        };
        rails.push(LegacyRail {
            id: format!("library:{}", w.id),
            title_key: None,
            name: Some(r.name.clone()),
            landscape: false,
            tiles: {
                let tiles: Vec<LegacyTile> = r
                    .items
                    .iter()
                    .map(|i| legacy_tile(i, false, true, addresses, &words, &text))
                    .collect();
                note_pictures(&r.items, &tiles, false);
                shown.extend(r.items.iter().cloned());
                tiles
            },
            library: Some(w.id.clone()),
            collection: w.collection,
            jump_art: None,
            jump_sorting: None,
        });
    }
    for g in &state.genre_rails {
        rails.push(LegacyRail {
            id: String::new(),
            title_key: None,
            name: Some(g.name.clone()),
            landscape: false,
            tiles: {
                let tiles: Vec<LegacyTile> = g
                    .items
                    .iter()
                    .map(|i| legacy_tile(i, false, true, addresses, &words, &text))
                    .collect();
                note_pictures(&g.items, &tiles, false);
                shown.extend(g.items.iter().cloned());
                tiles
            },
            library: None,
            collection: false,
            jump_art: None,
            jump_sorting: None,
        });
    }
    // No connection: the downloaded titles come first, they are the ones that play now (`HomeVm::set_downloaded`).
    if state.disrupted {
        let downloaded: Vec<Item> = args
            .downloaded
            .iter()
            .filter_map(|j| serde_json::from_str::<Item>(j).ok())
            .collect();
        if !downloaded.is_empty() {
            rails.insert(
                0,
                LegacyRail {
                    id: crate::home::DOWNLOADED_RAIL.to_owned(),
                    // l10n:keep (rail title key: the host translates it)
                    title_key: Some("Geladen".to_owned()),
                    name: None,
                    landscape: false,
                    tiles: downloaded
                        .iter()
                        .map(|i| legacy_tile(i, false, false, addresses, &words, &text))
                        .collect(),
                    library: None,
                    collection: false,
                    jump_art: None,
                    jump_sorting: None,
                },
            );
        }
    }
    for rail in &mut rails {
        let keys =
            crate::legacy_library::unique_keys(rail.tiles.iter().map(|t| t.id.clone()).collect());
        for (tile, key) in rail.tiles.iter_mut().zip(keys) {
            tile.row_key = key;
        }
    }
    let (load, failure) = home_load(
        state.disrupted,
        state.failure,
        rails.iter().any(|r| !r.tiles.is_empty()),
    );
    (
        LegacyHome {
            rails,
            disrupted: state.disrupted,
            load,
            failure,
        },
        shown,
    )
}

/// `Kern.home` for one account, as the JSON string the Compose code parses.
pub async fn legacy_home_json<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
    args: &LegacyHomeArgs,
) -> Result<String, ErrorKind> {
    let source = build_source(transport, host, account)?;
    let (home, shown) = match &source {
        Source::Jellyfin(c) => {
            let a = source
                .image_addresses()
                .ok_or(ErrorKind::NotAuthenticated)?;
            home_with(&**c, &a, args, host).await
        }
        Source::Engine(_, e) => {
            let a = source
                .image_addresses()
                .ok_or(ErrorKind::NotAuthenticated)?;
            home_with(&**e, &a, args, host).await
        }
        Source::Plex(c) => {
            let a = source
                .image_addresses()
                .ok_or(ErrorKind::NotAuthenticated)?;
            home_with(&**c, &a, args, host).await
        }
    };
    // What the rows said of their titles seeds the page a tile opens (text, chips, picture marks), and the series the rows
    // show are asked ahead (seasons, state, first episodes), as the Home view model does. Not what a page without a
    // server shows.
    if !home.disrupted
        && let Some(cache) = host.cache.as_ref()
    {
        let ticket = cache.ticket(&crate::cache::ViewCache::scope(account));
        cache.note_tiles(&ticket, &shown);
        crate::series::warm(transport, host, account, &shown);
        crate::proof_mark::warm(transport, host, account, &shown);
    }
    serde_json::to_string(&home).map_err(|e| ErrorKind::Decoding(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_net::ErrorTopic;

    #[test]
    fn a_tv_with_genre_chips_on_gets_genre_rows_and_no_chips() {
        let genres = vec!["Drama".to_owned(), "Komödie".to_owned()];
        let tv = LegacyHomeArgs {
            as_chips: true,
            tv: true,
            genres: genres.clone(),
            ..LegacyHomeArgs::default()
        };
        assert!(!tv.chips_shown());
        assert_eq!(tv.genre_rows_wanted(), Some(genres.clone()));
        // A phone with the same stored choice keeps its chips and asks for no genre rows.
        let phone = LegacyHomeArgs {
            tv: false,
            ..tv.clone()
        };
        assert!(phone.chips_shown());
        assert_eq!(phone.genre_rows_wanted(), None);
        // Rows chosen: rows everywhere.
        let rows = LegacyHomeArgs {
            as_chips: false,
            ..phone
        };
        assert_eq!(rows.genre_rows_wanted(), Some(genres));
    }

    #[test]
    fn an_unreachable_server_with_no_rows_is_offline_and_a_refused_one_is_an_error() {
        assert_eq!(home_load(true, None, false), ("offline", Some("offline")));
        assert_eq!(
            home_load(true, Some(ErrorTopic::Network), false),
            ("offline", Some("offline"))
        );
        assert_eq!(
            home_load(true, Some(ErrorTopic::Auth), false),
            ("fehler", Some("abgelehnt"))
        );
        assert_eq!(
            home_load(true, Some(ErrorTopic::Server), false),
            ("fehler", Some("server"))
        );
        assert_eq!(
            home_load(true, Some(ErrorTopic::Decode), false),
            ("fehler", Some("unlesbar"))
        );
    }

    #[test]
    fn an_answer_is_content_or_empty_never_an_error() {
        assert_eq!(home_load(false, None, true), ("inhalt", None));
        assert_eq!(home_load(false, None, false), ("leer", None));
    }

    #[test]
    fn the_json_carries_the_state_next_to_the_old_flag() {
        let home = LegacyHome {
            rails: Vec::new(),
            disrupted: true,
            load: "offline",
            failure: Some("offline"),
        };
        let json: serde_json::Value = serde_json::to_value(&home).unwrap();
        assert_eq!(json["gestoert"], true);
        assert_eq!(json["zustand"], "offline");
        assert_eq!(json["ausfall"], "offline");
        let ok = LegacyHome {
            rails: Vec::new(),
            disrupted: false,
            load: "leer",
            failure: None,
        };
        let json = serde_json::to_value(&ok).unwrap();
        assert!(json.get("ausfall").is_none());
    }
}
