//! Live TV over the Engine's v1 API, from answers recorded at the lab Engine (`tests/fixtures/livetv`,
//! made by `live_tv_lab.rs`; the stream signature is replaced). No network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_engine_client::livetv::{channel, guide_failure, program, tune_failure};
use swiftly_engine_client::{EngineClient, EngineConfig, EngineError};
use swiftly_livetv::{
    ChannelId, CloseRef, GuideFailure, PlayMethod, ProgramId, SeekInfo, TuneFailure, TuneRef,
};
use swiftly_net::{ErrorKind, Method, MockTransport};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/livetv")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn client(mock: MockTransport) -> EngineClient<MockTransport> {
    let c = EngineClient::new(
        mock,
        "http://engine.test:8098",
        EngineConfig {
            device_id: "dev-1".into(),
            device_name: "Test TV".into(),
            client: "Swiftly Player".into(),
            client_version: "1.1.2".into(),
        },
    )
    .unwrap();
    c.set_token(Some("tok".into()));
    c
}

fn first_channel_id() -> String {
    let v: Value = serde_json::from_str(&fixture("channels")).unwrap();
    v["items"][0]["id"].as_str().unwrap().to_owned()
}

#[test]
fn a_channel_keeps_its_logo_groups_favourite_and_tune() {
    let c = client(MockTransport::new().route("/livetv/channels", 200, &fixture("channels")));
    let page = block_on(c.live_channels(&Default::default())).unwrap();
    let first = channel(&page.items[0]);
    assert_eq!(first.id, ChannelId(first_channel_id()));
    assert_eq!(first.name, "Das Erste");
    assert_eq!(first.number.text, "1");
    let logo = first.logo.unwrap();
    // The query is not part of the path: the address builder adds the tag itself.
    assert_eq!(
        logo.path,
        format!("/swiftly/v1/images/{}/primary", first_channel_id())
    );
    assert_eq!(logo.tag.as_deref(), Some("12439156d8cf4ded"));
    assert_eq!(first.groups, vec!["tag:Öffentlich-rechtlich".to_owned()]);
    assert!(!first.favourite && !first.hidden);
    assert_eq!(
        first.tune,
        TuneRef::Engine {
            channel_id: first_channel_id()
        }
    );
}

#[test]
fn now_and_next_become_programmes_with_their_kind() {
    let c = client(MockTransport::new().route("/livetv/channels", 200, &fixture("channels")));
    let page = block_on(c.live_channels(&Default::default())).unwrap();
    let wire = &page.items[0];
    let now = program(wire.now.as_ref().unwrap()).unwrap();
    let next = program(wire.next.as_ref().unwrap()).unwrap();
    assert_eq!(now.channel, ChannelId(first_channel_id()));
    assert_eq!(now.genres, vec!["Quiz".to_owned()]);
    assert_eq!(
        next.episode_title.as_deref(),
        Some("Eine fast perfekte Masche")
    );
    assert_eq!(next.kind, swiftly_livetv::ProgramKind::Series);
    assert_eq!(now.end, next.start);
}

#[test]
fn a_programme_without_a_time_range_is_dropped() {
    let mut v: Value = serde_json::from_str(&fixture("channels")).unwrap();
    v["items"][0]["now"]["endMs"] = v["items"][0]["now"]["startMs"].clone();
    let wire: swiftly_proto::livetv::LiveChannelPage = serde_json::from_value(v).unwrap();
    assert!(program(wire.items[0].now.as_ref().unwrap()).is_none());
}

#[test]
fn the_list_walks_the_cursor_to_the_end() {
    let all: Value = serde_json::from_str(&fixture("channels")).unwrap();
    let mut one = all.clone();
    one["items"] = json!([all["items"][0].clone()]);
    one["nextCursor"] = json!("o1");
    let mut two = all.clone();
    two["items"] = json!([all["items"][1].clone()]);
    two.as_object_mut().unwrap().remove("nextCursor");
    let mock = MockTransport::new()
        .route("/livetv/channels", 200, &one.to_string())
        .route("/livetv/channels", 200, &two.to_string());
    let c = client(mock);
    let list = block_on(c.live_all_channels()).unwrap();
    assert_eq!(list.len(), 2);
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].url.query().unwrap().contains("limit=500"));
    assert!(seen[1].url.query().unwrap().contains("cursor=o1"));
    assert_eq!(seen[0].header("Authorization"), Some("Bearer tok"));
}

