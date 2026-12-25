//! Which server a redirect leads to: own headers and the sign-in stay with the own one. http moving to https of the same
//! name is the own server on any port, once its certificate is valid or accepted for that host by the user.
//! Real local services (127.0.0.1) and the default transport; values are made up.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, OnceLock};

use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};

use crate::local_services::{Service, reply};

const ACCESS: [&str; 4] = ["authorization", "cookie", "x-gate", "x-plex-token"];

fn accepted() -> TlsOptions {
    TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    }
}

async fn get(url: &str, tls: &TlsOptions) -> Result<HttpResponse, ErrorKind> {
    let t = ReqwestTransport::with_tls(TransportConfig::default(), tls).expect("transport");
    let mut r = HttpRequest::new(Method::Get, Url::parse(url).expect("url"));
    for name in ACCESS {
        r.set_header(name, "made-up");
    }
    t.send(r).await
}

/// The access headers in a request as it came in.
fn access(request: &str) -> Vec<&'static str> {
    ACCESS
        .into_iter()
        .filter(|name| {
            request.lines().any(|line| {
                line.split_once(':')
                    .is_some_and(|(n, _)| n.eq_ignore_ascii_case(name))
            })
        })
        .collect()
}

fn moved(to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |_| reply("302 Found", &format!("Location: {to}\r\n"), "")
}

fn page() -> Service {
    Service::https(|_| reply("200 OK", "", "{}"))
}

#[tokio::test]
async fn https_of_the_same_name_is_the_own_server_on_any_port() {
    let secure = page();
    let plain = Service::http(moved(format!("https://127.0.0.1:{}/in", secure.port)));
    let answer = get(&format!("http://127.0.0.1:{}/in", plain.port), &accepted()).await;
    assert_eq!(answer.expect("answer").status, 200);
    assert_eq!(access(&secure.seen()[0]), ACCESS);
}

#[tokio::test]
async fn without_a_valid_certificate_nothing_is_sent() {
    let secure = page();
    let plain = Service::http(moved(format!("https://127.0.0.1:{}/in", secure.port)));
    let answer = get(
        &format!("http://127.0.0.1:{}/in", plain.port),
        &TlsOptions::default(),
    )
    .await;
    assert!(matches!(answer, Err(ErrorKind::Certificate(_))));
    assert_eq!(secure.seen(), Vec::<String>::new());
}

/// The old switch "any certificate on every host" accepts none for this server: the way is followed as before, without them.
#[tokio::test]
async fn the_switch_for_every_host_does_not_vouch_for_this_one() {
    let secure = page();
    let plain = Service::http(moved(format!("https://127.0.0.1:{}/in", secure.port)));
    let every = TlsOptions {
        accept_invalid_certs: true,
        ..TlsOptions::default()
    };
    let answer = get(&format!("http://127.0.0.1:{}/in", plain.port), &every).await;
    assert_eq!(answer.expect("answer").status, 200);
    assert_eq!(access(&secure.seen()[0]), Vec::<&str>::new());
}

#[tokio::test]
async fn another_name_another_https_port_and_plain_http_get_nothing() {
    let other = page();
    let plain = Service::http(|_| reply("200 OK", "", "{}"));
    let from_plain = Service::http(moved(format!("https://localhost:{}/in", other.port)));
    let to_port = Service::https(moved(format!("https://127.0.0.1:{}/in", other.port)));
    let to_plain = Service::https(moved(format!("http://127.0.0.1:{}/in", plain.port)));
    for (from, goal) in [
        (format!("http://127.0.0.1:{}/in", from_plain.port), &other),
        (format!("https://127.0.0.1:{}/in", to_port.port), &other),
        (format!("https://127.0.0.1:{}/in", to_plain.port), &plain),
    ] {
        let before = goal.seen().len();
        let answer = get(&from, &accepted()).await;
        assert_eq!(answer.expect("answer").status, 200, "{from}");
        assert_eq!(goal.seen().len(), before + 1, "{from}");
        assert_eq!(access(&goal.seen()[before]), Vec::<&str>::new(), "{from}");
    }
}

/// own http -> own https -> another server -> own https: once the way led elsewhere nothing comes back.
#[tokio::test]
async fn after_another_server_nothing_comes_back() {
    let elsewhere = Arc::new(OnceLock::<String>::new());
    let to = Arc::clone(&elsewhere);
    let own = Service::https(move |request| {
        if request.starts_with("GET /back ") {
            reply("200 OK", "", "{}")
        } else {
            let to = to.get().cloned().unwrap_or_default();
            reply("302 Found", &format!("Location: {to}\r\n"), "")
        }
    });
    let other = Service::https(moved(format!("https://127.0.0.1:{}/back", own.port)));
    elsewhere
        .set(format!("https://localhost:{}/there", other.port))
        .expect("set once");
    let plain = Service::http(moved(format!("https://127.0.0.1:{}/in", own.port)));
    let answer = get(&format!("http://127.0.0.1:{}/in", plain.port), &accepted()).await;
    assert_eq!(answer.expect("answer").status, 200);
    assert_eq!(access(&own.seen()[0]), ACCESS);
    assert_eq!(access(&other.seen()[0]), Vec::<&str>::new());
    assert_eq!(access(&own.seen()[1]), Vec::<&str>::new());
}
