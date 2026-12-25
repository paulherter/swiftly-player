//! With a media server on https the automatic Seerr sign-in uses https addresses only. A Seerr on http is left to the
//! person: the page asks. A media server on http keeps its behaviour, and so does an http address a person typed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::OwnHeader;
use swiftly_net::{
    ErrorKind, HttpRequest, HttpResponse, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};
use swiftly_seerr::{MoveEnd, NoCookies, SeerrAccess, SeerrMode, SeerrServerConfig, SignInKind};
use swiftly_vm::{LinkState, SeerrSetupVm, SetupEntry, SetupPhase};

use crate::local_services::{Service, reply};

const SECURE: &str = "https://media.example.de";
const HTTP_SEERR: &str = "http://media.example.de:5055";
const HTTPS_SEERR: &str = "https://media.example.de:5055";
const PLAIN: &str = "http://192.168.1.5:8096";
const PLAIN_SEERR: &str = "http://192.168.1.5:5055";

/// A network where Seerr answers at `at` only; everything else refuses the connection.
struct Net {
    at: Vec<&'static str>,
    /// The status of `auth/me` for the stored session (a fresh one always works); `None` = no answer.
    session: Option<u16>,
    /// The address the search's answer came from, after a redirect.
    status_from: Option<&'static str>,
    seen: Arc<Mutex<Vec<(Method, String)>>>,
    /// A gateway in front refuses every sign-in without this header.
    gate: Option<&'static str>,
    /// A gateway in front refuses everything without this header.
    closed: Option<&'static str>,
    /// Where the stored session was sent.
    session_at: Arc<Mutex<Vec<String>>>,
}

impl Net {
    fn with(at: &[&'static str]) -> Self {
        Self {
            at: at.to_vec(),
            session: Some(200),
            status_from: None,
            seen: Arc::default(),
            gate: None,
            closed: None,
            session_at: Arc::default(),
        }
    }
    fn session(mut self, status: Option<u16>) -> Self {
        self.session = status;
        self
    }
}

impl HttpTransport for Net {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let url = request.url.to_string();
        self.seen
            .lock()
            .unwrap()
            .push((request.method, url.clone()));
        if request.header("Cookie").is_some_and(|c| c.contains("alt")) {
            self.session_at.lock().unwrap().push(url.clone());
        }
        let refused = ErrorKind::Network { code: -1004 };
        if !self.at.iter().any(|a| url.starts_with(&format!("{a}/"))) {
            return Err(refused);
        }
        let mut answer = if self.closed.is_some_and(|g| request.header(g).is_none()) {
            HttpResponse::new(403, "header missing")
        } else if url.ends_with("/status") {
            HttpResponse::new(200, r#"{"version":"2.0.0"}"#)
        } else if url.ends_with("/auth/me") {
            let fresh = request.header("Cookie").is_some_and(|c| c.contains("neu"));
            let status = if fresh { Some(200) } else { self.session };
            HttpResponse::new(status.ok_or(refused)?, r#"{"id":1,"displayName":"Lena"}"#)
        } else if self.gate.is_some_and(|g| request.header(g).is_none()) {
            HttpResponse::new(401, "{}")
        } else {
            HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/")
        };
        answer.url = Some(match self.status_from {
            Some(from) if url.ends_with("/status") => Url::parse(from).unwrap(),
            _ => request.url,
        });
        Ok(answer)
    }
}

type Seen = Arc<Mutex<Vec<(Method, String)>>>;

fn vm(net: Net) -> (SeerrSetupVm<Net, NoCookies>, Seen) {
    let seen = Arc::clone(&net.seen);
    (SeerrSetupVm::new(net, NoCookies, "de"), seen)
}

/// Where a sign-in was sent.
fn sign_ins(seen: &Seen) -> Vec<String> {
    let seen = seen.lock().unwrap();
    let posts = seen.iter().filter(|(m, _)| *m == Method::Post);
    posts.map(|(_, u)| u.clone()).collect()
}

fn account() -> Option<SignInKind> {
    Some(SignInKind::Jellyfin {
        user: "tester".into(),
        password: "made-up".into(),
    })
}

fn found(address: &str) -> Option<SeerrServerConfig> {
    SeerrServerConfig::found(address)
}

fn session(address: &str) -> Option<SeerrAccess> {
    Some(SeerrAccess::new(address, "connect.sid=alt", &[]))
}

#[test]
fn a_seerr_on_http_next_to_an_https_server_is_not_signed_in_by_itself() {
    let (s, seen) = vm(Net::with(&[HTTP_SEERR]));
    block_on(s.start_linked(SeerrMode::Auto, Some(SECURE), false, None, None, account));
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
    // The way by hand: the page asks for the address.
    let link = s.link_info();
    assert_eq!(link.state, LinkState::NeedsAddress);
    assert!(link.asks_address);
    assert_eq!(s.info().server_config, None);
}

#[test]
fn with_both_only_https_is_used() {
    let (s, seen) = vm(Net::with(&[HTTP_SEERR, HTTPS_SEERR]));
    block_on(s.start_linked(SeerrMode::Auto, Some(SECURE), false, None, None, account));
    assert_eq!(
        sign_ins(&seen),
        vec![format!("{HTTPS_SEERR}/api/v1/auth/jellyfin")]
    );
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    assert_eq!(
        s.info().server_config,
        found(HTTPS_SEERR).map(|c| c.to_json())
    );
    // Nothing at all went over http.
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(_, u)| u.starts_with("https:"))
    );
}

