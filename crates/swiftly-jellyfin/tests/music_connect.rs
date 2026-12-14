//! The Connect calls of the music client against the mock transport: exact address, query, method
//! and body, and the lenient reading of `GET Sessions` (`tests/fixtures/music_sessions.json`).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_jellyfin::{
    ClientConfig, JellyfinClient, MUSIC_COMMANDS, MusicSession, RemoteRequest, ServerKind, Session,
};
use swiftly_net::{ErrorKind, HttpRequest, Method, MockTransport, TransportReason};

const BASE: &str = "https://tv.example.de";

fn client(transport: MockTransport) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        transport,
        BASE,
        ClientConfig::new("dev", "Test", "1.0").program("Swiftly Music"),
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

fn last(c: &JellyfinClient<MockTransport>) -> HttpRequest {
    c.transport().last_request().expect("request")
}

fn query(r: &HttpRequest) -> Vec<(String, String)> {
    r.url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

#[test]
fn sessions_are_asked_for_the_own_account_with_the_long_window() {
    let c = client(
        MockTransport::new().route_fixture("/Sessions", "tests/fixtures/music_sessions.json"),
    );
    let list = block_on(c.music_sessions()).expect("sessions");
    let r = last(&c);
    assert_eq!(r.method, Method::Get);
    assert_eq!(r.url.path(), "/Sessions");
    assert_eq!(
        query(&r),
        vec![
            ("controllableByUserId".to_owned(), "u1".to_owned()),
            ("activeWithinSeconds".to_owned(), "960".to_owned()),
        ]
    );
    // The entry whose Id is a number falls out, the other five read.
    assert_eq!(list.len(), 5);
    let web = list.iter().find(|s| s.id == "s-web").expect("web");
    assert_eq!(web.running.as_ref().map(|i| i.id.as_str()), Some("l2"));
    assert_eq!(web.position_ticks, Some(735_000_000));
    assert_eq!(web.volume, Some(80));
    assert_eq!(web.repeat_mode.as_deref(), Some("RepeatAll"));
    assert_eq!(web.order.as_deref(), Some("Shuffle"));
    assert_eq!(web.entry_id.as_deref(), Some("playlistItem1"));
    assert_eq!(web.queue.len(), 3);
    assert_eq!(web.queue[1].entry_id.as_deref(), Some("playlistItem1"));
    assert!(web.takes_commands && web.plays_audio);
    assert!(web.commands.iter().any(|c| c == "Play"));
    assert!(web.last_check_in.is_some());
    let dash = list.iter().find(|s| s.id == "s-dash").expect("dash");
    assert!(!dash.takes_commands && !dash.plays_audio);
}

#[test]
fn the_server_writing_never_as_year_one_reads_as_no_date() {
    let v = json!([{
        "Id": "s", "LastPlaybackCheckIn": "0001-01-01T00:00:00.0000000Z",
        "LastPausedDate": "0001-01-01T00:00:00Z", "LastActivityDate": "2026-09-24T10:00:00Z",
        "PlayState": {"ShuffleMode": "Shuffle", "PositionTicks": "bad"}
    }]);
    let s = &MusicSession::list_from_value(&v)[0];
    assert_eq!((s.last_check_in, s.last_paused), (None, None));
    assert!(s.last_activity.is_some());
    // Older servers say ShuffleMode; one bad field empties only that field.
    assert_eq!(s.order.as_deref(), Some("Shuffle"));
    assert_eq!(s.position_ticks, None);
    assert!(MusicSession::list_from_value(&json!({"not": "a list"})).is_empty());
}

#[test]
fn capabilities_are_audio_only_and_every_name_is_a_general_command_type() {
    let c = client(MockTransport::new().route_method(
        Method::Post,
        "/Sessions/Capabilities/Full",
        204,
        "",
    ));
    block_on(c.report_music_capabilities()).expect("reported");
    let r = last(&c);
    assert_eq!(r.method, Method::Post);
    let body: Value = serde_json::from_slice(r.body.as_ref().expect("body")).unwrap();
    assert_eq!(body["PlayableMediaTypes"], json!(["Audio"]));
    assert_eq!(body["SupportsMediaControl"], json!(true));
    let known = [
        "Play",
        "PlayState",
        "PlayNext",
        "SetVolume",
        "Mute",
        "Unmute",
        "ToggleMute",
        "SetRepeatMode",
        "SetShuffleQueue",
        "PlayMediaSource",
        "DisplayMessage",
    ];
    let sent = body["SupportedCommands"].as_array().expect("commands");
    assert_eq!(sent.len(), MUSIC_COMMANDS.len());
    for name in sent {
        assert!(known.contains(&name.as_str().unwrap()), "{name}");
    }
}

#[test]
fn a_command_is_a_post_with_the_request_exactly_as_built() {
    let c = client(MockTransport::new());
    block_on(c.remote_post(&RemoteRequest::playstate("s", "Pause"))).expect("sent");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.path()),
        (Method::Post, "/Sessions/s/Playing/Pause")
    );
    assert!(r.body.is_none() && r.url.query().is_none());

    block_on(c.remote_post(&RemoteRequest::seek("s", 61.5))).expect("sent");
    assert_eq!(
        query(&last(&c)),
        vec![("seekPositionTicks".to_owned(), "615000000".to_owned())]
    );

    block_on(c.remote_post(&RemoteRequest::general(
        "s",
        "SetRepeatMode",
        &[("RepeatMode", "RepeatAll")],
    )))
    .expect("sent");
    let r = last(&c);
    assert_eq!(r.url.path(), "/Sessions/s/Command");
    let body: Value = serde_json::from_slice(r.body.as_ref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({"Name": "SetRepeatMode", "Arguments": {"RepeatMode": "RepeatAll"}})
    );

    let ids = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    block_on(c.remote_post(&RemoteRequest::play(
        "s",
        "PlayNow",
        &ids,
        Some(2),
        Some(12.0),
    )))
    .expect("sent");
    let r = last(&c);
    assert_eq!(r.url.path(), "/Sessions/s/Playing");
    assert_eq!(
        query(&r),
        vec![
            ("playCommand".to_owned(), "PlayNow".to_owned()),
            ("itemIds".to_owned(), "a,b,c".to_owned()),
            ("startIndex".to_owned(), "2".to_owned()),
            ("startPositionTicks".to_owned(), "120000000".to_owned()),
        ]
    );
}

#[test]
fn seconds_never_go_out_negative_and_a_refusal_is_a_silent_device() {
    assert_eq!(
        RemoteRequest::seek("s", -5.0).query,
        vec![("seekPositionTicks".to_owned(), "0".to_owned())]
    );
    assert_eq!(
        RemoteRequest::seek("s", f64::NAN).query[0].1,
        "0".to_owned()
    );
    let no_position = RemoteRequest::play("s", "PlayNow", &["a".to_owned()], Some(0), Some(0.0));
    assert!(
        no_position
            .query
            .iter()
            .all(|(k, _)| k != "startPositionTicks")
    );
    let c = client(MockTransport::new().route_method(Method::Post, "/Stop", 500, ""));
    let err = block_on(c.remote_post(&RemoteRequest::playstate("s", "Stop"))).unwrap_err();
    assert_eq!(
        err,
        ErrorKind::Transport(TransportReason::RemoteDeviceSilent)
    );
}
