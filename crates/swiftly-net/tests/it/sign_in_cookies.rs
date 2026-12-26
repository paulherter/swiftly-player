//! A request without the transport's cookie store ([`HttpRequest::no_stored_cookies`]): nothing out of it goes along and
//! nothing is kept, with and without a time limit of its own. What the own server sets on the way stays with the request.
//! Real local services (127.0.0.1) and the default transport; values are made up.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::Duration;

use swiftly_net::{
    HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};

use crate::local_services::{Service, reply};

fn transport() -> ReqwestTransport {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    ReqwestTransport::with_tls(TransportConfig::default(), &tls).expect("transport")
}

/// What to ask, with or without the store.
struct Ask {
    method: Method,
    stored: bool,
    limit: Option<Duration>,
}

impl Ask {
    async fn at(&self, t: &ReqwestTransport, url: &str) -> HttpResponse {
        let mut r = HttpRequest::new(self.method, Url::parse(url).expect("url"));
        if self.method == Method::Post {
            r.body = Some(b"{}".to_vec());
        }
        r.timeout = self.limit;
        r.no_stored_cookies = !self.stored;
        t.send(r).await.expect("answer")
    }
}

/// The cookie field of every request so far.
fn cookies(s: &Service) -> Vec<Option<String>> {
    let field = |request: &String| {
        request.lines().find_map(|line| {
            let (n, v) = line.split_once(':')?;
            n.eq_ignore_ascii_case("cookie")
                .then(|| v.trim().to_owned())
        })
    };
    s.seen().iter().map(field).collect()
}

/// The `Set-Cookie` fields of an answer, without their attributes.
fn set(answer: &HttpResponse) -> Vec<&str> {
    answer
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
        .filter_map(|(_, v)| v.split(';').next())
        .collect()
}

fn path(request: &str) -> &str {
    request.split_whitespace().nth(1).unwrap_or_default()
}

fn cookie(value: &str) -> String {
    format!("Set-Cookie: {value}; Path=/\r\n")
}

/// Both stores, and the same with the store on: there the old one goes along and the new one replaces it.
#[tokio::test]
async fn nothing_goes_along_and_nothing_is_kept() {
    for limit in [None, Some(Duration::from_secs(10))] {
        for stored in [false, true] {
            let t = transport();
            let server = Service::http(|request| match path(request) {
                "/first" => reply("200 OK", &cookie("sid=made-up-1"), "{}"),
                "/sign-in" => reply("200 OK", &cookie("sid=made-up-2"), "{}"),
                _ => reply("200 OK", "", "{}"),
            });
            let base = format!("http://127.0.0.1:{}", server.port);
            let usual = Ask {
                method: Method::Get,
                stored: true,
                limit,
            };
            let sign_in = Ask {
                method: Method::Post,
                stored,
                limit,
            };
            usual.at(&t, &format!("{base}/first")).await;
            let answer = sign_in.at(&t, &format!("{base}/sign-in")).await;
            assert_eq!(set(&answer), ["sid=made-up-2"]);
            usual.at(&t, &format!("{base}/page")).await;
            let (old, new) = ("sid=made-up-1".to_owned(), "sid=made-up-2".to_owned());
            let expected = if stored {
                [None, Some(old), Some(new)]
            } else {
                [None, None, Some(old)]
            };
            assert_eq!(cookies(&server), expected, "{limit:?} {stored}");
        }
    }
}

/// The own server leads on (308 keeps the POST) from http to https of the same name: what it sets there goes along, stands
/// in the answer, and is gone afterwards. The newer one of a name counts.
#[tokio::test]
async fn the_own_way_keeps_what_the_server_sets() {
    let t = transport();
    let secure = Service::https(|request| match path(request) {
        "/sign-in" => reply(
            "308 Permanent Redirect",
            &format!("{}Location: /in\r\n", cookie("sid=made-up-2")),
            "",
        ),
        _ => reply("200 OK", "", "{}"),
    });
    let to = format!("https://127.0.0.1:{}/sign-in", secure.port);
    let plain = Service::http(move |request| match path(request) {
        "/sign-in" => reply(
            "308 Permanent Redirect",
            &format!(
                "{}{}Location: {to}\r\n",
                cookie("gate=made-up-3"),
                cookie("sid=made-up-1")
            ),
            "",
        ),
        _ => reply("200 OK", "", "{}"),
    });
    let sign_in = Ask {
        method: Method::Post,
        stored: false,
        limit: None,
    };
    let base = format!("http://127.0.0.1:{}", plain.port);
    let answer = sign_in.at(&t, &format!("{base}/sign-in")).await;
    assert_eq!(answer.status, 200);
    assert_eq!(set(&answer), ["gate=made-up-3", "sid=made-up-2"]);
    assert_eq!(
        cookies(&secure),
        [
            Some("gate=made-up-3; sid=made-up-1".to_owned()),
            Some("gate=made-up-3; sid=made-up-2".to_owned())
        ]
    );
    let usual = Ask {
        method: Method::Get,
        stored: true,
        limit: None,
    };
    usual.at(&t, &format!("{base}/page")).await;
    assert_eq!(cookies(&plain), [None, None]);
}

/// Another server gets nothing, and what it sets is nobody's session; the same after the way led back.
#[tokio::test]
async fn nothing_is_taken_over_from_another_server() {
    let t = transport();
    let own = Service::http(|request| match path(request) {
        "/back" => reply("200 OK", &cookie("sid=made-up-4"), "{}"),
        _ => reply("200 OK", "", "{}"),
    });
    let back = format!("http://127.0.0.1:{}/back", own.port);
    let other = Service::http(move |_| {
        reply(
            "302 Found",
            &format!("{}Location: {back}\r\n", cookie("sid=made-up-5")),
            "",
        )
    });
    let away = format!("http://localhost:{}/there", other.port);
    let first = Service::http(move |_| {
        reply(
            "302 Found",
            &format!("{}Location: {away}\r\n", cookie("sid=made-up-6")),
            "",
        )
    });
    let ask = Ask {
        method: Method::Get,
        stored: false,
        limit: None,
    };
    let answer = ask
        .at(&t, &format!("http://127.0.0.1:{}/go", first.port))
        .await;
    assert_eq!(answer.status, 200);
    assert!(set(&answer).is_empty());
    assert_eq!((cookies(&other), cookies(&own)), (vec![None], vec![None]));
}