#[test]
fn a_plex_token_follows_the_same_rule() {
    let token = || {
        Some(SignInKind::Plex {
            token: "made-up".into(),
        })
    };
    let (s, seen) = vm(Net::with(&[HTTP_SEERR]));
    block_on(s.start_linked(SeerrMode::Auto, Some(SECURE), false, None, None, token));
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
}

#[test]
fn an_https_address_that_leads_to_http_is_no_find() {
    let mut net = Net::with(&[HTTPS_SEERR]);
    net.status_from = Some("http://media.example.de:5055/api/v1/status");
    let (s, seen) = vm(net);
    block_on(s.start_linked(SeerrMode::Auto, Some(SECURE), false, None, None, account));
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
    assert_eq!(s.link_info().state, LinkState::NeedsAddress);
}

#[test]
fn a_stored_found_http_address_is_not_signed_in_by_itself() {
    for mode in [SeerrMode::Auto, SeerrMode::Manual] {
        let (s, seen) = vm(Net::with(&[HTTP_SEERR]));
        block_on(s.start_linked(mode, Some(SECURE), false, found(HTTP_SEERR), None, account));
        assert_eq!(sign_ins(&seen), Vec::<String>::new(), "{mode:?}");
        // The form shows. Other profiles of the server may still hold a session for the address: it stays stored.
        let info = s.info();
        assert_eq!(info.phase, SetupPhase::NotConnected, "{mode:?}");
        assert!(!info.forget_server_config, "{mode:?}");
        assert_eq!(s.link_info().asks_address, mode == SeerrMode::Auto);
    }
}

#[test]
fn a_stored_found_http_address_gives_way_to_https() {
    let (s, seen) = vm(Net::with(&[HTTP_SEERR, HTTPS_SEERR]).session(Some(401)));
    block_on(s.start_linked(
        SeerrMode::Auto,
        Some(SECURE),
        false,
        found(HTTP_SEERR),
        session(HTTP_SEERR),
        account,
    ));
    assert_eq!(
        sign_ins(&seen),
        vec![format!("{HTTPS_SEERR}/api/v1/auth/jellyfin")]
    );
    assert_eq!(
        s.info().server_config,
        found(HTTPS_SEERR).map(|c| c.to_json())
    );
}

#[test]
fn an_ended_session_of_a_found_http_address_asks_by_hand() {
    let (s, seen) = vm(Net::with(&[HTTP_SEERR]).session(Some(401)));
    block_on(s.start_linked(
        SeerrMode::Auto,
        Some(SECURE),
        false,
        found(HTTP_SEERR),
        session(HTTP_SEERR),
        account,
    ));
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
    assert_eq!(s.link_info().state, LinkState::NeedsAddress);
    assert!(s.info().forget_session && !s.info().forget_server_config);
}

/// Opens the page in the automatic mode with a session an earlier search left on http.
fn open_with_leftover(
    net: Net,
    config: &str,
    auto: impl FnOnce() -> Option<SignInKind> + Send,
) -> (SeerrSetupVm<Net, NoCookies>, Seen) {
    let (s, seen) = vm(net);
    block_on(s.start_linked(
        SeerrMode::Auto,
        Some(SECURE),
        false,
        found(config),
        session(HTTP_SEERR),
        auto,
    ));
    (s, seen)
}

fn only_https(seen: &Seen) -> bool {
    let seen = seen.lock().unwrap();
    seen.iter().all(|(_, u)| u.starts_with("https:"))
}

/// The page and the start follow one rule. The tests of the page's own old rule (such a session was dropped on sight) went.
///
/// Red with `let old = None::<SeerrAccess>;` in `start_linked`: `cargo test -p swiftly-vm --test it leftover_session`.
#[test]
fn a_leftover_session_goes_on_where_seerr_is_not_on_https() {
    for (status, state) in [
        (Some(200), LinkState::SignedIn),
        (None, LinkState::Unreachable),
    ] {
        let net = Net::with(&[HTTP_SEERR]).session(status);
        let (s, seen) = open_with_leftover(net, HTTP_SEERR, account);
        assert_eq!(s.link_info().state, state);
        assert!(!s.info().forget_session && !s.info().forget_server_config);
        assert_eq!(sign_ins(&seen), Vec::<String>::new());
    }
}

