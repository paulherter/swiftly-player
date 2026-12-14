//! One test per v1 call added for the Player: Quick Connect, people, person, extras, search,
//! capabilities, prepare, progress, stop and bandwidth. The answers are built from the recorded
//! item fixture; no network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_engine_client::v1::ExtraKind;
use swiftly_engine_client::v1::play::{Capabilities, PrepareRequest, ProgressRequest, StopRequest};
use swiftly_engine_client::{ApiCode, EngineClient, EngineConfig, EngineError};
use swiftly_net::{HttpResponse, Method, MockTransport};

const MOVIE: &str = "00000000000000000000000000001007";
const PERSON: &str = "00000000000000000000000000002001";

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-proto/tests/fixtures/v1")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn item_json() -> Value {
    serde_json::from_str(&fixture("item")).unwrap()
}

fn client(mock: MockTransport) -> EngineClient<MockTransport> {
    let c = EngineClient::new(
        mock,
        "http://engine.test:8098/base",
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

fn body_of(c: &EngineClient<MockTransport>) -> Value {
    let r = c.transport().last_request().unwrap();
    serde_json::from_slice(r.body.as_ref().unwrap()).unwrap()
}

fn id(hex: &str) -> swiftly_engine_client::v1::Id {
    hex.parse().unwrap()
}

#[test]
fn quick_connect_start_sends_the_device_and_needs_no_token() {
    let answer = json!({"code": "123456", "secret": "s3cret", "expiresAt": 1_700_000_300_000_i64,
        "qr": "swiftly://quickconnect?server=http%3A%2F%2Fengine.test&code=123456"});
    let c = client(MockTransport::new().route("/auth/quick-connect", 200, &answer.to_string()));
    c.set_token(None);
    let out = block_on(c.quick_connect_start()).unwrap();
    assert_eq!(out.code, "123456");
    assert_eq!(out.secret.expose(), "s3cret");
    assert!(out.qr.starts_with("swiftly://quickconnect?"));
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url.as_str(),
        "http://engine.test:8098/base/swiftly/v1/auth/quick-connect"
    );
    assert!(r.header("Authorization").is_none());
    let b = body_of(&c);
    assert_eq!(b["deviceId"], "dev-1");
    assert_eq!(b["deviceName"], "Test TV");
    assert_eq!(b["client"], "Swiftly Player");
    assert_eq!(b["clientVersion"], "1.1.2");
}

#[test]
fn quick_connect_poll_approved_keeps_the_token() {
    let c =
        client(MockTransport::new().route("/auth/quick-connect/poll", 200, &fixture("auth-login")));
    c.set_token(None);
    let out = block_on(c.quick_connect_poll("s3cret")).unwrap().unwrap();
    assert_eq!(out.user.name, "alice");
    assert_eq!(c.token().as_deref(), Some("fixture-token"));
    assert_eq!(body_of(&c)["secret"], "s3cret");
}

#[test]
fn quick_connect_poll_outlasts_the_engines_25_second_hold() {
    let c = client(MockTransport::new().route("/auth/quick-connect/poll", 204, ""));
    block_on(c.quick_connect_poll("s3cret")).unwrap();
    let t = c.transport().last_request().unwrap().timeout.unwrap();
    assert!(t > std::time::Duration::from_secs(25), "{t:?}");
}

#[test]
fn quick_connect_poll_204_means_ask_again() {
    let c = client(MockTransport::new().route("/auth/quick-connect/poll", 204, ""));
    c.set_token(None);
    assert!(block_on(c.quick_connect_poll("s3cret")).unwrap().is_none());
    assert_eq!(c.token(), None);
}

#[test]
fn quick_connect_poll_unknown_code_is_not_found() {
    let c = client(MockTransport::new().route("/auth/quick-connect/poll", 404, &fixture("error")));
    let e = block_on(c.quick_connect_poll("dead")).err().unwrap();
    assert_eq!(e.code(), Some(&ApiCode::NotFound));
}

#[test]
fn quick_connect_info_needs_the_token() {
    let answer = json!({"code": "123456", "client": "Swiftly Player", "deviceName": "Test TV",
        "clientVersion": "1.1.2", "approved": false, "expiresAt": 1_700_000_300_000_i64});
    let c =
        client(MockTransport::new().route("/auth/quick-connect/123456", 200, &answer.to_string()));
    let info = block_on(c.quick_connect_info("123456")).unwrap();
    assert_eq!(info.device_name, "Test TV");
    assert!(!info.approved);
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Get);
    assert_eq!(r.header("Authorization"), Some("Bearer tok"));
    c.set_token(None);
    assert_eq!(
        block_on(c.quick_connect_info("123456")).unwrap_err(),
        EngineError::NotSignedIn
    );
}

