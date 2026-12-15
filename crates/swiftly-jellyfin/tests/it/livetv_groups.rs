//! Channel groups from the server's channel tags (`Fields=Tags`). The fixture is a recorded channel page
//! (Jellyfin 12.4 test server) with tags added to its items; a server that sends none gives no groups.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_livetv::groups::build_groups;
use swiftly_livetv::{GroupKind, LiveTvProvider};
use swiftly_net::MockTransport;

const BASE: &str = "https://tv.example.de";

fn client(mock: MockTransport) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        mock,
        BASE,
        ClientConfig::new("dev", "Test", "1.0").kind(ServerKind::Jellyfin),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: BASE.into(),
        kind: ServerKind::Jellyfin,
    }));
    c
}

fn page(fixture: &str) -> Vec<swiftly_livetv::Channel> {
    let path = format!(
        "{}/tests/fixtures/livetv/{fixture}",
        env!("CARGO_MANIFEST_DIR")
    );
    let c = client(MockTransport::new().route_fixture("LiveTv/Channels", path));
    block_on(c.livetv_channels(0, 75)).expect("page").channels
}

#[test]
fn tags_become_tag_groups_trimmed_and_deduplicated() {
    let ch = page("jf-06-channels-tags.json");
    assert_eq!(ch[0].groups, ["tag:News", "tag:Sport"]);
    assert_eq!(ch[1].groups, ["tag:Sport"]);
    assert_eq!(ch[2].groups, ["tag:Kids"]);
    assert!(ch[3].groups.is_empty());
    let groups = build_groups(&ch);
    let tags: Vec<(&str, u32)> = groups
        .iter()
        .filter(|g| matches!(g.kind, GroupKind::ServerTag(_)))
        .map(|g| (g.title_key.as_str(), g.count))
        .collect();
    assert_eq!(tags, [("Kids", 1), ("News", 1), ("Sport", 2)]);
}

#[test]
fn a_server_without_tags_gives_only_all_and_favourites() {
    let ch = page("jf-03-channels-basic.json");
    assert!(ch.iter().all(|c| c.groups.is_empty()));
    let kinds: Vec<_> = build_groups(&ch).into_iter().map(|g| g.kind).collect();
    assert!(
        kinds
            .iter()
            .all(|k| matches!(k, GroupKind::All | GroupKind::Favourites))
    );
}
