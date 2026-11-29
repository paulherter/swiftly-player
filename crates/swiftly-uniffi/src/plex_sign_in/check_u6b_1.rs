//! Check u6b-1: a connect that is still asking the server when the person goes back and takes another
//! profile must not save an account with the new profile's name on the old profile's token.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::check_support::{HOME_USERS, IDENTITY, PIN_DONE, RESOURCES, Secrets, sign_in_over};
use super::*;
use crate::stores::SecretStore;
use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

/// plex.tv with a Home of two profiles, each with its own token and its own key for the server.
/// The server's `/identity` waits while `hold` is set: the probe of a connect is on its way.
struct World {
    hold: AtomicBool,
    arrived: Notify,
    gate: Notify,
}

#[async_trait::async_trait]
impl HttpClient for World {
    async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
        let url = swiftly_net::Url::parse(&request.url).unwrap();
        let token = request
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("X-Plex-Token"))
            .map(|h| h.value.clone())
            .unwrap_or_default();
        let reply = |status: u16, body: &str| {
            Ok(NetResponse {
                status,
                headers: vec![],
                body: body.as_bytes().to_vec(),
                url: None,
            })
        };
        match (url.host_str().unwrap_or_default(), url.path()) {
            ("192.168.1.5", "/identity") => {
                if self.hold.load(Ordering::SeqCst) {
                    let open = self.gate.notified();
                    self.arrived.notify_one();
                    open.await;
                }
                reply(200, IDENTITY)
            }
            ("clients.plex.tv" | "plex.tv", path) => match path {
                "/api/v2/pins" | "/api/v2/pins/4711" => reply(200, PIN_DONE),
                "/api/v2/user" => reply(200, r#"{"id":7,"uuid":"u7","title":"paulplex"}"#),
                "/api/v2/home/users" => reply(200, HOME_USERS),
                "/api/v2/home/users/uuid-admin/switch" => {
                    reply(201, r#"{"authToken":"OWNERTOKEN"}"#)
                }
                "/api/v2/home/users/uuid-kid/switch" if url.query() == Some("pin=1234") => {
                    reply(201, r#"{"authToken":"KIDTOKEN"}"#)
                }
                "/api/v2/home/users/uuid-kid/switch" => reply(401, ""),
                // Each profile gets its own key for the server.
                "/api/v2/resources" => {
                    let key = if token == "KIDTOKEN" {
                        "KID-SERVER-KEY"
                    } else {
                        "OWNER-SERVER-KEY"
                    };
                    reply(200, &RESOURCES.replace("SERVERTOKEN", key))
                }
                _ => reply(404, ""),
            },
            _ => Err(HttpFailure::Network { code: -1004 }),
        }
    }
}

#[tokio::test]
async fn back_and_another_profile_during_a_connect_does_not_mix_two_profiles() {
    let secrets = Arc::new(Secrets::default());
    let world = Arc::new(World {
        hold: AtomicBool::new(false),
        arrived: Notify::new(),
        gate: Notify::new(),
    });
    let (flow, accounts) = sign_in_over(
        Arc::clone(&world) as Arc<dyn HttpClient>,
        Arc::clone(&secrets),
    );
    flow.start(true).await.unwrap();
    assert!(flow.check_now().await.unwrap());
    let PlexAccountEnd::Ready { info } = flow.load_account().await.unwrap() else {
        panic!("expired")
    };
    assert_eq!(info.profiles.len(), 2);

    // The owner's profile, then its server: the connect asks the server and the answer takes its time.
    assert_eq!(
        flow.pick_profile("uuid-admin".into(), None).await.unwrap(),
        PlexProfileEnd::Accepted
    );
    flow.servers().await.unwrap();
    world.hold.store(true, Ordering::SeqCst);
    let connecting = tokio::spawn({
        let flow = Arc::clone(&flow);
        async move { flow.connect("MACHINE1".into()).await }
    });
    world.arrived.notified().await;

    // Back to the profiles (the arrow at the top), the restricted profile with its PIN, its servers.
    assert_eq!(
        flow.pick_profile("uuid-kid".into(), Some("1234".into()))
            .await
            .unwrap(),
        PlexProfileEnd::Accepted
    );
    flow.servers().await.unwrap();

    // Now the server answers the first connect.
    world.hold.store(false, Ordering::SeqCst);
    world.gate.notify_waiters();
    let end = connecting.await.unwrap().unwrap();

    // Either the overtaken connect saves nothing, or it saves the owner completely.
    if let PlexConnectEnd::Connected { signed_in, .. } = end {
        let saved = accounts.accounts();
        let name = saved
            .iter()
            .find(|a| a.active)
            .map(|a| a.user_name.clone())
            .unwrap_or_default();
        let whose_key = match signed_in.account.token.as_str() {
            "OWNER-SERVER-KEY" => "Owner",
            "KID-SERVER-KEY" => "Kid",
            other => panic!("unknown key {other}"),
        };
        let stored = secrets
            .get("konten.plex".into())
            .unwrap()
            .unwrap_or_default();
        assert_eq!(
            name,
            whose_key,
            "the saved account is called {name} (user id {}) but opens the server with the key of {whose_key}; \
             owner's token stored with it: {}",
            signed_in.account.user_id,
            stored.contains("OWNERTOKEN")
        );
    }
}
