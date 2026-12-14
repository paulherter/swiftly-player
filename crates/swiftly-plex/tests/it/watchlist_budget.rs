#![allow(clippy::expect_used, clippy::unwrap_used)]
//! The Merkliste costs a bounded number of server requests: plex.tv's watchlist has no filters, so
//! the titles are looked up in batches, not one by one.
//! Options in python-plexapi (pkkid/python-plexapi at aa5bf6742eb8): `fetchItems` with a list of
//! ratingKeys asks `/library/metadata/<k1>,<k2>,...` (plexapi/base.py:334-335); a filter with
//! several values is sent comma-joined (plexapi/library.py:1102), so `guid=a,b,c` looks up many
//! guids at once (`getGuid`, library.py:643, asks for one) and `id=k1,k2` (the "Rating Key" filter,
//! library.py:2808) asks for known keys.
use crate::common;

use std::sync::Arc;

use common::*;
use futures_executor::block_on;
use swiftly_jellyfin::{ItemsQuery, ServerKind, Session};
use swiftly_net::HttpRequest;
use swiftly_playback::media_server::MediaServer;
use swiftly_plex::*;

const TITLES: usize = 300;
/// Requests allowed beyond one per 50 titles (sections, parent lookup).
const SMALL_CONSTANT: usize = 4;

fn guid_of(n: usize) -> String {
    format!("plex://movie/{n:024x}")
}

fn movie(n: usize) -> String {
    format!(
        "{{\"ratingKey\":\"{n}\",\"type\":\"movie\",\"title\":\"Film {n}\",\"guid\":\"{}\"}}",
        guid_of(n)
    )
}

fn container(entries: &[String]) -> String {
    format!(
        "{{\"MediaContainer\":{{\"size\":{n},\"totalSize\":{n},\"Metadata\":[{list}]}}}}",
        n = entries.len(),
        list = entries.join(",")
    )
}

fn query(r: &HttpRequest, key: &str) -> Option<String> {
    r.url
        .query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.to_string())
}

/// A server that has all 300 titles in library 1 and answers `guid=` / `id=` lists; with
/// `inProgress=1` only the even ones pass.
fn world() -> Arc<Stub> {
    Stub::new(|r| {
        let host = r.url.host_str().unwrap_or("");
        let path = r.url.path();
        if host == "discover.provider.plex.tv" {
            let rows: Vec<String> = (1..=TITLES).map(movie).collect();
            return (200, container(&rows));
        }
        match path {
            "/library/sections" => (200, SECTIONS.into()),
            "/library/sections/1/all" => {
                let mut keys: Vec<usize> = (1..=TITLES).collect();
                if let Some(list) = query(r, "guid") {
                    let asked: Vec<&str> = list.split(',').collect();
                    keys.retain(|n| asked.contains(&guid_of(*n).as_str()));
                }
                if let Some(list) = query(r, "id") {
                    let asked: Vec<usize> =
                        list.split(',').filter_map(|k| k.parse().ok()).collect();
                    keys.retain(|n| asked.contains(n));
                }
                if query(r, "inProgress").as_deref() == Some("1") {
                    keys.retain(|n| n % 2 == 0);
                }
                let rows: Vec<String> = keys.into_iter().map(movie).collect();
                (200, container(&rows))
            }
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

fn merkliste(filters: &[&str]) -> ItemsQuery {
    let mut f: Vec<String> = vec!["IsFavorite".into()];
    f.extend(filters.iter().map(|s| (*s).to_string()));
    ItemsQuery {
        filters: f,
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    }
}

fn server_requests(stub: &Arc<Stub>) -> Vec<HttpRequest> {
    stub.on_host("stub.test")
}

#[test]
fn opening_a_300_title_merkliste_asks_the_server_in_batches_of_50() {
    let stub = world();
    let plex = client(&stub);
    let page = block_on(MediaServer::items(&plex, &merkliste(&[]))).expect("page");
    assert_eq!(
        page.total_record_count, TITLES as i64,
        "all titles come back"
    );
    let n = server_requests(&stub).len();
    assert!(
        n <= TITLES.div_ceil(50) + SMALL_CONSTANT,
        "{n} server requests for {TITLES} titles"
    );
}

#[test]
fn a_filter_change_resolves_nothing_again() {
    let stub = world();
    let plex = client(&stub);
    block_on(MediaServer::items(&plex, &merkliste(&[]))).expect("open");
    let before = server_requests(&stub).len();
    let page = block_on(MediaServer::items(&plex, &merkliste(&["IsResumable"]))).expect("filtered");
    assert_eq!(
        page.total_record_count,
        (TITLES / 2) as i64,
        "the filter is applied"
    );
    let new: Vec<HttpRequest> = server_requests(&stub).split_off(before);
    let resolves = new.iter().filter(|r| query(r, "guid").is_some()).count();
    assert_eq!(
        resolves, 0,
        "guid -> ratingKey comes from the session cache"
    );
    assert!(
        new.len() <= TITLES.div_ceil(50) + SMALL_CONSTANT,
        "{} server requests for a filter change",
        new.len()
    );
}
