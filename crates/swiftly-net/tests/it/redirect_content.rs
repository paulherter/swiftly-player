//! The content of a request goes to the own server only. Whoever else a redirect leads to is not asked: the 3xx answer is
//! the result. Real local services (127.0.0.1) and the default transport; values are made up.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_net::{
    HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};

use crate::local_services::{Service, reply};

const CONTENT: &str = r#"{"Username":"tester","Pw":"made-up"}"#;
const KEEPING: [&str; 2] = ["307 Temporary Redirect", "308 Permanent Redirect"];

fn moved(status: &'static str, to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |_| reply(status, &format!("Location: {to}\r\n"), "")
}

fn plain() -> Service {
    Service::http(|_| reply("200 OK", "", "{}"))
}

fn secure() -> Service {
    Service::https(|_| reply("200 OK", "", "{}"))
}

async fn send(method: Method, url: &str) -> HttpResponse {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    let t = ReqwestTransport::with_tls(TransportConfig::default(), &tls).expect("transport");
    let mut r = HttpRequest::new(method, Url::parse(url).expect("url"));
    r.set_header("Content-Type", "application/json");
    r.body = Some(CONTENT.as_bytes().to_vec());
    t.send(r).await.expect("answer")
}

#[tokio::test]
async fn content_goes_to_no_other_server() {
    for status in KEEPING {
        let (http, https) = (plain(), secure());
        let from_http = |to: String| (Service::http(moved(status, to)), "http");
        let from_https = |to: String| (Service::https(moved(status, to)), "https");
        for ((own, scheme), other) in [
            // Another name.
            (
                from_http(format!("http://localhost:{}/in", http.port)),
                &http,
            ),
            (
                from_http(format!("https://localhost:{}/in", https.port)),
                &https,
            ),
            (
                from_https(format!("https://localhost:{}/in", https.port)),
                &https,
            ),
            // The same name on another port, and from https to http.
            (
                from_http(format!("http://127.0.0.1:{}/in", http.port)),
                &http,
            ),
            (
                from_https(format!("https://127.0.0.1:{}/in", https.port)),
                &https,
            ),
            (
                from_https(format!("http://127.0.0.1:{}/in", http.port)),
                &http,
            ),
        ] {
            for method in [Method::Post, Method::Put, Method::Delete] {
                let answer = send(method, &format!("{scheme}://127.0.0.1:{}/in", own.port)).await;
                assert_eq!(
                    answer.status.to_string(),
                    status[..3],
                    "{scheme} {method:?}"
                );
                assert_eq!(other.seen(), Vec::<String>::new(), "{scheme} {method:?}");
            }
        }
    }
}

#[tokio::test]
async fn content_goes_on_to_the_own_server() {
    for status in KEEPING {
        let end = secure();
        let to = format!("https://127.0.0.1:{}/in", end.port);
        // http -> http of the same port -> https of the same name on another port.
        let own = Service::http(move |request| {
            let next = if request.starts_with("POST /step ") {
                to.as_str()
            } else {
                "/step"
            };
            reply(status, &format!("Location: {next}\r\n"), "")
        });
        let answer = send(Method::Post, &format!("http://127.0.0.1:{}/in", own.port)).await;
        assert_eq!(answer.status, 200, "{status}");
        assert_eq!(own.seen().len(), 2, "{status}");
        assert!(end.seen()[0].starts_with("POST /in "), "{status}");
        assert!(end.seen()[0].contains(CONTENT), "{status}");
    }
}

/// Without its content a request may still be led on (a POST that a 302 makes a GET of).
#[tokio::test]
async fn a_post_that_becomes_a_get_is_led_on_without_its_content() {
    for status in ["301 Moved Permanently", "302 Found", "303 See Other"] {
        let other = plain();
        let own = Service::http(moved(status, format!("http://localhost:{}/in", other.port)));
        let answer = send(Method::Post, &format!("http://127.0.0.1:{}/in", own.port)).await;
        assert_eq!(answer.status, 200, "{status}");
        assert!(other.seen()[0].starts_with("GET /in "), "{status}");
        assert!(!other.seen()[0].contains("made-up"), "{status}");
    }
}