#[test]
fn the_grid_asks_one_window_and_keeps_every_programme_once() {
    let guide: Value = serde_json::from_str(&fixture("guide")).unwrap();
    let from = guide["fromMs"].as_i64().unwrap();
    let to = guide["toMs"].as_i64().unwrap();
    let mut last = guide.clone();
    last.as_object_mut().unwrap().remove("nextCursor");
    let mock = MockTransport::new()
        .route("/livetv/guide", 200, &guide.to_string())
        .route("/livetv/guide", 200, &last.to_string());
    let c = client(mock);
    let grid = block_on(c.live_grid(from, to)).unwrap();
    let rows = guide["rows"].as_array().unwrap();
    let once: usize = rows
        .iter()
        .map(|r| r["programs"].as_array().unwrap().len())
        .sum();
    // The second page answers the same rows again: nothing is counted twice.
    assert_eq!(grid.len(), once);
    let q = c.transport().requests()[0].url.query().unwrap().to_owned();
    assert!(
        q.contains(&format!("from={from}"))
            && q.contains(&format!("to={to}"))
            && q.contains("limit=100")
    );
}

#[test]
fn a_window_longer_than_two_days_is_asked_in_parts() {
    let guide: Value = serde_json::from_str(&fixture("guide")).unwrap();
    let mut last = guide.clone();
    last.as_object_mut().unwrap().remove("nextCursor");
    let mock = MockTransport::new().route("/livetv/guide", 200, &last.to_string());
    let c = client(mock);
    let day = 24 * 3_600_000;
    block_on(c.live_grid(0, 5 * day)).unwrap();
    assert_eq!(c.transport().requests().len(), 3);
}

#[test]
fn a_tune_is_a_plan_with_a_full_stream_address_and_a_close_reference() {
    let c = client(MockTransport::new().route("/livetv/plan", 200, &fixture("plan")));
    let tune = TuneRef::Engine {
        channel_id: first_channel_id(),
    };
    let handle = block_on(c.live_open(&tune, 7)).unwrap();
    assert_eq!(handle.generation, 7);
    assert_eq!(handle.seekable, SeekInfo::None);
    assert_eq!(handle.method, PlayMethod::DirectPlay);
    assert_eq!(handle.container.as_deref(), Some("hls"));
    assert!(
        handle
            .url
            .expose()
            .starts_with("http://engine.test:8098/swiftly/v1/livetv/streams/")
    );
    assert!(handle.url.expose().ends_with("/stream.m3u8?sig=SIG"));
    assert!(
        matches!(handle.close, CloseRef::Engine { ref stream_id } if stream_id == "3137d55a68b38f2d7ef622cb4951a900")
    );
    // The address never shows in a debug print.
    assert!(!format!("{handle:?}").contains("sig="));
    let sent = c.transport().last_request().unwrap();
    assert_eq!(sent.method, Method::Post);
    let body: Value = serde_json::from_slice(sent.body.as_ref().unwrap()).unwrap();
    assert_eq!(body, json!({"channelId": first_channel_id()}));
}

#[test]
fn a_tune_of_another_family_is_not_found() {
    let c = client(MockTransport::new());
    let tune = TuneRef::Jellyfin {
        item_id: "x".into(),
    };
    assert_eq!(
        block_on(c.live_open(&tune, 1)).unwrap_err(),
        TuneFailure::NotFound
    );
    assert!(c.transport().requests().is_empty());
}

#[test]
fn a_stop_deletes_the_stream_and_a_gone_stream_is_no_failure() {
    let mock = MockTransport::new().route_method(
        Method::Delete,
        "/livetv/streams/3137d55a68b38f2d7ef622cb4951a900",
        204,
        "",
    );
    let c = client(mock);
    let close = CloseRef::Engine {
        stream_id: "3137d55a68b38f2d7ef622cb4951a900".into(),
    };
    block_on(c.live_close(&close));
    let sent = c.transport().last_request().unwrap();
    assert_eq!(sent.method, Method::Delete);
    assert!(
        sent.url
            .path()
            .ends_with("/livetv/streams/3137d55a68b38f2d7ef622cb4951a900")
    );
    // The server answers 404 for a stream it already released: no panic, no error.
    let gone = client(MockTransport::new().route(
        "/livetv/streams/zz",
        404,
        "{\"code\":\"not_found\",\"message\":\"x\",\"requestId\":\"r\"}",
    ));
    block_on(gone.live_close(&CloseRef::Engine {
        stream_id: "zz".into(),
    }));
    // Another family's reference sends nothing.
    let other = client(MockTransport::new());
    block_on(other.live_close(&CloseRef::Plex {
        transcode_uuid: "u".into(),
        session_id: "s".into(),
    }));
    assert!(other.transport().requests().is_empty());
}

