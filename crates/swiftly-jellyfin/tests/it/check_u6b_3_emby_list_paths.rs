//! Check u6b-3: on Emby the year filter of a library and the counts of the server page ask the routes Emby has.
//! Emby's API (swagger.emby.media/openapi.json) lists `GET /Items/Filters` and `GET /Items/Counts`; under
//! `/Users/{UserId}/Items/` it only has `{Id}`, `Latest`, `Resume` and `Root`, so `Users/{id}/Items/Filters` asks
//! for a title with the id "Filters".
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_net::MockTransport;

fn emby(mock: MockTransport) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        mock,
        "https://emby.example.de",
        ClientConfig::new("dev1", "Test", "1.0").kind(ServerKind::Emby),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "n".into(),
        server_url: "https://emby.example.de".into(),
        kind: ServerKind::Emby,
    }));
    c
}

fn asked(c: &JellyfinClient<MockTransport>) -> Vec<String> {
    c.transport()
        .requests()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect()
}

#[test]
fn the_year_filter_of_an_emby_library_asks_items_filters() {
    let c = emby(MockTransport::new().route("/Items/Filters", 200, r#"{"Years":[2021,1999]}"#));
    let _ = block_on(c.years_in(Some("lib1"), &["Movie".to_owned()]));
    assert_eq!(
        asked(&c),
        ["/Items/Filters"],
        "Emby has no Users/{{id}}/Items/Filters: the year filter of the library stays empty"
    );
}

#[test]
fn the_counts_of_an_emby_server_page_ask_items_counts() {
    let c = emby(MockTransport::new().route("/Items/Counts", 200, r#"{"MovieCount":3}"#));
    let _ = block_on(c.item_counts());
    assert_eq!(
        asked(&c),
        ["/Items/Counts"],
        "Emby has no Users/{{id}}/Items/Counts: the server page shows no counts"
    );
}

#[test]
fn a_single_title_still_moves_under_the_user_on_emby() {
    let c =
        emby(MockTransport::new().route("/Items/abc123", 200, r#"{"Id":"abc123","Name":"Film"}"#));
    let _ = block_on(c.item("abc123"));
    assert_eq!(asked(&c), ["/Users/u1/Items/abc123"]);
}
