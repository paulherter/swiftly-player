//! The address a redirect leads to, when it is another server: parameters with a value this request signed in with are left
//! out, everything else goes on byte for byte. Real local services (127.0.0.1) and the default transport; values are made up.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_net::{
    HttpRequest, HttpTransport, Method, ReqwestTransport, TlsOptions, TransportConfig, Url,
};

use crate::local_services::{Service, reply};

const VALUE: &str = "made-up-0123456789abcdef";

fn transport() -> ReqwestTransport {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    ReqwestTransport::with_tls(TransportConfig::default(), &tls).expect("transport")
}

fn page() -> Service {
    Service::http(|_| reply("200 OK", "", "{}"))
}

fn moved(to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |_| reply("302 Found", &format!("Location: {to}\r\n"), "")
}

/// The path and query of a request as it came in.
fn target(request: &str) -> String {
    request
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned()
}

/// What another name is asked for, when the own server is asked for `/film?{query}` with `headers` and leads to `to` there.
async fn elsewhere(query: &str, headers: &[(&str, &str)], to: &str) -> String {
    let other = page();
    let own = Service::http(moved(format!("http://localhost:{}{to}", other.port)));
    let url = format!("http://127.0.0.1:{}/film?{query}", own.port);
    let mut r = HttpRequest::new(Method::Get, Url::parse(&url).unwrap());
    for (name, value) in headers {
        r.set_header(name, value);
    }
    assert_eq!(transport().send(r).await.expect("answer").status, 200);
    target(&other.seen()[0])
}

#[tokio::test]
async fn another_name_is_asked_without_the_sign_in() {
    for name in [
        "api_key",
        "ApiKey",
        "APIKEY",
        "X-Plex-Token",
        "x-plex-token",
    ] {
        let query = format!("static=true&{name}={VALUE}&a=1");
        let asked = elsewhere(&query, &[], &format!("/film?{query}")).await;
        assert_eq!(asked, "/film?static=true&a=1", "{name}");
        let only = format!("{name}={VALUE}");
        let asked = elsewhere(&only, &[], &format!("/film?{only}")).await;
        assert_eq!(asked, "/film", "{name}");
    }
}

/// The secret of a Quick Connect code and the PIN of a Plex profile, short as it is.
#[tokio::test]
async fn another_name_is_asked_without_a_secret_and_a_pin() {
    for (name, value) in [("secret", VALUE), ("Secret", VALUE), ("pin", "4711")] {
        let query = format!("a=1&{name}={value}&b=2");
        let asked = elsewhere(&query, &[], &format!("/in?{query}")).await;
        assert_eq!(asked, "/in?a=1&b=2", "{name}");
        let back = format!("/in?b=2&code={value}");
        assert_eq!(elsewhere(&query, &[], &back).await, "/in?b=2", "{name}");
    }
}

#[tokio::test]
async fn plain_http_is_asked_without_the_sign_in() {
    let plain = page();
    let own = Service::https(moved(format!(
        "http://127.0.0.1:{}/film?api_key={VALUE}&a=1",
        plain.port
    )));
    let url = format!("https://127.0.0.1:{}/film?api_key={VALUE}&a=1", own.port);
    let r = HttpRequest::new(Method::Get, Url::parse(&url).unwrap());
    assert_eq!(transport().send(r).await.expect("answer").status, 200);
    assert_eq!(target(&plain.seen()[0]), "/film?a=1");
}

/// The value counts, not the name it goes by, and also one the request carried as a header.
#[tokio::test]
async fn a_value_from_a_header_is_left_out_under_any_name() {
    let sign_in = format!("MediaBrowser Client=\"Swiftly\", Token=\"{VALUE}\"");
    for (name, value) in [
        ("X-Plex-Token", VALUE),
        ("X-Gate", VALUE),
        ("Authorization", &sign_in),
        ("Cookie", &format!("a=1; session={VALUE}")),
    ] {
        let to = format!("/film?a=1&handed={VALUE}&client=Swiftly");
        let asked = elsewhere("a=1", &[(name, value)], &to).await;
        assert_eq!(asked, "/film?a=1&client=Swiftly", "{name}");
    }
}

