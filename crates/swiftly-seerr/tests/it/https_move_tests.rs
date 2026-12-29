//! The silent move at the start: the old session on https, else the account, else the person signs in again; what counts as a
//! refusal, that no other host gets the session, and that nothing is given up while Seerr does not answer.
//!
//! Green: `cargo test -p swiftly-seerr --test it https_move`
//! Red, the same command after one of these, each undone with `git checkout -- <file>`; <file> is
//! `crates/swiftly-seerr/src/https_move.rs`:
//! - `a_refused_account_is_not_sent_again` and `every_refusal_counts`:
//!   `perl -pi -e 's/refused\.remember\(&address\)/()/' <file>`
//! - `the_old_session_moves_without_a_password`: `perl -pi -e 's/match takes\(transport, &same\)\.await/$&.filter(|yes| !yes)/' <file>`
//! - `no_other_host_gets_the_session`: `perl -pi -e 's/^    host_of\(a\)\.is_some_and.*/    true/' <file>`
//! - `no_answer_and_a_failing_server_give_nothing_up`: `perl -pi -e 's/unclear = true/unclear = false/' <file>`
//! - `a_seerr_known_on_https_that_is_down_is_not_asked_over_http`: `perl -pi -e 's/Some\(known\) => waits.*/Some(_) => MoveEnd::Stays,/' <file>`
//! - `a_session_is_not_over_while_its_move_waits`: `perl -pi -e 's/if self\.open/if false/' <file>`; its other half, that the
//!   rest stays a refusal: `perl -pi -e 's/let open = \*waits.*/let open = true;/' <file>`
//! - `an_old_session_never_goes_out_over_http_again`: `perl -pi -e 's/^        for \(old, new, waits\) in .*/$&\n            if true { break; }/' <file>`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use futures_executor::block_on;
use swiftly_jellyfin::OwnHeader;
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method, MockTransport, Url,
};
use swiftly_seerr::{
    AutoSignIn, HttpsMove, MoveEnd, MovedSessions, NoCookies, RefusedMoves, SeerrAccess,
    SeerrClient, SeerrMode, SeerrServerConfig, SeerrSessionState, SignInKind, auto_sign_in,
    move_refused_slot, move_to_engine, move_to_https, needs_engine_move, needs_https_move,
};

const MEDIA: &str = "https://media.example.de";
const HTTP: &str = "http://media.example.de:5055";
const HTTPS: &str = "https://media.example.de:5055";
const OLD: &str = "connect.sid=alt";

#[derive(Default)]
struct Note(Mutex<Option<String>>);

