//! Plex through the search and library view models: the hub search with its groups, and the
//! watched and watchlist toggles (scrobble and rating) against a scripted Plex server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::script::{GateSleeper, Script, host, wait_for};
use swiftly_library::{MemoryKeyValue, ShelfSource};
use swiftly_plex::{PlexClient, PlexIdentity};
use swiftly_vm::{
    LibraryIntent, LibrarySpec, LibraryVm, SearchIntent, SearchKind, SearchStatus, SearchVm, Shared,
};

fn plex(net: &Arc<Script>) -> Arc<PlexClient<Shared<Script>>> {
    let identity = PlexIdentity::new("client-1", "1.0", "macOS", "Mac", "Test");
    Arc::new(PlexClient::new(
        "https://plex.example.test".parse().unwrap(),
        "TOKEN",
        identity,
        Arc::new(Shared(net.clone())),
    ))
}

fn open_gate() -> Arc<common::Gate> {
    let gate = Arc::new(common::Gate::default());
    gate.open();
    gate
}

fn server() -> Arc<Script> {
    Script::new(|r| {
        if r.url.path().ends_with("/hubs/search") {
            return Some(
                serde_json::json!({"MediaContainer": {"Hub": [
                    {"type": "movie", "Metadata": [
                        {"ratingKey": "10", "type": "movie", "title": "Dark Plex", "year": 2020}]},
                    {"type": "show", "Metadata": [
                        {"ratingKey": "11", "type": "show", "title": "Dark Show"}]},
                    {"type": "artist", "Metadata": [
                        {"ratingKey": "12", "type": "artist", "title": "Dark Band"}]}
                ]}})
                .to_string(),
            );
        }
        if r.url.path() == "/library/metadata/10" {
            return Some(
                serde_json::json!({"MediaContainer": {"Metadata": [
                    {"ratingKey": "10", "type": "movie", "title": "Dark Plex",
                     "guid": "plex://movie/5d776b59ad5437001f79c6f8"}]}})
                .to_string(),
            );
        }
        Some("{}".into())
    })
}

#[test]
fn plex_search_groups_movies_and_series_only() {
    let net = server();
    let vm = SearchVm::new(
        net.clone(),
        host(),
        Arc::new(GateSleeper(open_gate())),
        Arc::new(MemoryKeyValue::new()),
        None,
    )
    .unwrap();
    assert_eq!(vm.status().status, SearchStatus::SignedOut);
    vm.set_plex(Some(plex(&net)));
    assert_eq!(vm.status().status, SearchStatus::Idle);
    vm.send(SearchIntent::Pick {
        term: "dark".into(),
    });
    wait_for("done", || vm.status().status == SearchStatus::Done);
    let kinds: Vec<_> = vm.results().groups.iter().map(|g| g.kind).collect();
    assert_eq!(kinds, [SearchKind::Series, SearchKind::Movies]);
    assert_eq!(vm.results().groups[1].tiles[0].title, "Dark Plex");
}

#[test]
fn plex_toggles_scrobble_and_the_plex_watchlist() {
    let net = server();
    let vm = LibraryVm::new(
        net.clone(),
        host(),
        Arc::new(MemoryKeyValue::new()),
        LibrarySpec {
            source: ShelfSource::new(Some("lib1"), Some("movies"), false, &[]),
            genre: None,
            remember_name: None,
        },
        None,
    )
    .unwrap();
    vm.set_plex(Some(plex(&net)));
    vm.send(LibraryIntent::SetWatched {
        id: "10".into(),
        on: true,
    });
    vm.send(LibraryIntent::SetWatchlist {
        id: "10".into(),
        on: true,
    });
    wait_for("calls", || {
        net.count("/:/scrobble") == 1 && net.count("/actions/addToWatchlist") == 1
    });
    // Merken never writes a rating.
    assert_eq!(net.count("/:/rate"), 0);
    let add = net
        .seen
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.url.path() == "/actions/addToWatchlist")
        .cloned()
        .expect("the add call");
    assert_eq!(add.method, swiftly_net::Method::Put);
    assert_eq!(add.url.host_str(), Some("discover.provider.plex.tv"));
    assert_eq!(add.url.query(), Some("ratingKey=5d776b59ad5437001f79c6f8"));
    // This client has no account block, so plex.tv gets the token it has (the account token is
    // covered in swiftly-plex tests/watchlist.rs).
    assert_eq!(add.header("X-Plex-Token"), Some("TOKEN"));
    // Un-Merken goes through the same path and removes it.
    vm.send(LibraryIntent::SetWatchlist {
        id: "10".into(),
        on: false,
    });
    wait_for("remove", || net.count("/actions/removeFromWatchlist") == 1);
    assert_eq!(net.count("/:/rate"), 0);
}