#[test]
fn quick_connect_approve_and_deny_post_without_a_body() {
    for verb in ["approve", "deny"] {
        let c = client(MockTransport::new().route(
            &format!("/auth/quick-connect/123456/{verb}"),
            204,
            "",
        ));
        if verb == "approve" {
            block_on(c.quick_connect_approve("123456")).unwrap();
        } else {
            block_on(c.quick_connect_deny("123456")).unwrap();
        }
        let r = c.transport().last_request().unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(
            r.url.as_str(),
            format!("http://engine.test:8098/base/swiftly/v1/auth/quick-connect/123456/{verb}")
        );
        assert_eq!(r.header("Authorization"), Some("Bearer tok"));
        assert!(r.body.is_none());
    }
}

#[test]
fn quick_connect_approve_and_deny_404_for_dead_and_malformed_codes() {
    for code in ["123456", "12ab"] {
        for verb in ["approve", "deny"] {
            let c = client(MockTransport::new().route(
                &format!("/auth/quick-connect/{code}/{verb}"),
                404,
                &fixture("error"),
            ));
            let e = if verb == "approve" {
                block_on(c.quick_connect_approve(code))
            } else {
                block_on(c.quick_connect_deny(code))
            }
            .unwrap_err();
            assert_eq!(e.code(), Some(&ApiCode::NotFound));
        }
    }
}

#[test]
fn quick_connect_approve_and_deny_need_the_token() {
    let c = client(MockTransport::new().route("/deny", 204, ""));
    c.set_token(None);
    assert_eq!(
        block_on(c.quick_connect_approve("123456")).unwrap_err(),
        EngineError::NotSignedIn
    );
    assert_eq!(
        block_on(c.quick_connect_deny("123456")).unwrap_err(),
        EngineError::NotSignedIn
    );
}

#[test]
fn people_of_an_item() {
    let answer = json!({"people": [
        {"id": PERSON, "name": "Ada", "kind": "actor", "role": "Eve", "imageTag": "p1"},
        {"id": "00000000000000000000000000002002", "name": "Bob", "kind": "director"}]});
    let c = client(MockTransport::new().route(
        &format!("/items/{MOVIE}/people"),
        200,
        &answer.to_string(),
    ));
    let page = block_on(c.people(&id(MOVIE))).unwrap();
    assert_eq!(page.people.len(), 2);
    assert_eq!(page.people[0].role.as_deref(), Some("Eve"));
    assert_eq!(page.people[1].image_tag, None);
}

#[test]
fn person_with_credits() {
    let answer = json!({"id": PERSON, "name": "Ada", "overview": "Actor.", "birthDate": 1000,
        "imageTag": "p1", "credits": [item_json()]});
    let c =
        client(MockTransport::new().route(&format!("/persons/{PERSON}"), 200, &answer.to_string()));
    let p = block_on(c.person(&id(PERSON))).unwrap();
    assert_eq!(p.name, "Ada");
    assert_eq!(p.birth_date, Some(1000));
    assert_eq!(p.credits.len(), 1);
    assert_eq!(p.credits[0].id.to_string(), MOVIE);
}

#[test]
fn extras_of_an_item() {
    let answer = json!({"items": [
        {"id": "00000000000000000000000000003001", "kind": "trailer", "title": "Trailer", "runtimeMs": 90000},
        {"id": "00000000000000000000000000003002", "kind": "something_new", "title": "X"}]});
    let c = client(MockTransport::new().route(
        &format!("/items/{MOVIE}/extras"),
        200,
        &answer.to_string(),
    ));
    let list = block_on(c.extras(&id(MOVIE))).unwrap();
    assert_eq!(list.items[0].kind, ExtraKind::Trailer);
    assert_eq!(list.items[0].runtime_ms, Some(90000));
    assert_eq!(list.items[1].kind, ExtraKind::Unknown);
}

#[test]
fn search_sends_query_kinds_and_limit() {
    let answer = json!({"movies": [item_json()], "series": [], "episodes": [], "music": [],
        "people": [{"id": PERSON, "name": "Ada"}]});
    let c = client(MockTransport::new().route("/search", 200, &answer.to_string()));
    let hits =
        block_on(c.search("ada lovelace", &["movie".into(), "series".into()], Some(20))).unwrap();
    assert_eq!(hits.movies.len(), 1);
    assert_eq!(hits.people[0].name, "Ada");
    assert_eq!(
        c.transport().last_request().unwrap().url.query(),
        Some("q=ada+lovelace&kinds=movie%2Cseries&limit=20")
    );
    block_on(c.search("x", &[], None)).unwrap();
    assert_eq!(
        c.transport().last_request().unwrap().url.query(),
        Some("q=x")
    );
}

