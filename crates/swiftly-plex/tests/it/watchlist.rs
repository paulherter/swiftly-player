#![allow(clippy::expect_used, clippy::unwrap_used)]
//! "Merken" on a Plex account is Plex's own Watchlist (plex.tv discover provider), never a star
//! rating. The fake plex.tv answers the way python-plexapi's `MyPlexAccount` expects
//! (plexapi/myplex.py:128-129 hosts, :978-1017 add/remove, :1020-1028 userState, :924-967 list).
use crate::common;

use std::sync::Arc;

use common::*;
use futures_executor::block_on;
use swiftly_jellyfin::{ItemsQuery, ServerKind, Session};
use swiftly_library::library_filter::{LibraryFilter, Sorting};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method};
use swiftly_playback::media_server::MediaServer;
use swiftly_plex::*;

const GUID_7: &str = "plex://movie/5d776b59ad5437001f79c6f8";
const GUID_8: &str = "plex://movie/5d776b59ad5437001f79c6f9";
const GUID_ELSEWHERE: &str = "plex://movie/5d776b59ad5437001f79c6ff";

fn movie(key: &str, guid: &str, rating: Option<u8>) -> String {
    let rating = rating
        .map(|r| format!(",\"userRating\":{r}"))
        .unwrap_or_default();
    format!(
        "{{\"ratingKey\":\"{key}\",\"type\":\"movie\",\"title\":\"Film {key}\",\"guid\":\"{guid}\"{rating}}}"
    )
}

fn container(entries: &[String]) -> String {
    format!(
        "{{\"MediaContainer\":{{\"size\":{n},\"totalSize\":{n},\"Metadata\":[{list}]}}}}",
        n = entries.len(),
        list = entries.join(",")
    )
}

/// Server `stub.test` + fake plex.tv. `on_list` are the guids the account's watchlist holds.
fn world(on_list: &'static [&'static str], tv_status: u16) -> Arc<Stub> {
    Stub::new(move |r| {
        let host = r.url.host_str().unwrap_or("");
        let path = r.url.path();
        if host == "discover.provider.plex.tv" || host == "metadata.provider.plex.tv" {
            if tv_status != 200 {
                return (tv_status, String::new());
            }
            if path == "/library/sections/watchlist/all" {
                let rows: Vec<String> = on_list
                    .iter()
                    .map(|g| movie(g.rsplit('/').next().unwrap(), g, None))
                    .collect();
                return (200, container(&rows));
            }
            if path.ends_with("/userState") {
                let key = path.split('/').nth(3).unwrap_or("");
                let on = on_list.iter().any(|g| g.ends_with(key));
                let body = if on {
                    "{\"MediaContainer\":{\"UserState\":[{\"watchlistedAt\":1700000000}]}}"
                } else {
                    "{\"MediaContainer\":{\"UserState\":[{}]}}"
                };
                return (200, body.into());
            }
            return (200, String::new());
        }
        match path {
            "/library/sections" => (200, SECTIONS.into()),
            "/library/sections/1/genre" => (
                200,
                "{\"MediaContainer\":{\"size\":2,\"Directory\":[{\"key\":\"5\",\"title\":\"Action\"},{\"key\":\"9\",\"title\":\"\u{c4}\"}]}}"
                    .into(),
            ),
            "/library/metadata/7" => (200, container(&[movie("7", GUID_7, Some(10))])),
            "/library/metadata/8" => (200, container(&[movie("8", GUID_8, None)])),
            "/library/sections/1/all" => {
                let guid = r
                    .url
                    .query_pairs()
                    .find(|(k, _)| k == "guid")
                    .map(|(_, v)| v.to_string());
                // A lookup asks for many guids at once, comma-joined (python-plexapi library.py:1102).
                match guid.as_deref() {
                    Some(list) => {
                        let rows: Vec<String> = list
                            .split(',')
                            .filter_map(|g| match g {
                                GUID_7 => Some(movie("7", GUID_7, None)),
                                GUID_8 => Some(movie("8", GUID_8, None)),
                                _ => None,
                            })
                            .collect();
                        (200, container(&rows))
                    }
                    None => match r.url.query_pairs().find(|(k, _)| k == "id") {
                        // Known ratingKeys, comma-joined (library.py:2808 "Rating Key" filter).
                        Some((_, ids)) => {
                            let rows: Vec<String> = ids
                                .split(',')
                                .filter_map(|k| match k {
                                    "7" => Some(movie("7", GUID_7, None)),
                                    "8" => Some(movie("8", GUID_8, None)),
                                    _ => None,
                                })
                                .collect();
                            (200, container(&rows))
                        }
                        None => (200, container(&[movie("7", GUID_7, Some(10))])),
                    },
                }
            }
            "/library/metadata/50" => (
                200,
                container(&[
                    "{\"ratingKey\":\"50\",\"type\":\"collection\",\"title\":\"Sammlung\"}"
                        .to_string(),
                ]),
            ),
            "/library/collections/50/children" => (
                200,
                container(&[movie("7", GUID_7, None), movie("9", GUID_ELSEWHERE, None)]),
            ),
            _ => (200, container(&[])),
        }
    })
}

