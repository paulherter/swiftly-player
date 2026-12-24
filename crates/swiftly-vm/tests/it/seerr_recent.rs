//! "Zuletzt angefragt" says the same about a title as the search and the management page: the request's own verdict.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use futures_executor::block_on;
use swiftly_net::MockTransport;
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient};
use swiftly_vm::{BadgeKind, SeerrHub, SeerrListsScreen, Shared};

/// (request id, its status, TMDB id, the status of the title)
fn badges(requests: &[(i64, i64, i64, i64)]) -> Vec<(i64, BadgeKind)> {
    let rows: Vec<String> = requests
        .iter()
        .map(|(id, status, tmdb, media)| {
            format!(
                r#"{{"id":{id},"status":{status},"type":"movie","is4k":false,"requestedBy":{{"id":2}},
                "media":{{"id":{tmdb},"tmdbId":{tmdb},"mediaType":"movie","status":{media}}}}}"#
            )
        })
        .collect();
    let mut world = MockTransport::new()
        .route(
            "auth/me",
            200,
            r#"{"id":2,"displayName":"demo","permissions":2}"#,
        )
        .route("settings/public", 200, "{}")
        .route(
            "settings/discover",
            200,
            r#"[{"id":1,"type":2,"enabled":true}]"#,
        )
        .route(
            "api/v1/request",
            200,
            &format!(
                r#"{{"pageInfo":{{"results":9}},"results":[{}]}}"#,
                rows.join(",")
            ),
        );
    for (_, _, tmdb, _) in requests {
        world = world.route(
            &format!("movie/{tmdb}"),
            200,
            &format!(r#"{{"id":{tmdb},"title":"Film {tmdb}","releaseDate":"2020-01-01"}}"#),
        );
    }
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        Shared(Arc::new(world)),
    );
    let lists: Arc<SeerrListsScreen<_, NoCookies>> =
        SeerrListsScreen::new(SeerrHub::new(Some(client), "de".into()));
    let rails = block_on(lists.load_discover()).rails;
    assert_eq!(rails.len(), 1, "only the rail of the last requests");
    rails[0]
        .tiles
        .iter()
        .map(|t| (t.tmdb, t.badge.as_ref().expect("badge").kind))
        .collect()
}

#[test]
fn the_rail_shows_the_verdict_of_the_request() {
    assert_eq!(
        badges(&[
            (1, 3, 101, 1), // declined, the title is unknown again
            (2, 4, 102, 3), // failed, the title still "processing"
            (3, 1, 103, 2),
            (4, 2, 104, 3),
            (5, 5, 105, 5),
        ]),
        [
            (101, BadgeKind::Declined),
            (102, BadgeKind::Failed),
            (103, BadgeKind::Waits),
            (104, BadgeKind::Searching),
            (105, BadgeKind::Available),
        ]
    );
}

/// Asked again after a refusal: the running request decides, whichever row comes first.
#[test]
fn a_live_request_beats_a_declined_one_of_the_same_title() {
    assert_eq!(
        badges(&[(8, 3, 101, 2), (7, 1, 101, 2)]),
        [(101, BadgeKind::Waits)]
    );
}
