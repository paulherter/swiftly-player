//! A wrong password on Jellyfin 12.x answers 401 with a text/plain body. The sign-in must report the
//! wrong-credentials login error (an `Http` 401), never a decoding failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient};
use swiftly_net::{ErrorKind, HttpResponse, MockTransport};

fn client(mock: MockTransport) -> JellyfinClient<MockTransport> {
    JellyfinClient::new(
        mock,
        "https://tv.example.de",
        ClientConfig::new("dev1", "Test", "1.0"),
    )
    .expect("client")
}

#[test]
fn a_text_plain_401_on_authenticate_is_the_wrong_credentials_error() {
    for body in [
        "Error processing request.",
        "",
        "Invalid username or password entered.",
    ] {
        let res =
            HttpResponse::new(401, body).with_header("Content-Type", "text/plain; charset=utf-8");
        let c = client(MockTransport::new().route_response("/Users/AuthenticateByName", res));
        let err = block_on(c.authenticate("anna", "wrong")).expect_err("must fail");
        assert!(
            matches!(err, ErrorKind::Http { status: 401, .. }),
            "body {body:?}: got {err:?}"
        );
    }
}