#[test]
fn playback_capabilities_answers_an_id() {
    let c = client(MockTransport::new().route(
        "/playback/capabilities",
        200,
        r#"{"capabilitiesId":"abc123"}"#,
    ));
    let caps = Capabilities {
        containers: vec!["mp4".into()],
        video_codecs: vec!["h264".into()],
        hdr: true,
        ..Capabilities::default()
    };
    let out = block_on(c.playback_capabilities(&caps)).unwrap();
    assert_eq!(out.capabilities_id, "abc123");
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Post);
    assert!(r.url.path().ends_with("/swiftly/v1/playback/capabilities"));
    let b = body_of(&c);
    assert_eq!(b["videoCodecs"][0], "h264");
    assert_eq!(b["hdr"], true);
}

#[test]
fn playback_prepare_answers_the_session() {
    let c = client(MockTransport::new().route(
        "/playback/prepare",
        200,
        &json!({"playSessionId": "ps-1", "fileId": "00000000000000000000000000001008"}).to_string(),
    ));
    let out = block_on(c.playback_prepare(&PrepareRequest {
        item_id: id(MOVIE),
        file_id: None,
    }))
    .unwrap();
    assert_eq!(out.play_session_id, "ps-1");
    assert_eq!(out.file_id.to_string(), "00000000000000000000000000001008");
    let b = body_of(&c);
    assert_eq!(b["itemId"], MOVIE);
    assert!(b.get("fileId").is_none());
}

#[test]
fn playback_progress_and_stop_post_to_the_session() {
    let c = client(
        MockTransport::new()
            .route("/playback/ps-1/progress", 204, "")
            .route("/playback/ps-1/stop", 200, "{}"),
    );
    block_on(c.playback_progress(
        "ps-1",
        &ProgressRequest {
            position_ms: 12_000,
            paused: true,
            audio_index: Some(1),
            subtitle_index: None,
        },
    ))
    .unwrap();
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Post);
    assert!(r.url.path().ends_with("/swiftly/v1/playback/ps-1/progress"));
    assert_eq!(r.header("Authorization"), Some("Bearer tok"));
    let b = body_of(&c);
    assert_eq!(b["positionMs"], 12_000);
    assert_eq!(b["paused"], true);
    assert_eq!(b["audioIndex"], 1);
    assert!(b.get("subtitleIndex").is_none());

    block_on(c.playback_stop(
        "ps-1",
        &StopRequest {
            position_ms: 99_000,
        },
    ))
    .unwrap();
    assert!(
        c.transport()
            .last_request()
            .unwrap()
            .url
            .path()
            .ends_with("/playback/ps-1/stop")
    );
    assert_eq!(body_of(&c)["positionMs"], 99_000);
}

#[test]
fn a_session_id_cannot_leave_its_path_segment() {
    let c = client(MockTransport::new().route("/stop", 204, ""));
    block_on(c.playback_stop("a/../b?x", &StopRequest { position_ms: 1 })).unwrap();
    let u = c.transport().last_request().unwrap().url;
    assert!(u.path().ends_with("/playback/a%2F..%2Fb%3Fx/stop"), "{u}");
    assert_eq!(u.query(), None);
}

#[test]
fn progress_failure_maps_to_the_error() {
    let c = client(MockTransport::new().route("/playback/gone/progress", 404, &fixture("error")));
    let e = block_on(c.playback_progress(
        "gone",
        &ProgressRequest {
            position_ms: 0,
            paused: false,
            audio_index: None,
            subtitle_index: None,
        },
    ))
    .unwrap_err();
    assert_eq!(e.code(), Some(&ApiCode::NotFound));
}

#[test]
fn bandwidth_counts_the_bytes_and_reads_the_last_test() {
    let c = client(
        MockTransport::new()
            .route_response(
                "/playback/bandwidth/last",
                HttpResponse::new(200, br#"{"kbps":42000}"#.to_vec()),
            )
            .route_response(
                "/playback/bandwidth",
                HttpResponse::new(200, vec![0u8; 4096]),
            ),
    );
    assert_eq!(block_on(c.bandwidth_download()).unwrap(), 4096);
    assert_eq!(block_on(c.bandwidth_last()).unwrap().kbps, Some(42000));
}

#[test]
fn bandwidth_last_without_a_test_is_empty() {
    let c = client(MockTransport::new().route("/playback/bandwidth/last", 200, "{}"));
    assert_eq!(block_on(c.bandwidth_last()).unwrap().kbps, None);
}