/// Only a POST turns into a GET at 301 and 302: a PUT stays one, and its content with the own server.
#[tokio::test]
async fn a_put_stays_a_put() {
    for status in ["301 Moved Permanently", "302 Found"] {
        let end = secure();
        let own = Service::http(moved(status, format!("https://127.0.0.1:{}/in", end.port)));
        let answer = send(Method::Put, &format!("http://127.0.0.1:{}/in", own.port)).await;
        assert_eq!(answer.status, 200, "{status}");
        assert!(end.seen()[0].starts_with("PUT /in "), "{status}");
        assert!(end.seen()[0].contains(CONTENT), "{status}");

        let other = plain();
        let own = Service::http(moved(status, format!("http://localhost:{}/in", other.port)));
        let answer = send(Method::Put, &format!("http://127.0.0.1:{}/in", own.port)).await;
        assert_eq!(answer.status.to_string(), status[..3]);
        assert_eq!(other.seen(), Vec::<String>::new(), "{status}");
    }
}

/// Every status that leads on.
const STATUSES: [&str; 5] = [
    "301 Moved Permanently",
    "302 Found",
    "303 See Other",
    "307 Temporary Redirect",
    "308 Permanent Redirect",
];

/// Everything an app changes at its servers: what is sent, whether with content, and what for.
const CALLS: [(Method, &str, bool); 21] = [
    // The sign-in, with a password and with a code; another device released; signed out.
    (Method::Post, "/Users/AuthenticateByName", true),
    (Method::Post, "/QuickConnect/Initiate", false),
    (Method::Post, "/Users/AuthenticateWithQuickConnect", true),
    (Method::Post, "/QuickConnect/Authorize?code=482915", false),
    (Method::Post, "/Sessions/Logout", false),
    // The settings sync, the session.
    (Method::Post, "/DisplayPreferences/swiftly?userId=u1", true),
    (Method::Post, "/Sessions/Capabilities/Full", true),
    // Playing a film and a channel.
    (Method::Post, "/Items/f1/PlaybackInfo?UserId=u1", true),
    (Method::Post, "/Sessions/Playing", true),
    (Method::Post, "/Sessions/Playing/Progress", true),
    (Method::Post, "/Sessions/Playing/Stopped", true),
    (Method::Post, "/LiveStreams/Open?UserId=u1", true),
    (Method::Delete, "/Videos/ActiveEncodings?deviceId=d", false),
    // Watched, remembered, rated, playlists.
    (Method::Post, "/UserPlayedItems/f1?userId=u1", false),
    (Method::Delete, "/UserFavoriteItems/f1?userId=u1", false),
    (Method::Post, "/UserItems/f1/UserData?userId=u1", true),
    (Method::Post, "/Playlists", true),
    (Method::Delete, "/Playlists/p1/Items?entryIds=1", false),
    // A subtitle, a deleted title, a request at Seerr.
    (Method::Post, "/Items/f1/RemoteSearch/Subtitles/s1", false),
    (Method::Delete, "/Items/f1", false),
    (Method::Post, "/api/v1/request", true),
];

/// The access every call carries, in its headers.
const ACCESS: [&str; 3] = [
    "authorization: mediabrowser token=\"made-up-token\"",
    "x-gate: made-up-gate",
    "cookie: connect.sid=made-up-session",
];

/// One call with [`ACCESS`].
async fn call(method: Method, url: &str, with_content: bool) -> HttpResponse {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    let t = ReqwestTransport::with_tls(TransportConfig::default(), &tls).expect("transport");
    let mut r = HttpRequest::new(method, Url::parse(url).expect("url"));
    for field in ACCESS {
        let (name, value) = field.split_once(": ").expect("field");
        r.set_header(name, value);
    }
    if with_content {
        r.set_header("Content-Type", "application/json");
        r.body = Some(CONTENT.as_bytes().to_vec());
    }
    t.send(r).await.expect("answer")
}

