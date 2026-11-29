//! Check u6b-2: when the profile list of a Plex Home cannot be loaded, the sign-in must stop with a
//! sentence. It must not go on as the owner without the profile page and without the PIN.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::check_support::{IDENTITY, PIN_DONE, RESOURCES, Secrets, sign_in_over};
use super::*;
use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};

/// plex.tv answers, but `clients.plex.tv/api/v2/home/users` is down (503).
struct HomeDown;

#[async_trait::async_trait]
impl HttpClient for HomeDown {
    async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
        let url = swiftly_net::Url::parse(&request.url).unwrap();
        let reply = |status: u16, body: &str| {
            Ok(NetResponse {
                status,
                headers: vec![],
                body: body.as_bytes().to_vec(),
                url: None,
            })
        };
        match (url.host_str().unwrap_or_default(), url.path()) {
            ("192.168.1.5", "/identity") => reply(200, IDENTITY),
            ("clients.plex.tv" | "plex.tv", path) => match path {
                "/api/v2/pins" | "/api/v2/pins/4711" => reply(200, PIN_DONE),
                "/api/v2/user" => reply(200, r#"{"id":7,"uuid":"u7","title":"paulplex"}"#),
                "/api/v2/home/users" => reply(503, ""),
                "/api/v2/resources" => reply(200, RESOURCES),
                _ => reply(404, ""),
            },
            _ => Err(HttpFailure::Network { code: -1004 }),
        }
    }
}

#[tokio::test]
async fn a_profile_list_that_fails_to_load_does_not_sign_the_owner_in() {
    let secrets = Arc::new(Secrets::default());
    let (flow, accounts) = sign_in_over(Arc::new(HomeDown), Arc::clone(&secrets));
    flow.start(true).await.unwrap();
    assert!(flow.check_now().await.unwrap());

    // What the shell does with the answer (`PlexRun.signedIn`): no profiles -> the servers -> connect.
    let mut signed_in_as = None;
    if let Ok(PlexAccountEnd::Ready { info }) = flow.load_account().await
        && info.profiles.is_empty()
        && let Ok(servers) = flow.servers().await
        && let Some(first) = servers.first()
        && let Ok(PlexConnectEnd::Connected { signed_in, .. }) =
            flow.connect(first.id.clone()).await
    {
        signed_in_as = Some(signed_in.account.user_id);
    }
    assert_eq!(
        (signed_in_as, accounts.accounts().len()),
        (None, 0),
        "home/users answered 503, yet an account was saved without the profile page or a PIN"
    );
}
