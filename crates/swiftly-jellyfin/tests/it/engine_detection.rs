//! PL-A2: the address check asks `/swiftly/v1/system` first (3 s, `product == "swiftly-engine"`), then the old
//! classifier. Table of recorded answers: Engine, Jellyfin, Emby, Plex, a timeout, an unknown product.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::Duration;

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, Detected, JellyfinClient, ServerKind};
use swiftly_net::{ErrorKind, MockTransport, url_error};

const ENGINE: &str = "swiftly/v1/system";
const PUBLIC: &str = "System/Info/Public";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn text(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).expect("fixture")
}

fn client(mock: MockTransport) -> JellyfinClient<MockTransport> {
    JellyfinClient::new(
        mock,
        "https://tv.example.de",
        ClientConfig::new("dev1", "Test", "1.0"),
    )
    .expect("client")
}

fn engine_answer() -> MockTransport {
    MockTransport::new().route_fixture(ENGINE, fixture("engine_system.json"))
}

fn jellyfin_answer(m: MockTransport) -> MockTransport {
    m.route(PUBLIC, 200, &text("detect_jellyfin_public.json"))
}

/// What a row of the table expects.
#[derive(Debug, PartialEq)]
enum Want {
    Kind(ServerKind),
    Failed,
}

fn run(mock: MockTransport) -> (Want, Option<Detected>) {
    match block_on(client(mock).detect()) {
        Ok(d) => (Want::Kind(d.kind()), Some(d)),
        Err(_) => (Want::Failed, None),
    }
}

#[test]
fn recorded_answers_pick_the_kind() {
    let timeout = || ErrorKind::Network {
        code: url_error::TIMED_OUT,
    };
    let table: Vec<(&str, MockTransport, Want)> = vec![
        ("engine", engine_answer(), Want::Kind(ServerKind::Swiftly)),
        (
            "jellyfin: no engine route",
            jellyfin_answer(MockTransport::new().route(ENGINE, 404, "Not Found")),
            Want::Kind(ServerKind::Jellyfin),
        ),
        (
            "emby",
            MockTransport::new().route(ENGINE, 404, "").route(
                PUBLIC,
                200,
                &text("detect_emby_public.json"),
            ),
            Want::Kind(ServerKind::Emby),
        ),
        (
            "plex answers 401 xml everywhere: not an engine, not reachable as Jellyfin",
            MockTransport::new()
                .route(ENGINE, 401, &text("detect_plex_unauthorized.xml"))
                .route(PUBLIC, 401, &text("detect_plex_unauthorized.xml")),
            Want::Failed,
        ),
        (
            "engine probe times out: the old classifier still runs",
            jellyfin_answer(MockTransport::new().route_error(ENGINE, timeout())),
            Want::Kind(ServerKind::Jellyfin),
        ),
        (
            "unknown product on the engine path is no engine",
            jellyfin_answer(MockTransport::new().route(
                ENGINE,
                200,
                &text("detect_unknown_product.json"),
            )),
            Want::Kind(ServerKind::Jellyfin),
        ),
        (
            "engine route answers non-json (a web page)",
            jellyfin_answer(MockTransport::new().route(ENGINE, 200, "<html>hi</html>")),
            Want::Kind(ServerKind::Jellyfin),
        ),
        (
            "nothing answers at all",
            MockTransport::new()
                .route_error(ENGINE, timeout())
                .route_error(PUBLIC, timeout()),
            Want::Failed,
        ),
    ];
    for (name, mock, want) in table {
        let (got, _) = run(mock);
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn the_engine_answer_is_read_by_features_not_by_version() {
    let (_, found) = run(engine_answer());
    let Some(Detected::Engine(e)) = found else {
        panic!("engine not detected");
    };
    assert_eq!(e.version.as_deref(), Some("0"), "fixture says version 0");
    assert!(e.has("play-plan") && e.has("requests") && e.has("sync"));
    assert!(!e.has("something-new"));
    assert_eq!(e.features.len(), 15);
    assert_eq!(
        Detected::Engine(e).public_info().server_name.as_deref(),
        Some("Test Engine")
    );
}

#[test]
fn the_engine_question_comes_first_and_has_three_seconds() {
    let mock = jellyfin_answer(MockTransport::new().route(ENGINE, 404, ""));
    let c = client(mock);
    block_on(c.detect()).expect("detect");
    let seen = c.transport().requests();
    assert!(
        seen[0].url.path().ends_with("/swiftly/v1/system"),
        "{:?}",
        seen[0].url
    );
    assert_eq!(seen[0].timeout, Some(Duration::from_secs(3)));
    assert!(seen[1].url.path().ends_with("/System/Info/Public"));
}

#[test]
fn an_engine_never_asks_the_old_endpoint() {
    let c = client(engine_answer());
    block_on(c.detect()).expect("detect");
    assert_eq!(c.transport().requests().len(), 1);
}

#[test]
fn an_engine_that_says_nothing_of_requests_has_none() {
    let body = r#"{"product":"swiftly-engine","apiVersion":"1.0","features":[]}"#;
    let (_, found) = run(MockTransport::new().route(ENGINE, 200, body));
    let Some(Detected::Engine(e)) = found else {
        panic!("engine");
    };
    assert!(!e.requests_on());
    let on = r#"{"product":"swiftly-engine","requestsEnabled":true}"#;
    let (_, found) = run(MockTransport::new().route(ENGINE, 200, on));
    let Some(Detected::Engine(e)) = found else {
        panic!("engine");
    };
    assert!(e.requests_on());
    let off = r#"{"product":"swiftly-engine","requestsEnabled":false}"#;
    let (_, found) = run(MockTransport::new().route(ENGINE, 200, off));
    let Some(Detected::Engine(e)) = found else {
        panic!("engine");
    };
    assert!(!e.requests_on());
    // The recorded fixture has the switch off.
    let (_, found) = run(engine_answer());
    let Some(Detected::Engine(e)) = found else {
        panic!("engine");
    };
    assert!(!e.requests_on());
}

#[test]
fn an_engine_session_stores_kind_swiftly_and_an_old_blob_loads_as_jellyfin() {
    use swiftly_jellyfin::Session;
    let engine = Session {
        access_token: "t".into(),
        user_id: "u".into(),
        user_name: "n".into(),
        server_url: "https://e.test".into(),
        kind: ServerKind::Swiftly,
    };
    let json = serde_json::to_string(&engine).expect("encode");
    assert!(json.contains(r#""kind":"swiftly""#), "{json}");
    assert_eq!(
        serde_json::from_str::<Session>(&json).expect("decode"),
        engine
    );
    // A blob an older version wrote has no `kind` at all.
    let old = r#"{"accessToken":"t","userID":"u","userName":"n","serverURL":"https://j.test"}"#;
    assert_eq!(
        serde_json::from_str::<Session>(old).expect("decode").kind,
        ServerKind::Jellyfin
    );
}