// ---- a Plex account from the AccountRef: library paging and the detail page ----

use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_jellyfin::ServerKind;
use swiftly_library::library_filter::Sorting;
use swiftly_library::{LibraryFilter, ShelfSource as Source};
use swiftly_model::Item;
use swiftly_vm::{
    AccountRef, DetailIntent, DetailVm, HomeIntent, HomeVm, Host, LibraryStatus, PlayAction,
    RailKind, Status, ViewCache, plex_client_for,
};

const SECTIONS: &str = include_str!("../../../swiftly-plex/tests/fixtures/sections.json");
const MOVIE: &str = include_str!("../../../swiftly-plex/tests/fixtures/movie.json");

fn plex_account() -> AccountRef {
    AccountRef {
        base_url: "https://plex.example.test".into(),
        user_id: "u1".into(),
        token: "TOKEN".into(),
        server_kind: ServerKind::Plex,
        device_id: "dev-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

fn param(net: &Script, path: &str, name: &str) -> Vec<String> {
    net.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with(path))
        .filter_map(|r| {
            common::script::param(r, name).or_else(|| {
                r.headers
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
            })
        })
        .collect()
}

/// A library of 130 entries, cut as the request asks. The second entry has no ratingKey.
fn library_page(r: &swiftly_net::HttpRequest) -> String {
    let ask = |name: &str| r.header(name).and_then(|v| v.parse::<usize>().ok());
    let since = ask("X-Plex-Container-Start").unwrap_or(0);
    let count = ask("X-Plex-Container-Size").unwrap_or(LIBRARY_TOTAL);
    let entries: Vec<_> = (since..(since + count).min(LIBRARY_TOTAL))
        .map(|i| match i {
            0 => serde_json::json!({"ratingKey": "10", "type": "movie", "title": "One",
                "thumb": "/library/metadata/10/thumb/1"}),
            1 => serde_json::json!({"type": "movie", "title": "Broken"}),
            2 => serde_json::json!({"ratingKey": "11", "type": "show", "title": "Two"}),
            _ => serde_json::json!({"ratingKey": (100 + i).to_string(), "type": "movie",
                "title": format!("Title {i}")}),
        })
        .collect();
    serde_json::json!({"MediaContainer": {"size": entries.len(), "totalSize": LIBRARY_TOTAL,
        "offset": since, "Metadata": entries}})
    .to_string()
}

const LIBRARY_TOTAL: usize = 130;

fn library_server() -> Arc<Script> {
    Script::new(|r| {
        let path = r.url.path();
        if path.ends_with("/library/sections") {
            Some(SECTIONS.into())
        } else if path.ends_with("/all") {
            Some(library_page(r))
        } else {
            Some(r#"{"MediaContainer":{"size":0}}"#.into())
        }
    })
}

#[test]
fn the_client_is_built_from_a_plex_account_only() {
    let net = library_server();
    let host = host();
    assert!(
        plex_client_for(&net, &host, &plex_account())
            .unwrap()
            .is_some()
    );
    let mut jelly = plex_account();
    jelly.server_kind = ServerKind::Jellyfin;
    assert!(plex_client_for(&net, &host, &jelly).unwrap().is_none());
    let mut bad = plex_account();
    bad.base_url = "not an address".into();
    assert!(plex_client_for(&net, &host, &bad).is_err());
}

#[test]
fn a_plex_library_loads_sorts_filters_and_pages() {
    let net = library_server();
    let vm = LibraryVm::new(
        net.clone(),
        host(),
        Arc::new(MemoryKeyValue::new()),
        LibrarySpec {
            source: Source::new(Some("1"), Some("movies"), false, &[]),
            genre: None,
            remember_name: None,
        },
        Some(plex_account()),
    )
    .unwrap();
    vm.send(LibraryIntent::SetSorting {
        sorting: Sorting::Latest,
    });
    wait_for("ready", || vm.status().status == LibraryStatus::Ready);
    // The entry without a ratingKey is dropped; the others are Plex poster tiles.
    let titles: Vec<_> = vm.grid().tiles.iter().map(|t| t.title.clone()).collect();
    assert_eq!(titles.len(), 59);
    assert_eq!(titles[..3], ["One", "Two", "Title 3"]);
    assert_eq!(vm.grid().total, 130);
    assert!(vm.status().more_available);
    assert!(
        vm.grid().tiles[0]
            .image
            .as_ref()
            .is_some_and(|i| i.address.contains("plex.example.test"))
    );
    assert_eq!(param(&net, "/all", "sort"), ["addedAt:desc"]);
    assert_eq!(param(&net, "/all", "X-Plex-Container-Start"), ["0"]);

    vm.send(LibraryIntent::LoadMore);
    wait_for("second page", || net.count("/all") == 2);
    // The next page starts after the titles shown (the dropped entry is not counted). The one that comes again for it stands once.
    assert_eq!(param(&net, "/all", "X-Plex-Container-Start")[1], "59");
    wait_for("its titles", || vm.grid().tiles.len() == 118);

    vm.send(LibraryIntent::SetFilter {
        filter: LibraryFilter::Unwatched,
    });
    wait_for("filtered", || net.count("/all") == 3);
    assert_eq!(param(&net, "/all", "unwatched").last().unwrap(), "1");
}

fn detail_server() -> Arc<Script> {
    Script::new(|r| {
        let path = r.url.path();
        if path.ends_with("/library/metadata/1") {
            Some(MOVIE.into())
        } else {
            Some(r#"{"MediaContainer":{"size":0}}"#.into())
        }
    })
}

fn entry() -> Item {
    serde_json::from_value(serde_json::json!({"Id": "1", "Name": "Testfilm", "Type": "Movie"}))
        .unwrap()
}

#[test]
fn a_plex_detail_page_has_the_plan_and_the_proof_row() {
    let net = detail_server();
    let vm = DetailVm::new(net.clone(), host(), entry(), Some(plex_account())).unwrap();
    assert!(!vm.actions().proof.visible);
    vm.send(DetailIntent::Load);
    wait_for("plan", || vm.actions().proof.visible && vm.bottom().ready);
    let plan = vm.plan().expect("plan");
    assert!(plan.is_lossless(), "Plex plays the file directly");
    assert!(vm.actions().proof.direct_play);
    assert!(vm.bottom().file.is_some());
    // Plex keeps no list of who watched a title.
    assert!(vm.bottom().watchers.is_empty());
    assert!(vm.hero().image.is_some());
    assert!(matches!(vm.play(None), PlayAction::Start { .. }));

    vm.send(DetailIntent::SetWatched { on: true });
    wait_for("scrobble", || net.count("/:/scrobble") == 1);
}

// ---- the Plex start page ----

#[test]
fn plex_start_page_fills_the_rails_from_the_plex_client() {
    let net = Script::new(|r| {
        let p = r.url.path();
        if p.ends_with("/hubs/continueWatching/items") || p.ends_with("/library/onDeck") {
            // A row needs three titles, so the page carries a third one.
            return Some(
                r#"{"MediaContainer":{"size":4,"Metadata":[
                {"ratingKey":"10","type":"movie","title":"One","year":2001},
                {"type":"movie","title":"Broken"},
                {"ratingKey":"11","type":"show","title":"Two","year":"2002"},
                {"ratingKey":"12","type":"movie","title":"Three","year":2003}]}}"#
                    .into(),
            );
        }
        if p.ends_with("/library/sections") {
            return Some(SECTIONS.into());
        }
        if p.contains("/recentlyAdded") {
            // From twelve titles on the server is not "small": the rows stay separate.
            let many: Vec<String> = (20..32)
                .map(|n| format!(r#"{{"ratingKey":"{n}","type":"movie","title":"Neu {n}"}}"#))
                .collect();
            return Some(format!(
                r#"{{"MediaContainer":{{"size":12,"Metadata":[{}]}}}}"#,
                many.join(",")
            ));
        }
        Some("{}".into())
    });
    let vm = HomeVm::new(
        net.clone(),
        host(),
        swiftly_vm::HomePrefs::default(),
        Some(AccountRef {
            server_kind: ServerKind::Plex,
            ..plex_account()
        }),
    )
    .unwrap();
    vm.send(HomeIntent::Load);
    wait_for("ready", || {
        let s = vm.status();
        s.status == Status::Ready && !s.preview && !s.refreshing
    });
    let rails = vm.rails();
    let resume = &rails.rails[0];
    assert_eq!(resume.kind, RailKind::ContinueWatching);
    // The broken entry without a rating key is dropped by the mapper, as in Swift.
    assert_eq!(resume.ids, ["10", "11", "12"]);
    assert_eq!(resume.tiles[0].title, "One");
    assert!(net.count("/hubs/continueWatching/items") >= 1);
    assert!(net.count("/library/onDeck") >= 1);
    assert_eq!(net.count("/UserItems/Resume"), 0);
}

// ---- Plex series page and the detail page's collection rails and cast photos ----

use swiftly_vm::{EpisodesStatus, SeriesIntent, SeriesSpec, SeriesVm};

fn series_server() -> Arc<Script> {
    Script::new(|r| {
        let p = r.url.path();
        let metas = |list: serde_json::Value| {
            Some(serde_json::json!({"MediaContainer": {"Metadata": list}}).to_string())
        };
        if p.ends_with("/library/metadata/3") {
            return Some(include_str!("../../../swiftly-plex/tests/fixtures/show.json").into());
        }
        if p.ends_with("/library/metadata/3/children") {
            return metas(serde_json::json!([
                {"ratingKey": "31", "type": "season", "title": "Staffel 1", "index": 1,
                 "parentRatingKey": "3"},
                {"ratingKey": "32", "type": "season", "title": "Staffel 2", "index": 2,
                 "parentRatingKey": "3"}]));
        }
        if p.ends_with("/library/metadata/3/allLeaves") {
            return metas(serde_json::json!([
                {"ratingKey": "311", "type": "episode", "title": "Pilot", "index": 1,
                 "parentIndex": 1, "grandparentRatingKey": "3", "viewCount": 1},
                {"ratingKey": "321", "type": "episode", "title": "Back", "index": 1,
                 "parentIndex": 2, "grandparentRatingKey": "3"}]));
        }
        if p.ends_with("/library/metadata/32/children") {
            return metas(serde_json::json!([
                {"ratingKey": "321", "type": "episode", "title": "Back", "index": 1,
                 "parentIndex": 2, "grandparentRatingKey": "3"}]));
        }
        Some(r#"{"MediaContainer":{"size":0}}"#.into())
    })
}

#[test]
fn a_plex_series_page_has_seasons_episodes_and_the_next_episode() {
    let net = series_server();
    let series: Item = serde_json::from_value(
        serde_json::json!({"Id": "3", "Name": "Test Show", "Type": "Series"}),
    )
    .unwrap();
    let vm = SeriesVm::new(
        net.clone(),
        host(),
        series,
        SeriesSpec::default(),
        Some(plex_account()),
    )
    .unwrap();
    vm.send(SeriesIntent::Load);
    wait_for("page", || {
        vm.button().label_ready && vm.episodes().status == EpisodesStatus::Ready
    });
    assert_eq!(vm.seasons().seasons.len(), 2);
    // Season 1 is watched, so the viewer is in season 2 at its first episode.
    assert_eq!(vm.seasons().selected.as_deref(), Some("32"));
    assert_eq!(vm.episodes().rows.len(), 1);
    assert_eq!(vm.button().next_episode.as_deref(), Some("321"));
    assert!(vm.button().enabled);
    assert_eq!(net.count("/UserItems"), 0);

    vm.send(SeriesIntent::SetWatched { on: true });
    wait_for("scrobble", || net.count("/:/scrobble") == 1);
}

/// A Plex server with one section, one collection (two titles) and the movie of `entry()`.
fn collections_server() -> Arc<Script> {
    Script::new(|r| {
        let p = r.url.path();
        let metas = |list: serde_json::Value| {
            Some(serde_json::json!({"MediaContainer": {"Metadata": list}}).to_string())
        };
        if p.ends_with("/library/metadata/1") {
            return Some(MOVIE.into());
        }
        if p.ends_with("/library/sections") {
            return Some(SECTIONS.into());
        }
        if p.ends_with("/library/sections/1/collections") {
            return metas(serde_json::json!([
                {"ratingKey": "50", "type": "collection", "title": "Saga"}]));
        }
        if p.ends_with("/library/collections/50/children") {
            return metas(serde_json::json!([
                {"ratingKey": "1", "type": "movie", "title": "Testfilm"},
                {"ratingKey": "2", "type": "movie", "title": "Teil zwei"}]));
        }
        Some(r#"{"MediaContainer":{"size":0}}"#.into())
    })
}

#[test]
fn a_plex_detail_page_has_collection_rails_and_cast_photos() {
    let net = collections_server();
    let vm = DetailVm::new(net.clone(), host(), entry(), Some(plex_account())).unwrap();
    vm.send(DetailIntent::Load);
    wait_for("bottom", || vm.bottom().ready);
    let bottom = vm.bottom();
    assert_eq!(bottom.collections.len(), 1);
    assert_eq!(bottom.collections[0].title, "Saga");
    let ids: Vec<_> = bottom.collections[0]
        .tiles
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(ids, ["2"], "the title itself is left out");
    let ann = bottom
        .cast
        .iter()
        .find(|c| c.name == "Ann Actor")
        .expect("cast");
    assert_eq!(
        ann.image.as_ref().map(|i| i.address.as_str()),
        Some("https://metadata-static.plex.tv/a.jpg")
    );
}

/// The memory of what a Plex account offers belongs to the account like every other thing kept for it: signing out
/// (`drop_account`) forgets it, so the next page asks the server again.
#[test]
fn signing_out_of_a_plex_account_makes_the_next_page_ask_for_the_collections_again() {
    let net = collections_server();
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let app = Host {
        cache: Some(cache.clone()),
        ..host()
    };
    let account = AccountRef {
        base_url: "https://plex-sign-out.example.test".into(),
        ..plex_account()
    };
    let asked = || net.count("/library/sections/1/collections");
    let first = DetailVm::new(net.clone(), app.clone(), entry(), Some(account.clone())).unwrap();
    first.send(DetailIntent::Load);
    wait_for("the first page", || first.bottom().ready);
    assert_eq!(first.bottom().collections.len(), 1);
    drop(first);
    let before = asked();
    assert!(before > 0);

    cache.drop_account(&account);

    let second = DetailVm::new(net.clone(), app, entry(), Some(account)).unwrap();
    second.send(DetailIntent::Load);
    wait_for("the second page", || second.bottom().ready);
    assert!(
        asked() > before,
        "the page after the sign-out drew from what the signed-out account had offered"
    );
}