#[test]
fn a_leftover_session_stays_stored_while_the_seerr_known_on_https_is_down() {
    // Nothing answers; Seerr answers but not about the session; only the http port is left.
    for net in [
        Net::with(&[]),
        Net::with(&[HTTPS_SEERR, HTTP_SEERR]).session(None),
        Net::with(&[HTTP_SEERR]),
    ] {
        let (s, seen) = open_with_leftover(net, HTTPS_SEERR, account);
        assert_eq!(s.link_info().state, LinkState::Unreachable);
        assert!(!s.info().forget_session && !s.info().forget_server_config);
        assert_eq!(s.connection(), None);
        assert!(only_https(&seen), "{seen:?}");
    }
}

#[test]
fn a_leftover_session_seerr_on_https_refuses_is_given_up() {
    let net = Net::with(&[HTTP_SEERR, HTTPS_SEERR]).session(Some(401));
    let (s, seen) = open_with_leftover(net, HTTP_SEERR, || None);
    assert_eq!(s.info().phase, SetupPhase::NotConnected);
    assert!(s.info().forget_session && !s.info().forget_server_config);
    assert!(only_https(&seen), "{seen:?}");
}

/// Red: `cargo test -p swiftly-vm --test it the_manual_mode_keeps` after
/// `perl -0pi -e 's/let leftover = mode == SeerrMode::Auto\s+&& stored/let leftover = stored/' crates/swiftly-vm/src/seerr_setup.rs`.
#[test]
fn the_manual_mode_keeps_a_session_of_a_found_http_address() {
    for status in [200, 401] {
        let (s, seen) = vm(Net::with(&[HTTP_SEERR, HTTPS_SEERR]).session(Some(status)));
        block_on(s.start_linked(
            SeerrMode::Manual,
            Some(SECURE),
            false,
            found(HTTP_SEERR),
            session(HTTP_SEERR),
            account,
        ));
        let info = s.info();
        assert!(!info.forget_session && !info.forget_server_config);
        if status == 200 {
            assert_eq!(s.connection(), session(HTTP_SEERR));
        } else {
            // An ended one asks.
            assert_eq!(info.phase, SetupPhase::NotConnected);
        }
        // Either way the password does not go over http by itself.
        assert_eq!(sign_ins(&seen), Vec::<String>::new());
    }
}

#[test]
fn a_leftover_session_moves_to_the_seerr_on_https_without_a_password() {
    let net = Net::with(&[HTTP_SEERR, HTTPS_SEERR]);
    let (s, seen) = open_with_leftover(net, HTTP_SEERR, account);
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    assert_eq!(s.connection(), session(HTTPS_SEERR));
    assert_eq!(stored_now(&s), found(HTTPS_SEERR));
    assert!(only_https(&seen), "{seen:?}");
}

/// What the hosts do with a session the page moved: keep it without telling the settings sync, and let the pages built with
/// the old one follow. Red: `cargo test -p swiftly-vm --test it the_page_says` after
/// `perl -0pi -e 's/g\.left = Some\(\(old\.clone\(\), end\)\);//' crates/swiftly-vm/src/seerr_setup.rs`.
#[test]
fn the_page_says_what_became_of_a_leftover_session() {
    let moved = |s: &SeerrSetupVm<Net, NoCookies>| match s.left() {
        Some((old, MoveEnd::Moved(to))) => {
            assert_eq!(Some(old), session(HTTP_SEERR));
            assert_eq!(Some(to.access), s.connection());
            assert_eq!(Some(to.config), found(HTTPS_SEERR));
            true
        }
        _ => false,
    };
    // With the session itself, and with the account.
    for status in [200, 401] {
        let net = Net::with(&[HTTP_SEERR, HTTPS_SEERR]).session(Some(status));
        let (s, _) = open_with_leftover(net, HTTP_SEERR, account);
        assert!(moved(&s) && s.info().moved, "{status}");
        // A sign-in by hand is the person's: told to the sync.
        s.disconnect();
        assert!(!s.info().moved);
        block_on(s.sign_in("", &[], account().unwrap()));
        assert_eq!(s.info().phase, SetupPhase::Connected);
        assert!(!s.info().moved && s.left().is_none());
    }
    // Refused there: no page goes on with it.
    let net = Net::with(&[HTTP_SEERR, HTTPS_SEERR]).session(Some(401));
    let (s, _) = open_with_leftover(net, HTTP_SEERR, || None);
    assert_eq!(s.left().map(|l| l.1), Some(MoveEnd::SignInAgain));
    // Down for now: only over https.
    let (s, _) = open_with_leftover(Net::with(&[HTTP_SEERR]), HTTPS_SEERR, account);
    assert!(matches!(s.left(), Some((_, MoveEnd::Waits(a))) if a.address == HTTPS_SEERR));
    // Only on http: it goes on as it is.
    let (s, _) = open_with_leftover(Net::with(&[HTTP_SEERR]), HTTP_SEERR, account);
    assert_eq!(s.left().map(|l| l.1), Some(MoveEnd::Stays));
    assert!(!s.info().moved);
    // A session that was never on http is no move.
    let (s, _) = vm(Net::with(&[HTTPS_SEERR]));
    block_on(s.start_linked(
        SeerrMode::Auto,
        Some(SECURE),
        false,
        found(HTTPS_SEERR),
        session(HTTPS_SEERR),
        account,
    ));
    assert!(s.left().is_none() && !s.info().moved);
}

