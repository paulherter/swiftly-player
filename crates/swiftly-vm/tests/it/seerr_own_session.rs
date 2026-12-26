//! Two people on one device, one Seerr: each keeps the own session, whoever signs in after them.
//! The stand-in keeps a valid session that comes along with a sign-in and gives it to whoever signs in, as Seerr does, and
//! names it again or not. The default transport with its cookie store; names and values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::sync::Mutex;

use swiftly_net::{HttpRequest, HttpTransport, Method, ReqwestTransport, Url};
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient, SignInKind};

use crate::local_services::{Service, reply};

type Client = SeerrClient<ReqwestTransport, NoCookies>;

fn cookie_line(request: &str) -> Option<String> {
    request.lines().find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case("cookie")
            .then(|| v.trim().to_owned())
    })
}

/// `again`: a sign-in that brings a valid session gets it named once more.
fn seerr(again: bool) -> Service {
    let sessions: Mutex<BTreeMap<String, String>> = Mutex::default();
    Service::http(move |request| {
        let mut sessions = sessions.lock().unwrap();
        let path = request.split_whitespace().nth(1).unwrap_or_default();
        let brought = cookie_line(request).filter(|c| sessions.contains_key(c));
        let body = request.split_once("\r\n\r\n").map_or("", |(_, b)| b);
        match path.trim_start_matches("/api/v1/auth/") {
            "jellyfin" | "local" | "plex" => {
                let body: serde_json::Value = serde_json::from_str(body).unwrap();
                let who = ["username", "email", "authToken"]
                    .iter()
                    .find_map(|k| body[k].as_str())
                    .unwrap();
                let known = brought.is_some();
                let id =
                    brought.unwrap_or_else(|| format!("connect.sid=made-up-{}", sessions.len()));
                sessions.insert(id.clone(), who.to_owned());
                let named = if known && !again {
                    String::new()
                } else {
                    format!("Set-Cookie: {id}; Path=/; HttpOnly\r\n")
                };
                reply("200 OK", &named, "{}")
            }
            "me" => match brought.and_then(|c| sessions.get(&c)) {
                Some(who) => reply("200 OK", "", &format!(r#"{{"displayName":"{who}"}}"#)),
                None => reply("401 Unauthorized", "", "{}"),
            },
            "logout" => {
                if let Some(c) = brought {
                    sessions.insert(c, String::new());
                }
                reply("200 OK", "", "{}")
            }
            _ => reply("404 Not Found", "", "{}"),
        }
    })
}

fn kinds(who: &str) -> [SignInKind; 3] {
    let (who, secret) = (who.to_owned(), "made-up".to_owned());
    [
        SignInKind::Jellyfin {
            user: who.clone(),
            password: secret.clone(),
        },
        SignInKind::Local {
            email: who.clone(),
            password: secret,
        },
        SignInKind::Plex { token: who },
    ]
}

async fn sign_in(t: &ReqwestTransport, address: &str, kind: &SignInKind) -> SeerrAccess {
    Client::sign_in_with(t, &NoCookies, address, kind, &[])
        .await
        .expect("signed in")
}

async fn name(t: &ReqwestTransport, access: &SeerrAccess) -> Option<String> {
    Client::user_name(t, access).await
}

/// A sign-in as any other request, with the store.
async fn plainly(t: &ReqwestTransport, address: &str, who: &str) -> Option<String> {
    let url = Url::parse(&format!("{address}/api/v1/auth/jellyfin")).unwrap();
    let mut r = HttpRequest::new(Method::Post, url);
    r.body = Some(format!(r#"{{"username":"{who}"}}"#).into_bytes());
    let answer = t.send(r).await.unwrap();
    answer
        .header("Set-Cookie")
        .and_then(|c| c.split(';').next())
        .map(str::to_owned)
}

fn run(work: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work);
}

#[test]
fn each_person_stays_who_they_are() {
    run(async {
        for again in [true, false] {
            for way in 0..3 {
                let server = seerr(again);
                let address = format!("http://127.0.0.1:{}", server.port);
                let t = ReqwestTransport::new().unwrap();
                // The store holds a valid session already.
                let older = plainly(&t, &address, "older").await.unwrap();
                let older = SeerrAccess::new(&address, &older, &[]);

                let demo = sign_in(&t, &address, &kinds("demo")[way]).await;
                assert_eq!(name(&t, &demo).await.as_deref(), Some("demo"));
                let guest = sign_in(&t, &address, &kinds("guest")[way]).await;
                assert_eq!(name(&t, &guest).await.as_deref(), Some("guest"));
                // Back to the first one, with the session kept for them, and with a new one.
                assert_eq!(name(&t, &demo).await.as_deref(), Some("demo"));
                let anew = sign_in(&t, &address, &kinds("demo")[way]).await;
                assert_eq!(name(&t, &anew).await.as_deref(), Some("demo"));

                // One signs out: the others stay.
                Client::logout(&t, &guest).await.unwrap();
                assert_ne!(name(&t, &guest).await.as_deref(), Some("guest"));
                for (access, who) in [(&demo, "demo"), (&anew, "demo"), (&older, "older")] {
                    assert_eq!(name(&t, access).await.as_deref(), Some(who), "{again}");
                }
                let mut all = [&older.cookie, &demo.cookie, &guest.cookie, &anew.cookie];
                all.sort_unstable();
                assert!(all.windows(2).all(|two| two[0] != two[1]));
            }
        }
    });
}

/// The stand-in is worth something: the same with the store on gives the first person's session to the second.
#[test]
fn with_the_store_the_session_changes_hands() {
    run(async {
        for again in [true, false] {
            let server = seerr(again);
            let address = format!("http://127.0.0.1:{}", server.port);
            let t = ReqwestTransport::new().unwrap();
            let demo = plainly(&t, &address, "demo").await.unwrap();
            let access = SeerrAccess::new(&address, &demo, &[]);
            assert_eq!(name(&t, &access).await.as_deref(), Some("demo"));
            let guest = plainly(&t, &address, "guest").await;
            assert_eq!(guest, again.then_some(demo));
            assert_eq!(name(&t, &access).await.as_deref(), Some("guest"));
        }
    });
}
