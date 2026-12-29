//! After a redirect to another server its answer says nothing about this one: the sign-in stays, a change is neither done nor
//! refused, and a report left over stays.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{
    ClientConfig, JellyfinClient, PendingReport, PostReportOutput, ReportPlan, ServerKind, Session,
};
use swiftly_net::{ErrorKind, HttpResponse, Method, MockTransport, TransportReason};

fn client(kind: ServerKind, mock: MockTransport) -> JellyfinClient<MockTransport> {
    let mut config = ClientConfig::new("dev1", "Test", "1.0");
    config.kind = kind;
    let c = JellyfinClient::new(mock, "https://tv.example.de", config).expect("client");
    c.set_session(Some(Session {
        access_token: "made-up".into(),
        user_id: "u1".into(),
        user_name: "anna".into(),
        server_url: "https://tv.example.de".into(),
        kind,
    }));
    c
}

/// Every request is answered with `status`, by another server or by this one.
fn answered(status: u16, body: &str, elsewhere: bool) -> MockTransport {
    let mut answer = HttpResponse::new(status, body);
    answer.elsewhere = elsewhere;
    MockTransport::new().fallback(answer)
}

const KINDS: [ServerKind; 2] = [ServerKind::Jellyfin, ServerKind::Emby];

fn no_answer<T>() -> Result<T, ErrorKind> {
    Err(ErrorKind::Transport(TransportReason::NoHttpResponse))
}

#[test]
fn only_this_servers_401_ends_the_sign_in() {
    for kind in KINDS {
        let other = client(kind, answered(401, "", true));
        assert!(block_on(other.session_applies_still()), "{kind:?}");
        assert_eq!(block_on(other.user_views(false)).map(|_| ()), no_answer());
        let own = client(kind, answered(401, "", false));
        assert!(!block_on(own.session_applies_still()), "{kind:?}");
        assert!(matches!(
            block_on(own.user_views(false)),
            Err(ErrorKind::Http { status: 401, .. })
        ));
    }
}

#[test]
fn a_change_counts_only_when_this_server_answers() {
    for kind in KINDS {
        for status in [200, 204, 401, 404] {
            let other = client(kind, answered(status, "{}", true));
            for on in [true, false] {
                assert_eq!(block_on(other.set_watchlist("f1", on)), no_answer());
                assert_eq!(block_on(other.set_watched("f1", on)), no_answer());
            }
            let plan = ReportPlan::from_file();
            assert_eq!(block_on(other.report_stopped("f1", &plan, 1)), no_answer());
        }
        let own = client(kind, answered(204, "", false));
        assert_eq!(block_on(own.set_watchlist("f1", true)), Ok(()));
        assert_eq!(block_on(own.set_watched("f1", true)), Ok(()));
    }
}

#[test]
fn a_report_left_over_is_dropped_by_this_servers_404_only() {
    let report = PendingReport::new("f1", "u1", 1, 1_788_444_609.0);
    for kind in KINDS {
        let other = client(kind, answered(404, "", true));
        assert_eq!(block_on(other.report_later(&report)), no_answer());
        let seen = other.transport().requests();
        assert_eq!((seen.len(), seen[0].method), (1, Method::Get));
        let own = client(kind, answered(404, "", false));
        let dropped = Ok(PostReportOutput::Discarded);
        assert_eq!(block_on(own.report_later(&report)), dropped);
    }
}

#[test]
fn a_sign_in_page_of_another_server_keeps_its_name() {
    let mut page = HttpResponse::new(200, "<html></html>").with_header("Content-Type", "text/html");
    page.elsewhere = true;
    let c = client(ServerKind::Jellyfin, MockTransport::new().fallback(page));
    assert_eq!(
        block_on(c.set_watched("f1", true)),
        Err(ErrorKind::Transport(TransportReason::LoginPage))
    );
}