/// Without them the gateway refuses the sign-in, and the host deletes a good password (`start_linked` returns `true`).
/// Red: `cargo test -p swiftly-vm --test it the_own_headers` after
/// `perl -pi -e 's/config\.headers = session.*/let _ = session;/' crates/swiftly-vm/src/seerr_setup.rs`.
#[test]
fn the_own_headers_of_an_ended_session_go_with_the_new_sign_in() {
    let own = [OwnHeader::new("X-Gate", "made-up")];
    for (stored_at, config) in [(HTTPS_SEERR, HTTPS_SEERR), (HTTP_SEERR, HTTP_SEERR)] {
        let mut net = Net::with(&[HTTPS_SEERR]).session(Some(401));
        net.gate = Some("X-Gate");
        let (s, seen) = vm(net);
        let refused = block_on(s.start_linked(
            SeerrMode::Auto,
            Some(SECURE),
            false,
            found(config),
            Some(SeerrAccess::new(stored_at, "connect.sid=alt", &own)),
            account,
        ));
        assert!(!refused, "{stored_at}");
        assert_eq!(s.info().phase, SetupPhase::Connected, "{stored_at}");
        assert!(only_https(&seen));
        // The address of the server is stored for every profile, without this person's headers.
        let stored = s.info().server_config.unwrap_or_default();
        assert!(!stored.contains("made-up"), "{stored_at}");
    }
}

#[test]
fn only_a_found_http_session_next_to_an_https_server_is_dropped() {
    let typed = SeerrServerConfig::typed(HTTP_SEERR, &[]);
    let [old, none] = before_source();
    for (media, config) in [
        (Some(SECURE), typed),
        (Some(SECURE), old),
        (Some(SECURE), none),
        // The media server's address is not known, or is http itself.
        (None, found(HTTP_SEERR)),
        (Some("http://media.example.de"), found(HTTP_SEERR)),
    ] {
        for status in [Some(200), None] {
            let (s, _) = vm(Net::with(&[HTTP_SEERR]).session(status));
            let stored = session(HTTP_SEERR);
            block_on(s.start_linked(
                SeerrMode::Auto,
                media,
                false,
                config.clone(),
                stored,
                account,
            ));
            assert!(
                !s.info().forget_session && !s.info().forget_server_config,
                "{media:?} {config:?} {status:?}"
            );
        }
    }
}

/// What a version before `source` stored: the address alone, or (the desktop) nothing.
fn before_source() -> [Option<SeerrServerConfig>; 2] {
    let old = format!(r#"{{"address":"{HTTP_SEERR}","headers":[]}}"#);
    [SeerrServerConfig::from_json(old.as_bytes()), None]
}

#[test]
fn a_session_of_an_older_version_that_still_works_stays() {
    for config in before_source() {
        for address in [HTTP_SEERR, "https://wish.example.org"] {
            // Nothing is found on https; the session is for an address a person typed back then.
            let (s, seen) = vm(Net::with(&[address]));
            block_on(s.start_linked(
                SeerrMode::Auto,
                Some(SECURE),
                false,
                config.clone(),
                session(address),
                account,
            ));
            assert_eq!(
                s.link_info().state,
                LinkState::SignedIn,
                "{config:?} {address}"
            );
            assert!(!s.info().forget_session && !s.info().forget_server_config);
            assert_eq!(sign_ins(&seen), Vec::<String>::new());
        }
        // No answer is no verdict.
        let (s, _) = vm(Net::with(&[HTTP_SEERR]).session(None));
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(SECURE),
            false,
            config.clone(),
            session(HTTP_SEERR),
            account,
        ));
        assert_eq!(s.link_info().state, LinkState::Unreachable, "{config:?}");
        assert!(!s.info().forget_session && !s.info().forget_server_config);
        // An ended one asks by hand, and the password stays here.
        let (s, seen) = vm(Net::with(&[HTTP_SEERR]).session(Some(401)));
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(SECURE),
            false,
            config,
            session(HTTP_SEERR),
            account,
        ));
        assert_eq!(s.link_info().state, LinkState::NeedsAddress);
        assert_eq!(sign_ins(&seen), Vec::<String>::new());
    }
}

