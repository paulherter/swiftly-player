//! Class guard for u6b-1: whatever order Back, profile picks and connects arrive in, a connect saves an
//! account only when nothing happened since it started, and the saved account is the profile that was
//! picked last, with that profile's own server key and token.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::check_support::{HOME_USERS, IDENTITY, PIN_DONE, RESOURCES, Secrets, sign_in_over};
use super::*;
use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
use proptest::prelude::*;
use tokio::sync::Semaphore;

/// plex.tv with an owner and a restricted profile; the server's `/identity` waits for a permit.
struct World {
    gate: Semaphore,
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
                self.gate.acquire().await.unwrap().forget();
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

#[derive(Debug, Clone, Copy)]
enum Op {
    PickOwner,
    PickKid,
    Back,
    Connect,
    /// Lets the held server answers through.
    Release,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::PickOwner),
        Just(Op::PickKid),
        Just(Op::Back),
        Just(Op::Connect),
        Just(Op::Release),
    ]
}

async fn run(ops: Vec<Op>) {
    let secrets = Arc::new(Secrets::default());
    let world = Arc::new(World {
        gate: Semaphore::new(0),
    });
    let (flow, accounts) = sign_in_over(
        Arc::clone(&world) as Arc<dyn HttpClient>,
        Arc::clone(&secrets),
    );
    flow.start(true).await.unwrap();
    assert!(flow.check_now().await.unwrap());
    flow.load_account().await.unwrap();
    flow.pick_profile("uuid-admin".into(), None).await.unwrap();
    flow.servers().await.unwrap();

    // The model: `epoch` moves with every Back and every pick; a connect keeps the one it started in
    // and may save only if it is still the same when the server answers (`Release` or the end).
    let mut epoch = 0_u32;
    let mut last = "Owner";
    let mut connects = Vec::new();
    // After a `Release` the server answers at once: a later connect is finished before the next step.
    let mut open = false;
    for op in ops {
        match op {
            Op::PickOwner | Op::PickKid => {
                let (id, pin, who) = if matches!(op, Op::PickOwner) {
                    ("uuid-admin", None, "Owner")
                } else {
                    ("uuid-kid", Some("1234".to_owned()), "Kid")
                };
                epoch += 1;
                flow.pick_profile(id.into(), pin).await.unwrap();
                flow.servers().await.unwrap();
                last = who;
            }
            Op::Back => {
                epoch += 1;
                flow.back();
            }
            Op::Connect => {
                let started = epoch;
                let flow = Arc::clone(&flow);
                let task = tokio::spawn(async move { flow.connect("MACHINE1".into()).await });
                for _ in 0..8 {
                    tokio::task::yield_now().await;
                }
                connects.push((started, task));
                if open {
                    settle(&mut connects, epoch, last, &accounts).await;
                }
            }
            Op::Release => {
                open = true;
                world.gate.add_permits(10_000);
                settle(&mut connects, epoch, last, &accounts).await;
            }
        }
    }
    world.gate.add_permits(64);
    settle(&mut connects, epoch, last, &accounts).await;
}

/// Waits for the connects that were let through and checks what they saved.
async fn settle(
    connects: &mut Vec<(
        u32,
        tokio::task::JoinHandle<Result<PlexConnectEnd, CoreError>>,
    )>,
    epoch: u32,
    last: &str,
    accounts: &Arc<AccountsModel>,
) {
    for (started, task) in connects.drain(..) {
        let end = task.await.unwrap();
        if let Ok(PlexConnectEnd::Connected { signed_in, .. }) = end {
            assert_eq!(
                started, epoch,
                "a connect that was overtaken saved an account"
            );
            let saved = accounts.accounts();
            let name = saved
                .iter()
                .find(|a| a.active)
                .map(|a| a.user_name.clone())
                .unwrap_or_default();
            assert_eq!(name, last, "the saved profile is not the one picked last");
            assert_eq!(
                signed_in.account.token,
                format!("{}-SERVER-KEY", last.to_uppercase()),
                "the server key belongs to another profile"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_interleaving_saves_only_the_profile_picked_last(ops in proptest::collection::vec(op(), 1..12)) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(run(ops));
    }
}
