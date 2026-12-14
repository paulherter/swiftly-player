//! u6b-4 round 6: a Merken or Un-Merken reaches every page that shows the watchlist (Plex, Jellyfin), a failed write
//! or refresh says so, and the Merkliste sorted by release year really is sorted. All through the view models.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::script::{Script, host as plain_host, wait_for};
use swiftly_library::library_filter::{LibraryFilter, Sorting};
use swiftly_library::{MemoryKeyValue, RememberGenre, ShelfSource};
use swiftly_net::Method;
use swiftly_vm::{LibraryIntent, LibrarySpec, LibraryVm, ViewCache};

const SECTIONS: &str = include_str!("../../../swiftly-plex/tests/fixtures/sections.json");

fn host() -> swiftly_vm::Host {
    let mut h = plain_host();
    h.cache = ViewCache::open_in(None, |_| {});
    assert!(h.cache.is_some(), "the cache is what tells the pages");
    h
}

fn guid(key: &str) -> String {
    format!("plex://movie/5d776b59ad5437001f79c6f{key}")
}

/// The year of a film key: 7 -> 2018, 8 -> 2020, 9 -> 2019 (not in watchlist order on purpose).
fn year(key: &str) -> i64 {
    match key {
        "7" => 2018,
        "8" => 2020,
        _ => 2019,
    }
}

fn film(key: &str) -> serde_json::Value {
    serde_json::json!({"ratingKey": key, "type": "movie", "title": format!("Film {key}"), "guid": guid(key),
        "year": year(key)})
}

fn container(rows: &[serde_json::Value]) -> String {
    serde_json::json!({"MediaContainer": {"size": rows.len(), "totalSize": rows.len(), "Metadata": rows}}).to_string()
}

struct Plex {
    net: Arc<Script>,
    on: Arc<Mutex<Vec<String>>>,
    down: Arc<AtomicBool>,
}

/// A Plex server with films 7, 8, 9 plus a plex.tv whose watchlist starts as 7 and 8 and follows add and remove.
fn plex_world() -> Plex {
    let on = Arc::new(Mutex::new(vec!["7".to_owned(), "8".to_owned()]));
    let down = Arc::new(AtomicBool::new(false));
    let (state, off) = (on.clone(), down.clone());
    let net = Script::new(move |r| {
        let host = r.url.host_str().unwrap_or("");
        let path = r.url.path();
        if host.ends_with("provider.plex.tv") {
            if off.load(Ordering::SeqCst) {
                return None; // a 500: plex.tv is not well
            }
            let key = |r: &swiftly_net::HttpRequest| {
                common::script::param(r, "ratingKey")
                    .unwrap_or_default()
                    .trim_start_matches("5d776b59ad5437001f79c6f")
                    .to_owned()
            };
            if path.ends_with("addToWatchlist") {
                let k = key(r);
                let mut v = state.lock().unwrap();
                if !v.contains(&k) {
                    v.insert(0, k);
                }
                return Some(String::new());
            }
            if path.ends_with("removeFromWatchlist") {
                let k = key(r);
                state.lock().unwrap().retain(|x| *x != k);
                return Some(String::new());
            }
            if path == "/library/sections/watchlist/all" {
                let rows: Vec<_> = state.lock().unwrap().iter().map(|k| film(k)).collect();
                return Some(container(&rows));
            }
            return Some(String::new());
        }
        if path == "/library/sections" {
            return Some(SECTIONS.into());
        }
        if let Some(key) = path.strip_prefix("/library/metadata/") {
            return Some(container(&[film(key)]));
        }
        if path == "/library/sections/1/all" {
            let asked = common::script::param(r, "guid").unwrap_or_default();
            let ids = common::script::param(r, "id").unwrap_or_default();
            let rows: Vec<_> = ["7", "8", "9"]
                .iter()
                .filter(|k| {
                    asked.is_empty() && ids.is_empty()
                        || asked.split(',').any(|g| g == guid(k))
                        || ids.split(',').any(|i| i == **k)
                })
                .map(|k| film(k))
                .collect();
            return Some(container(&rows));
        }
        Some(container(&[]))
    });
    Plex { net, on, down }
}

fn account() -> swiftly_vm::AccountRef {
    let mut a = common::account("TOKEN");
    a.base_url = "https://plex.example.test".into();
    a.server_kind = swiftly_jellyfin::ServerKind::Plex;
    a
}

fn merkliste(
    net: &Arc<Script>,
    host: swiftly_vm::Host,
    account: swiftly_vm::AccountRef,
) -> LibraryVm<Script> {
    let vm = LibraryVm::new(
        net.clone(),
        host,
        Arc::new(MemoryKeyValue::new()),
        LibrarySpec {
            source: ShelfSource::new(None, None, false, &[]),
            genre: None,
            remember_name: Some("merkliste".into()),
        },
        Some(account),
    )
    .unwrap();
    assert!(vm.set_remember_kind(RememberGenre::All));
    vm
}

fn films_list(
    net: &Arc<Script>,
    host: swiftly_vm::Host,
    account: swiftly_vm::AccountRef,
) -> LibraryVm<Script> {
    let vm = LibraryVm::new(
        net.clone(),
        host,
        Arc::new(MemoryKeyValue::new()),
        LibrarySpec {
            source: ShelfSource::new(Some("1"), Some("movies"), false, &[]),
            genre: None,
            remember_name: None,
        },
        Some(account),
    )
    .unwrap();
    vm.send(LibraryIntent::Load);
    vm
}