/// The configuration the screen hands back to store.
fn stored_now(s: &SeerrSetupVm<Net, NoCookies>) -> Option<SeerrServerConfig> {
    SeerrServerConfig::from_json(s.info().server_config?.as_bytes())
}

#[test]
fn signed_in_by_hand_at_a_known_http_address_counts_as_typed() {
    let [old, _] = before_source();
    for config in [old, found(HTTP_SEERR)] {
        // Android and Apple TV open with `start`, the others in manual mode with `start_linked`.
        for linked in [false, true] {
            let (s, _) = vm(Net::with(&[HTTP_SEERR]));
            if linked {
                block_on(s.start_linked(
                    SeerrMode::Manual,
                    Some(SECURE),
                    false,
                    config.clone(),
                    None,
                    account,
                ));
            } else {
                block_on(s.start(false, config.clone(), None, || None));
            }
            assert_eq!(s.info().entry, SetupEntry::KnownAddress);
            assert_eq!(stored_now(&s), None);
            block_on(s.sign_in("", &[], account().unwrap()));
            assert_eq!(s.info().phase, SetupPhase::Connected);
            let now = stored_now(&s).expect("handed back to store");
            assert!(now.is_typed() && now.address == HTTP_SEERR, "{now:?}");
        }
    }
}

#[test]
fn signed_in_at_a_known_address_that_needs_no_choice_stores_nothing_new() {
    // Over https, and next to a media server on http.
    for (media, address) in [(SECURE, HTTPS_SEERR), (PLAIN, PLAIN_SEERR)] {
        let (s, _) = vm(Net::with(&[address]));
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(media),
            false,
            found(address),
            None,
            || None,
        ));
        block_on(s.sign_in("", &[], account().unwrap()));
        assert_eq!(s.link_info().state, LinkState::SignedIn);
        assert_eq!(stored_now(&s), None);
    }
}

// ---- What stays as it was ----

#[test]
fn a_media_server_on_http_is_as_before() {
    let (s, seen) = vm(Net::with(&[PLAIN_SEERR]));
    block_on(s.start_linked(SeerrMode::Auto, Some(PLAIN), false, None, None, account));
    assert_eq!(
        sign_ins(&seen),
        vec![format!("{PLAIN_SEERR}/api/v1/auth/jellyfin")]
    );
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    // And with the address stored.
    let (s, seen) = vm(Net::with(&[PLAIN_SEERR]));
    block_on(s.start_linked(
        SeerrMode::Auto,
        Some(PLAIN),
        false,
        found(PLAIN_SEERR),
        None,
        account,
    ));
    assert_eq!(sign_ins(&seen).len(), 1);
    assert_eq!(s.link_info().state, LinkState::SignedIn);
}

#[test]
fn an_http_address_a_person_typed_stays_in_use() {
    // Typed on the page.
    let (s, seen) = vm(Net::with(&[HTTP_SEERR]));
    block_on(s.start_linked(SeerrMode::Manual, Some(SECURE), false, None, None, account));
    assert_eq!(s.info().entry, SetupEntry::AskAddress);
    assert_eq!(sign_ins(&seen), Vec::<String>::new());
    block_on(s.sign_in(HTTP_SEERR, &[], account().unwrap()));
    assert_eq!(sign_ins(&seen).len(), 1);
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    // What was typed then signs in by itself later.
    let typed = SeerrServerConfig::from_json(s.info().server_config.unwrap().as_bytes());
    for mode in [SeerrMode::Auto, SeerrMode::Manual] {
        let (s, seen) = vm(Net::with(&[HTTP_SEERR]));
        block_on(s.start_linked(mode, Some(SECURE), false, typed.clone(), None, account));
        assert_eq!(
            sign_ins(&seen),
            vec![format!("{HTTP_SEERR}/api/v1/auth/jellyfin")]
        );
        assert_eq!(s.link_info().state, LinkState::SignedIn);
    }
}

// ---- A media server on http and the session of an older version ----

/// Seerr at an address the search does not try.
const OTHER_PORT: &str = "http://192.168.1.5:5056";
const OTHER_HOST: &str = "http://192.168.1.9:3000";

