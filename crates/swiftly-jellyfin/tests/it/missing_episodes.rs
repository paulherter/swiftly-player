//! "Fehlende Folgen zeigen": the lists a series page shows ask the server for the placeholders it knows without a file
//! only while the switch is on; everything that plays or picks the next episode never does. The switch is
//! process-wide: one test body in this file.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_model::switches;
use swiftly_net::MockTransport;

const BASE: &str = "https://tv.example.de";

const EPISODES: &str = r#"{"Items":[
  {"Id":"e1","Name":"One","Type":"Episode","IndexNumber":1,"LocationType":"FileSystem"},
  {"Id":"e2","Name":"Two","Type":"Episode","IndexNumber":2,"LocationType":"Virtual"}
],"TotalRecordCount":2}"#;

fn client() -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        MockTransport::new().route("Episodes", 200, EPISODES),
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

fn asked(c: &JellyfinClient<MockTransport>) -> String {
    c.transport()
        .last_request()
        .expect("request")
        .url
        .to_string()
}

#[test]
fn the_page_lists_ask_for_placeholders_only_while_the_switch_is_on() {
    let c = client();
    let plain = "https://tv.example.de/Shows/s1/Episodes?userId=u1&isMissing=false&Fields=Overview,MediaSources";
    let all = "https://tv.example.de/Shows/s1/Episodes?userId=u1&Fields=Overview,MediaSources";

    switches::set_show_missing_episodes(false);
    block_on(c.episodes_listing("s1", None)).expect("ok");
    assert_eq!(asked(&c), plain, "off: the placeholders stay out");

    switches::set_show_missing_episodes(true);
    let listed = block_on(c.episodes_listing("s1", None)).expect("ok");
    assert_eq!(asked(&c), all, "on: no isMissing filter");
    assert_eq!(
        listed
            .iter()
            .map(|e| e.is_missing_placeholder())
            .collect::<Vec<_>>(),
        [false, true],
        "the placeholder is marked, the real episode is not"
    );
    block_on(c.seasons_listing("s1")).expect("ok");
    assert_eq!(
        asked(&c),
        "https://tv.example.de/Shows/s1/Seasons?userId=u1&Fields=Overview,ChildCount,RecursiveItemCount"
    );
    block_on(c.episodes_listing("s1", Some("se2"))).expect("ok");
    assert_eq!(
        asked(&c),
        "https://tv.example.de/Shows/s1/Episodes?userId=u1&Fields=Overview,MediaSources&seasonId=se2"
    );

    // Playback, "next episode" and shuffle keep asking for files that exist, switch or not.
    block_on(c.episodes("s1", None)).expect("ok");
    assert_eq!(asked(&c), plain);
    block_on(c.seasons("s1")).expect("ok");
    assert_eq!(
        asked(&c),
        "https://tv.example.de/Shows/s1/Seasons?userId=u1&isMissing=false&Fields=Overview,ChildCount,RecursiveItemCount"
    );
    block_on(c.first_episode("s1")).expect("ok");
    assert!(asked(&c).contains("isMissing=false"));

    switches::set_show_missing_episodes(false);
}
