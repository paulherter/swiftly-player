#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Live check against a real Plex Media Server (unclaimed, local only); ignored by default.
//!
//! plex.tv's discover provider is faked (a fixed watchlist of guids), everything else goes to the
//! real server on 127.0.0.1:32400 over plain HTTP/1.0.
//!
//! Start the server: `Werkzeuge/plex-live-matrix.sh up` (podman, pinned pms-docker image, bound to
//! 127.0.0.1 only, two libraries with tiny clips). The guids, ratingKeys and the in-progress state
//! this test expects are the ones that script creates. Then run:
//! `cargo test -p swiftly-plex --test live_pms -- --ignored --nocapture`
//! and stop it with `Werkzeuge/plex-live-matrix.sh down`.
use crate::common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use common::*;
use futures_executor::block_on;
use swiftly_jellyfin::{ItemsQuery, ServerKind, Session};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_playback::media_server::MediaServer;
use swiftly_plex::*;

/// Watchlist in this order: movie 2, unknown, movie 1, show 4, movie 3, unknown.
const WATCHLIST: &[&str] = &[
    "plex://movie/6297348e222e0cfd73807953",
    "plex://movie/ffffffffffffffffffffffff",
    "plex://movie/5f40cefc58b26e00426c04d2",
    "plex://show/66d278ffbefd7259d0f37bc6",
    "plex://movie/5f40df695a76a80042f2b99a",
    "plex://movie/eeeeeeeeeeeeeeeeeeeeeeee",
];

struct Hybrid {
    seen: Mutex<Vec<String>>,
}

impl Hybrid {
    fn get(&self, path_and_query: &str) -> (u16, String) {
        let mut s = TcpStream::connect("127.0.0.1:32400").expect("connect");
        write!(
            s,
            "GET {path_and_query} HTTP/1.0\r\nHost: 127.0.0.1:32400\r\nAccept: application/json\r\n\r\n"
        )
        .unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let text = String::from_utf8_lossy(&raw).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        (status, body.to_string())
    }
}

impl HttpTransport for Hybrid {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let host = r.url.host_str().unwrap_or("").to_string();
        if host.ends_with("provider.plex.tv") {
            if r.url.path() == "/library/sections/watchlist/all" {
                let rows: Vec<String> = WATCHLIST
                    .iter()
                    .map(|g| {
                        format!(
                            "{{\"ratingKey\":\"{}\",\"type\":\"movie\",\"title\":\"w\",\"guid\":\"{g}\"}}",
                            g.rsplit('/').next().unwrap()
                        )
                    })
                    .collect();
                return Ok(HttpResponse::new(
                    200,
                    format!(
                        "{{\"MediaContainer\":{{\"size\":{n},\"totalSize\":{n},\"Metadata\":[{}]}}}}",
                        rows.join(","),
                        n = rows.len()
                    ),
                ));
            }
            return Ok(HttpResponse::new(200, ""));
        }
        let pq = match r.url.query() {
            Some(q) => format!("{}?{q}", r.url.path()),
            None => r.url.path().to_string(),
        };
        self.seen.lock().unwrap().push(pq.clone());
        let (status, body) = self.get(&pq);
        Ok(HttpResponse::new(status, body))
    }
}

fn client(t: &Arc<Hybrid>) -> PlexClient<Hybrid> {
    let session = PlexAccountSession {
        session: Session {
            access_token: "x".into(),
            user_id: "1".into(),
            user_name: "t".into(),
            server_url: "http://127.0.0.1:32400".into(),
            kind: ServerKind::Plex,
        },
        plex: Some(PlexSessionDetails::new("MACHINE", "Home", "ACCOUNT")),
    };
    PlexClient::from_session(&session, identity(), Arc::clone(t), None).expect("client")
}

/// The one-by-one truth: every watchlist guid asked alone, with the same filters, in both sections.
fn one_by_one(t: &Hybrid, extra: &str) -> Vec<String> {
    let mut out = Vec::new();
    for g in WATCHLIST {
        let section = if g.starts_with("plex://movie/") { 1 } else { 2 };
        let (st, body) = t.get(&format!("/library/sections/{section}/all?guid={g}{extra}"));
        assert_eq!(st, 200, "single guid lookup");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        if let Some(list) = v["MediaContainer"]["Metadata"].as_array() {
            out.extend(
                list.iter()
                    .map(|m| m["ratingKey"].as_str().unwrap().to_string()),
            );
        }
    }
    out
}

#[test]
#[ignore = "needs a local PMS, see Werkzeuge/plex-live-matrix.sh"]
fn batched_watchlist_equals_one_by_one() {
    // (name, query, the same filters as raw PMS query for the one-by-one reference)
    let cases: Vec<(&str, ItemsQuery, &str)> = vec![
        ("plain", ItemsQuery::default(), ""),
        (
            "unwatched",
            ItemsQuery {
                is_watched: Some(false),
                ..ItemsQuery::default()
            },
            "&unwatched=1",
        ),
        (
            "inProgress",
            ItemsQuery {
                filters: vec!["IsResumable".into()],
                ..ItemsQuery::default()
            },
            "&inProgress=1",
        ),
        (
            "actor",
            ItemsQuery {
                person_ids: vec!["13".into()],
                ..ItemsQuery::default()
            },
            "&actor=13",
        ),
        (
            "type=Movie",
            ItemsQuery {
                include_item_types: vec!["Movie".into()],
                ..ItemsQuery::default()
            },
            "&type=1",
        ),
        (
            "genre=Animation",
            ItemsQuery {
                genres: vec!["Animation".into()],
                ..ItemsQuery::default()
            },
            "&genre=11",
        ),
    ];
    let mut failed = Vec::new();
    for (name, mut q, extra) in cases {
        q.filters.push("IsFavorite".into());
        let t = Arc::new(Hybrid {
            seen: Mutex::new(Vec::new()),
        });
        let c = client(&t);
        // genre filter is movie-only in the reference (show section has no "Animation" key 11).
        let mut want = one_by_one(&t, extra);
        if name.starts_with("type") {
            want.retain(|k| k != "4");
        }
        for round in ["cold (guid=)", "warm (id=)"] {
            t.seen.lock().unwrap().clear();
            let page = block_on(MediaServer::items(&c, &q)).expect("page");
            let got: Vec<String> = page.items.iter().map(|i| i.id.clone()).collect();
            let sent: Vec<String> = t
                .seen
                .lock()
                .unwrap()
                .iter()
                .filter(|s| s.contains("/all"))
                .cloned()
                .collect();
            println!("[{name} {round}] got {got:?} want {want:?}");
            for s in &sent {
                println!("    -> {s}");
            }
            // Order is the page's own sort (merge::merged), not the server's: compare as sets.
            let (mut a, mut b) = (got.clone(), want.clone());
            a.sort();
            b.sort();
            if a != b {
                failed.push(format!("{name} {round}: got {got:?} want {want:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