fn titles(vm: &LibraryVm<Script>) -> Vec<String> {
    vm.grid().tiles.iter().map(|t| t.title.clone()).collect()
}

#[test]
fn plex_a_merken_elsewhere_reaches_the_standing_merkliste() {
    let w = plex_world();
    let h = host();
    let list = merkliste(&w.net, h.clone(), account());
    wait_for("two titles", || titles(&list).len() == 2);
    let other = films_list(&w.net, h, account());
    other.send(LibraryIntent::SetWatchlist {
        id: "9".into(),
        on: true,
    });
    wait_for("three titles, no sort change needed", || {
        titles(&list).len() == 3
    });
    assert!(w.on.lock().unwrap().contains(&"9".to_owned()));
    other.send(LibraryIntent::SetWatchlist {
        id: "8".into(),
        on: false,
    });
    wait_for("the removed title is gone", || {
        !titles(&list).contains(&"Film 8".to_owned())
    });
}

#[test]
fn plex_the_merkliste_tiles_carry_the_heart() {
    let w = plex_world();
    let list = merkliste(&w.net, host(), account());
    wait_for("tiles", || titles(&list).len() == 2);
    assert!(
        list.grid()
            .tiles
            .iter()
            .all(|t| t.badges.contains(&swiftly_vm::Badge::Favorite)),
        "every title of the Merkliste is remembered: the tile menu must offer Nicht mehr merken"
    );
}

#[test]
fn plex_a_failed_merken_says_why_and_a_failed_refresh_says_so() {
    let w = plex_world();
    let h = host();
    let list = merkliste(&w.net, h.clone(), account());
    wait_for("two titles", || titles(&list).len() == 2);
    let other = films_list(&w.net, h, account());
    w.down.store(true, Ordering::SeqCst);
    other.send(LibraryIntent::SetWatchlist {
        id: "9".into(),
        on: true,
    });
    wait_for("the failed write is named", || {
        other.status().toggle_error.is_some()
    });
    // The refresh of a standing list that fails keeps the list and names the failure.
    list.send(LibraryIntent::SetSorting {
        sorting: Sorting::Erscheinung,
    });
    wait_for("the failed refresh is named", || {
        list.status().toggle_error.is_some()
    });
    assert_eq!(titles(&list).len(), 2, "the old list stays");
    list.dismiss_toggle_error();
    wait_for("dismissed", || list.status().toggle_error.is_none());
}

#[test]
fn plex_the_merkliste_sorted_by_release_year_is_sorted_even_without_release_dates() {
    let w = plex_world();
    let list = merkliste(&w.net, host(), account());
    wait_for("two titles", || titles(&list).len() == 2);
    w.on.lock().unwrap().insert(0, "9".into());
    list.send(LibraryIntent::SetSorting {
        sorting: Sorting::Erscheinung,
    });
    wait_for("sorted", || {
        list.grid().tiles.len() == 3 && list.status().sorting == Sorting::Erscheinung
    });
    let years: Vec<String> = list
        .grid()
        .tiles
        .iter()
        .filter_map(|t| t.subtitle.clone())
        .collect();
    let mut sorted = years.clone();
    sorted.sort();
    let mut reversed = sorted.clone();
    reversed.reverse();
    assert!(years == sorted || years == reversed, "years {years:?}");
    assert_ne!(years, ["2018", "2020", "2019"], "still in watchlist order");
}

/// The same on Jellyfin and Emby (the core path Apple and Android use): favourites on the server.
#[test]
fn jellyfin_a_merken_elsewhere_reaches_the_standing_merkliste() {
    let favs = Arc::new(Mutex::new(vec![1usize, 2]));
    let state = favs.clone();
    let item = |n: usize, fav: bool| {
        let mut m = common::script::movie(n);
        m["UserData"] = serde_json::json!({"Played": false, "IsFavorite": fav});
        m
    };
    let net = Script::new(move |r| {
        let url = r.url.to_string();
        if r.method != Method::Get && url.contains("FavoriteItems") {
            let id: usize = r
                .url
                .path()
                .rsplit('/')
                .next()
                .unwrap()
                .trim_start_matches('m')
                .parse()
                .unwrap();
            let mut v = state.lock().unwrap();
            if r.method == Method::Delete {
                v.retain(|x| *x != id);
            } else if !v.contains(&id) {
                v.push(id);
            }
            return Some("{}".into());
        }
        if !r.url.path().ends_with("/Items") {
            return Some("{}".into());
        }
        let on = state.lock().unwrap().clone();
        let rows: Vec<_> = match common::script::param(r, "Ids") {
            Some(ids) => ids
                .split(',')
                .filter_map(|i| i.trim_start_matches('m').parse::<usize>().ok())
                .map(|n| item(n, on.contains(&n)))
                .collect(),
            None if url.contains("IsFavorite") => on.iter().map(|n| item(*n, true)).collect(),
            None => (1..=5).map(|n| item(n, on.contains(&n))).collect(),
        };
        Some(common::script::list(&rows, rows.len()))
    });
    let h = host();
    let acct = common::account("TOKEN");
    let list = merkliste(&net, h.clone(), acct.clone());
    wait_for("two titles", || titles(&list).len() == 2);
    let other = films_list(&net, h, acct);
    other.send(LibraryIntent::SetWatchlist {
        id: "m3".into(),
        on: true,
    });
    wait_for("three titles", || titles(&list).len() == 3);
    other.send(LibraryIntent::SetWatchlist {
        id: "m1".into(),
        on: false,
    });
    wait_for("the removed title is gone", || titles(&list).len() == 2);
    let _ = LibraryFilter::Watchlist;
}