impl Note {
    fn now(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
}

impl RefusedMoves for Note {
    fn refused_at(&self) -> Option<String> {
        self.now()
    }
    fn remember(&self, address: &str) {
        *self.0.lock().unwrap() = Some(address.to_owned());
    }
}

/// Seerr on https that does not know the old session; `sign_in` is what it says to the account.
fn seerr(sign_in: HttpResponse) -> MockTransport {
    MockTransport::new()
        .route("/api/v1/status", 200, r#"{"version":"2.0.0"}"#)
        .route("/api/v1/auth/me", 401, "{}")
        .route_response("/api/v1/auth/jellyfin", sign_in)
}

fn old() -> SeerrAccess {
    SeerrAccess::new(HTTP, OLD, &[])
}

fn account() -> Option<SignInKind> {
    Some(SignInKind::Jellyfin {
        user: "tester".into(),
        password: "made-up".into(),
    })
}

fn start_with<T: HttpTransport>(net: &T, note: &Note, kind: Option<SignInKind>) -> MoveEnd {
    let config = SeerrServerConfig::found(HTTP);
    let (config, old) = (config.as_ref(), old());
    block_on(move_to_https(
        net,
        &NoCookies,
        MEDIA,
        config,
        &old,
        note,
        || kind,
    ))
}

fn start<T: HttpTransport>(net: &T, note: &Note) -> MoveEnd {
    start_with(net, note, account())
}

fn moved(end: MoveEnd) -> HttpsMove {
    match end {
        MoveEnd::Moved(moved) => moved,
        other => panic!("not moved: {other:?}"),
    }
}

/// The old session, on https.
fn over_https() -> SeerrAccess {
    SeerrAccess::new(HTTPS, OLD, &[])
}

fn sign_ins(net: &MockTransport) -> usize {
    let all = net.requests();
    all.iter().filter(|r| r.method == Method::Post).count()
}

/// Answers from a closure and keeps the requests.
struct Net<F> {
    answer: F,
    seen: Mutex<Vec<HttpRequest>>,
}

impl<F: Fn(&HttpRequest) -> Option<(u16, &'static str)> + Send + Sync> Net<F> {
    fn new(answer: F) -> Self {
        Self {
            answer,
            seen: Mutex::default(),
        }
    }
    /// The addresses that got the old session.
    fn got_the_session(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        let with = seen.iter().filter(|r| r.header("Cookie") == Some(OLD));
        with.map(|r| r.url.to_string()).collect()
    }
}

impl<F: Fn(&HttpRequest) -> Option<(u16, &'static str)> + Send + Sync> HttpTransport for Net<F> {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let answer = (self.answer)(&request);
        self.seen.lock().unwrap().push(request);
        let (status, body) = answer.ok_or(ErrorKind::Network { code: -1004 })?;
        let answer = HttpResponse::new(status, body);
        Ok(if status == 200 && body == "{}" {
            answer.with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/")
        } else {
            answer
        })
    }
}

const VERSION: &str = r#"{"version":"2.0.0"}"#;
const ME: &str = r#"{"id":1,"displayName":"Tester"}"#;

#[test]
fn the_old_session_moves_without_a_password() {
    let net = Net::new(|r| match r.url.path() {
        _ if !r.url.as_str().starts_with(HTTPS) => None,
        "/api/v1/status" => Some((200, VERSION)),
        "/api/v1/auth/me" => Some((200, ME)),
        _ => Some((500, "")),
    });
    // Not even an account that was refused before is in the way.
    for refused in [None, Some(HTTPS.to_owned())] {
        let note = Note(Mutex::new(refused.clone()));
        let moved = moved(start_with(&net, &note, None));
        assert_eq!(moved.access, over_https());
        assert_eq!(Some(moved.config), SeerrServerConfig::found(HTTPS));
        assert_eq!(note.now(), refused);
    }
    let seen = net.seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.method == Method::Get));
    assert!(seen.iter().all(|r| r.url.scheme() == "https"));
}

#[test]
fn no_other_host_gets_the_session() {
    let net = Net::new(|r| match (r.url.host_str(), r.url.path()) {
        (Some("seerr.example.de"), "/api/v1/status") => Some((200, VERSION)),
        (Some("seerr.example.de"), "/api/v1/auth/me") => Some((200, ME)),
        (Some("seerr.example.de"), "/api/v1/auth/jellyfin") => Some((200, "{}")),
        _ => None,
    });
    let to = moved(start(&net, &Note::default()));
    assert_eq!(to.access.address, "https://seerr.example.de");
    assert_eq!(to.access.cookie, "connect.sid=s%3Aneu");
    // Without a password the person signs in again.
    assert_eq!(
        start_with(&net, &Note::default(), None),
        MoveEnd::SignInAgain
    );
    assert_eq!(net.got_the_session(), Vec::<String>::new());
}

#[test]
fn a_page_in_front_of_seerr_does_not_take_the_session() {
    for body in ["<html>Sign in</html>", r#"{"error":"who are you"}"#] {
        let net = Net::new(move |r| match r.url.path() {
            "/api/v1/status" => Some((200, VERSION)),
            _ => Some((200, body)),
        });
        assert_eq!(
            start_with(&net, &Note::default(), None),
            MoveEnd::Waits(over_https())
        );
    }
}

