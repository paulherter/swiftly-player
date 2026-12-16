//! The season list of a series page leaves out a season that holds no episode, unless the device switched
//! "Leere Serien ausblenden" off or shows the missing episodes. The switches are process-wide: one test body here.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_model::switches;
use swiftly_net::MockTransport;

const BASE: &str = "https://tv.example.de";

/// Season 1 with episodes, season 2 stated empty, season 3 without a stated count.
const SEASONS: &str = r#"{"Items":[
  {"Id":"se1","Name":"Staffel 1","Type":"Season","IndexNumber":1,"ChildCount":8,"RecursiveItemCount":8},
  {"Id":"se2","Name":"Staffel 2","Type":"Season","IndexNumber":2,"ChildCount":0,"RecursiveItemCount":0},
  {"Id":"se3","Name":"Staffel 3","Type":"Season","IndexNumber":3}
],"TotalRecordCount":3}"#;

fn client() -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        MockTransport::new().route("Seasons", 200, SEASONS),
        BASE,
        ClientConfig::new("dev", "Test", "1.0"),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "T".into(),
        user_id: "u1".into(),
        user_name: "t".into(),
        server_url: BASE.into(),
        kind: ServerKind::Jellyfin,
    }));
    c
}

fn ids(items: &[swiftly_model::Item]) -> Vec<&str> {
    items.iter().map(|i| i.id.as_str()).collect()
}

#[test]
fn a_season_without_episodes_stays_out_of_the_season_list() {
    let c = client();
    switches::set_show_missing_episodes(false);

    switches::set_hide_empty_series(true);
    let page = block_on(c.seasons_listing("s1")).expect("seasons");
    assert_eq!(ids(&page), ["se1", "se3"]);
    let plain = block_on(c.seasons("s1")).expect("seasons");
    assert_eq!(ids(&plain), ["se1", "se3"]);

    switches::set_hide_empty_series(false);
    let page = block_on(c.seasons_listing("s1")).expect("seasons");
    assert_eq!(ids(&page), ["se1", "se2", "se3"]);

    switches::set_hide_empty_series(true);
    switches::set_show_missing_episodes(true);
    let page = block_on(c.seasons_listing("s1")).expect("seasons");
    assert_eq!(ids(&page), ["se1", "se2", "se3"]);
    switches::set_show_missing_episodes(false);
}