fn named(method: Method) -> &'static str {
    match method {
        Method::Post => "POST",
        Method::Delete => "DELETE",
        _ => "GET",
    }
}

/// Sends every request on to `base`, its path and query kept.
fn moved_whole(status: &'static str, base: String) -> impl Fn(&str) -> String + Send + 'static {
    move |request| {
        let target = request.split(' ').nth(1).unwrap_or("/");
        reply(status, &format!("Location: {base}{target}\r\n"), "")
    }
}

/// The own server sends http on to https, most of the services in front of one with 301: every call arrives as it was sent,
/// with its access. Only 303 asks for a GET.
#[tokio::test]
async fn every_call_arrives_whole_at_the_own_server_on_https() {
    let mut wrong = Vec::new();
    for status in STATUSES {
        let end = secure();
        let own = Service::http(moved_whole(
            status,
            format!("https://127.0.0.1:{}", end.port),
        ));
        for (at, (method, target, with_content)) in CALLS.into_iter().enumerate() {
            let url = format!("http://127.0.0.1:{}{target}", own.port);
            let answer = call(method, &url, with_content).await;
            assert_eq!(answer.status, 200, "{status} {target}");
            let seen = &end.seen()[at];
            let as_get = status.starts_with("303");
            let name = if as_get { "GET" } else { named(method) };
            let right = seen.starts_with(&format!("{name} {target} "))
                && seen.ends_with(CONTENT) == (with_content && !as_get)
                && ACCESS.iter().all(|a| seen.to_lowercase().contains(a));
            if !right {
                let first = seen.lines().next().unwrap_or_default();
                wrong.push(format!("{status}: {name} {target} arrived as {first}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whoever is not the own server gets neither the access nor the content, also when the first step was the own one.
#[tokio::test]
async fn no_call_takes_anything_to_another_server() {
    for status in STATUSES {
        let end = secure();
        let away = format!("https://localhost:{}", end.port);
        let at_once = Service::http(moved_whole(status, away.clone()));
        let own = Service::https(moved_whole(status, away));
        let over_own = Service::http(moved_whole(
            status,
            format!("https://127.0.0.1:{}", own.port),
        ));
        for (method, target, with_content) in CALLS {
            for from in [&at_once, &over_own] {
                let url = format!("http://127.0.0.1:{}{target}", from.port);
                call(method, &url, with_content).await;
            }
        }
        assert_eq!(own.seen().len(), CALLS.len(), "{status}: the own step");
        for seen in end.seen() {
            let first = seen.lines().next().unwrap_or_default();
            assert!(!seen.contains("Pw"), "{status}: {first}");
            assert!(!seen.contains("made-up"), "{status}: {first}");
        }
    }
}

/// Everywhere else a POST is what it was at 301 and 302, and 303 makes a GET of it at the own server too.
#[tokio::test]
async fn only_the_own_way_to_https_keeps_a_post() {
    let (http, https) = (plain(), secure());
    let (own_https, name) = (
        format!("https://127.0.0.1:{}", https.port),
        format!("https://localhost:{}", https.port),
    );
    let from_http = |status, to: &str| (Service::http(moved_whole(status, to.into())), "http");
    let from_https = |status, to: &str| (Service::https(moved_whole(status, to.into())), "https");
    let mut ways = vec![from_http("303 See Other", &own_https)];
    for status in ["301 Moved Permanently", "302 Found"] {
        // Another name; the same name from https to https on another port.
        ways.push(from_http(status, &name));
        ways.push(from_https(status, &own_https));
    }
    for (at, (own, scheme)) in ways.iter().enumerate() {
        let url = format!("{scheme}://127.0.0.1:{}/Sessions/Playing", own.port);
        assert_eq!(send(Method::Post, &url).await.status, 200, "way {at}");
        let seen = &https.seen()[at];
        assert!(seen.starts_with("GET /Sessions/Playing "), "way {at}");
        assert!(!seen.contains("made-up"), "way {at}");
    }
    // From https to http nothing with content goes on at all.
    for status in ["301 Moved Permanently", "302 Found", "303 See Other"] {
        let (own, _) = from_https(status, &format!("http://127.0.0.1:{}", http.port));
        let url = format!("https://127.0.0.1:{}/Sessions/Playing", own.port);
        let answer = send(Method::Post, &url).await;
        assert_eq!(answer.status.to_string(), status[..3]);
    }
    assert_eq!(http.seen(), Vec::<String>::new());
}

/// Without a certificate that counts for this server ("any certificate on every host") it is not known to be the own one.
#[tokio::test]
async fn an_unproven_https_address_gets_no_content() {
    let end = secure();
    let own = Service::http(moved_whole(
        "301 Moved Permanently",
        format!("https://127.0.0.1:{}", end.port),
    ));
    let every = TlsOptions {
        accept_invalid_certs: true,
        ..TlsOptions::default()
    };
    let t = ReqwestTransport::with_tls(TransportConfig::default(), &every).expect("transport");
    let url = format!("http://127.0.0.1:{}/Sessions/Playing", own.port);
    let mut r = HttpRequest::new(Method::Post, Url::parse(&url).expect("url"));
    r.body = Some(CONTENT.as_bytes().to_vec());
    assert_eq!(t.send(r).await.expect("answer").status, 200);
    assert!(end.seen()[0].starts_with("GET /Sessions/Playing "));
    assert!(!end.seen()[0].contains("made-up"));
}

/// A `POST /auth` with content that is to stay one, to `url`.
async fn keeping(url: &str, tls: &TlsOptions) -> HttpResponse {
    let t = ReqwestTransport::with_tls(TransportConfig::default(), tls).expect("transport");
    let mut r = HttpRequest::new(Method::Post, Url::parse(url).expect("url"));
    r.set_header("Cookie", "made-up-session");
    r.body = Some(CONTENT.as_bytes().to_vec());
    r.keep_method = true;
    t.send(r).await.expect("answer")
}

fn both_names() -> TlsOptions {
    TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    }
}

/// A request that keeps its method goes along on the own server's way from http to https, whole.
#[tokio::test]
async fn a_request_that_keeps_its_method_arrives_whole_on_https() {
    for status in ["301 Moved Permanently", "302 Found"] {
        let end = secure();
        let own = Service::http(moved_whole(
            status,
            format!("https://127.0.0.1:{}", end.port),
        ));
        let url = format!("http://127.0.0.1:{}/auth", own.port);
        assert_eq!(keeping(&url, &both_names()).await.status, 200, "{status}");
        let seen = end.seen();
        assert_eq!(seen.len(), 1, "{status}");
        assert!(seen[0].starts_with("POST /auth "), "{status}");
        assert!(seen[0].ends_with(CONTENT), "{status}");
        assert!(seen[0].contains("made-up-session"), "{status}");
    }
}

/// Everywhere else it gets the 3xx rather than another method, and nobody else is asked.
#[tokio::test]
async fn a_request_that_keeps_its_method_gets_every_other_redirect() {
    let (http, https) = (plain(), secure());
    let own_https = format!("https://127.0.0.1:{}", https.port);
    let own_http = format!("http://127.0.0.1:{}", http.port);
    let names = [
        format!("http://localhost:{}", http.port),
        format!("https://localhost:{}", https.port),
    ];
    let mut ways = vec![("http", "303 See Other", own_https.clone())];
    for status in ["301 Moved Permanently", "302 Found"] {
        // Another name; another port of the same scheme; from https to http.
        for name in &names {
            ways.push(("http", status, name.clone()));
        }
        ways.push(("http", status, own_http.clone()));
        ways.push(("https", status, own_https.clone()));
        ways.push(("https", status, own_http.clone()));
    }
    for (scheme, status, to) in ways {
        let answers = moved_whole(status, to.clone());
        let own = if scheme == "http" {
            Service::http(answers)
        } else {
            Service::https(answers)
        };
        let url = format!("{scheme}://127.0.0.1:{}/auth", own.port);
        let answer = keeping(&url, &both_names()).await;
        assert_eq!(answer.status.to_string(), status[..3], "{scheme} to {to}");
    }
    // An https address whose certificate says nothing about the server is not known to be the own one.
    let own = Service::http(moved_whole("301 Moved Permanently", own_https));
    let every = TlsOptions {
        accept_invalid_certs: true,
        ..TlsOptions::default()
    };
    let url = format!("http://127.0.0.1:{}/auth", own.port);
    assert_eq!(keeping(&url, &every).await.status, 301);
    assert_eq!(http.seen(), Vec::<String>::new());
    assert_eq!(https.seen(), Vec::<String>::new());
}

/// Whose answer it is: only the server asked can refuse the sign-in, over any way of its own.
#[tokio::test]
async fn an_answer_says_whether_the_way_left_the_server() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};
    let refuses = || reply("401 Unauthorized", "", "");
    for status in STATUSES {
        // Another name answers.
        let other = Service::http(move |_| refuses());
        let own = Service::http(moved(status, format!("http://localhost:{}/in", other.port)));
        let url = |port: u16| format!("http://127.0.0.1:{port}/Users/u1");
        let answer = call(Method::Get, &url(own.port), false).await;
        assert_eq!((answer.status, answer.elsewhere), (401, true), "{status}");
        assert!(!answer.refuses_sign_in(), "{status}");

        // own -> another -> own: the sign-in stayed behind on the way.
        let back = Arc::new(AtomicU16::new(0));
        let to = Arc::clone(&back);
        let between = Service::http(move |_| {
            let to = to.load(Ordering::SeqCst);
            reply(
                status,
                &format!("Location: http://127.0.0.1:{to}/back\r\n"),
                "",
            )
        });
        let away = format!("Location: http://localhost:{}/in\r\n", between.port);
        let own = Service::http(move |request| {
            if request.starts_with("GET /back ") {
                refuses()
            } else {
                reply(status, &away, "")
            }
        });
        back.store(own.port, Ordering::SeqCst);
        let answer = call(Method::Get, &url(own.port), false).await;
        assert_eq!(own.seen().len(), 2, "{status}");
        assert_eq!((answer.status, answer.elsewhere), (401, true), "{status}");
        assert!(!answer.refuses_sign_in(), "{status}");

        // The own server itself, now on https.
        let end = Service::https(move |_| refuses());
        let own = Service::http(moved(status, format!("https://127.0.0.1:{}/in", end.port)));
        let answer = call(Method::Get, &url(own.port), false).await;
        assert_eq!((answer.status, answer.elsewhere), (401, false), "{status}");
        assert!(answer.refuses_sign_in(), "{status}");
    }
}

/// A change another server answers is neither done nor refused; a redirect that is not followed is the own server's answer.
#[tokio::test]
async fn another_servers_answer_to_a_change_does_not_count() {
    for says in ["200 OK", "401 Unauthorized", "404 Not Found"] {
        for status in STATUSES {
            let other = Service::http(move |_| reply(says, "", "{}"));
            let own = Service::http(moved_whole(
                status,
                format!("http://localhost:{}", other.port),
            ));
            let url = format!("http://127.0.0.1:{}/UserFavoriteItems/f1", own.port);
            for method in [Method::Post, Method::Delete] {
                let answer = call(method, &url, false).await;
                assert!(answer.elsewhere, "{status} {says} {method:?}");
                assert!(answer.of_server(method, &[]).is_err(), "{status} {says}");
            }
        }
    }
    let other = plain();
    let own = Service::http(moved_whole(
        "307 Temporary Redirect",
        format!("http://localhost:{}", other.port),
    ));
    let url = format!("http://127.0.0.1:{}/Sessions/Playing", own.port);
    let answer = call(Method::Post, &url, true).await;
    assert_eq!((answer.status, answer.elsewhere), (307, false));
}