/// The old session is refused there: the account signs in.
#[test]
fn it_hands_back_the_session_and_the_address_on_https() {
    let net = seerr(
        HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
    );
    let note = Note::default();
    let moved = moved(start(&net, &note));
    assert_eq!(moved.access.address, HTTPS);
    assert_eq!(moved.access.cookie, "connect.sid=s%3Aneu");
    assert_eq!(Some(moved.config), SeerrServerConfig::found(HTTPS));
    assert_eq!(note.now(), None);
}

#[test]
fn a_refused_account_is_not_sent_again() {
    let net = seerr(HttpResponse::new(401, "{}"));
    let note = Note::default();
    assert_eq!(start(&net, &note), MoveEnd::SignInAgain);
    assert_eq!(note.now().as_deref(), Some(HTTPS));
    assert_eq!(start(&net, &note), MoveEnd::SignInAgain);
    assert_eq!(sign_ins(&net), 1);
    // Forgotten (password saved again, page opened) or refused somewhere else: tried again.
    for before in [None, Some("https://old.example.de".to_owned())] {
        *note.0.lock().unwrap() = before;
        let count = sign_ins(&net);
        assert_eq!(start(&net, &note), MoveEnd::SignInAgain);
        assert_eq!(sign_ins(&net), count + 1);
    }
}

