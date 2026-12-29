//! A Swiftly Engine that starts or rebuilds its database: every route answers 503, its own API with the code `starting`, the
//! Jellyfin routes with a plain text. Every case has a host of its own, because the word of a server is kept per address.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_net::{
    ErrorKind, HttpResponse, MockTransport, TransportReason, is_starting, server_starting,
};

const SYSTEM: &str = "swiftly/v1/system";
const USER: &str = "/Users/u1";
const CODE: &str = r#"{"code":"starting","message":"Der Server startet gerade.","requestId":""}"#;

fn said() -> HttpResponse {
    let mut r = HttpResponse::new(503, CODE);
    r.headers.push(("Retry-After".into(), "5".into()));
    r
}

fn client(mock: MockTransport, host: &str) -> JellyfinClient<MockTransport> {
    let address = format!("https://{host}");
    let c = JellyfinClient::new(mock, &address, ClientConfig::new("dev1", "Test", "1.0"))
        .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "anna".into(),
        server_url: address,
        kind: ServerKind::Jellyfin,
    }));
    c
}

/// How often the Engine's own API was asked.
fn questions(c: &JellyfinClient<MockTransport>) -> usize {
    c.transport()
        .requests()
        .iter()
        .filter(|r| r.url.path().ends_with(SYSTEM))
        .count()
}

/// An account stored as Jellyfin meets the start on a Jellyfin route: the Engine's own API names it, and nobody is signed out.
#[test]
fn a_jellyfin_route_learns_of_the_start_from_the_engine() {
    let host = "engine-starts.test";
    let mock = MockTransport::new()
        .route(USER, 503, "Migrating")
        .route(USER, 200, "{}")
        .route("System/Info/Public", 503, "Migrating")
        .route_response(SYSTEM, said());
    let c = client(mock, host);
    let error = block_on(c.public_system_info()).expect_err("still starting");
    assert!(is_starting(&error), "{error:?}");
    assert!(server_starting(host));
    assert_eq!(questions(&c), 1);

    assert!(
        block_on(c.session_applies_still()),
        "a starting server signed the account out"
    );
    assert!(server_starting(host));
    // It answers again.
    assert!(block_on(c.session_applies_still()));
    assert!(!server_starting(host));
}

/// A 503 from everyone else stays what it was, and nobody is asked a second question unless the text gives a reason to.
#[test]
fn a_503_without_the_code_stays_a_503() {
    let public = "System/Info/Public";
    for (host, body, system, asked) in [
        ("proxy-503.test", "Service Unavailable", said(), 0),
        ("empty-503.test", "", said(), 0),
        (
            "not-an-engine-503.test",
            "Migrating",
            HttpResponse::new(404, "Not Found"),
            1,
        ),
    ] {
        let mock = MockTransport::new()
            .route(public, 503, body)
            .route_response(SYSTEM, system);
        let c = client(mock, host);
        let error = block_on(c.public_system_info()).expect_err("503");
        assert!(
            matches!(error, ErrorKind::Http { status: 503, .. }) && !is_starting(&error),
            "{host}: {error:?}"
        );
        assert!(!server_starting(host), "{host}");
        assert_eq!(questions(&c), asked, "{host}");
    }
}

/// The address check says that the server starts instead of that nothing it knows answers.
#[test]
fn the_address_check_names_the_start() {
    let host = "engine-check.test";
    let c = client(MockTransport::new().route_response(SYSTEM, said()), host);
    let error = block_on(c.detect()).expect_err("still starting");
    assert!(is_starting(&error), "{error:?}");
    assert_eq!(c.transport().requests().len(), 1);
}

/// A server that starts has not switched Quick Connect off.
#[test]
fn quick_connect_is_not_off_during_the_start() {
    let path = "QuickConnect/Initiate";
    let starting = client(
        MockTransport::new()
            .route(path, 503, "Migrating")
            .route_response(SYSTEM, said()),
        "engine-code.test",
    );
    let error = block_on(starting.quick_connect_start()).expect_err("503");
    assert!(is_starting(&error), "{error:?}");

    let off = client(MockTransport::new().route(path, 503, ""), "old-code.test");
    assert_eq!(
        block_on(off.quick_connect_start()).expect_err("off"),
        ErrorKind::Transport(TransportReason::QuickConnectDisabled)
    );
}

/// The same for the device that approves a code.
#[test]
fn approving_a_code_is_not_off_during_the_start() {
    let path = "QuickConnect/Authorize";
    let starting = client(
        MockTransport::new()
            .route(path, 503, "Migrating")
            .route_response(SYSTEM, said()),
        "engine-share.test",
    );
    let error = block_on(starting.quick_connect_share("482915")).expect_err("503");
    assert!(is_starting(&error), "{error:?}");

    let off = client(MockTransport::new().route(path, 503, ""), "old-share.test");
    assert_eq!(
        block_on(off.quick_connect_share("482915")).expect_err("off"),
        ErrorKind::Transport(TransportReason::QuickConnectDisabled)
    );
}
