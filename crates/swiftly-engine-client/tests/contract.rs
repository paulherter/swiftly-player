//! Contract tests: every recorded v1 answer (`crates/swiftly-proto/tests/fixtures/v1`) goes through the
//! client over the mock transport; no network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use futures_executor::block_on;
use swiftly_engine_client::v1::play::PlanRequest;
use swiftly_engine_client::v1::{HealthStatus, Id, ItemKind, LibraryKind, UserDataPatch};
use swiftly_engine_client::{ApiCode, EngineClient, EngineConfig, EngineError, ItemsQuery};
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_net::{Method, MockTransport, Url};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-proto/tests/fixtures/v1")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn id(hex: &str) -> Id {
    hex.parse().unwrap()
}

const MOVIE: &str = "00000000000000000000000000001007";

fn client(mock: MockTransport) -> EngineClient<MockTransport> {
    let c = EngineClient::new(
        mock,
        "http://engine.test:8098/base",
        EngineConfig {
            device_id: "dev-1".into(),
            device_name: "Test Phone".into(),
            client: "Swiftly Player".into(),
            client_version: "1.1.2".into(),
        },
    )
    .unwrap();
    c.set_token(Some("tok".into()));
    c
}

#[test]
fn system_decodes_without_a_token() {
    let c = client(MockTransport::new().route("/system", 200, &fixture("system")));
    c.set_token(None);
    let s = block_on(c.system()).unwrap();
    assert_eq!(s.product, "swiftly-engine");
    assert_eq!(s.api_version, "1.0");
    assert_eq!(s.status, HealthStatus::Ok);
    assert!(s.features.iter().any(|f| f == "play-plan"));
    assert!(!s.requests_enabled);
    let r = c.transport().last_request().unwrap();
    assert_eq!(
        r.url.as_str(),
        "http://engine.test:8098/base/swiftly/v1/system"
    );
    assert!(r.header("Authorization").is_none());
}

#[test]
fn own_headers_go_with_the_request() {
    let base = "http://gated-engine.test:8098/base";
    let gate = "made-up, with,commas";
    OwnHeaders::set_down(
        &[OwnHeader::new("X-Gate", gate)],
        &Url::parse(base).unwrap(),
    );
    for (address, expected) in [(base, Some(gate)), ("http://engine.test:8098/base", None)] {
        let mock = MockTransport::new().route("/system", 200, &fixture("system"));
        let c = EngineClient::new(
            mock,
            address,
            EngineConfig {
                device_id: "dev-1".into(),
                device_name: "Test Phone".into(),
                client: "Swiftly Player".into(),
                client_version: "1.1.2".into(),
            },
        )
        .unwrap();
        block_on(c.system()).unwrap();
        let r = c.transport().last_request().unwrap();
        assert_eq!(r.header("X-Gate"), expected, "{address}");
    }
}

#[test]
fn login_keeps_the_token_and_sends_the_device() {
    let c = client(MockTransport::new().route("/auth/login", 200, &fixture("auth-login")));
    c.set_token(None);
    let out = block_on(c.login("alice", Some("pw"))).unwrap();
    assert_eq!(out.user.name, "alice");
    assert_eq!(out.token.expose(), "fixture-token");
    assert_eq!(c.token().as_deref(), Some("fixture-token"));
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Post);
    let body: serde_json::Value = serde_json::from_slice(r.body.as_ref().unwrap()).unwrap();
    assert_eq!(body["username"], "alice");
    assert_eq!(body["password"], "pw");
    assert_eq!(body["deviceId"], "dev-1");
    assert_eq!(body["deviceName"], "Test Phone");
    assert_eq!(body["client"], "Swiftly Player");
}

#[test]
fn me_libraries_and_bearer_header() {
    let c = client(
        MockTransport::new()
            .route("/me", 200, &fixture("me"))
            .route("/libraries", 200, &fixture("libraries")),
    );
    let me = block_on(c.me()).unwrap();
    assert_eq!(me.device_name, "Fixture TV");
    assert_eq!(me.parental_rating, None);
    assert!(!me.user.is_admin);
    assert_eq!(
        c.transport()
            .last_request()
            .unwrap()
            .header("Authorization"),
        Some("Bearer tok")
    );
    let libs = block_on(c.libraries()).unwrap().libraries;
    assert_eq!(libs.len(), 3);
    assert_eq!(libs[1].kind, LibraryKind::Shows);
    assert_eq!(libs[2].name, "Private");
}

#[test]
fn home_is_one_call() {
    let c = client(MockTransport::new().route("/home", 200, &fixture("home")));
    let home = block_on(c.home(Some(12))).unwrap();
    assert!(home.continue_watching.is_empty());
    assert!(!home.latest.is_empty());
    assert!(!home.latest[0].items.is_empty());
    assert_eq!(c.transport().requests().len(), 1);
    assert_eq!(
        c.transport().last_request().unwrap().url.query(),
        Some("limit=12")
    );
}

