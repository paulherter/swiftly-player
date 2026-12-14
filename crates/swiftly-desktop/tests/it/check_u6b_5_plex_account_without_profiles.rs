//! Check u6b-5: two plex.tv accounts without a profile list, signed in at the same server on the desktop, stay two
//! accounts with their own id and name. (`home/users` answering an empty list is the scripted case here.)
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use swiftly_desktop::signin_flows::{self, PlexState, SharedPlex};
use swiftly_net::MockTransport;
use swiftly_plex::{PlexAccountService, PlexIdentity, Sleep};

const PIN_DONE: &str = include_str!("../../../swiftly-plex/tests/fixtures/pin_done.json");
const RESOURCES: &str = include_str!("../../../swiftly-plex/tests/fixtures/resources.json");
const IDENTITY: &str = include_str!("../../../swiftly-plex/tests/fixtures/identity.json");

/// Signs in with the plex.tv account `user` (no Home profiles), takes the one row and the first server.
/// Answer: the account key, the user id and the name of the session the desktop stores.
fn sign_in(user: &str) -> (String, String, String) {
    let net = Arc::new(
        MockTransport::new()
            .route("/api/v2/pins", 201, PIN_DONE)
            .route("/api/v2/pins/4711", 200, PIN_DONE)
            .route(
                "/api/v2/home/users",
                200,
                r#"{"id":99,"name":"Home","users":[]}"#,
            )
            .route("/api/v2/user", 200, user)
            .route("/api/v2/resources", 200, RESOURCES)
            .route("/identity", 200, IDENTITY),
    );
    let identity = PlexIdentity::new("cid", "1.0", "Linux", "PC", "Test PC");
    let svc = PlexAccountService::with_bases(
        identity.clone(),
        Arc::clone(&net),
        "https://plex.tv",
        "https://clients.plex.tv",
        "https://app.plex.tv",
    );
    let sleep: Sleep = Arc::new(|d| Box::pin(tokio::time::sleep(d)));
    let state: SharedPlex = Arc::new(Mutex::new(PlexState::default()));
    let (tx, _rx) = mpsc::channel();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime");
    rt.block_on(async {
        signin_flows::plex_sign_in(
            &svc,
            &sleep,
            Duration::from_millis(1),
            Duration::from_secs(5),
            &state,
            &tx,
        )
        .await;
        signin_flows::plex_pick(&svc, &state, 0, "")
            .await
            .expect("servers");
        let (session, name) = signin_flows::plex_finish(net, &identity, &sleep, &state, 0)
            .await
            .expect("session");
        (session.account_key(), session.session.user_id.clone(), name)
    })
}

#[test]
fn two_plex_accounts_without_profiles_stay_two_accounts() {
    let (key_a, id_a, name_a) = sign_in(r#"{"id":7,"uuid":"u7","title":"paulplex"}"#);
    let (key_b, id_b, name_b) = sign_in(r#"{"id":8,"uuid":"u8","title":"annaplex"}"#);
    assert_ne!(
        key_a, key_b,
        "both accounts are stored under one key: the second replaces the first (ids {id_a} / {id_b})"
    );
    assert_eq!(
        (id_a.as_str(), name_a.as_str(), name_b.as_str()),
        ("7", "paulplex", "annaplex"),
        "the stored account carries the plex.tv account's own id and name"
    );
}
