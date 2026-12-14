//! u7-4: a 403 on the token check ("not from outside the home network", access schedule, a proxy
//! in front of the server) is not a revoked token. Only a 401 says the token is gone; the shells
//! delete the account when this check answers `false`.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_net::MockTransport;

fn client(mock: MockTransport) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        mock,
        "https://tv.example.de",
        ClientConfig::new("dev1", "Test", "1.0"),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "anna".into(),
        server_url: "https://tv.example.de".into(),
        kind: ServerKind::Jellyfin,
    }));
    c
}

#[test]
fn a_forbidden_answer_does_not_sign_the_user_out() {
    let revoked = client(MockTransport::new().route("/Users/u1", 401, ""));
    assert!(
        !block_on(revoked.session_applies_still()),
        "fixture: a 401 is a revoked token"
    );
    let forbidden = client(MockTransport::new().route("/Users/u1", 403, "Forbidden"));
    assert!(
        block_on(forbidden.session_applies_still()),
        "a 403 counted as a revoked token: the account is removed although its token is valid"
    );
}