#[test]
fn items_and_item() {
    let c = client(
        MockTransport::new()
            .route("/items", 200, &fixture("items"))
            .route(&format!("/items/{MOVIE}"), 200, &fixture("item"))
            .route(
                "/items/0000000000000000000000000000100d",
                200,
                &fixture("item-episode"),
            ),
    );
    let q = ItemsQuery {
        library_id: Some(id("00000000000000000000000000001001")),
        kind: Some("movie".into()),
        limit: Some(50),
        ..ItemsQuery::default()
    };
    let page = block_on(c.items(&q)).unwrap();
    assert!(!page.items.is_empty());
    assert_eq!(page.items[0].kind, ItemKind::Movie);
    assert_eq!(
        c.transport().last_request().unwrap().url.query(),
        Some("libraryId=00000000000000000000000000001001&kind=movie&limit=50")
    );

    let item = block_on(c.item(&id(MOVIE))).unwrap();
    assert_eq!(item.id.to_string(), MOVIE);
    assert_eq!(item.runtime_ms, Some(100_000));
    assert_eq!(item.image.as_ref().unwrap().tag, "t1");
    assert_eq!(item.files[0].container.as_deref(), Some("matroska,webm"));

    let ep = block_on(c.item(&id("0000000000000000000000000000100d"))).unwrap();
    assert_eq!(ep.kind, ItemKind::Episode);
    assert_eq!((ep.season_number, ep.episode_number), (Some(1), Some(1)));
    assert_eq!(
        ep.parent_id.unwrap().to_string(),
        "0000000000000000000000000000100c"
    );
}

#[test]
fn user_data_get_and_patch() {
    let c = client(
        MockTransport::new()
            .route_method(
                Method::Get,
                &format!("/user-data/{MOVIE}"),
                200,
                &fixture("user-data"),
            )
            .route_method(
                Method::Patch,
                &format!("/user-data/{MOVIE}"),
                200,
                &fixture("user-data-patched"),
            ),
    );
    let before = block_on(c.user_data(&id(MOVIE))).unwrap();
    assert!(!before.played);
    assert_eq!(before.position_ms, 0);
    let patch = UserDataPatch {
        played: Some(true),
        ..UserDataPatch::default()
    };
    let after = block_on(c.patch_user_data(&id(MOVIE), &patch)).unwrap();
    assert!(after.played);
    assert_eq!(after.play_count, 1);
    assert_eq!(after.last_played_at, Some(1_700_000_000_000));
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.method, Method::Patch);
    assert_eq!(
        String::from_utf8(r.body.unwrap()).unwrap(),
        r#"{"played":true,"isFavorite":null,"positionMs":null}"#
    );
}

#[test]
fn playback_plan_carries_the_player_fields() {
    let c = client(MockTransport::new().route("/playback/plan", 200, &fixture("playback-plan")));
    let req = PlanRequest {
        item_id: id(MOVIE),
        file_id: None,
        play_session_id: None,
        capabilities_id: Some("dfe94fb9d80c74ecdcca2af88e0fa784".into()),
        capabilities: None,
        start_ms: Some(0),
        audio_index: None,
        subtitle_index: None,
        max_bitrate_kbps: None,
    };
    let plan = block_on(c.playback_plan(&req)).unwrap();
    assert_eq!(plan.file_id.to_string(), "00000000000000000000000000001008");
    assert_eq!(plan.container, "matroska,webm");
    assert_eq!(plan.duration_ms, Some(100_000));
    assert_eq!(plan.audio_index, Some(1));
    assert_eq!(plan.streams.len(), 3);
    assert_eq!(plan.streams[1].language.as_deref(), Some("eng"));
    assert!(plan.segments.is_empty() && plan.chapters.is_empty());
    assert_eq!(c.transport().last_request().unwrap().method, Method::Post);
}

#[test]
fn sync_pages_changes() {
    let c = client(MockTransport::new().route("/sync", 200, &fixture("sync")));
    let page = block_on(c.sync(Some("c1"), Some(100))).unwrap();
    assert!(page.changes.len() >= 4);
    assert!(!page.cursor.is_empty());
    assert_eq!(
        c.transport().last_request().unwrap().url.query(),
        Some("since=c1&limit=100")
    );
}

#[test]
fn error_fixture_maps_to_the_error_enum() {
    let c = client(MockTransport::new().route("/me", 404, &fixture("error")));
    let e = block_on(c.me()).unwrap_err();
    assert_eq!(e.code(), Some(&ApiCode::NotFound));
    match e {
        EngineError::Api { status, body, .. } => {
            assert_eq!(status, 404);
            assert_eq!(body.request_id, "8fba5f39a59a1aeea341bb38745cd023");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn error_code_table() {
    for (word, code) in [
        ("unauthorized", ApiCode::Unauthorized),
        ("cursor_expired", ApiCode::CursorExpired),
        ("capabilities_unknown", ApiCode::CapabilitiesUnknown),
        ("rate_limited", ApiCode::RateLimited),
        ("brand_new", ApiCode::Other("brand_new".into())),
    ] {
        assert_eq!(ApiCode::from_code(word), code);
    }
}

#[test]
fn non_json_error_and_missing_token() {
    let c = client(MockTransport::new().route("/home", 502, "<html>bad gateway</html>"));
    match block_on(c.home(None)).unwrap_err() {
        EngineError::Status { status, body } => {
            assert_eq!(status, 502);
            assert!(body.unwrap().contains("bad gateway"));
        }
        other => panic!("{other:?}"),
    }
    c.set_token(None);
    assert_eq!(
        block_on(c.home(None)).unwrap_err(),
        EngineError::NotSignedIn
    );
}

#[test]
fn bad_address_is_refused() {
    let cfg = EngineConfig {
        device_id: String::new(),
        device_name: String::new(),
        client: String::new(),
        client_version: String::new(),
    };
    assert!(matches!(
        EngineClient::new(MockTransport::new(), "ftp://x", cfg),
        Err(EngineError::InvalidUrl)
    ));
}
