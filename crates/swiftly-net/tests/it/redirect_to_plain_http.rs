//! A request with content never moves from https to http by a redirect: the 3xx answer is the result.
//! Real local services (127.0.0.1) and the default transport.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_net::{
    HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};

use crate::local_services::{Service, reply};

const CONTENT: &str = r#"{"username":"tester","password":"made-up"}"#;

fn target() -> Service {
    Service::http(|_| reply("200 OK", "", "{}"))
}

fn moved(status: &'static str, to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |_| reply(status, &format!("Location: {to}\r\n"), "")
}

async fn send(method: Method, url: &str, body: Option<&str>) -> HttpResponse {
    let t = ReqwestTransport::with_tls(
        TransportConfig::default(),
        &TlsOptions {
            accept_invalid_hosts: vec!["127.0.0.1".into()],
            ..TlsOptions::default()
        },
    )
    .expect("transport");
    let mut r = HttpRequest::new(method, Url::parse(url).expect("url"));
    if let Some(body) = body {
        r.set_header("Content-Type", "application/json");
        r.body = Some(body.as_bytes().to_vec());
    }
    t.send(r).await.expect("answer")
}

#[tokio::test]
async fn content_stays_on_https_whatever_the_redirect() {
    for status in [
        "307 Temporary Redirect",
        "308 Permanent Redirect",
        "301 Moved Permanently",
        "302 Found",
        "303 See Other",
    ] {
        let plain = target();
        let secure = Service::https(moved(status, format!("http://127.0.0.1:{}/in", plain.port)));
        let answer = send(
            Method::Post,
            &format!("https://127.0.0.1:{}/in", secure.port),
            Some(CONTENT),
        )
        .await;
        assert_eq!(secure.seen().len(), 1, "{status}");
        assert!(secure.seen()[0].contains("made-up"), "{status}");
        assert_eq!(plain.seen(), Vec::<String>::new(), "{status}");
        assert_eq!(answer.status.to_string(), status[..3], "{status}");
    }
}

#[tokio::test]
async fn content_does_not_move_on_a_later_hop_either() {
    let plain = target();
    let second = Service::https(moved(
        "307 Temporary Redirect",
        format!("http://127.0.0.1:{}/in", plain.port),
    ));
    // http moving to https of the same name is the own server; https on another port would be another one.
    let first = Service::http(moved(
        "307 Temporary Redirect",
        format!("https://127.0.0.1:{}/in", second.port),
    ));
    let answer = send(
        Method::Post,
        &format!("http://127.0.0.1:{}/in", first.port),
        Some(CONTENT),
    )
    .await;
    assert!(second.seen()[0].contains("made-up"));
    assert_eq!((answer.status, plain.seen().len()), (307, 0));
}

#[tokio::test]
async fn a_get_without_content_still_follows() {
    let plain = target();
    let secure = Service::https(moved(
        "307 Temporary Redirect",
        format!("http://127.0.0.1:{}/page", plain.port),
    ));
    let answer = send(
        Method::Get,
        &format!("https://127.0.0.1:{}/page", secure.port),
        None,
    )
    .await;
    assert_eq!((answer.status, plain.seen().len()), (200, 1));
}

#[tokio::test]
async fn content_still_follows_from_http_to_https_but_to_no_other_port_on_http() {
    let plain = target();
    let secure = Service::https(|_| reply("200 OK", "", "{}"));
    for (to, service, led_on) in [
        (format!("http://127.0.0.1:{}/in", plain.port), &plain, false),
        (
            format!("https://127.0.0.1:{}/in", secure.port),
            &secure,
            true,
        ),
    ] {
        let from = Service::http(moved("307 Temporary Redirect", to));
        let answer = send(
            Method::Post,
            &format!("http://127.0.0.1:{}/in", from.port),
            Some(CONTENT),
        )
        .await;
        assert_eq!(answer.status, if led_on { 200 } else { 307 });
        let seen = service.seen();
        assert_eq!(seen.len(), usize::from(led_on));
        assert!(seen.iter().all(|r| r.contains("made-up")));
    }
}
