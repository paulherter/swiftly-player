//! The token header against a real Jellyfin: Jellyfin 12.4 only takes `Authorization: MediaBrowser …, Token="…"`
//! (the old `X-Emby-Token` and `X-Emby-Authorization` answer 401/400) and `ApiKey=` in the query (not `api_key=`).
//! Never runs by default; the test account comes from the environment (`LIVE_SERVER`, `LIVE_USER`, `LIVE_PASS`):
//! `cargo test -p swiftly-jellyfin --test auth_live -- --ignored --nocapture`.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_jellyfin::{ClientConfig, JellyfinClient, authorization_value};
use swiftly_net::{HttpRequest, HttpTransport, Method, ReqwestTransport, Url};

fn status(t: &ReqwestTransport, url: &str, header: Option<(&str, &str)>) -> u16 {
    let mut r = HttpRequest::new(Method::Get, Url::parse(url).expect("url"));
    if let Some((n, v)) = header {
        r.set_header(n, v);
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(t.send(r))
        .map_or(0, |a| a.status)
}

#[test]
#[ignore = "needs LIVE_SERVER, LIVE_USER, LIVE_PASS (the test account) and a reachable server"]
fn only_the_one_authorization_header_is_accepted() {
    let (Ok(server), Ok(user), Ok(pass)) = (
        std::env::var("LIVE_SERVER"),
        std::env::var("LIVE_USER"),
        std::env::var("LIVE_PASS"),
    ) else {
        swiftly_test_support::skip!("LIVE_SERVER, LIVE_USER and LIVE_PASS are not all set");
    };
    let base = if server.starts_with("http") {
        server
    } else {
        format!("https://{server}")
    };
    let base = base.trim_end_matches('/').to_string();
    let transport = ReqwestTransport::new().expect("transport");
    let c = JellyfinClient::new(
        ReqwestTransport::new().expect("transport"),
        &base,
        ClientConfig::new("auth-live-test", "Live Test", "1.0"),
    )
    .expect("client");
    let token = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let s = c.authenticate(&user, &pass).await.expect("sign in");
            s.access_token
        });

    let info = format!("{base}/System/Info");
    let header = authorization_value(
        "Swiftly Player",
        "Live Test",
        "auth-live-test",
        "1.0",
        Some(&token),
    );
    // The one function's header is accepted ...
    assert_eq!(
        status(&transport, &info, Some(("Authorization", &header))),
        200
    );
    // ... and the token in the query under the name the core hands out (`ApiKey` on Jellyfin).
    assert_eq!(
        status(&transport, &format!("{info}?ApiKey={token}"), None),
        200
    );
    // What older servers took is reported, not required (Jellyfin 12.4: 401).
    println!(
        "X-Emby-Token: {}, api_key=: {}",
        status(&transport, &info, Some(("X-Emby-Token", &token))),
        status(&transport, &format!("{info}?api_key={token}"), None)
    );
}