fn client(stub: &Arc<Stub>) -> PlexClient<Stub> {
    let session = PlexAccountSession {
        session: Session {
            access_token: "SERVERTOKEN".into(),
            user_id: "42".into(),
            user_name: "Ann".into(),
            server_url: "http://stub.test:32400".into(),
            kind: ServerKind::Plex,
        },
        plex: Some(PlexSessionDetails::new("MACHINE1", "Home", "ACCOUNTTOKEN")),
    };
    PlexClient::from_session(&session, identity(), Arc::clone(stub), None).expect("client")
}

fn query(r: &HttpRequest, key: &str) -> Option<String> {
    r.url
        .query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.to_string())
}

#[test]
fn merken_puts_the_title_on_the_plex_watchlist_and_never_rates() {
    let stub = world(&[], 200);
    block_on(client(&stub).set_favorite("7", true)).expect("on");
    let adds = stub.on_host("discover.provider.plex.tv");
    assert_eq!(adds.len(), 1, "one call to the discover provider");
    assert_eq!(adds[0].method, Method::Put);
    assert_eq!(adds[0].url.path(), "/actions/addToWatchlist");
    assert_eq!(
        query(&adds[0], "ratingKey").as_deref(),
        Some("5d776b59ad5437001f79c6f8")
    );
    // The account token, not the server's token (python-plexapi myplex.py:244-246).
    assert_eq!(
        header(&adds[0], "X-Plex-Token").as_deref(),
        Some("ACCOUNTTOKEN")
    );
    assert!(
        stub.requests().iter().all(|r| r.url.path() != "/:/rate"),
        "never touches ratings"
    );
}

#[test]
fn un_merken_takes_it_off_the_watchlist_and_never_rates() {
    let stub = world(&[GUID_7], 200);
    block_on(client(&stub).set_favorite("7", false)).expect("off");
    let calls = stub.on_host("discover.provider.plex.tv");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].url.path(), "/actions/removeFromWatchlist");
    assert_eq!(
        query(&calls[0], "ratingKey").as_deref(),
        Some("5d776b59ad5437001f79c6f8")
    );
    assert!(stub.requests().iter().all(|r| r.url.path() != "/:/rate"));
}

#[test]
fn the_merkliste_is_the_account_watchlist_mapped_to_local_items() {
    // GUID_ELSEWHERE is on the watchlist but not on this server: not shown here.
    let stub = world(&[GUID_8, GUID_ELSEWHERE], 200);
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    let page = block_on(MediaServer::items(&client(&stub), &q)).expect("page");
    let ids: Vec<&str> = page.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["8"]);
    assert!(
        stub.requests()
            .iter()
            .all(|r| query(r, "userRating>>").is_none()),
        "no rating filter any more"
    );
    assert!(
        !stub.on_host("discover.provider.plex.tv").is_empty(),
        "asked the watchlist"
    );
}