#[test]
fn every_refusal_counts() {
    for (status, body) in [
        (401, "{}"),
        (403, r#"{"message":"Access denied."}"#),
        (403, r#"{"message":"Ask the admin."}"#),
        (500, r#"{"error":"Jellyfin login is disabled"}"#),
    ] {
        let note = Note::default();
        let end = start(&seerr(HttpResponse::new(status, body)), &note);
        assert_eq!(end, MoveEnd::SignInAgain);
        assert_eq!(note.now().as_deref(), Some(HTTPS), "{status} {body}");
    }
    // Nothing to sign in with.
    let net = seerr(HttpResponse::new(200, "{}"));
    let end = start_with(&net, &Note::default(), None);
    assert_eq!((end, sign_ins(&net)), (MoveEnd::SignInAgain, 0));
}

#[test]
fn no_answer_and_a_failing_server_give_nothing_up() {
    let failing = [
        seerr(HttpResponse::new(
            500,
            r#"{"message":"Something went wrong."}"#,
        )),
        seerr(HttpResponse::new(502, "")),
        seerr(HttpResponse::new(
            500,
            r#"{"message":"Jellyfin cannot be reached"}"#,
        )),
        MockTransport::new()
            .route("/api/v1/status", 200, VERSION)
            .route("/api/v1/auth/me", 401, "{}")
            .route_error("/api/v1/auth/jellyfin", ErrorKind::Network { code: -1001 }),
    ];
    for net in failing {
        let note = Note::default();
        assert_eq!(start(&net, &note), MoveEnd::Waits(over_https()));
        assert_eq!(note.now(), None);
        assert_eq!(start(&net, &note), MoveEnd::Waits(over_https()));
        assert_eq!(sign_ins(&net), 2, "the next start tries again");
    }
    // It is there, and fails when it is asked about the session. A refused account does not change that.
    for me in [Some((502, "")), Some((500, "{}")), None] {
        let net = Net::new(move |r| match r.url.path() {
            "/api/v1/status" => Some((200, VERSION)),
            "/api/v1/auth/me" => me,
            _ => Some((401, "{}")),
        });
        for kind in [None, account()] {
            let end = start_with(&net, &Note::default(), kind);
            assert_eq!(end, MoveEnd::Waits(over_https()), "{me:?}");
        }
    }
}

#[test]
fn without_seerr_on_https_everything_stays() {
    // An invalid certificate is no answer either.
    let bad = ErrorKind::from_tls_failure(-1202, "certificate not trusted");
    for error in [ErrorKind::Network { code: -1004 }, bad] {
        let gone = MockTransport::new().route_error("/api/v1/status", error);
        let note = Note::default();
        assert_eq!(start(&gone, &note), MoveEnd::Stays);
        assert_eq!((note.now(), sign_ins(&gone)), (None, 0));
        let seen = gone.requests();
        assert!(seen.iter().all(|r| r.url.scheme() == "https"));
    }
}

#[test]
fn a_seerr_known_on_https_that_is_down_is_not_asked_over_http() {
    let down = MockTransport::new().route("/api/v1/status", 503, "");
    // Refused there before.
    let note = Note(Mutex::new(Some(HTTPS.to_owned())));
    assert_eq!(start(&down, &note), MoveEnd::Waits(over_https()));
    // Another device found it there and the sync brought its address; the session stays with its own host.
    for known in [HTTPS, "https://seerr.example.de"] {
        let config = SeerrServerConfig::found(known);
        let (config, old, note) = (config.as_ref(), old(), Note::default());
        let ask = move_to_https(&down, &NoCookies, MEDIA, config, &old, &note, account);
        assert_eq!(block_on(ask), MoveEnd::Waits(over_https()), "{known}");
    }
}

fn request(address: &str, cookie: &str) -> HttpRequest {
    let url = Url::parse(&format!("{address}/api/v1/movie/77?language=de")).unwrap();
    let mut request = HttpRequest::new(Method::Get, url);
    request.set_header("Cookie", cookie);
    request.set_header("X-Gate", "old");
    request
}

#[test]
fn an_old_session_never_goes_out_over_http_again() {
    let gate = |value: &str| OwnHeader {
        name: "X-Gate".into(),
        value: value.into(),
    };
    let old = SeerrAccess::new(&format!("{HTTP}/"), OLD, &[gate("old")]);
    let sessions = MovedSessions::default();
    let follow = |address: &str, cookie: &str| {
        let mut request = request(address, cookie);
        sessions.follow(&mut request).map(|()| request)
    };
    let as_it_is = |address: &str, cookie: &str| {
        let sent = follow(address, cookie).unwrap();
        assert!(sent.url.as_str().starts_with(address), "{}", sent.url);
        assert_eq!(sent.header("Cookie"), Some(cookie));
        assert_eq!(sent.header("X-Gate"), Some("old"));
    };
    as_it_is(HTTP, OLD);

    let new = SeerrAccess::new("https://seerr.example.de", "connect.sid=neu", &[]);
    let config = SeerrServerConfig::found(&new.address).unwrap();
    sessions.keep(
        &old,
        &MoveEnd::Moved(HttpsMove {
            access: new,
            config,
        }),
    );
    let sent = follow(HTTP, OLD).unwrap();
    assert_eq!(
        sent.url.as_str(),
        "https://seerr.example.de/api/v1/movie/77?language=de"
    );
    assert_eq!(sent.header("Cookie"), Some("connect.sid=neu"));
    assert_eq!(sent.header("X-Gate"), None, "a header of the old host");
    // Another profile's session, another address.
    as_it_is(HTTP, "connect.sid=other");
    as_it_is("http://media.example.de:50551", OLD);

    let waiting = SeerrAccess::new(HTTPS, OLD, &[gate("old")]);
    sessions.keep(&old, &MoveEnd::Waits(waiting));
    let sent = follow(HTTP, OLD).unwrap();
    assert!(sent.url.as_str().starts_with(HTTPS));
    assert_eq!(sent.header("Cookie"), Some(OLD));
    assert_eq!(sent.header("X-Gate"), Some("old"));

    sessions.keep(&old, &MoveEnd::SignInAgain);
    assert!(follow(HTTP, OLD).is_err());
    as_it_is(HTTP, "connect.sid=other");
    // Looked for again, and not on https any more.
    sessions.keep(&old, &MoveEnd::Stays);
    as_it_is(HTTP, OLD);
}

#[test]
fn only_a_found_http_session_in_automatic_mode_moves() {
    let found = SeerrServerConfig::found(HTTP);
    let needs = |mode, media, config: &Option<SeerrServerConfig>| {
        needs_https_move(mode, media, config.as_ref(), HTTP)
    };
    assert!(needs(SeerrMode::Auto, Some(MEDIA), &found));
    // Another device moved first and the sync brought its address: this one still moves by itself.
    // Red: `perl -0pi -e 's/\s+\|\| has_scheme\(&c\.address, "https"\)//' crates/swiftly-seerr/src/link.rs`.
    let ahead = SeerrServerConfig::found(HTTPS);
    assert!(needs(SeerrMode::Auto, Some(MEDIA), &ahead));
    assert!(!needs(SeerrMode::Manual, Some(MEDIA), &ahead));
    assert!(!needs(
        SeerrMode::Auto,
        Some(MEDIA),
        &SeerrServerConfig::typed(HTTPS, &[])
    ));
    assert!(!needs(
        SeerrMode::Auto,
        Some(MEDIA),
        &SeerrServerConfig::found("http://other.example.de")
    ));
    assert!(!needs(SeerrMode::Manual, Some(MEDIA), &found));
    assert!(!needs(
        SeerrMode::Auto,
        Some("http://media.example.de"),
        &found
    ));
    assert!(!needs(SeerrMode::Auto, None, &found));
    assert!(!needs(
        SeerrMode::Auto,
        Some(MEDIA),
        &SeerrServerConfig::typed(HTTP, &[])
    ));
    assert!(!needs(SeerrMode::Auto, Some(MEDIA), &None));
}

#[test]
fn the_slot_is_one_accounts() {
    assert_eq!(
        move_refused_slot("https://a", " Tester"),
        move_refused_slot("https://a", "tester")
    );
    assert_ne!(
        move_refused_slot("https://a", "tester"),
        move_refused_slot("https://a", "other")
    );
    assert_ne!(
        move_refused_slot("https://a", "tester"),
        move_refused_slot("https://b", "tester")
    );
}

/// A request with the session of a move under way waits, others do not; it goes where the move ended, and fails without
/// going out when the move takes too long.
#[test]
fn a_request_waits_while_the_move_is_being_decided() {
    use futures_util::FutureExt;
    let sessions = MovedSessions::default();
    let never = std::future::pending::<()>;
    let first = sessions.begin(&old());
    // The start and the opened page can both be at it.
    let second = sessions.begin(&old());

    let mut other = request(HTTP, "connect.sid=other");
    assert!(matches!(
        sessions.settle(&mut other, never).now_or_never(),
        Some(Ok(_))
    ));
    let mut there = request(HTTPS, OLD);
    assert!(matches!(
        sessions.settle(&mut there, never).now_or_never(),
        Some(Ok(_))
    ));

    let mut late = request(HTTP, OLD);
    let over = || std::future::ready(());
    assert_eq!(
        sessions.settle(&mut late, over).now_or_never(),
        Some(Err(ErrorKind::Network { code: -1001 }))
    );

    let mut held = request(HTTP, OLD);
    let mut waiting = Box::pin(sessions.settle(&mut held, never));
    assert_eq!((&mut waiting).now_or_never(), None);
    first.end(&MoveEnd::Waits(over_https()));
    assert_eq!((&mut waiting).now_or_never(), None, "the other one goes on");
    second.end(&MoveEnd::Waits(over_https()));
    assert!(block_on(waiting).is_ok());
    assert!(held.url.as_str().starts_with(HTTPS));

    // No Seerr on https, and a move that was broken off: over http as before.
    for end in [Some(MoveEnd::Stays), None] {
        let sessions = MovedSessions::default();
        let deciding = sessions.begin(&old());
        let mut held = request(HTTP, OLD);
        let mut waiting = Box::pin(sessions.settle(&mut held, never));
        assert_eq!((&mut waiting).now_or_never(), None);
        match end {
            Some(end) => deciding.end(&end),
            None => drop(deciding),
        }
        assert!(block_on(waiting).is_ok());
        assert!(held.url.as_str().starts_with(HTTP));
    }
}

/// A host's transport: every request goes through the sessions.
struct Behind<'a>(&'a MovedSessions, &'a MockTransport);

impl HttpTransport for Behind<'_> {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let verdict = self.0.settle(&mut request, std::future::pending).await?;
        verdict.of(self.1.send(request).await)
    }
}

/// Seerr on https does not know the old session and the sign-in there gets no answer: that is no end of the session. Without
/// Seerr on https, at another refusal than that of the session itself, and with another session a refusal stays one.
#[test]
fn a_session_is_not_over_while_its_move_waits() {
    let state = |sessions: &MovedSessions, net: &MockTransport, access: &SeerrAccess| {
        block_on(SeerrClient::<_, NoCookies>::session_state(
            &Behind(sessions, net),
            access,
        ))
    };
    for status in [401, 403] {
        let net = MockTransport::new()
            .route("/api/v1/status", 200, VERSION)
            .route("/api/v1/auth/me", status, "{}")
            .route("/api/v1/movie/77", status, "{}")
            .route_error("/api/v1/auth/jellyfin", ErrorKind::Network { code: -1001 });
        let sessions = MovedSessions::default();
        let end = start(&net, &Note::default());
        assert_eq!(end, MoveEnd::Waits(over_https()));
        sessions.begin(&old()).end(&end);
        assert_eq!(
            state(&sessions, &net, &old()),
            SeerrSessionState::Unreachable
        );
        // The check that signs in by itself does not ask for a password either.
        let checked = block_on(auto_sign_in(
            &Behind(&sessions, &net),
            &NoCookies,
            HTTP,
            "tester",
            Some(old()),
            || panic!("no password over http"),
            &[],
        ));
        assert_eq!(checked, AutoSignIn::Unreachable);
        // What a page may not do there is a refusal as ever.
        let page = block_on(Behind(&sessions, &net).send(request(HTTP, OLD)));
        assert_eq!(page.map(|a| a.status), Ok(status));
        for other in [
            SeerrAccess::new(HTTP, "connect.sid=other", &[]),
            over_https(),
        ] {
            assert_eq!(state(&sessions, &net, &other), SeerrSessionState::Invalid);
        }
        sessions.keep(&old(), &MoveEnd::Stays);
        assert_eq!(state(&sessions, &net, &old()), SeerrSessionState::Invalid);
    }
}

#[test]
fn a_found_seerr_gives_way_to_the_engine() {
    let found = SeerrServerConfig::found(HTTPS);
    let typed = SeerrServerConfig::typed(HTTPS, &[]);
    let needed = |mode, config: &Option<SeerrServerConfig>, session| {
        needs_engine_move(mode, MEDIA, config.as_ref(), session)
    };
    assert!(needed(SeerrMode::Auto, &found, HTTPS));
    assert!(!needed(SeerrMode::Manual, &found, HTTPS));
    assert!(!needed(SeerrMode::Auto, &typed, HTTPS));
    assert!(!needed(SeerrMode::Auto, &found, MEDIA));

    let ok = HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
    let net = seerr(ok);
    let end = block_on(move_to_engine(
        &net,
        &NoCookies,
        MEDIA,
        &Note::default(),
        account,
    ));
    let now = moved(end);
    assert_eq!(now.access.address, MEDIA);
    assert_eq!(now.access.cookie, "connect.sid=s%3Aneu");
    assert_eq!(Some(now.config), SeerrServerConfig::found(MEDIA));
    // One sign-in at the Engine: nothing is looked for, nobody else is asked, and the old session stays out of it.
    let seen = net.requests();
    let urls: Vec<_> = seen.iter().map(|r| r.url.to_string()).collect();
    assert_eq!(urls, vec![format!("{MEDIA}/api/v1/auth/jellyfin")]);
    assert_eq!(seen[0].header("Cookie"), None);
}

#[test]
fn an_engine_that_refuses_is_asked_once_and_one_that_is_down_again() {
    let refusing = seerr(HttpResponse::new(401, "{}"));
    let note = Note::default();
    for _ in 0..2 {
        let end = block_on(move_to_engine(&refusing, &NoCookies, MEDIA, &note, account));
        assert_eq!(end, MoveEnd::SignInAgain);
    }
    assert_eq!(sign_ins(&refusing), 1);
    // Nothing to sign in with: the page asks.
    let end = block_on(move_to_engine(
        &refusing,
        &NoCookies,
        MEDIA,
        &Note::default(),
        || None,
    ));
    assert_eq!(end, MoveEnd::SignInAgain);
    assert_eq!(sign_ins(&refusing), 1);

    let down = MockTransport::new()
        .route_error("/api/v1/auth/jellyfin", ErrorKind::Network { code: -1004 });
    let note = Note::default();
    let end = block_on(move_to_engine(&down, &NoCookies, MEDIA, &note, account));
    assert_eq!((end, note.now()), (MoveEnd::Stays, None));
}

/// The last safeguard: a delete with the number of the Seerr before never reaches the Engine; to the same Seerr on https it goes.
#[test]
fn no_delete_follows_a_session_to_the_engine() {
    let delete = || {
        let url = Url::parse(&format!("{HTTP}/api/v1/media/9/file?is4k=false")).unwrap();
        let mut r = HttpRequest::new(Method::Delete, url);
        r.set_header("Cookie", OLD);
        r
    };
    let end = |address: &str| {
        MoveEnd::Moved(HttpsMove {
            access: SeerrAccess::new(address, "connect.sid=neu", &[]),
            config: SeerrServerConfig::found(address).unwrap(),
        })
    };
    let sessions = MovedSessions::default();
    let to_engine = end(MEDIA);
    sessions.note_engine_move(MEDIA, &to_engine);
    sessions.keep(&old(), &to_engine);
    assert!(sessions.follow(&mut delete()).is_err());
    let mut read = request(HTTP, OLD);
    assert!(sessions.follow(&mut read).is_ok());
    assert!(read.url.as_str().starts_with(MEDIA));

    let sessions = MovedSessions::default();
    sessions.keep(&old(), &end(HTTPS));
    let mut same = delete();
    assert!(sessions.follow(&mut same).is_ok());
    assert!(same.url.as_str().starts_with(HTTPS));
}

/// What the settings sync brings has no session: the own one stays at that Seerr and on https in its place, and goes nowhere else.
/// Red: `perl -pi -e 's/if moved \|\| same_address.*/if true {/' crates/swiftly-seerr/src/https_move.rs`.
#[test]
fn a_synced_address_keeps_the_session_of_that_seerr_only() {
    let held = SeerrAccess::new(HTTP, OLD, &[]);
    let on_https = SeerrAccess::new(HTTPS, OLD, &[]);
    let take = |address: &str, cookie: &str, held: &SeerrAccess| {
        SeerrAccess::new(address, cookie, &[])
            .keeping_session_of(Some(held))
            .cookie
    };
    assert_eq!(take(HTTP, "", &held), OLD);
    assert_eq!(take("http://media.example.de:5055/", "", &held), OLD);
    assert_eq!(take(HTTPS, "", &held), OLD);
    assert_eq!(take(HTTP, "", &on_https), "", "never back to http");
    assert_eq!(take("https://media.example.de:5056", "", &on_https), "");
    assert_eq!(take("https://other.example.de:5055", "", &held), "");
    assert_eq!(take(HTTP, "connect.sid=neu", &held), "connect.sid=neu");
    assert_eq!(
        SeerrAccess::new(HTTP, "", &[])
            .keeping_session_of(None)
            .cookie,
        ""
    );
}

/// Versions up to 1.1.1 send their session along. Only that is another one; an address alone never is.
/// Red: `perl -pi -e 's/!self\.cookie\.is_empty\(\) && //' crates/swiftly-seerr/src/https_move.rs`.
#[test]
fn only_a_session_that_came_along_is_another_one() {
    let held = SeerrAccess::new(HTTP, OLD, &[]);
    let other = |cookie: &str, held: Option<&SeerrAccess>| {
        SeerrAccess::new(HTTPS, cookie, &[]).brings_another_session(held)
    };
    assert!(other("connect.sid=neu", Some(&held)));
    assert!(other("connect.sid=neu", None));
    assert!(!other(OLD, Some(&held)), "the same one on https");
    assert!(!other("", Some(&held)));
    assert!(!other("", None));
}
