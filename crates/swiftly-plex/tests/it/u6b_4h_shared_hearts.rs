#![allow(clippy::expect_used, clippy::unwrap_used)]
//! u6b-4h: what one client of an account resolved for the Merkliste is known to the other clients of the same
//! account (the Merkliste page and the Filme page each build their own client in the window), and a refused
//! batch of keys does not take the other titles of the page down.
use crate::common;

use std::sync::Arc;

use common::*;
use futures_executor::block_on;
use swiftly_jellyfin::{ItemsQuery, ServerKind, Session};
use swiftly_playback::media_server::MediaServer;
use swiftly_plex::*;

const GUIDS: [&str; 3] = [
    "plex://movie/5d776b59ad5437001f79c6f7",
    "plex://movie/5d776b59ad5437001f79c6f8",
    "plex://movie/5d776b59ad5437001f79c6f9",
];

fn movie(i: usize) -> String {
    format!(
        "{{\"ratingKey\":\"{i}\",\"type\":\"movie\",\"title\":\"Film {i}\",\"guid\":\"{}\"}}",
        GUIDS[i - 7]
    )
}

fn container(rows: &[String]) -> String {
    format!(
        "{{\"MediaContainer\":{{\"size\":{n},\"totalSize\":{n},\"Metadata\":[{}]}}}}",
        rows.join(","),
        n = rows.len()
    )
}

fn world(batches: bool) -> Arc<Stub> {
    Stub::new(move |r| {
        let path = r.url.path();
        if r.url.host_str().unwrap_or("").ends_with("provider.plex.tv") {
            return if path == "/library/sections/watchlist/all" {
                (200, container(&[movie(8)]))
            } else {
                (200, String::new())
            };
        }
        if let Some(keys) = path.strip_prefix("/library/metadata/") {
            if keys.contains(',') && !batches {
                return (404, String::new());
            }
            let rows: Vec<String> = keys
                .split(',')
                .filter_map(|k| k.parse::<usize>().ok())
                .filter(|k| (7..=9).contains(k))
                .map(movie)
                .collect();
            return (200, container(&rows));
        }
        match path {
            "/library/sections" => (200, SECTIONS.into()),
            "/library/sections/1/all" => {
                let q = |k: &str| {
                    r.url
                        .query_pairs()
                        .find(|(a, _)| a == k)
                        .map(|(_, v)| v.to_string())
                };
                let rows: Vec<String> = (7..=9)
                    .filter(|i| match (q("guid"), q("id")) {
                        (Some(g), _) => g.split(',').any(|x| x == GUIDS[i - 7]),
                        (_, Some(ids)) => ids.split(',').any(|x| x == i.to_string()),
                        _ => true,
                    })
                    .map(movie)
                    .collect();
                (200, container(&rows))
            }
            _ => (200, container(&[])),
        }
    })
}

fn client(stub: &Arc<Stub>, memory: &WatchlistMemory) -> PlexClient<Stub> {
    let session = PlexAccountSession {
        session: Session {
            access_token: "SERVERTOKEN-4H".into(),
            user_id: "42".into(),
            user_name: "Ann".into(),
            server_url: "http://shared-hearts.test:32400".into(),
            kind: ServerKind::Plex,
        },
        plex: Some(PlexSessionDetails::new("MACHINE1", "Home", "ACCOUNTTOKEN")),
    };
    PlexClient::from_session(&session, identity(), Arc::clone(stub), None)
        .expect("client")
        .with_memory(memory)
}

fn hearts(items: &[swiftly_model::Item]) -> Vec<&str> {
    items
        .iter()
        .filter(|i| i.user_data.as_ref().and_then(|d| d.is_favorite) == Some(true))
        .map(|i| i.id.as_str())
        .collect()
}

#[test]
fn a_second_client_of_the_account_marks_what_the_first_resolved_for_the_merkliste() {
    let stub = world(true);
    let memory = WatchlistMemory::default(); // what the host hands every client of the account
    let merkliste_page = client(&stub, &memory);
    let filme_page = client(&stub, &memory);
    let merkliste = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    assert_eq!(
        block_on(MediaServer::items(&merkliste_page, &merkliste))
            .expect("merkliste")
            .items
            .len(),
        1
    );
    let asked = stub.on_host("discover.provider.plex.tv").len();
    let list = ItemsQuery {
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    let page = block_on(MediaServer::items(&filme_page, &list)).expect("list");
    assert_eq!(
        hearts(&page.items),
        ["8"],
        "the other client's Merkliste load is known here"
    );
    assert_eq!(
        stub.on_host("discover.provider.plex.tv").len(),
        asked,
        "no extra plex.tv request"
    );
}

#[test]
fn a_refused_batch_of_keys_falls_back_to_one_request_per_key() {
    let stub = world(false);
    let plex = client(&stub, &WatchlistMemory::default());
    let ids: Vec<String> = ["9", "7", "8"].iter().map(|s| (*s).to_owned()).collect();
    let got = block_on(MediaServer::items(
        &plex,
        &ItemsQuery {
            ids,
            ..ItemsQuery::default()
        },
    ))
    .expect("every title still comes");
    let names: Vec<&str> = got.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(names, ["9", "7", "8"], "in the order asked");
}