#[test]
fn the_heart_follows_the_watchlist_not_the_star_rating() {
    // 7 is rated 10 but not on the watchlist: no heart. 8 is on the watchlist, not rated: heart.
    let stub = world(&[GUID_8], 200);
    let c = client(&stub);
    let rated = block_on(c.detail("7")).expect("detail");
    assert_eq!(
        rated.item.user_data.as_ref().and_then(|d| d.is_favorite),
        Some(false)
    );
    let listed = block_on(c.detail("8")).expect("detail");
    assert_eq!(
        listed.item.user_data.as_ref().and_then(|d| d.is_favorite),
        Some(true)
    );
}

#[test]
fn plex_tv_down_is_an_error_not_a_silent_success() {
    let stub = world(&[], 503);
    assert!(block_on(client(&stub).set_favorite("7", true)).is_err());
    // And the detail page still opens, without a heart.
    let detail = block_on(client(&stub).detail("7")).expect("detail opens");
    assert_eq!(
        detail.item.user_data.as_ref().and_then(|d| d.is_favorite),
        Some(false)
    );
}

fn ids_of(page: &swiftly_model::ItemsResponse) -> Vec<&str> {
    page.items.iter().map(|i| i.id.as_str()).collect()
}

#[test]
fn the_merkliste_keeps_sort_and_the_other_filters() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into(), "IsResumable".into()],
        is_watched: Some(false),
        person_ids: vec!["a".into()],
        sort_by: "SortName".into(),
        sort_order: "Descending".into(),
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    let page = block_on(MediaServer::items(&client(&stub), &q)).expect("page");
    assert_eq!(ids_of(&page), ["8", "7"], "sorted by name, descending");
    let lookups: Vec<HttpRequest> = stub
        .requests()
        .into_iter()
        .filter(|r| query(r, "guid").is_some())
        .collect();
    assert_eq!(lookups.len(), 1, "both titles in one lookup");
    for r in &lookups {
        assert_eq!(query(r, "inProgress").as_deref(), Some("1"));
        assert_eq!(query(r, "unwatched").as_deref(), Some("1"));
        assert_eq!(query(r, "actor").as_deref(), Some("a"));
    }
}

/// The title lookups the fake server saw in library 1 (`guid=` for unknown titles, `id=` for
/// ones the session already resolved).
fn lookups(stub: &Arc<Stub>) -> Vec<HttpRequest> {
    stub.requests()
        .into_iter()
        .filter(|r| r.url.path() == "/library/sections/1/all")
        .collect()
}

/// Asks twice: the first time every title is unknown (`guid=`), the second time the session has
/// resolved them (`id=`). Each lookup must carry `key=value`; both ids are asked for at once.
fn assert_lookups_carry(stub: &Arc<Stub>, key: &str, value: &str) {
    let all = lookups(stub);
    assert_eq!(all.len(), 2, "one batched lookup per round: {all:?}");
    assert_eq!(
        query(&all[0], "guid").as_deref(),
        Some(format!("{GUID_7},{GUID_8}").as_str()),
        "first round asks by guid"
    );
    assert_eq!(
        query(&all[1], "id").as_deref(),
        Some("7,8"),
        "second round asks by id"
    );
    for r in &all {
        assert_eq!(query(r, key).as_deref(), Some(value), "{r:?}");
    }
}

#[test]
fn a_collection_on_the_merkliste_lists_its_watchlist_titles() {
    let stub = world(&[GUID_7], 200);
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("50".into()),
        ..ItemsQuery::default()
    };
    let page = block_on(MediaServer::items(&client(&stub), &q)).expect("page");
    assert_eq!(ids_of(&page), ["7"]);
}