/// A sign-in page gets the address to come back to as a parameter of its own.
#[tokio::test]
async fn an_address_to_come_back_to_is_left_out_with_the_value_in_it() {
    let to = format!("/login?rd=http%3A%2F%2F127.0.0.1%2Ffilm%3Fapi_key%3D{VALUE}%26a%3D1&lang=de");
    let asked = elsewhere(&format!("api_key={VALUE}"), &[], &to).await;
    assert_eq!(asked, "/login?lang=de");
}

/// own -> own without the value in the address -> another server: it is still the one this request signed in with.
#[tokio::test]
async fn the_first_request_counts_along_the_whole_way() {
    let other = page();
    let to = format!("http://localhost:{}/film?api_key={VALUE}&a=1", other.port);
    let own = Service::http(move |request| {
        let next = if request.starts_with("GET /step ") {
            to.as_str()
        } else {
            "/step"
        };
        reply("302 Found", &format!("Location: {next}\r\n"), "")
    });
    let url = format!("http://127.0.0.1:{}/film?api_key={VALUE}", own.port);
    let r = HttpRequest::new(Method::Get, Url::parse(&url).unwrap());
    assert_eq!(transport().send(r).await.expect("answer").status, 200);
    assert_eq!(target(&other.seen()[0]), "/film?a=1");
}

#[tokio::test]
async fn a_signed_address_stays_byte_for_byte() {
    let signed = "X-Amz-Signature=ab%2Fcd%3d%7E&&empty=&flag&x=a+b&y=%C3%bc&api_key=theirs-0123456789&X-Amz-Date=1";
    let asked = elsewhere(
        &format!("api_key={VALUE}"),
        &[("X-Plex-Product", "Swiftly"), ("X-Gate", "1")],
        &format!("/film?{signed}"),
    )
    .await;
    assert_eq!(asked, format!("/film?{signed}"));
}

#[tokio::test]
async fn next_to_a_left_out_value_the_rest_stays_byte_for_byte() {
    let (before, after) = (
        "sig=ab%2Fcd%3d%7E&&empty=",
        "flag&x=a+b&y=%C3%bc&api_key=theirs",
    );
    let asked = elsewhere(
        &format!("api_key={VALUE}"),
        &[],
        &format!("/film?{before}&ApiKey={VALUE}&{after}"),
    )
    .await;
    assert_eq!(asked, format!("/film?{before}&{after}"));
}

