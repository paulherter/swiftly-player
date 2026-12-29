//! After a redirect to another server its answer says nothing about this one: the sign-in stays, a change is neither done nor
//! refused, and a report left over stays.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use crate::common;

use std::sync::Arc;

use common::*;
use futures_executor::block_on;
use swiftly_jellyfin::PendingReport;
use swiftly_net::{ErrorKind, HttpResponse, MockTransport, TransportReason};
use swiftly_playback::media_server::MediaServer;
use swiftly_plex::*;
use url::Url;

fn client(status: u16, elsewhere: bool) -> PlexClient<MockTransport> {
    let mut answer = HttpResponse::new(status, "{}");
    answer.elsewhere = elsewhere;
    PlexClient::new(
        Url::parse("http://stub.test:32400").expect("url"),
        "made-up",
        identity(),
        Arc::new(MockTransport::new().fallback(answer)),
    )
}

fn no_answer() -> Result<(), ErrorKind> {
    Err(ErrorKind::Transport(TransportReason::NoHttpResponse))
}

#[test]
fn only_this_servers_401_ends_the_sign_in() {
    for (elsewhere, reported) in [(true, 0), (false, 1)] {
        let c = client(401, elsewhere);
        let told = counter();
        let t = Arc::clone(&told);
        c.on_unauthorized(Some(Arc::new(move || {
            next(&t);
        })));
        assert_eq!(block_on(c.session_applies_still()), elsewhere);
        assert_eq!(count(&told), reported);
    }
}

#[test]
fn a_change_counts_only_when_this_server_answers() {
    for status in [200, 401, 404] {
        let other = client(status, true);
        for on in [true, false] {
            assert_eq!(block_on(other.set_watched("7", on)), no_answer());
        }
    }
    assert_eq!(block_on(client(200, false).set_watched("7", true)), Ok(()));
}

#[test]
fn a_report_left_over_is_dropped_by_this_servers_404_only() {
    let report = [PendingReport::new("7", "u1", 1, 1_788_444_609.0)];
    let settled = block_on(MediaServer::report_later(&client(404, true), &report));
    assert!(settled.is_empty());
    let dropped = block_on(MediaServer::report_later(&client(404, false), &report));
    assert_eq!(dropped, [report[0].id()]);
}
