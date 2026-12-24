//! A1: the request of the desktop's title page over a fake Seerr, the way `seerr_views.rs` drives it: open the sheet, load its
//! quota, tick seasons, press the button. What goes out is `POST /api/v1/request` with `mediaType`, `mediaId` and (series)
//! `seasons`, as Overseerr and Jellyseerr expect it, with the session cookie and a JSON content type.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_net::{HttpRequest, Method, MockTransport};
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient};
use swiftly_vm::{SeerrHub, SeerrRequestResult, SeerrTitleScreen, Shared};

/// Seerr's permission bits: "request" (32) for a plain user, administrator (2) for everything.
const USER: i64 = 32;
const ADMIN: i64 = 2;

fn world(perms: i64) -> Arc<MockTransport> {
    world_answering(perms, 201, r#"{"id":42,"status":1}"#)
}

/// A Seerr that answers `POST request` with `status` and `answer`.
fn world_answering(perms: i64, status: u16, answer: &str) -> Arc<MockTransport> {
    Arc::new(
        MockTransport::new()
            .route("auth/me", 200, &format!(r#"{{"id":2,"displayName":"demo","permissions":{perms}}}"#))
            .route("settings/public", 200, r#"{"partialRequestsEnabled":true}"#)
            .route(
                "user/2/quota",
                200,
                r#"{"movie":{"days":7,"limit":0,"used":0,"restricted":false},"tv":{"days":7,"limit":0,"used":0,"restricted":false}}"#,
            )
            .route("movie/603", 200, r#"{"id":603,"title":"Matrix","releaseDate":"1999-03-31","posterPath":"/m.jpg"}"#)
            .route(
                "tv/7777",
                200,
                r#"{"id":7777,"name":"Küstenwache","firstAirDate":"2010-05-01","posterPath":"/k.jpg",
                "seasons":[{"seasonNumber":1,"episodeCount":10,"airDate":"2010-05-01"},
                           {"seasonNumber":2,"episodeCount":12,"airDate":"2011-05-01"},
                           {"seasonNumber":3,"episodeCount":8,"airDate":"2012-05-01"}]}"#,
            )
            .route("recommendations", 200, r#"{"results":[]}"#)
            .route("similar", 200, r#"{"results":[]}"#)
            .route("service/radarr", 200, r#"[{"id":1,"name":"radarr","isDefault":true,"is4k":false,"activeProfileId":4,"activeDirectory":"/movies"}]"#)
            .route(
                "service/radarr/1",
                200,
                r#"{"server":{"id":1,"name":"radarr","isDefault":true,"activeProfileId":4,"activeDirectory":"/movies"},
                "profiles":[{"id":4,"name":"HD-1080p"}],"rootFolders":[{"path":"/movies"}],"tags":[]}"#,
            )
            .route_method(Method::Post, "request", status, answer),
    )
}

fn title(
    world: &Arc<MockTransport>,
    art: &str,
    tmdb: i64,
) -> Arc<SeerrTitleScreen<Shared<MockTransport>, NoCookies>> {
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=s%3Aabc.def", &[]),
        Shared(Arc::clone(world)),
    );
    SeerrTitleScreen::new(SeerrHub::new(Some(client), "de".into()), art.into(), tmdb)
}

fn posts(world: &MockTransport) -> Vec<HttpRequest> {
    world
        .requests()
        .into_iter()
        .filter(|r| r.method == Method::Post && r.url.path().ends_with("/api/v1/request"))
        .collect()
}

fn header<'a>(r: &'a HttpRequest, name: &str) -> Option<&'a str> {
    r.headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn body(r: &HttpRequest) -> Value {
    serde_json::from_slice(r.body.as_deref().expect("a body")).unwrap()
}

#[test]
fn a_film_request_sends_media_type_and_id_with_the_session_cookie() {
    let world = world(USER);
    let screen = title(&world, "movie", 603);
    block_on(screen.load());
    screen.open_sheet(None);
    block_on(screen.load_sheet());
    let result = block_on(screen.confirm());
    assert_eq!(
        result,
        SeerrRequestResult::Requested {
            auto_approved: false
        }
    );
    let sent = posts(&world);
    assert_eq!(sent.len(), 1, "exactly one POST /api/v1/request");
    assert_eq!(
        body(&sent[0]),
        json!({"mediaType": "movie", "mediaId": 603})
    );
    assert_eq!(header(&sent[0], "Content-Type"), Some("application/json"));
    assert_eq!(header(&sent[0], "Cookie"), Some("connect.sid=s%3Aabc.def"));
}

#[test]
fn a_series_request_sends_the_ticked_seasons() {
    let world = world(USER);
    let screen = title(&world, "tv", 7777);
    block_on(screen.load());
    // Opened from the primary button: the first season that can be asked for is ticked; the user adds the third.
    let sheet = screen.open_sheet(None);
    assert_eq!(
        sheet
            .rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.number)
            .collect::<Vec<_>>(),
        [1]
    );
    block_on(screen.load_sheet());
    screen.toggle(3);
    let result = block_on(screen.confirm());
    assert_eq!(
        result,
        SeerrRequestResult::Requested {
            auto_approved: false
        }
    );
    let sent = posts(&world);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        body(&sent[0]),
        json!({"mediaType": "tv", "mediaId": 7777, "seasons": [1, 3]})
    );
}

#[test]
fn an_administrator_sends_server_quality_and_folder_with_the_film() {
    let world = world(ADMIN);
    let screen = title(&world, "movie", 603);
    block_on(screen.load());
    screen.open_sheet(None);
    block_on(screen.load_sheet());
    let result = block_on(screen.confirm());
    assert_eq!(
        result,
        SeerrRequestResult::Requested {
            auto_approved: false
        }
    );
    let sent = posts(&world);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        body(&sent[0]),
        json!({"mediaType": "movie", "mediaId": 603, "serverId": 1, "profileId": 4, "rootFolder": "/movies"})
    );
}

/// SP-099: every way Seerr says no reaches the sheet as a sentence, the sheet stays open and the button can be pressed
/// again. A session that ended between opening the sheet and the press is one of them (the bodies are Seerr's own).
#[test]
fn a_refused_request_says_why_and_can_be_sent_again() {
    for (status, answer, text) in [
        (
            403,
            r#"{"message":"Movie Quota exceeded."}"#,
            "Dein Film-Limit für diese Woche ist erreicht.",
        ),
        (
            403,
            r#"{"message":"You do not have permission to make movie requests."}"#,
            "Dafür fehlt dir die Berechtigung.",
        ),
        (
            403,
            r#"{"message":"This media is blocklisted."}"#,
            "Dieser Titel ist gesperrt.",
        ),
        (
            401,
            r#"{"message":"Unauthorized"}"#,
            "Seerr braucht eine neue Anmeldung.",
        ),
        (
            403,
            r#"{"status":403,"error":"You do not have permission to access this endpoint"}"#,
            "Seerr braucht eine neue Anmeldung.",
        ),
        (
            500,
            r#"{"message":"No default server"}"#,
            "Seerr meldet: No default server",
        ),
    ] {
        let world = world_answering(USER, status, answer);
        let screen = title(&world, "movie", 603);
        block_on(screen.load());
        screen.open_sheet(None);
        block_on(screen.load_sheet());
        let refused = SeerrRequestResult::Failed {
            message: text.to_owned(),
        };
        assert_eq!(block_on(screen.confirm()), refused, "{status} {answer}");
        assert_eq!(screen.info().sheet.error.as_deref(), Some(text));
        assert_eq!(block_on(screen.confirm()), refused, "the second press");
        assert_eq!(posts(&world).len(), 2, "{status}: both presses go out");
    }
}

/// 409 is no failure: the title was asked for already, the sheet closes. 202 means that no season is left.
#[test]
fn a_duplicate_closes_the_sheet_and_no_season_left_is_said() {
    let world = world_answering(
        USER,
        409,
        r#"{"message":"Request for this media already exists."}"#,
    );
    let screen = title(&world, "movie", 603);
    block_on(screen.load());
    screen.open_sheet(None);
    block_on(screen.load_sheet());
    assert_eq!(block_on(screen.confirm()), SeerrRequestResult::Exists);
    assert_eq!(screen.info().sheet.error, None);

    let world = world_answering(
        USER,
        202,
        r#"{"message":"No seasons available to request"}"#,
    );
    let screen = title(&world, "tv", 7777);
    block_on(screen.load());
    screen.open_sheet(None);
    block_on(screen.load_sheet());
    assert_eq!(
        block_on(screen.confirm()),
        SeerrRequestResult::Failed {
            message: "Alle Staffeln sind schon angefragt oder da.".to_owned()
        }
    );
}

/// An administrator's request is approved on the spot (`status` 2) and says so.
#[test]
fn an_administrators_request_is_approved_at_once() {
    let world = world_answering(ADMIN, 201, r#"{"id":42,"status":2}"#);
    let screen = title(&world, "movie", 603);
    block_on(screen.load());
    screen.open_sheet(None);
    block_on(screen.load_sheet());
    assert_eq!(
        block_on(screen.confirm()),
        SeerrRequestResult::Requested {
            auto_approved: true
        }
    );
}