/// What a version before `source` left for the address: address and headers, or (the desktop, and everybody before that) the
/// session alone.
fn left_for(address: &str) -> [Option<SeerrServerConfig>; 2] {
    let old = format!(r#"{{"address":"{address}","headers":[]}}"#);
    [SeerrServerConfig::from_json(old.as_bytes()), None]
}

/// Opens the page next to the media server on http; also gives where anything and where the stored session went.
fn open_plain(
    net: Net,
    config: Option<SeerrServerConfig>,
    stored: Option<SeerrAccess>,
) -> (SeerrSetupVm<Net, NoCookies>, Seen, Vec<String>) {
    let session_at = Arc::clone(&net.session_at);
    let (s, seen) = vm(net);
    block_on(s.start_linked(SeerrMode::Auto, Some(PLAIN), false, config, stored, account));
    let session_at = session_at.lock().unwrap().clone();
    (s, seen, session_at)
}

fn nothing_forgotten(s: &SeerrSetupVm<Net, NoCookies>) -> bool {
    let info = s.info();
    !info.forget_session && !info.forget_server_config
}

#[test]
fn next_to_http_a_session_the_search_does_not_find_stays() {
    for address in [PLAIN_SEERR, OTHER_PORT, OTHER_HOST] {
        for config in left_for(address) {
            let (s, seen, session_at) =
                open_plain(Net::with(&[address]), config.clone(), session(address));
            assert_eq!(
                s.link_info().state,
                LinkState::SignedIn,
                "{address} {config:?}"
            );
            assert!(nothing_forgotten(&s), "{address} {config:?}");
            assert_eq!(s.connection(), session(address), "{address} {config:?}");
            assert_eq!(sign_ins(&seen), Vec::<String>::new());
            assert!(session_at.iter().all(|u| u.starts_with(address)));
        }
    }
}

#[test]
fn next_to_http_a_session_behind_a_gateway_stays_with_its_header() {
    for address in [PLAIN_SEERR, OTHER_PORT, PLAIN] {
        let header = [OwnHeader::new("X-Gate", "made-up")];
        let stored = Some(SeerrAccess::new(address, "connect.sid=alt", &header));
        let mut net = Net::with(&[address]);
        net.closed = Some("X-Gate");
        let (s, _, _) = open_plain(net, None, stored.clone());
        assert_eq!(s.link_info().state, LinkState::SignedIn, "{address}");
        assert!(nothing_forgotten(&s), "{address}");
        assert_eq!(s.connection(), stored, "{address}");
    }
}

#[test]
fn next_to_http_a_seerr_that_does_not_answer_now_keeps_everything() {
    for address in [PLAIN_SEERR, OTHER_PORT, OTHER_HOST] {
        for config in left_for(address) {
            let nets = [
                Net::with(&[]),
                Net::with(&[address]).session(None),
                Net::with(&[address]).session(Some(503)),
            ];
            for net in nets {
                let (s, seen, _) = open_plain(net, config.clone(), session(address));
                assert_eq!(
                    s.link_info().state,
                    LinkState::Unreachable,
                    "{address} {config:?}"
                );
                assert!(nothing_forgotten(&s), "{address} {config:?}");
                assert_eq!(sign_ins(&seen), Vec::<String>::new());
            }
        }
    }
}

#[test]
fn next_to_http_a_find_at_another_address_takes_no_session_away() {
    // Found while this page looks, and by another profile or device before.
    let [old, none] = left_for(OTHER_PORT);
    for config in [old, none, found(PLAIN_SEERR)] {
        let (s, _, session_at) = open_plain(
            Net::with(&[PLAIN_SEERR, OTHER_PORT]),
            config.clone(),
            session(OTHER_PORT),
        );
        assert_eq!(s.link_info().state, LinkState::SignedIn, "{config:?}");
        assert!(nothing_forgotten(&s), "{config:?}");
        assert_eq!(s.connection(), session(OTHER_PORT), "{config:?}");
        assert!(session_at.iter().all(|u| u.starts_with(OTHER_PORT)));
        // The own one is down: no verdict, and the session does not go to the other one.
        let (s, seen, session_at) = open_plain(
            Net::with(&[PLAIN_SEERR]),
            config.clone(),
            session(OTHER_PORT),
        );
        assert!(nothing_forgotten(&s), "{config:?}");
        assert_eq!(sign_ins(&seen), Vec::<String>::new(), "{config:?}");
        assert!(session_at.iter().all(|u| u.starts_with(OTHER_PORT)));
    }
}

#[test]
fn next_to_http_an_ended_session_gives_way_to_a_new_sign_in() {
    for config in left_for(PLAIN_SEERR) {
        let (s, seen, _) = open_plain(
            Net::with(&[PLAIN_SEERR]).session(Some(401)),
            config,
            session(PLAIN_SEERR),
        );
        assert_eq!(
            sign_ins(&seen),
            vec![format!("{PLAIN_SEERR}/api/v1/auth/jellyfin")]
        );
        assert_eq!(s.link_info().state, LinkState::SignedIn);
        assert_ne!(s.connection(), session(PLAIN_SEERR));
    }
    // Where the search does not find it, the page asks.
    for config in left_for(OTHER_PORT) {
        let (s, seen, _) = open_plain(
            Net::with(&[OTHER_PORT]).session(Some(401)),
            config,
            session(OTHER_PORT),
        );
        assert_eq!(s.link_info().state, LinkState::NeedsAddress);
        assert!(s.info().forget_session);
        assert_eq!(sign_ins(&seen), Vec::<String>::new());
    }
}

#[test]
fn next_to_http_a_disconnect_still_ends_the_session() {
    for address in [PLAIN_SEERR, OTHER_PORT] {
        let (s, _, _) = open_plain(Net::with(&[address]), None, session(address));
        assert_eq!(s.link_info().state, LinkState::SignedIn, "{address}");
        assert!(s.disconnect());
        assert_eq!(s.connection(), None, "{address}");
        assert_ne!(s.link_info().state, LinkState::SignedIn, "{address}");
    }
}

#[test]
fn an_address_of_this_device_counts_only_next_to_a_media_server_here() {
    const HERE: &str = "http://127.0.0.1:5056";
    for (media, stays) in [("http://127.0.0.1:8096", true), (PLAIN, false)] {
        let (s, _) = vm(Net::with(&[HERE]));
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(media),
            false,
            None,
            session(HERE),
            || None,
        ));
        assert_eq!(!s.info().forget_session, stays, "{media}");
    }
}

