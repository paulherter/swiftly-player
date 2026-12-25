//! Cookies belong to the server that set them: scheme, name and port. http moving to https of the same name takes them
//! along; another server gets none, and once the way led there none come back.
//! Real local services (127.0.0.1) and the default transport; values are made up.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, OnceLock};

use swiftly_net::{
    HttpRequest, HttpTransport, Method, ReqwestTransport, TlsOptions, TransportConfig, Url,
};

use crate::local_services::{Service, reply};

fn transport() -> ReqwestTransport {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    ReqwestTransport::with_tls(TransportConfig::default(), &tls).expect("transport")
}

/// Signs in at `/login` (sets `cookie`), leads `/go` on to `to` and answers everything else.
fn leads(cookie: &'static str, to: &Arc<OnceLock<String>>) -> impl Fn(&str) -> String + use<> {
    let to = Arc::clone(to);
    move |request| match request.split_whitespace().nth(1) {
        Some("/login") => reply("200 OK", &format!("Set-Cookie: {cookie}; Path=/\r\n"), "{}"),
        Some("/go") => {
            let to = to.get().cloned().unwrap_or_default();
            reply("302 Found", &format!("Location: {to}\r\n"), "")
        }
        _ => reply("200 OK", "", "{}"),
    }
}

fn nowhere() -> Arc<OnceLock<String>> {
    Arc::default()
}

fn to(address: String) -> Arc<OnceLock<String>> {
    let to = nowhere();
    to.set(address).expect("set once");
    to
}

async fn get(t: &ReqwestTransport, url: &str, cookie: Option<&str>) {
    let mut r = HttpRequest::new(Method::Get, Url::parse(url).expect("url"));
    if let Some(cookie) = cookie {
        r.set_header("Cookie", cookie);
    }
    assert_eq!(t.send(r).await.expect("answer").status, 200, "{url}");
}

/// The cookie field of the last request.
fn cookie(s: &Service) -> Option<String> {
    s.seen().last().expect("asked").lines().find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case("cookie")
            .then(|| v.trim().to_owned())
    })
}

#[tokio::test]
async fn another_port_of_the_name_has_its_own() {
    let t = transport();
    let one = Service::http(leads("sid=made-up-1", &nowhere()));
    let two = Service::http(leads("sid=made-up-2", &nowhere()));
    let (a, b) = (
        format!("http://127.0.0.1:{}", one.port),
        format!("http://127.0.0.1:{}", two.port),
    );
    get(&t, &format!("{a}/login"), None).await;
    get(&t, &format!("{b}/page"), None).await;
    assert_eq!(cookie(&two), None);
    get(&t, &format!("{b}/login"), None).await;
    get(&t, &format!("{a}/page"), None).await;
    assert_eq!(cookie(&one).as_deref(), Some("sid=made-up-1"));
    get(&t, &format!("{b}/page"), None).await;
    assert_eq!(cookie(&two).as_deref(), Some("sid=made-up-2"));
}

/// Led on to another port, and from https to http: with a cookie of the store and with one the request brought itself.
#[tokio::test]
async fn another_server_gets_none() {
    for brought in [None, Some("sid=made-up-3")] {
        let t = transport();
        let other = Service::http(leads("a=1", &nowhere()));
        let there = format!("http://127.0.0.1:{}/in", other.port);
        let http = Service::http(leads("sid=made-up-1", &to(there.clone())));
        let https = Service::https(leads("sid=made-up-2", &to(there)));
        for own in [
            format!("http://127.0.0.1:{}", http.port),
            format!("https://127.0.0.1:{}", https.port),
        ] {
            get(&t, &format!("{own}/login"), None).await;
            get(&t, &format!("{own}/go"), brought).await;
            assert_eq!(cookie(&other), None, "{own} {brought:?}");
        }
        // Each own server was asked with one.
        assert!(cookie(&http).is_some() && cookie(&https).is_some());
    }
}

/// own -> another name -> own: neither sent there nor changed by what the way back sets.
#[tokio::test]
async fn none_come_back_from_another_server() {
    for brought in [None, Some("sid=made-up-3")] {
        let t = transport();
        let away = nowhere();
        let own = Service::http(leads("sid=made-up-1", &away));
        let base = format!("http://127.0.0.1:{}", own.port);
        let other = Service::http(leads("a=1", &to(format!("{base}/back"))));
        away.set(format!("http://localhost:{}/go", other.port))
            .expect("set once");
        get(&t, &format!("{base}/login"), None).await;
        get(&t, &format!("{base}/go"), brought).await;
        assert_eq!(own.seen().len(), 3, "{brought:?}");
        assert_eq!(cookie(&own), None, "{brought:?}");
        get(&t, &format!("{base}/page"), None).await;
        assert_eq!(
            cookie(&own).as_deref(),
            Some("sid=made-up-1"),
            "{brought:?}"
        );
    }
}

#[tokio::test]
async fn a_cookie_set_on_the_way_back_is_not_kept() {
    let t = transport();
    let away = nowhere();
    let own = Service::http(leads("sid=made-up-1", &away));
    let base = format!("http://127.0.0.1:{}", own.port);
    let other = Service::http(leads("a=1", &to(format!("{base}/login"))));
    away.set(format!("http://localhost:{}/go", other.port))
        .expect("set once");
    get(&t, &format!("{base}/go"), None).await;
    get(&t, &format!("{base}/page"), None).await;
    assert_eq!(cookie(&own), None);
}

/// The own server moves from http to https of the same name: its session goes along, and the newer one of the same name wins.
#[tokio::test]
async fn https_of_the_same_name_gets_them() {
    let t = transport();
    let secure = Service::https(leads("sid=made-up-2", &nowhere()));
    let secure_base = format!("https://127.0.0.1:{}", secure.port);
    let plain = Service::http(leads("sid=made-up-1", &to(format!("{secure_base}/in"))));
    let base = format!("http://127.0.0.1:{}", plain.port);
    get(&t, &format!("{base}/login"), None).await;
    get(&t, &format!("{base}/go"), None).await;
    assert_eq!(cookie(&secure).as_deref(), Some("sid=made-up-1"));
    get(&t, &format!("{secure_base}/login"), None).await;
    get(&t, &format!("{base}/go"), None).await;
    assert_eq!(cookie(&secure).as_deref(), Some("sid=made-up-2"));
    get(&t, &format!("{base}/page"), None).await;
    assert_eq!(cookie(&plain).as_deref(), Some("sid=made-up-1"));
}