// Coverage the old rating tests had (remembered_items, set_watchlist, list(Watchlist)), now for the Watchlist.
#[test]
fn remembered_items_pages_sorts_and_fails_with_plex_tv() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let c = client(&stub);
    let first = block_on(MediaServer::remembered_items(
        &c,
        &["Movie".into()],
        "DateCreated",
        "Descending",
        0,
        1,
    ))
    .expect("page");
    assert_eq!((first.items.len(), first.total_record_count), (1, 2));
    let second = block_on(MediaServer::remembered_items(
        &c,
        &["Movie".into()],
        "SortName",
        "Ascending",
        1,
        5,
    ))
    .expect("page");
    assert_eq!(ids_of(&second), ["8"]);
    assert!(
        stub.requests()
            .iter()
            .any(|r| query(r, "guid").is_some() && query(r, "type").as_deref() == Some("1")),
        "the Movie type goes to the server"
    );
    let down = world(&[GUID_7], 500);
    assert!(
        block_on(MediaServer::remembered_items(
            &client(&down),
            &[],
            "SortName",
            "Ascending",
            0,
            5
        ))
        .is_err()
    );
}

#[test]
fn set_watchlist_through_the_trait_adds_and_removes() {
    let stub = world(&[], 200);
    let c = client(&stub);
    block_on(MediaServer::set_watchlist(&c, "7", true)).expect("on");
    block_on(MediaServer::set_watchlist(&c, "7", false)).expect("off");
    let calls: Vec<String> = stub
        .on_host("discover.provider.plex.tv")
        .iter()
        .map(|r| format!("{} {}", r.method.as_str(), r.url.path()))
        .collect();
    assert_eq!(
        calls,
        [
            "PUT /actions/addToWatchlist",
            "PUT /actions/removeFromWatchlist"
        ]
    );
}

#[test]
fn list_with_the_watchlist_filter_asks_plex_tv_and_keeps_the_sort() {
    let stub = world(&[GUID_8, GUID_7], 200);
    let page = block_on(client(&stub).list(
        "1",
        None,
        Sorting::Name,
        LibraryFilter::Watchlist,
        None,
        0,
        50,
    ))
    .expect("page");
    let ids: Vec<&str> = page.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["7", "8"], "Sorting::Name beats the watchlist order");
    assert_eq!(page.total, 2);
    assert!(
        stub.requests()
            .iter()
            .all(|r| query(r, "userRating>>").is_none())
    );
}

#[test]
fn golden_add_and_remove_requests() {
    let stub = world(&[], 200);
    let c = client(&stub);
    block_on(c.set_favorite("7", true)).expect("on");
    block_on(c.set_favorite("7", false)).expect("off");
    let calls = stub.on_host("discover.provider.plex.tv");
    let lines: Vec<String> = calls
        .iter()
        .map(|r| format!("{} {}", r.method.as_str(), r.url))
        .collect();
    assert_eq!(
        lines,
        [
            "PUT https://discover.provider.plex.tv/actions/addToWatchlist?ratingKey=5d776b59ad5437001f79c6f8",
            "PUT https://discover.provider.plex.tv/actions/removeFromWatchlist?ratingKey=5d776b59ad5437001f79c6f8",
        ]
    );
    for r in &calls {
        assert_eq!(header(r, "X-Plex-Token").as_deref(), Some("ACCOUNTTOKEN"));
        assert_eq!(header(r, "Accept").as_deref(), Some("application/json"));
        assert!(header(r, "X-Plex-Client-Identifier").is_some());
    }
}

/// plex.tv never answers; the server answers at once.
struct Hang(Arc<Stub>);
impl HttpTransport for Hang {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if request
            .url
            .host_str()
            .is_some_and(|h| h.ends_with("provider.plex.tv"))
        {
            std::future::pending::<()>().await;
        }
        self.0.send(request).await
    }
}

/// The server holds its answer until plex.tv has been asked: only a parallel lookup gets through.
struct Gate {
    inner: Arc<Stub>,
    asked_tv: std::sync::atomic::AtomicBool,
}
impl HttpTransport for Gate {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        use std::sync::atomic::Ordering::SeqCst;
        if request.url.host_str() == Some("metadata.provider.plex.tv") {
            self.asked_tv.store(true, SeqCst);
        } else if request.url.path() == "/library/metadata/8" {
            for _ in 0..200 {
                if self.asked_tv.load(SeqCst) {
                    break;
                }
                yield_now().await;
            }
            if !self.asked_tv.load(SeqCst) {
                return Ok(HttpResponse::new(500, ""));
            }
        }
        self.inner.send(request).await
    }
}

