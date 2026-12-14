#![allow(clippy::expect_used, clippy::unwrap_used)]
//! u6b-4g: a Plex library list shows the remembered state of the titles the session already resolved for the
//! Merkliste (guid -> ratingKey cache), without one more request to plex.tv.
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

/// Films 7, 8, 9 on the server; only film 8 is on the account's watchlist.
fn world() -> Arc<Stub> {
    Stub::new(|r| {
        let path = r.url.path();
        if r.url.host_str().unwrap_or("").ends_with("provider.plex.tv") {
            return if path == "/library/sections/watchlist/all" {
                (200, container(&[movie(8)]))
            } else {
                (200, String::new())
            };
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

#[test]
fn a_library_list_marks_the_titles_the_merkliste_resolved_without_asking_plex_tv() {
    let stub = world();
    let plex = client(&stub);
    let merkliste = ItemsQuery {
        filters: vec!["IsFavorite".into()],
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    let on = block_on(MediaServer::items(&plex, &merkliste)).expect("merkliste");
    assert_eq!(on.items.len(), 1);
    let asked = stub.on_host("discover.provider.plex.tv").len();
    let list = ItemsQuery {
        parent_id: Some("1".into()),
        ..ItemsQuery::default()
    };
    let page = block_on(MediaServer::items(&plex, &list)).expect("list");
    let hearts: Vec<(String, Option<bool>)> = page
        .items
        .iter()
        .map(|i| {
            (
                i.id.clone(),
                i.user_data.as_ref().and_then(|d| d.is_favorite),
            )
        })
        .collect();
    assert_eq!(page.items.len(), 3, "{hearts:?}");
    let remembered: Vec<&str> = hearts
        .iter()
        .filter(|(_, h)| *h == Some(true))
        .map(|(i, _)| i.as_str())
        .collect();
    assert_eq!(
        remembered,
        ["8"],
        "exactly the watchlisted title: {hearts:?}"
    );
    assert_eq!(
        stub.on_host("discover.provider.plex.tv").len(),
        asked,
        "no extra plex.tv request"
    );
}