// ---- Real local services ----

/// The real transport. The app always looks at port 5055; here that port leads to the free port the test's
/// service got (`http`, `https`), so nothing depends on 5055 being free on this machine. The names of [`NAMES`]
/// lead to the same two services, as a name server would.
struct Ports {
    net: ReqwestTransport,
    http: u16,
    https: Option<u16>,
}

impl HttpTransport for Ports {
    async fn send(&self, mut request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let named = request.url.host_str().is_some_and(|h| NAMES.contains(&h));
        if named {
            request.url.set_host(Some("127.0.0.1")).unwrap();
        }
        if named || request.url.port() == Some(5055) {
            let port = match request.url.scheme() {
                "http" => Some(self.http),
                _ => self.https,
            };
            let port = port.ok_or(ErrorKind::Network { code: -1004 })?;
            request.url.set_port(Some(port)).unwrap();
        }
        self.net.send(request).await
    }
}

const NAMES: [&str; 3] = ["seerr.example.de", "nas", "203.0.113.5"];

fn seerr(raw: &str) -> String {
    if raw.starts_with("GET /api/v1/status") {
        reply("200 OK", "", r#"{"version":"2.0.0"}"#)
    } else if raw.starts_with("POST /api/v1/auth/") {
        let cookie = "Set-Cookie: connect.sid=s%3Aneu; Path=/\r\n";
        reply("200 OK", cookie, "{}")
    } else {
        reply("200 OK", "", r#"{"displayName":"Tester"}"#)
    }
}

fn media_server() -> Service {
    Service::https(|_| reply("404 Not Found", "", "{}"))
}

/// Sign-ins that arrived with the password in them.
fn arrived(service: &Service) -> usize {
    let seen = service.seen();
    let posts = seen.iter().filter(|r| r.starts_with("POST "));
    posts.filter(|r| r.contains("made-up")).count()
}

fn real_vm(http: &Service, https: Option<&Service>) -> SeerrSetupVm<Ports, NoCookies> {
    let net = ReqwestTransport::with_tls(
        TransportConfig::default(),
        &TlsOptions {
            accept_invalid_hosts: vec!["127.0.0.1".into()],
            ..TlsOptions::default()
        },
    )
    .unwrap();
    let ports = Ports {
        net,
        http: http.port,
        https: https.map(|s| s.port),
    };
    SeerrSetupVm::new(ports, NoCookies, "de")
}

fn run<F: std::future::Future>(work: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

/// The page opens in automatic mode, nothing stored but the account's password.
fn open_real(media: &Service, http: &Service, https: Option<&Service>) -> LinkState {
    let s = real_vm(http, https);
    let address = format!("https://127.0.0.1:{}", media.port);
    run(s.start_linked(SeerrMode::Auto, Some(&address), true, None, None, account));
    s.link_info().state
}

#[test]
fn real_services_no_sign_in_arrives_at_the_http_seerr() {
    let (media, plain) = (media_server(), Service::http(seerr));
    let state = open_real(&media, &plain, None);
    assert_eq!(arrived(&plain), 0, "sign-ins at the http service");
    assert_eq!(state, LinkState::NeedsAddress);
    assert!(!media.seen().is_empty(), "the https server was asked");
}

#[test]
fn real_services_the_https_seerr_gets_the_sign_in() {
    let (media, plain) = (media_server(), Service::http(seerr));
    let secure = Service::https(seerr);
    let state = open_real(&media, &plain, Some(&secure));
    assert_eq!((arrived(&plain), arrived(&secure)), (0, 1));
    assert_eq!(state, LinkState::SignedIn);
}

#[test]
fn real_services_a_redirect_brings_no_content_to_http() {
    // Seerr is known on https, but it sends the sign-in on to http.
    let plain = Service::http(seerr);
    let to = format!(
        "Location: http://127.0.0.1:{}/api/v1/auth/jellyfin\r\n",
        plain.port
    );
    let secure = Service::https(move |raw| {
        if raw.starts_with("POST ") {
            reply("307 Temporary Redirect", &to, "")
        } else {
            seerr(raw)
        }
    });
    let s = real_vm(&plain, Some(&secure));
    let media = "https://127.0.0.1:1";
    run(async {
        s.start_linked(SeerrMode::Manual, Some(media), true, None, None, || None)
            .await;
        s.sign_in("https://127.0.0.1:5055", &[], account().unwrap())
            .await;
    });
    assert_eq!((arrived(&secure), arrived(&plain)), (1, 0));
    assert_eq!(s.link_info().state, LinkState::Failed);
}

// ---- An address typed without a scheme ----

/// The three ways a typed address is signed in to; each secret holds "made-up".
fn every_kind() -> [SignInKind; 3] {
    [
        account().unwrap(),
        SignInKind::Local {
            email: "tester@example.com".into(),
            password: "made-up".into(),
        },
        SignInKind::Plex {
            token: "made-up".into(),
        },
    ]
}

/// A person types `typed` on the page and signs in; what the page then says.
fn type_real(
    typed: &str,
    kind: SignInKind,
    http: &Service,
    https: Option<&Service>,
) -> (LinkState, Option<String>) {
    let s = real_vm(http, https);
    let media = Some("https://media.example.de");
    run(async {
        s.start_linked(SeerrMode::Manual, media, true, None, None, || None)
            .await;
        s.sign_in(typed, &[], kind).await;
    });
    (s.link_info().state, s.info().error)
}

#[test]
fn typed_without_a_scheme_a_public_address_never_gets_the_sign_in_over_http() {
    for typed in ["seerr.example.de", "203.0.113.5:5055"] {
        for kind in every_kind() {
            // https says no.
            let plain = Service::http(seerr);
            let secure = Service::https(|_| reply("401 Unauthorized", "", "{}"));
            let (state, error) = type_real(typed, kind.clone(), &plain, Some(&secure));
            assert_eq!(
                (arrived(&secure), arrived(&plain)),
                (1, 0),
                "{typed} 401 {kind:?}"
            );
            assert_eq!(state, LinkState::Failed);
            let said = error.unwrap();
            assert!(
                said.contains("stimmen nicht") || said.contains("Plex hat"),
                "{said}"
            );

            // https does not connect.
            let (state, error) = type_real(typed, kind.clone(), &plain, None);
            assert_eq!(arrived(&plain), 0, "{typed} refused {kind:?}");
            assert_eq!(state, LinkState::Unreachable);
            assert_eq!(
                error.as_deref(),
                Some("Seerr antwortet nicht. Stimmt die Adresse?")
            );

            // https sends the sign-in on to http.
            for status in ["302 Found", "307 Temporary Redirect"] {
                let to = format!("Location: http://127.0.0.1:{}/in\r\n", plain.port);
                let secure = Service::https(move |_| reply(status, &to, ""));
                let (state, _) = type_real(typed, kind.clone(), &plain, Some(&secure));
                assert_eq!(
                    (arrived(&secure), arrived(&plain)),
                    (1, 0),
                    "{typed} {status}"
                );
                assert_eq!(state, LinkState::Failed);
            }
            // Not even a request without the secret.
            assert_eq!(plain.seen(), Vec::<String>::new(), "{typed}");
        }
    }
}

#[test]
fn typed_without_a_scheme_a_home_address_still_goes_over_http() {
    for typed in ["nas:5055", "127.0.0.1:5055"] {
        for kind in every_kind() {
            let plain = Service::http(seerr);
            let (state, _) = type_real(typed, kind.clone(), &plain, None);
            assert_eq!(
                (arrived(&plain), state),
                (1, LinkState::SignedIn),
                "{typed}"
            );
            // And https after it, when nothing answers on http.
            let secure = Service::https(seerr);
            let gone = Service::http(|_| String::new());
            let (state, _) = type_real(typed, kind, &gone, Some(&secure));
            assert_eq!(
                (arrived(&secure), state),
                (1, LinkState::SignedIn),
                "{typed}"
            );
        }
    }
}

#[test]
fn typed_with_http_a_public_address_goes_over_http() {
    let plain = Service::http(seerr);
    let (state, _) = type_real(
        "http://seerr.example.de",
        every_kind()[0].clone(),
        &plain,
        None,
    );
    assert_eq!((arrived(&plain), state), (1, LinkState::SignedIn));
}