fn session() -> PlexAccountSession {
    PlexAccountSession {
        session: Session {
            access_token: "SERVERTOKEN".into(),
            user_id: "42".into(),
            user_name: "Ann".into(),
            server_url: "http://stub.test:32400".into(),
            kind: ServerKind::Plex,
        },
        plex: Some(PlexSessionDetails::new("MACHINE1", "Home", "ACCOUNTTOKEN")),
    }
}

#[test]
fn a_silent_plex_tv_does_not_hold_the_detail_page() {
    // The body runs on its own thread so a hang fails fast instead of blocking the test run.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let c = PlexClient::from_session(
            &session(),
            identity(),
            Arc::new(Hang(world(&[GUID_8], 200))),
            None,
        )
        .expect("client")
        .with_sleep(sleeper());
        let began = std::time::Instant::now();
        let detail = block_on(c.detail("8")).expect("the page opens");
        let _ = tx.send((began.elapsed(), detail));
    });
    let (elapsed, detail) = rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the detail page opened within 20 s while plex.tv is silent");
    assert!(elapsed < std::time::Duration::from_secs(4), "{elapsed:?}");
    assert_eq!(
        detail.item.user_data.as_ref().and_then(|d| d.is_favorite),
        Some(false)
    );
}

#[test]
fn a_title_a_list_showed_asks_plex_tv_while_the_server_answers() {
    let gate = Arc::new(Gate {
        inner: world(&[GUID_8], 200),
        asked_tv: false.into(),
    });
    let c =
        PlexClient::from_session(&session(), identity(), Arc::clone(&gate), None).expect("client");
    // A list shows title 8 (and so its guid) first.
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    assert_eq!(
        ids_of(&block_on(MediaServer::items(&c, &q)).expect("list")),
        ["8"]
    );
    gate.asked_tv
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let detail = block_on(c.detail("8"))
        .expect("detail: the server answer waited for plex.tv, so both ran at once");
    assert_eq!(
        detail.item.user_data.as_ref().and_then(|d| d.is_favorite),
        Some(true)
    );
}

fn merkliste(stub: &Arc<Stub>, q: &ItemsQuery) {
    let c = client(stub);
    for _ in 0..2 {
        let page = block_on(MediaServer::items(&c, q)).expect("page");
        assert_eq!(ids_of(&page), ["7", "8"]);
    }
}

#[test]
fn the_merkliste_sends_the_genre_to_the_lookup_in_non_ascii_too() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        genres: vec!["\u{c4}".into()],
        ..ItemsQuery::default()
    };
    merkliste(&stub, &q);
    assert_lookups_carry(&stub, "genre", "9");
}

#[test]
fn the_merkliste_sends_the_type_to_the_lookup() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let q = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        include_item_types: vec!["Movie".into()],
        ..ItemsQuery::default()
    };
    merkliste(&stub, &q);
    assert_lookups_carry(&stub, "type", "1");
}

#[test]
fn list_on_the_watchlist_sends_the_type_to_the_lookup() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let c = client(&stub);
    for _ in 0..2 {
        let page = block_on(c.list(
            "1",
            Some("Movie"),
            Sorting::Name,
            LibraryFilter::Watchlist,
            None,
            0,
            50,
        ))
        .expect("page");
        assert_eq!(page.total, 2);
    }
    assert_lookups_carry(&stub, "type", "1");
}

#[test]
fn list_on_the_watchlist_sends_the_genre_to_the_lookup() {
    let stub = world(&[GUID_7, GUID_8], 200);
    let c = client(&stub);
    for _ in 0..2 {
        let page = block_on(c.list(
            "1",
            None,
            Sorting::Name,
            LibraryFilter::Watchlist,
            Some("9"),
            0,
            50,
        ))
        .expect("page");
        assert_eq!(page.total, 2);
    }
    assert_lookups_carry(&stub, "genre", "9");
}
