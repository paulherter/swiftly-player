//! A typed server address that leads on to another one: what the check reports and how the sign-in flow takes it.
//! Real local services (127.0.0.1) and the default transport; values are made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use swiftly_jellyfin::{Detected, OwnHeader, OwnHeaders, ServerKind};
use swiftly_net::{ErrorKind, ReqwestTransport, ServerMove, TlsOptions, TransportConfig, Url};
use swiftly_vm::login_flow::{CheckedServer, Effect, Entry, Event, LoginFlow, Step};
use swiftly_vm::make_signed_out_client;

use crate::common::script::host;
use crate::local_services::{Service, reply};

const PUBLIC: &str =
    r#"{"ServerName":"Home","Version":"10.9.0","Id":"s1","ProductName":"Jellyfin Server"}"#;
const ENGINE: &str = r#"{"product":"swiftly-engine","name":"Home","version":"1"}"#;

fn json(body: &str) -> String {
    reply("200 OK", "Content-Type: application/json\r\n", body)
}

/// A Jellyfin that knows no Engine route.
fn jellyfin(prefix: &'static str) -> impl Fn(&str) -> String + Send + 'static {
    move |request| {
        if request.starts_with(&format!("GET {prefix}/System/Info/Public ")) {
            json(PUBLIC)
        } else {
            reply("404 Not Found", "", "")
        }
    }
}

/// Leads every request on to the same path under `to`.
fn leads_to(status: &'static str, to: String) -> impl Fn(&str) -> String + Send + 'static {
    move |request| {
        let path = request.split_whitespace().nth(1).unwrap_or_default();
        reply(status, &format!("Location: {to}{path}\r\n"), "")
    }
}

async fn check(url: &str) -> Result<(Detected, Option<ServerMove>), ErrorKind> {
    let tls = TlsOptions {
        accept_invalid_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        ..TlsOptions::default()
    };
    let net = Arc::new(ReqwestTransport::with_tls(TransportConfig::default(), &tls).unwrap());
    make_signed_out_client(&net, &host(), ServerKind::Jellyfin, url, "dev-1")
        .unwrap()
        .detect_moved()
        .await
}

#[tokio::test]
async fn the_check_reports_the_address_that_answered() {
    for status in [
        "301 Moved Permanently",
        "302 Found",
        "307 Temporary Redirect",
        "308 Permanent Redirect",
    ] {
        let secure = Service::https(jellyfin("/tv"));
        let to = format!("https://127.0.0.1:{}/tv", secure.port);
        let typed = Service::http(leads_to(status, to.clone()));
        let from = format!("http://127.0.0.1:{}", typed.port);
        let (found, moved) = check(&from).await.unwrap();
        assert_eq!(found.kind(), ServerKind::Jellyfin, "{status}");
        let expected = ServerMove {
            from,
            to,
            ask: false,
            own: true,
        };
        assert_eq!(moved, Some(expected), "{status}");
    }
}

#[tokio::test]
async fn another_name_is_reported_with_a_question() {
    let other = Service::http(jellyfin(""));
    let to = format!("http://localhost:{}", other.port);
    let typed = Service::http(leads_to("308 Permanent Redirect", to.clone()));
    let from = format!("http://127.0.0.1:{}", typed.port);
    let (_, moved) = check(&from).await.unwrap();
    let moved = moved.expect("moved");
    assert_eq!((moved.to, moved.ask, moved.own), (to, true, false));
}

#[tokio::test]
async fn an_engine_that_moved_is_reported_too() {
    let engine = Service::https(|request| {
        if request.starts_with("GET /swiftly/v1/system ") {
            json(ENGINE)
        } else {
            reply("404 Not Found", "", "")
        }
    });
    let to = format!("https://127.0.0.1:{}", engine.port);
    let typed = Service::http(leads_to("302 Found", to.clone()));
    let (found, moved) = check(&format!("http://127.0.0.1:{}", typed.port))
        .await
        .unwrap();
    assert_eq!(found.kind(), ServerKind::Swiftly);
    assert_eq!(moved.map(|m| m.to), Some(to));
}

/// Only where a media server names itself; never from https to http; not when the server answers where it was asked.
#[tokio::test]
async fn no_other_address_is_reported_without_a_server_there() {
    let some_page = Service::http(|_| json("{}"));
    let typed = Service::http(leads_to(
        "302 Found",
        format!("http://localhost:{}", some_page.port),
    ));
    let answer = check(&format!("http://127.0.0.1:{}", typed.port)).await;
    assert_eq!(answer.map(|(_, moved)| moved), Ok(None));

    let plain = Service::http(jellyfin(""));
    let secure = Service::https(leads_to(
        "302 Found",
        format!("http://127.0.0.1:{}", plain.port),
    ));
    let answer = check(&format!("https://127.0.0.1:{}", secure.port)).await;
    assert_eq!(answer.map(|(_, moved)| moved), Ok(None));

    let answer = check(&format!("http://127.0.0.1:{}", plain.port)).await;
    assert_eq!(answer.map(|(_, moved)| moved), Ok(None));
}

/// The user's own headers are not shown to another name, also not by the check.
#[tokio::test]
async fn the_check_leaves_the_own_headers_behind() {
    let other = Service::http(jellyfin(""));
    let typed = Service::http(leads_to(
        "307 Temporary Redirect",
        format!("http://localhost:{}", other.port),
    ));
    let from = format!("http://127.0.0.1:{}", typed.port);
    let base = Url::parse(&from).unwrap();
    OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up")], &base);
    let answer = check(&from).await;
    OwnHeaders::set_down(&[], &base);
    assert!(answer.unwrap().1.is_some());
    let holds = |s: &Service| s.seen().iter().any(|r| r.contains("made-up"));
    assert_eq!((holds(&typed), holds(&other)), (true, false));
}

// ---- The sign-in flow ------------------------------------------------------------------------------------------------

const TYPED: &str = "http://box.test:8096";

fn server() -> CheckedServer {
    CheckedServer {
        kind: ServerKind::Jellyfin,
        name: "Home".into(),
        version: None,
    }
}

fn checking() -> (LoginFlow, u64) {
    checking_at(TYPED)
}

/// With one header of the user's own for the typed server.
fn checking_at(typed: &str) -> (LoginFlow, u64) {
    let mut f = LoginFlow::start(Entry::FirstRun).0;
    f.reduce(Event::PickKind(ServerKind::Jellyfin));
    f.reduce(Event::EditAddress(typed.into()));
    f.reduce(Event::AddHeader);
    f.reduce(Event::EditHeader {
        index: 0,
        name: "X-Gate".into(),
        value: "made-up".into(),
    });
    f.reduce(Event::Connect);
    let mark = mark(&f);
    (f, mark)
}

fn mark(f: &LoginFlow) -> u64 {
    match f.step() {
        Step::Checking { mark, .. } => *mark,
        other => panic!("not checking: {other:?}"),
    }
}

fn moved(mark: u64, to: &str) -> Event {
    Event::CheckedMoved {
        mark,
        server: server(),
        to: to.into(),
    }
}

fn found_at(f: &LoginFlow) -> &str {
    match f.step() {
        Step::Found { card } => &card.address,
        other => panic!("not found: {other:?}"),
    }
}

#[test]
fn the_flow_takes_the_same_name_without_a_question() {
    let (mut f, mark) = checking();
    f.reduce(moved(mark, "https://box.test/tv"));
    assert_eq!(f.moved(), None);
    assert_eq!(found_at(&f), "https://box.test/tv");
    assert_eq!(f.headers().len(), 1, "its own server: they stay");
}

/// The same name, but not the own server by the rule for redirects: the address is taken, the headers stay behind.
#[test]
fn another_https_port_is_taken_without_the_own_headers() {
    let (mut f, mark) = checking_at("https://box.test:8920");
    f.reduce(moved(mark, "https://box.test"));
    assert_eq!(found_at(&f), "https://box.test");
    assert!(f.headers().is_empty());
}

#[test]
fn the_flow_waits_for_an_answer_before_it_goes_to_another_name() {
    let (mut f, first) = checking();
    f.set_move_question(true);
    f.reduce(moved(first, "https://tv.other.test"));
    let open = f.moved().cloned().expect("a question");
    assert_eq!(
        (open.from.as_str(), open.to.as_str()),
        (TYPED, "https://tv.other.test")
    );
    // Nothing goes on without the answer.
    f.reduce(Event::Checked {
        mark: first,
        result: Ok(server()),
    });
    f.reduce(Event::UsersLoaded(Vec::new()));
    f.reduce(Event::FoundShown);
    assert!(matches!(f.step(), Step::Checking { .. }) && f.moved().is_some());
    assert_eq!(f.headers().len(), 1, "no answer yet");

    let effects = f.reduce(Event::AnswerMove(true));
    let second = mark(&f);
    assert_ne!(first, second);
    assert!(
        matches!(&effects[..], [Effect::CheckAddress { mark, url, headers, .. }]
            if *mark == second && url == "https://tv.other.test" && headers.is_empty()),
        "{effects:?}"
    );
    assert!(f.headers().is_empty(), "typed for the old server");
    assert_eq!(f.moved(), None);
    // The new address is a whole one: when nothing answers there, http is not tried.
    let mut silent = f.clone();
    let effects = silent.reduce(Event::Checked {
        mark: second,
        result: Err(ErrorKind::Network { code: -1004 }),
    });
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(silent.step(), Step::Unreachable { .. }));
    f.reduce(Event::Checked {
        mark: second,
        result: Ok(server()),
    });
    assert_eq!(found_at(&f), "https://tv.other.test");
}

/// A page that does not draw the question: the check ends as a failed one, nothing goes to the new address and the typed one
/// stands in the field.
#[test]
fn without_the_question_another_name_ends_the_check() {
    use swiftly_l10n::{Locale, Translator};
    let de = Translator::new(Locale::parse("de"));
    // Typed without a scheme: http is not tried either.
    for typed in [TYPED, "box.example.com"] {
        let (mut f, first) = checking_at(typed);
        let effects = f.reduce(moved(first, "https://tv.other.test"));
        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(f.moved(), None);
        assert!(
            matches!(f.step(), Step::Unreachable { .. }),
            "{:?}",
            f.step()
        );
        assert_eq!(f.title(&de), "Der Server hat die Anfrage abgelehnt");
        assert!(f.line(&de).unwrap().contains("Prüf die Adresse"));
        // What the check still brings, and an answer nobody asked for, change nothing.
        f.reduce(Event::UsersLoaded(Vec::new()));
        f.reduce(Event::FoundShown);
        assert!(f.reduce(Event::AnswerMove(true)).is_empty());
        assert!(matches!(f.step(), Step::Unreachable { .. }));
        // Again: the old address, with its headers.
        let mut again = f.clone();
        let effects = again.reduce(Event::Retry);
        assert!(
            matches!(&effects[..], [Effect::CheckAddress { url, headers, .. }]
                if url.contains("box.") && headers.len() == 1),
            "{effects:?}"
        );
        f.reduce(Event::OtherAddress);
        assert!(
            matches!(f.step(), Step::Address { text, .. } if text == typed),
            "{:?}",
            f.step()
        );
    }
}

#[test]
fn no_and_cancel_lead_back_to_the_entry() {
    for event in [Event::AnswerMove(false), Event::Cancel, Event::Back] {
        let (mut f, mark) = checking();
        f.set_move_question(true);
        f.reduce(moved(mark, "https://tv.other.test"));
        assert!(f.reduce(event).is_empty());
        assert!(
            matches!(f.step(), Step::Address { text, .. } if text == TYPED),
            "{:?}",
            f.step()
        );
        assert_eq!(f.moved(), None);
        assert_eq!(f.headers().len(), 1);
        // A late answer changes nothing.
        f.reduce(moved(mark, "https://tv.other.test"));
        assert!(matches!(f.step(), Step::Address { .. }));
    }
}

#[test]
fn the_flow_stays_on_https_and_ignores_an_old_check() {
    let mut f = LoginFlow::start(Entry::FirstRun).0;
    f.reduce(Event::PickKind(ServerKind::Jellyfin));
    f.reduce(Event::EditAddress("https://box.test".into()));
    f.reduce(Event::Connect);
    let now = mark(&f);
    f.reduce(moved(now + 1, "https://tv.other.test"));
    assert!(matches!(f.step(), Step::Checking { .. }) && f.moved().is_none());
    f.reduce(moved(now, "http://box.test:8096"));
    assert_eq!(found_at(&f), "https://box.test");
}
