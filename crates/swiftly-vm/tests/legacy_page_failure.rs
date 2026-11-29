//! r12-r8: a page that failed on a refused token (401) must not read as "the server went dark". The core names the
//! cause once (`legacy_failure_message`), the Compose pages read the word (`legacy_failure_word`) and show the
//! words of `LoadFailure::copy`; every server kind answers a bad token the same way (Plex: `NotAuthenticated`).
#![allow(clippy::unwrap_used)]

use swiftly_net::{ErrorKind, TransportReason, url_error};
use swiftly_vm::{legacy_failure_message, legacy_failure_word};

fn word(e: &ErrorKind) -> Option<String> {
    legacy_failure_word(&legacy_failure_message(e)).map(str::to_owned)
}

#[test]
fn a_refused_token_is_denied_for_every_server_kind() {
    // Jellyfin / Emby answer 401, Plex's client turns a 401 into NotAuthenticated, plex.tv's login page is a Transport reason.
    for e in [
        ErrorKind::Http {
            status: 401,
            body: Some("Invalid token".into()),
        },
        ErrorKind::Http {
            status: 403,
            body: None,
        },
        ErrorKind::NotAuthenticated,
        ErrorKind::Transport(TransportReason::LoginPage),
    ] {
        assert_eq!(word(&e).as_deref(), Some("abgelehnt"), "{e:?}");
    }
}

#[test]
fn the_other_causes_keep_their_words() {
    assert_eq!(
        word(&ErrorKind::Network {
            code: url_error::TIMED_OUT
        })
        .as_deref(),
        Some("offline")
    );
    assert_eq!(
        word(&ErrorKind::Http {
            status: 502,
            body: None
        })
        .as_deref(),
        Some("server")
    );
    assert_eq!(
        word(&ErrorKind::Decoding("x".into())).as_deref(),
        Some("unlesbar")
    );
}

#[test]
fn a_message_without_the_prefix_has_no_word() {
    assert_eq!(
        legacy_failure_word("Http { status: 401, body: \"x\" }"),
        None
    );
    assert_eq!(legacy_failure_word("failed: something"), None);
}
