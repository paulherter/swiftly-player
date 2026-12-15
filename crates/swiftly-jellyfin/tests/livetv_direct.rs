//! Which address a live channel is played at: its own public address (M3U tuner entry, `IsRemote`, `Http`) or the
//! server's conversion. Server rule: Jellyfin 12 `M3UTunerHost.CreateMediaSourceInfo` sets `SupportsDirectPlay`
//! to false for every manifest path, so a public HLS channel always arrives with `SupportsDirectPlay=false`.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_livetv::{ChannelId, LiveStreamHandle, PlayMethod as LivePlayMethod};
use swiftly_net::MockTransport;

const BASE: &str = "https://tv.example.de";
const TRANSCODE: &str =
    "/videos/c1/master.m3u8?MediaSourceId=s1&TranscodeReasons=ContainerNotSupported&ApiKey=TOKEN";

fn source(over: Value) -> Value {
    let mut s = json!({
        "Id": "s1", "Protocol": "Http", "Container": "hls", "IsRemote": true,
        "Path": "https://live.example.org/ch/master.m3u8",
        "SupportsDirectPlay": false, "SupportsDirectStream": false, "RequiresLooping": false,
        "LiveStreamId": "ls1", "TranscodingUrl": TRANSCODE, "MediaStreams": []
    });
    for (k, v) in over.as_object().unwrap() {
        s[k] = v.clone();
    }
    s
}

fn open(src: &Value) -> LiveStreamHandle {
    let body = json!({"MediaSources": [src], "PlaySessionId": "ps1"}).to_string();
    let mock = MockTransport::new().route("PlaybackInfo", 200, &body);
    let c =
        JellyfinClient::new(mock, BASE, ClientConfig::new("dev", "Test", "1.0")).expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: BASE.into(),
        kind: ServerKind::Jellyfin,
    }));
    block_on(c.open_live_stream(&ChannelId("ch".into()), &json!({}), 20_000_000, 1))
        .expect("handle")
}

#[test]
fn a_public_hls_channel_the_server_refuses_to_direct_play_is_read_at_its_own_address() {
    let h = open(&source(json!({})));
    assert_eq!(h.url.expose(), "https://live.example.org/ch/master.m3u8");
    assert_eq!(h.method, LivePlayMethod::DirectPlay);
}

#[test]
fn a_manifest_with_a_query_string_still_counts_as_a_manifest() {
    let h = open(&source(
        json!({"Path": "https://live.example.org/ch/index.M3U8?token=1"}),
    ));
    assert_eq!(
        h.url.expose(),
        "https://live.example.org/ch/index.M3U8?token=1"
    );
}

#[test]
fn the_server_offering_direct_play_is_taken_for_a_non_manifest_source() {
    let h = open(&source(
        json!({"Path": "https://live.example.org/ch/stream.ts", "Container": "mpegts", "SupportsDirectPlay": true}),
    ));
    assert_eq!(h.url.expose(), "https://live.example.org/ch/stream.ts");
    assert_eq!(h.method, LivePlayMethod::DirectPlay);
}

#[test]
fn a_non_manifest_source_without_the_servers_yes_is_converted() {
    let h = open(&source(
        json!({"Path": "https://live.example.org/ch/stream.ts", "Container": "mpegts"}),
    ));
    assert!(
        h.url
            .expose()
            .starts_with("https://tv.example.de/videos/c1/master.m3u8?"),
        "{}",
        h.url.expose()
    );
    assert_ne!(h.method, LivePlayMethod::DirectPlay);
}

#[test]
fn a_source_in_the_local_network_is_converted() {
    let h = open(&source(
        json!({"IsRemote": false, "Path": "http://192.168.1.5/ch/master.m3u8"}),
    ));
    assert!(
        h.url.expose().starts_with("https://tv.example.de/videos/"),
        "{}",
        h.url.expose()
    );
}

#[test]
fn a_source_the_server_must_loop_is_converted() {
    let h = open(&source(json!({"RequiresLooping": true})));
    assert!(
        h.url.expose().starts_with("https://tv.example.de/videos/"),
        "{}",
        h.url.expose()
    );
}

#[test]
fn a_non_http_source_is_converted() {
    let h = open(&source(
        json!({"Protocol": "Rtsp", "Path": "rtsp://live.example.org/ch.m3u8"}),
    ));
    assert!(
        h.url.expose().starts_with("https://tv.example.de/videos/"),
        "{}",
        h.url.expose()
    );
}