#[test]
fn a_favourite_is_put_or_deleted_and_the_server_keeps_it() {
    let mut on: Value = serde_json::from_str(&fixture("channels")).unwrap();
    let item = on["items"][0].clone();
    let mut marked = item.clone();
    marked["favorite"] = json!(true);
    on = marked;
    let mock = MockTransport::new()
        .route_method(Method::Put, "/favorite", 200, &on.to_string())
        .route_method(Method::Delete, "/favorite", 200, &item.to_string());
    let c = client(mock);
    let id = ChannelId(first_channel_id());
    assert_eq!(
        block_on(c.live_favourite(&id, true)).unwrap(),
        swiftly_livetv::FavOrigin::Server
    );
    block_on(c.live_favourite(&id, false)).unwrap();
    let seen = c.transport().requests();
    assert_eq!(
        (seen[0].method, seen[1].method),
        (Method::Put, Method::Delete)
    );
}

#[test]
fn availability_follows_enabled_and_the_guide_span() {
    let c = client(MockTransport::new().route("/swiftly/v1/livetv", 200, &fixture("info")));
    let a = block_on(c.live_availability(5)).unwrap();
    assert!(a.enabled);
    assert!(a.guide_days.0 > 5 && a.guide_days.1 > a.guide_days.0);
    let off = client(MockTransport::new().route(
        "/swiftly/v1/livetv",
        200,
        r#"{"enabled":false,"channels":0,"groups":0,"favorites":0}"#,
    ));
    let a = block_on(off.live_availability(5)).unwrap();
    assert!(!a.enabled);
    assert_eq!(a.guide_days, (0, 0));
}

#[test]
fn program_detail_keeps_the_overview() {
    let mut p: Value = serde_json::from_str(&fixture("channels")).unwrap();
    let programme = p["items"][0]["now"].take();
    let mut programme_with = programme.clone();
    programme_with["overview"] = json!("Ein Quiz.");
    let detail = json!({"program": programme_with, "channel": p["items"][0], "onAir": true});
    let c = client(MockTransport::new().route("/livetv/programs/abc", 200, &detail.to_string()));
    let got = block_on(c.live_program_detail(&ProgramId("abc".into()))).unwrap();
    assert_eq!(got.overview.as_deref(), Some("Ein Quiz."));
}

fn api(status: u16) -> EngineError {
    EngineError::Api {
        status,
        code: swiftly_engine_client::ApiCode::Other("x".into()),
        body: serde_json::from_str(r#"{"code":"x","message":"m","requestId":"r"}"#).unwrap(),
    }
}

#[test]
fn failures_map_like_the_other_families() {
    assert_eq!(guide_failure(api(401)), GuideFailure::SessionExpired);
    assert_eq!(guide_failure(api(403)), GuideFailure::NoLiveTv);
    assert_eq!(guide_failure(api(404)), GuideFailure::NoLiveTv);
    assert_eq!(guide_failure(api(500)), GuideFailure::Server);
    assert_eq!(
        guide_failure(EngineError::NotSignedIn),
        GuideFailure::SessionExpired
    );
    assert_eq!(
        guide_failure(EngineError::Decode("x".into())),
        GuideFailure::Unreadable
    );
    assert_eq!(
        guide_failure(EngineError::Transport(ErrorKind::Network { code: -1004 })),
        GuideFailure::Offline
    );
    assert_eq!(tune_failure(api(401)), TuneFailure::SessionExpired);
    assert_eq!(tune_failure(api(403)), TuneFailure::Denied);
    assert_eq!(tune_failure(api(404)), TuneFailure::NotFound);
    assert_eq!(tune_failure(api(502)), TuneFailure::SourceDown);
    assert_eq!(tune_failure(api(500)), TuneFailure::Server(500));
    assert_eq!(
        tune_failure(EngineError::Transport(ErrorKind::Network {
            code: swiftly_net::url_error::TIMED_OUT
        })),
        TuneFailure::Timeout
    );
    assert_eq!(
        tune_failure(EngineError::Transport(ErrorKind::Network { code: -1004 })),
        TuneFailure::Offline
    );
}

#[test]
fn live_tv_v1_is_used_only_when_the_engine_lists_it() {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../swiftly-proto/tests/fixtures/v1/system.json"),
    )
    .unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let without: swiftly_proto::v1::System = serde_json::from_value(v.clone()).unwrap();
    assert!(!swiftly_engine_client::livetv::lists_live_tv(&without));
    v["features"].as_array_mut().unwrap().push("livetv".into());
    let with: swiftly_proto::v1::System = serde_json::from_value(v).unwrap();
    assert!(swiftly_engine_client::livetv::lists_live_tv(&with));
}
