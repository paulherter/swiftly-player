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

/// What Jellyfin answers for a channel of an M3U tuner with "AllowStreamSharing" and a TS source: it reads the source itself
/// (`SharedHttpStream`), `Path` is its own loopback address, direct play is on and no conversion is offered.
fn shared_ts() -> Value {
    json!({
        "IsRemote": false, "Container": "ts", "SupportsDirectPlay": true, "SupportsDirectStream": true,
        "Path": "http://127.0.0.1:8096/LiveTv/LiveStreamFiles/5f1c/stream.ts", "TranscodingUrl": null
    })
}

fn client(mock: MockTransport) -> JellyfinClient<MockTransport> {
    let c =
        JellyfinClient::new(mock, BASE, ClientConfig::new("dev", "Test", "1.0")).expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: BASE.into(),
        kind: ServerKind::Jellyfin,
    }));
    c
}

#[test]
fn a_shared_stream_the_server_lets_play_directly_is_read_through_the_server() {
    let h = open(&source(shared_ts()));
    let url = h.url.expose();
    assert!(
        url.starts_with("https://tv.example.de/Videos/ch/stream?static=true&"),
        "{url}"
    );
    for part in [
        "mediaSourceId=s1",
        "liveStreamId=ls1",
        "playSessionId=ps1",
        "=TOKEN",
    ] {
        assert!(url.contains(part), "{part} is missing in {url}");
    }
    assert_eq!(h.method, LivePlayMethod::DirectPlay);
}

#[test]
fn a_shared_stream_with_a_conversion_offered_is_still_converted() {
    let mut src = shared_ts();
    src["TranscodingUrl"] = json!(TRANSCODE);
    let h = open(&source(src));
    assert!(
        h.url
            .expose()
            .starts_with("https://tv.example.de/videos/c1/master.m3u8?"),
        "{}",
        h.url.expose()
    );
}

#[test]
fn a_track_change_of_a_shared_stream_keeps_playing_through_the_server() {
    let body = json!({"MediaSources": [source(shared_ts())], "PlaySessionId": "ps1"}).to_string();
    let mock = MockTransport::new().route("PlaybackInfo", 200, &body);
    let c = client(mock);
    let h = block_on(c.open_live_stream(&ChannelId("ch".into()), &json!({}), 20_000_000, 1))
        .expect("handle");
    let h =
        block_on(c.change_live_tracks(&h, &json!({}), 20_000_000, Some(2), None)).expect("changed");
    assert!(h.url.expose().contains("liveStreamId=ls1"));
    assert_eq!(h.method, LivePlayMethod::DirectPlay);
    assert!(
        c.transport()
            .requests()
            .iter()
            .all(|r| !r.url.as_str().contains("LiveStreams/Close"))
    );
}

#[test]
fn an_open_without_any_address_lets_go_of_its_own_stream_exactly_once() {
    let src =
        source(json!({"IsRemote": false, "SupportsDirectPlay": false, "TranscodingUrl": null}));
    let body = json!({"MediaSources": [src], "PlaySessionId": "ps1"}).to_string();
    for close_status in [204, 500] {
        let mock = MockTransport::new()
            .route("PlaybackInfo", 200, &body)
            .route("LiveStreams/Close", close_status, "");
        let c = client(mock);
        let e = block_on(c.open_live_stream(&ChannelId("ch".into()), &json!({}), 20_000_000, 1))
            .expect_err("no address");
        assert_eq!(e.status, Some(200));
        let closes: Vec<_> = c
            .transport()
            .requests()
            .into_iter()
            .filter(|r| r.url.as_str().contains("LiveStreams/Close"))
            .collect();
        assert_eq!(closes.len(), 1);
        assert!(closes[0].url.as_str().contains("liveStreamId=ls1"));
    }
}

#[test]
fn an_open_without_a_live_stream_id_closes_nothing() {
    let mut src = source(shared_ts());
    src["LiveStreamId"] = json!(null);
    let body = json!({"MediaSources": [src], "PlaySessionId": "ps1"}).to_string();
    let mock = MockTransport::new().route("PlaybackInfo", 200, &body);
    let c = client(mock);
    block_on(c.open_live_stream(&ChannelId("ch".into()), &json!({}), 20_000_000, 1))
        .expect_err("no stream");
    assert_eq!(c.transport().requests().len(), 1);
}