/// The cases of `AddressAccessTests.swift` (Apple): both decide the same.
#[tokio::test]
async fn the_cases_of_the_apple_apps() {
    const NONE: &[(&str, &str)] = &[];
    const DEVICE: &[(&str, &str)] = &[
        ("X-Plex-Client-Identifier", "device-0001"),
        ("User-Agent", "Swiftly/1.2.0"),
        ("X-Mode", "1"),
        (
            "Authorization",
            "MediaBrowser Client=\"Swiftly\", DeviceId=\"device-0001\", Token=\"made-up-1\"",
        ),
    ];
    const SIGNED: &str = "X-Amz-Credential=AK%2f1%2Fs3&&b=a+b%20c&X-Amz-Signature=0aF%3D&empty=&flag&u=%C3%BC&token=theirs";
    let mut cases = Vec::new();
    let mut case =
        |first: &str, headers: &'static [(&'static str, &'static str)], to: &str, asked: &str| {
            cases.push((first.to_owned(), headers, to.to_owned(), asked.to_owned()));
        };
    for name in ["ApiKey", "api_key", "X-Plex-Token", "x-emby-token"] {
        let first = format!("static=true&{name}=made-up-1&tag=t");
        case(&first, NONE, &format!("/a?{first}"), "/a?static=true&tag=t");
        case(&first, NONE, &format!("/a?{name}=made-up-1#part"), "/a");
        case(&first, NONE, "/a?key=made-up-1&b=2", "/a?b=2");
    }
    let carried: [&'static [(&str, &str)]; 6] = [
        &[("X-Plex-Token", "made-up-1")],
        &[("X-Emby-Token", "made-up-1")],
        &[("Cookie", "a=1; connect.sid=made-up-1")],
        &[("Authorization", "Bearer made-up-1")],
        &[("X-Gate", "made-up-1")],
        &[(
            "Authorization",
            "MediaBrowser Client=\"Swiftly\", Token=\"made-up-1\", Version=\"1\"",
        )],
    ];
    for headers in carried {
        case("", headers, "/a?a=1&t=made-up-1&b=2", "/a?a=1&b=2");
    }
    case("ApiKey=a/b==", NONE, "/a?t=a%2Fb%3D%3D&c=1", "/a?c=1");
    let signed = format!("/x%2Fy?{SIGNED}");
    case("ApiKey=made-up-1", NONE, &signed, &signed);
    case(
        "ApiKey=made-up-1",
        NONE,
        &format!("{signed}&ApiKey=made-up-1"),
        &signed,
    );
    let described = "/a?client=device-0001&agent=Swiftly/1.2.0&mode=1&app=Swiftly";
    case("", DEVICE, described, described);
    for to in ["/a", "/a?", "/a?token=theirs"] {
        case("ApiKey=&x=1", NONE, to, to);
    }
    // An address to come back to, encoded once and twice; a value of its own that only looks alike stays.
    let back = "http%3A%2F%2Fown.test%2Fa%3FApiKey%3Dmade-up-1";
    for rd in [back.to_owned(), back.replace('%', "%25")] {
        case(
            "ApiKey=made-up-1",
            NONE,
            &format!("/in?rd={rd}&b=a+b%2f"),
            "/in?b=a+b%2f",
        );
    }
    case(
        "ApiKey=made-up-1",
        NONE,
        "/in?rd=made-up-2&b=1",
        "/in?rd=made-up-2&b=1",
    );
    // Shorter than eight characters it is only left out where it stands alone.
    case(
        "ApiKey=short",
        NONE,
        "/in?t=short&rd=a-short-way",
        "/in?rd=a-short-way",
    );
    for (first, headers, to, asked) in cases {
        assert_eq!(elsewhere(&first, headers, &to).await, asked, "{first} {to}");
    }
}

#[tokio::test]
async fn the_own_server_is_asked_with_the_address_as_it_is() {
    let query = format!("api_key={VALUE}&x=a+b&y=%C3%bc");
    let secure = Service::https(|_| reply("200 OK", "", "{}"));
    let to_secure = format!("https://127.0.0.1:{}/film?{query}", secure.port);
    let again = format!("/again?{query}");
    let own = Service::http(move |request| {
        let next = if request.starts_with("GET /again?") {
            &to_secure
        } else {
            &again
        };
        reply("302 Found", &format!("Location: {next}\r\n"), "")
    });
    let url = format!("http://127.0.0.1:{}/film?{query}", own.port);
    let r = HttpRequest::new(Method::Get, Url::parse(&url).unwrap());
    assert_eq!(transport().send(r).await.expect("answer").status, 200);
    assert_eq!(target(&own.seen()[1]), format!("/again?{query}"));
    assert_eq!(target(&secure.seen()[0]), format!("/film?{query}"));
}

/// Where the way came from is told to no other server, neither by the caller's header nor by the transport itself.
#[tokio::test]
async fn another_server_gets_no_referer() {
    for own_header in [false, true] {
        let other = page();
        let own = Service::http(moved(format!("http://localhost:{}/film", other.port)));
        let url = format!("http://127.0.0.1:{}/film?api_key={VALUE}", own.port);
        let mut r = HttpRequest::new(Method::Get, Url::parse(&url).unwrap());
        if own_header {
            r.set_header("Referer", &url);
        }
        assert_eq!(transport().send(r).await.expect("answer").status, 200);
        let seen = other.seen()[0].to_ascii_lowercase();
        assert!(!seen.contains("referer:"));
        assert!(!seen.contains(VALUE));
    }
}
