//! u6b-4 round 8: the exact window flow. Merkliste first, then Filme (also after a filter change): the tile menu of
//! a title on the Merkliste must offer "Nicht mehr merken" (the heart badge), and a batch request the server
//! refuses must not turn the whole list into "Keine Verbindung" with a stale list.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::script::{Script, host as plain_host, wait_for};
use swiftly_library::library_filter::Sorting;
use swiftly_library::{MemoryKeyValue, RememberGenre, ShelfSource};
use swiftly_vm::{Badge, LibraryIntent, LibrarySpec, LibraryVm, ViewCache};

const SECTIONS: &str = include_str!("../../../swiftly-plex/tests/fixtures/sections.json");

fn host() -> swiftly_vm::Host {
    let mut h = plain_host();
    h.cache = ViewCache::open_in(None, |_| {});
    h
}

fn guid(key: &str) -> String {
    format!("plex://movie/5d776b59ad5437001f79c6f{key}")
}

fn film(key: &str) -> serde_json::Value {
    serde_json::json!({"ratingKey": key, "type": "movie", "title": format!("Film {key}"), "guid": guid(key),
        "year": 2000 + key.parse::<i64>().unwrap()})
}

fn container(rows: &[serde_json::Value]) -> String {
    serde_json::json!({"MediaContainer": {"size": rows.len(), "totalSize": rows.len(), "Metadata": rows}}).to_string()
}

/// Films 7, 8, 9 on the server, 7 and 8 on the watchlist. `comma_ids`: whether `/library/metadata/7,8,9` is answered
/// (a batch of keys) or refused like the r7 fixture did.
fn world(comma_ids: Arc<AtomicBool>) -> Arc<Script> {
    Script::new(move |r| {
        let host = r.url.host_str().unwrap_or("");
        let path = r.url.path();
        if host.ends_with("provider.plex.tv") {
            return Some(if path == "/library/sections/watchlist/all" {
                container(&[film("7"), film("8")])
            } else {
                String::new()
            });
        }
        if path == "/library/sections" {
            return Some(SECTIONS.into());
        }
        if let Some(keys) = path.strip_prefix("/library/metadata/") {
            if !comma_ids.load(Ordering::SeqCst) && keys.contains(',') {
                return None; // refused
            }
            let rows: Vec<_> = keys.split(',').map(film).collect();
            return Some(container(&rows));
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
    })
}

fn account() -> swiftly_vm::AccountRef {
    let mut a = common::account("TOKEN");
    a.base_url = "https://plex-r8.example.test".into();
    a.server_kind = swiftly_jellyfin::ServerKind::Plex;
    a
}

fn vm(net: &Arc<Script>, h: swiftly_vm::Host, spec: LibrarySpec) -> LibraryVm<Script> {
    LibraryVm::new(
        net.clone(),
        h,
        Arc::new(MemoryKeyValue::new()),
        spec,
        Some(account()),
    )
    .unwrap()
}

fn merkliste(net: &Arc<Script>, h: swiftly_vm::Host) -> LibraryVm<Script> {
    let v = vm(
        net,
        h,
        LibrarySpec {
            source: ShelfSource::new(None, None, false, &[]),
            genre: None,
            remember_name: Some("merkliste".into()),
        },
    );
    assert!(v.set_remember_kind(RememberGenre::All));
    v
}

fn filme(net: &Arc<Script>, h: swiftly_vm::Host) -> LibraryVm<Script> {
    let v = vm(
        net,
        h,
        LibrarySpec {
            source: ShelfSource::new(Some("1"), Some("movies"), false, &[]),
            genre: None,
            remember_name: None,
        },
    );
    v.send(LibraryIntent::Load);
    v
}

/// (title, has the heart) per tile.
fn hearts(v: &LibraryVm<Script>) -> Vec<(String, bool)> {
    v.grid()
        .tiles
        .iter()
        .map(|t| (t.title.clone(), t.badges.contains(&Badge::Favorite)))
        .collect()
}

fn expected() -> Vec<(String, bool)> {
    vec![
        ("Film 7".into(), true),
        ("Film 8".into(), true),
        ("Film 9".into(), false),
    ]
}

#[test]
fn the_filme_list_after_the_merkliste_carries_the_hearts() {
    let net = world(Arc::new(AtomicBool::new(true)));
    let h = host();
    let m = merkliste(&net, h.clone());
    wait_for("merkliste", || m.grid().tiles.len() == 2);
    let f = filme(&net, h);
    wait_for("filme", || f.grid().tiles.len() == 3);
    let mut got = hearts(&f);
    got.sort();
    assert_eq!(got, expected());
}

#[test]
fn the_filme_list_keeps_the_hearts_after_a_sort_change() {
    let net = world(Arc::new(AtomicBool::new(true)));
    let h = host();
    let m = merkliste(&net, h.clone());
    wait_for("merkliste", || m.grid().tiles.len() == 2);
    let f = filme(&net, h);
    wait_for("filme", || f.grid().tiles.len() == 3);
    f.send(LibraryIntent::SetSorting {
        sorting: Sorting::Erscheinung,
    });
    wait_for("sorted", || {
        f.status().sorting == Sorting::Erscheinung && f.grid().tiles.len() == 3
    });
    f.send(LibraryIntent::SetSorting {
        sorting: Sorting::Name,
    });
    wait_for("by name", || {
        f.status().sorting == Sorting::Name && f.grid().tiles.len() == 3
    });
    let mut got = hearts(&f);
    got.sort();
    assert_eq!(got, expected());
}

#[test]
fn a_refused_batch_request_does_not_say_keine_verbindung_for_the_whole_list() {
    let net = world(Arc::new(AtomicBool::new(true)));
    let h = host();
    let m = merkliste(&net, h.clone());
    wait_for("merkliste", || m.grid().tiles.len() == 2);
    let f = filme(&net, h);
    wait_for("filme", || f.grid().tiles.len() == 3);
    // From now on the server answers `/library/metadata/a,b,c` with 404 (the r7 fixture did).
    *net.refuse.lock().unwrap() = Some(|r| {
        (r.url.path().starts_with("/library/metadata/") && r.url.path().contains(','))
            .then_some(404)
    });
    f.send(LibraryIntent::SetSorting {
        sorting: Sorting::Erscheinung,
    });
    wait_for("sorted", || f.status().sorting == Sorting::Erscheinung);
    f.send(LibraryIntent::SetSorting {
        sorting: Sorting::Name,
    });
    wait_for("by name", || f.status().sorting == Sorting::Name);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(f.grid().tiles.len(), 3, "the list stays whole");
    assert!(
        f.status().toggle_error.is_none(),
        "no \"Keine Verbindung\" for one refused batch"
    );
}
