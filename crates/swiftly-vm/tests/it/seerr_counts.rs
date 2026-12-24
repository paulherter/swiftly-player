//! The numbers on the tabs of the management page and on the Profile row follow every change of the queue: a page that
//! waits on `SeerrHub::changed` is woken by a withdrawal, a verdict and a new request, and `profile_entry` has the new count.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use futures_executor::block_on;
use futures_util::FutureExt;
use swiftly_jellyfin::ServerKind;
use swiftly_l10n::Locale;
use swiftly_net::{Method, MockTransport};
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient};
use swiftly_vm::{
    HubSectionKind, MyRequests, SeerrAdminScreen, SeerrHub, SeerrTitleScreen, Shared, profile_entry,
};

type Hub = Arc<SeerrHub<Shared<MockTransport>, NoCookies>>;

/// A Seerr of an administrator whose queue answers `pending`, one number per read (the last one stays).
fn world(pending: &[i64]) -> MockTransport {
    let mut w = MockTransport::new()
        .route(
            "auth/me",
            200,
            r#"{"id":2,"displayName":"demo","permissions":2}"#,
        )
        .route("settings/public", 200, "{}")
        .route("issue/count", 200, r#"{"open":1,"closed":0,"total":1}"#)
        .route(
            "movie/603",
            200,
            r#"{"id":603,"title":"Matrix","releaseDate":"1999-03-31"}"#,
        )
        .route_method(Method::Delete, "request/50", 204, "")
        .route_method(Method::Post, "request/50/approve", 200, r#"{"id":50,"status":2}"#)
        .route_method(Method::Post, "request/50/decline", 200, r#"{"id":50,"status":3}"#)
        .route_method(Method::Post, "request", 201, r#"{"id":60,"status":1}"#)
        .route_method(
            Method::Get,
            "request",
            200,
            r#"{"pageInfo":{"results":1},"results":[{"id":50,"status":1,"mediaType":"movie","requestedBy":{"id":2},
            "media":{"id":20,"tmdbId":603,"mediaType":"movie","status":2}}]}"#,
        );
    for n in pending {
        w = w.route(
            "request/count",
            200,
            &format!(r#"{{"pending":{n},"total":9}}"#),
        );
    }
    w
}

fn hub(world: MockTransport) -> Hub {
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        Shared(Arc::new(world)),
    );
    SeerrHub::new(Some(client), "de".into())
}

/// The number on the tab "Anfragen".
fn tab(hub: &Hub) -> i64 {
    profile_entry(
        &Locale::parse("de"),
        ServerKind::Jellyfin,
        true,
        Some(&hub.info()),
    )
    .expect("entry")
    .sections
    .iter()
    .find(|s| s.kind == HubSectionKind::Requests)
    .expect("the queue")
    .count
}

/// The page stands with four waiting requests and waits for a change; `act` runs; the page must have been woken and
/// read `after`.
fn follows(after: i64, act: impl FnOnce(&Hub)) {
    let hub = hub(world(&[4, after]));
    block_on(hub.refresh_counts());
    assert_eq!(tab(&hub), 4);
    let mut waiting = hub.changed(hub.version());
    assert!(
        (&mut waiting).now_or_never().is_none(),
        "nothing changed yet"
    );
    act(&hub);
    assert!(
        waiting.now_or_never().is_some(),
        "the page is told that the number changed"
    );
    assert_eq!(tab(&hub), after);
}

#[test]
fn a_withdrawn_request_leaves_the_tab_count() {
    follows(3, |hub| {
        let admin = SeerrAdminScreen::new(Arc::clone(hub));
        block_on(admin.withdraw(50));
    });
    follows(3, |hub| {
        block_on(MyRequests::new(Arc::clone(hub)).withdraw(50));
    });
}

#[test]
fn an_approved_and_a_declined_request_leave_the_tab_count() {
    follows(3, |hub| {
        let admin = SeerrAdminScreen::new(Arc::clone(hub));
        block_on(admin.approve(50));
    });
    follows(3, |hub| {
        let admin = SeerrAdminScreen::new(Arc::clone(hub));
        block_on(admin.decline(50));
    });
}

#[test]
fn a_new_request_joins_the_tab_count() {
    follows(5, |hub| {
        let page = SeerrTitleScreen::new(Arc::clone(hub), "movie".into(), 603);
        block_on(page.load());
        page.open_sheet(None);
        block_on(page.load_sheet());
        block_on(page.confirm());
    });
}

/// A read that brings the same numbers wakes nobody: a page that reads again on a change must not spin.
#[test]
fn unchanged_counts_wake_no_page() {
    let hub = hub(world(&[4]));
    block_on(hub.refresh_counts());
    let seen = hub.version();
    block_on(hub.refresh_counts());
    assert_eq!(hub.version(), seen);
}

/// The desktop has one hub per page: the Profile row takes the number the page beside it has just read.
#[test]
fn a_second_hub_adopts_the_counts_that_were_read_live() {
    let (row, page) = (hub(world(&[4])), hub(world(&[3])));
    block_on(row.refresh_counts());
    assert!(!row.adopt_counts(&page), "the page has read nothing yet");
    assert_eq!(tab(&row), 4);
    block_on(page.refresh_counts());
    let seen = row.version();
    assert!(row.adopt_counts(&page));
    assert_eq!(tab(&row), 3);
    assert!(row.version() > seen);
    assert!(!row.adopt_counts(&page), "nothing new");
}
