//! One place decides where the server of a stored public http address is asked, for every client of the account.
//!
//! Green: `cargo test -p swiftly-plex --test it shared_route`. Red, each undone afterwards:
//! * `nothing_carries_the_token_before_the_search_has_ended`:
//!   `perl -pi -e 's/Way::Held => true/Way::Held => false/' crates/swiftly-plex/src/client.rs`
//! * `a_slow_search_lets_nothing_out`:
//!   `perl -0pi -e 's/self\.settle_route\(\)\.await\?;\n        let used/let _ = self.settle_route().await;\n        let used/' crates/swiftly-plex/src/client.rs`
//! * `a_caller_that_left_leaves_the_search_running`:
//!   `perl -pi -e 's/\(guard\.drive\)\(/drop::<BoxFuture<()>>(/' crates/swiftly-plex/src/shared_route.rs`
//! * `no_request_is_held_longer_than_ten_seconds_after_the_search_began`:
//!   `perl -pi -e 's/^(pub\(crate\) const SEARCH_LIMIT.*)from_secs\(10\)/$1from_secs(60)/' crates/swiftly-plex/src/shared_route.rs`
//! * `a_found_address_that_fails_is_searched_anew_and_never_given_up_for_http`:
//!   `perl -pi -e 's/_ if matches!\(s\.known, Known::Nothing\) =>/_ =>/' crates/swiftly-plex/src/shared_route.rs`
//! * `another_device_at_the_home_address_never_gets_the_token` and `an_unclear_answer_is_no_proof`:
//!   `perl -pi -e 's/if response\.status != 200/if false/; s/\.map\(\|l\| l\.machine_identifier.*/.map(|_| true)/; s/\.unwrap_or\(false\)$/.unwrap_or(true)/' crates/swiftly-plex/src/connections.rs`
//! * `the_proof_of_a_home_address_grows_old`:
//!   `perl -pi -e 's/^const HOME_PROOF: f64 = 60\.0/const HOME_PROOF: f64 = 6000.0/' crates/swiftly-plex/src/shared_route.rs`
//! * `a_change_of_network_ends_the_proof_at_once` and `an_answer_from_the_network_before_is_no_proof`:
//!   `perl -0pi -e 's/s\.proven = None;\n        s\.running = None;//' crates/swiftly-plex/src/shared_route.rs`
//! * `a_silent_home_address_is_looked_past_and_holds_nothing_longer_than_ten_seconds`:
//!   `perl -pi -e 's/^(const HOME_HEAD_START.*)from_secs\(1\)/$1from_secs(60)/' crates/swiftly-plex/src/shared_route.rs`
//! * `a_silent_https_address_leaves_nothing_for_public_http` and `a_found_public_http_address_ends_when_https_is_listed`:
//!   `perl -pi -e 's/self\.https && public_http/false \&\& public_http/' crates/swiftly-plex/src/shared_route.rs`
#![allow(clippy::expect_used)] // test helpers outside #[test] fns

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use futures_executor::block_on;
use futures_util::FutureExt;
use futures_util::future::join;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_plex::{
    Drive, Now, PlexChosenConnection, PlexClient, PlexError, PlexResolvedRoute, PlexSessionDetails,
    Resolver, SharedRoute, Sleep, find_route,
};

use crate::common::{
    IDENTITY, RESOURCES, SECTIONS, Stub, count, counter, header, identity, nap, next, sleeper,
};

const OLD: &str = "http://old.test:32400";

fn details(is_local: bool) -> PlexSessionDetails {
    let mut details = PlexSessionDetails::new("MACHINE1", "Home", "ACCOUNT");
    details.is_local = is_local;
    details
}

fn at(uri: &str) -> PlexResolvedRoute {
    PlexResolvedRoute {
        connection: PlexChosenConnection {
            machine_identifier: "MACHINE1".into(),
            uri: uri.into(),
            is_local: false,
            is_relay: false,
        },
        token: "NEW".into(),
    }
}

/// A search that takes `wait` and ends with `found` (nothing: plex.tv does not answer).
fn search(calls: &Arc<AtomicUsize>, wait: u64, found: Option<&str>) -> Resolver {
    let (calls, found) = (Arc::clone(calls), found.map(at));
    Arc::new(move |asked| {
        assert_eq!(asked.account_token, "ACCOUNT");
        next(&calls);
        let found = found.clone();
        Box::pin(async move {
            nap(Duration::from_millis(wait)).await;
            found.ok_or(PlexError::ServerUnreachable)
        })
    })
}

/// The real clock; a thread of its own runs each search.
fn real() -> (Sleep, Drive, Now) {
    let drive: Drive = Arc::new(|search| {
        std::thread::spawn(move || block_on(search));
    });
    (sleeper(), drive, Arc::new(|| 0.0))
}

/// A clock that stands until it is moved, and the searches it drives. Everything here is polled by hand.
#[derive(Clone, Default)]
struct Hands(Arc<Mutex<Dial>>);

#[derive(Default)]
struct Dial {
    now: Duration,
    driven: Vec<Pin<Box<dyn Future<Output = ()> + Send>>>,
}

impl Hands {
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let dial = Arc::clone(&self.0);
        let until = dial.lock().expect("dial").now + duration;
        Box::pin(std::future::poll_fn(move |_| {
            if dial.lock().expect("dial").now >= until {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }))
    }

    fn timer(&self) -> (Sleep, Drive, Now) {
        let (a, b, c) = (self.clone(), self.clone(), self.clone());
        (
            Arc::new(move |d| a.sleep(d)),
            Arc::new(move |search| b.0.lock().expect("dial").driven.push(search)),
            Arc::new(move || c.0.lock().expect("dial").now.as_secs_f64()),
        )
    }

    /// Moves the clock to `ms` and gives the searches a turn.
    fn to(&self, ms: u64) {
        let mut driven = {
            let mut dial = self.0.lock().expect("dial");
            dial.now = Duration::from_millis(ms);
            std::mem::take(&mut dial.driven)
        };
        driven.retain_mut(|d| d.now_or_never().is_none());
        self.0.lock().expect("dial").driven.extend(driven);
    }

    /// A search that ends at `ms` with `found`.
    fn search(&self, calls: &Arc<AtomicUsize>, ms: u64, found: Option<&str>) -> Resolver {
        let (hands, calls, found) = (self.clone(), Arc::clone(calls), found.map(at));
        Arc::new(move |_| {
            next(&calls);
            let (end, found) = (hands.sleep(Duration::from_millis(ms)), found.clone());
            Box::pin(async move {
                end.await;
                found.ok_or(PlexError::ServerUnreachable)
            })
        })
    }
}

fn unanswered<T>(result: Option<Result<T, PlexError>>) -> bool {
    result.is_some_and(|r| r.err() == Some(PlexError::Request(ErrorKind::Network { code: -1001 })))
}

fn client<T: HttpTransport + 'static>(
    stub: &Arc<T>,
    base: &str,
    is_local: bool,
    shared: &SharedRoute,
    resolver: Resolver,
    (sleep, drive, now): (Sleep, Drive, Now),
) -> PlexClient<T> {
    PlexClient::new(
        base.parse().expect("address"),
        "OLDTOKEN",
        identity(),
        Arc::clone(stub),
    )
    .with_shared_route(shared, details(is_local), resolver, sleep, drive, now)
}

#[test]
fn nothing_carries_the_token_before_the_search_has_ended() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let c = client(
        &stub,
        OLD,
        false,
        &shared,
        search(&calls, 0, Some("https://new.test:32400")),
        real(),
    );
    // Ready addresses: a page builds them from its stored copy before it asks anything.
    assert_eq!(c.ready_route(), None);
    assert_eq!(c.access_token(), "");
    let picture = c.subtitle_url_path("/library/metadata/1/thumb/1");
    assert!(picture.is_none_or(|u| !u.as_str().contains("OLDTOKEN")));
    assert!(
        c.notifications_url()
            .is_none_or(|u| !u.as_str().contains("OLDTOKEN"))
    );
    assert_eq!(count(&calls), 0, "asking for an address starts no search");

    assert_eq!(block_on(c.views()).expect("views").len(), 2);
    let (base, token) = c.ready_route().expect("decided");
    assert_eq!(
        (base.as_str(), token.as_str()),
        ("https://new.test:32400/", "NEW")
    );
    assert!(stub.on_host("old.test").is_empty());
    assert!(
        stub.on_host("new.test")
            .iter()
            .all(|r| header(r, "X-Plex-Token").as_deref() == Some("NEW"))
    );
}

#[test]
fn the_clients_of_an_account_share_one_search() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let make = || {
        client(
            &stub,
            OLD,
            false,
            &shared,
            search(&calls, 20, Some("https://new.test:32400")),
            real(),
        )
    };
    let (a, b) = (make(), make());
    let both = block_on(join(a.views(), b.views()));
    assert!(both.0.is_ok() && both.1.is_ok());
    // One that never asked and one built later know it too.
    let later = make();
    assert_eq!(later.base_url().as_str(), "https://new.test:32400/");
    assert_eq!(later.access_token(), "NEW");
    block_on(later.views()).expect("views");
    assert_eq!(count(&calls), 1);
    assert!(stub.on_host("old.test").is_empty());
}

#[test]
fn a_search_that_ends_without_an_address_leaves_the_stored_one() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let c = client(&stub, OLD, false, &shared, search(&calls, 0, None), real());
    for _ in 0..2 {
        assert_eq!(block_on(c.views()).expect("views").len(), 2);
    }
    assert_eq!(stub.on_host("old.test").len(), 2);
    let (base, token) = c.ready_route().expect("decided");
    assert_eq!(
        (base.as_str(), token.as_str()),
        ("http://old.test:32400/", "OLDTOKEN")
    );
    assert_eq!(count(&calls), 1);
}

#[test]
fn an_https_address_never_waits() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let c = client(
        &stub,
        "https://old.test:32400",
        false,
        &shared,
        search(&calls, 0, Some("https://new.test:32400")),
        real(),
    );
    assert_eq!(c.access_token(), "OLDTOKEN");
    assert!(c.ready_route().is_some());
    block_on(c.views()).expect("views");
    assert_eq!(count(&calls), 0);
    assert_eq!(stub.on_host("old.test").len(), 1);
}

/// The requests that carried a token to `host`, and those that asked who it is.
fn told(stub: &Stub, host: &str) -> (usize, usize) {
    let all = stub.on_host(host);
    let asked = all.iter().filter(|r| r.url.path() == "/identity").count();
    let carries =
        |r: &&HttpRequest| header(r, "X-Plex-Token").is_some() || r.url.as_str().contains("TOKEN");
    (all.iter().filter(carries).count(), asked)
}

/// A server that answers `identity` (status, body) when it is asked who it is.
fn at_home(status: u16, identity: &str) -> Arc<Stub> {
    let identity = identity.to_owned();
    Stub::new(move |r| match (r.url.host_str(), r.url.path()) {
        (Some("old.test"), "/identity") => (status, identity.clone()),
        _ => (200, SECTIONS.into()),
    })
}

#[test]
fn a_home_address_proves_itself_before_it_gets_the_token() {
    let stub = at_home(200, IDENTITY);
    let (shared, calls) = (SharedRoute::default(), counter());
    let c = client(
        &stub,
        OLD,
        true,
        &shared,
        search(&calls, 0, Some("https://new.test:32400")),
        real(),
    );
    assert_eq!(c.ready_route(), None);
    assert_eq!(c.access_token(), "");
    for _ in 0..2 {
        assert_eq!(block_on(c.views()).expect("views").len(), 2);
    }
    let requests = stub.on_host("old.test");
    assert_eq!(requests[0].url.path(), "/identity");
    assert!(header(&requests[0], "X-Plex-Token").is_none());
    assert_eq!(told(&stub, "old.test"), (2, 1), "asked once, then used");
    assert_eq!(c.access_token(), "OLDTOKEN");
    assert_eq!(count(&calls), 0, "plex.tv is not needed at home");
}

/// Another network, where another device has the address of the server.
#[test]
fn another_device_at_the_home_address_never_gets_the_token() {
    let other = IDENTITY.replace("MACHINE1", "OTHER");
    for found in [Some("https://new.test:32400"), None] {
        let stub = at_home(200, &other);
        let (shared, calls) = (SharedRoute::default(), counter());
        let c = client(&stub, OLD, true, &shared, search(&calls, 0, found), real());
        let views = block_on(c.views());
        assert_eq!(told(&stub, "old.test"), (0, 1));
        assert_eq!(count(&calls), 1);
        if found.is_some() {
            assert_eq!(views.expect("views").len(), 2);
            assert_eq!(c.base_url().host_str(), Some("new.test"));
        } else {
            assert_eq!(
                views.err(),
                Some(PlexError::Request(ErrorKind::Network { code: -1004 }))
            );
            assert_eq!(c.ready_route(), None);
            // The next request asks again: the device may be back home.
            assert!(block_on(c.views()).is_err());
            assert_eq!(told(&stub, "old.test"), (0, 2));
        }
    }
}

/// Only the machine we look for is a proof; the other addresses are tried all the same.
#[test]
fn an_unclear_answer_is_no_proof() {
    for (status, body) in [
        (401, IDENTITY),
        (500, ""),
        (200, ""),
        (200, "<html>Sign in to this network</html>"),
        (200, r#"{"MediaContainer":{"size":0}}"#),
    ] {
        let stub = at_home(status, body);
        let (shared, calls) = (SharedRoute::default(), counter());
        let resolver = search(&calls, 0, Some("https://new.test:32400"));
        let c = client(&stub, OLD, true, &shared, resolver, real());
        assert_eq!(
            block_on(c.views()).expect("views").len(),
            2,
            "{status} {body}"
        );
        assert_eq!(told(&stub, "old.test"), (0, 1), "{status} {body}");
        assert_eq!(c.base_url().host_str(), Some("new.test"));
    }
}

/// The app stays open while the device goes from home to another network: an old proof does not count there. The same holds
/// for a home address the search found.
#[test]
fn the_proof_of_a_home_address_grows_old() {
    for stored in [true, false] {
        let moved = Arc::new(AtomicBool::new(false));
        let away = Arc::clone(&moved);
        let home = if stored { "old.test" } else { "lan.test" };
        let stub = Stub::new(move |r| match r.url.path() {
            "/identity" if away.load(Ordering::SeqCst) => {
                (200, IDENTITY.replace("MACHINE1", "OTHER"))
            }
            "/identity" => (200, IDENTITY.into()),
            _ => (200, SECTIONS.into()),
        });
        let (shared, clock) = (SharedRoute::default(), Hands::default());
        let first = Arc::new(AtomicBool::new(!stored));
        let resolver: Resolver = Arc::new(move |_| {
            // Out on the road first, then home; from there on plex.tv does not answer.
            let mut route = at("http://lan.test:32400");
            route.connection.is_local = true;
            let found = first.swap(false, Ordering::SeqCst).then_some(route);
            Box::pin(async move { found.ok_or(PlexError::ServerUnreachable) })
        });
        let c = client(&stub, OLD, stored, &shared, resolver, clock.timer());
        let ask = || c.views().now_or_never().expect("nothing to wait for");
        assert!(ask().is_ok());
        let asked = told(&stub, home).1;
        clock.to(59_000);
        assert!(ask().is_ok());
        assert_eq!(told(&stub, home), (2, asked), "the proof still counts");
        clock.to(60_000);
        assert!(ask().is_ok());
        assert_eq!(told(&stub, home), (3, asked + 1));

        moved.store(true, Ordering::SeqCst);
        clock.to(120_000);
        assert!(ask().is_err());
        assert_eq!(
            told(&stub, home),
            (3, asked + 2),
            "no token to the other device"
        );
        assert_eq!(c.ready_route(), None);
        // Home again.
        moved.store(false, Ordering::SeqCst);
        assert!(ask().is_ok());
        assert_eq!(told(&stub, home), (4, asked + 3));
    }
}

/// The app reports another network: the proof is over in the same moment, not only after its minute.
#[test]
fn a_change_of_network_ends_the_proof_at_once() {
    let moved = Arc::new(AtomicBool::new(false));
    let away = Arc::clone(&moved);
    let stub = Stub::new(move |r| match r.url.path() {
        "/identity" if away.load(Ordering::SeqCst) => (200, IDENTITY.replace("MACHINE1", "OTHER")),
        "/identity" => (200, IDENTITY.into()),
        _ => (200, SECTIONS.into()),
    });
    let (shared, calls, clock) = (SharedRoute::default(), counter(), Hands::default());
    let resolver = clock.search(&calls, 0, None);
    let c = client(&stub, OLD, true, &shared, resolver, clock.timer());
    let ask = || c.views().now_or_never().expect("nothing to wait for");
    assert!(ask().is_ok() && ask().is_ok());
    assert_eq!(told(&stub, "old.test"), (2, 1), "proven");

    // The same second, another network with another device at the address.
    moved.store(true, Ordering::SeqCst);
    shared.forget_proof();
    assert_eq!(c.ready_route(), None);
    assert_eq!(c.access_token(), "");
    assert!(ask().is_err());
    assert_eq!(told(&stub, "old.test"), (2, 2), "asked, and no token");

    // Home again, reported as well.
    moved.store(false, Ordering::SeqCst);
    shared.forget_proof();
    assert!(ask().is_ok());
    assert_eq!(told(&stub, "old.test"), (3, 3));
}

/// The network changes while the address is being asked: that answer says nothing about the new network, and the request that
/// waits for it asks once more by itself. Its wait has one limit all the same.
#[test]
fn an_answer_from_the_network_before_is_no_proof() {
    let (clock, calls) = (Hands::default(), counter());
    let stub = at_home(200, IDENTITY);
    let late = Arc::new(Late {
        stub: Arc::clone(&stub),
        clock: clock.clone(),
        ms: 500,
    });
    let shared = SharedRoute::default();
    let resolver = clock.search(&calls, 3_600_000, None);
    let c = client(&late, OLD, true, &shared, resolver, clock.timer());
    let mut held = Box::pin(c.views());
    assert!(held.as_mut().now_or_never().is_none());
    clock.to(400);
    shared.forget_proof();
    clock.to(500);
    assert!(held.as_mut().now_or_never().is_none());
    assert_eq!(
        told(&stub, "old.test"),
        (0, 1),
        "the old answer counts for nothing"
    );
    assert_eq!(c.ready_route(), None);
    clock.to(1_000);
    assert!(held.as_mut().now_or_never().expect("proven").is_ok());
    assert_eq!(told(&stub, "old.test"), (1, 2));

    // A network that never comes to rest: the known error at the limit, no endless wait.
    shared.forget_proof();
    let mut held = Box::pin(c.views());
    for ms in (1_400..6_000).step_by(400) {
        assert!(held.as_mut().now_or_never().is_none());
        shared.forget_proof();
        clock.to(ms);
    }
    clock.to(6_000);
    assert!(unanswered(held.as_mut().now_or_never()));
    assert_eq!(told(&stub, "old.test").0, 1, "no token meanwhile");
}

/// Answers the question who it is only after `ms`.
struct Late {
    stub: Arc<Stub>,
    clock: Hands,
    ms: u64,
}

impl HttpTransport for Late {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if request.url.path() == "/identity" {
            self.clock.sleep(Duration::from_millis(self.ms)).await;
        }
        self.stub.send(request).await
    }
}

#[test]
fn a_silent_home_address_is_looked_past_and_holds_nothing_longer_than_ten_seconds() {
    let never = 3_600_000;
    let make = |clock: &Hands, calls: &Arc<AtomicUsize>, ms: u64, found: Option<&str>| {
        let stub = at_home(200, IDENTITY);
        let late = Arc::new(Late {
            stub: Arc::clone(&stub),
            clock: clock.clone(),
            ms,
        });
        let shared = SharedRoute::default();
        let ends = if found.is_some() { 500 } else { never };
        let resolver = clock.search(calls, ends, found);
        (
            stub,
            client(&late, OLD, true, &shared, resolver, clock.timer()),
        )
    };

    // Another address answers while the stored one is silent.
    let (clock, calls) = (Hands::default(), counter());
    let (stub, c) = make(&clock, &calls, never, Some("https://new.test:32400"));
    let mut held = Box::pin(c.views());
    assert!(held.as_mut().now_or_never().is_none());
    clock.to(999);
    assert_eq!(count(&calls), 0, "the home address has a second for itself");
    clock.to(1_000);
    assert_eq!(count(&calls), 1);
    clock.to(1_500);
    assert!(held.as_mut().now_or_never().expect("found").is_ok());
    assert_eq!(told(&stub, "old.test"), (0, 0));

    // Slow, but the right one, and plex.tv does not answer.
    let (clock, calls) = (Hands::default(), counter());
    let (stub, c) = make(&clock, &calls, 4_000, None);
    let mut held = Box::pin(c.views());
    assert!(held.as_mut().now_or_never().is_none());
    clock.to(1_000);
    clock.to(4_000);
    assert!(held.as_mut().now_or_never().expect("proven").is_ok());
    assert_eq!(told(&stub, "old.test"), (1, 1));

    // Nobody answers: the known error after five seconds, for the next one ten seconds after the beginning.
    let (clock, calls) = (Hands::default(), counter());
    let (stub, c) = make(&clock, &calls, never, None);
    let mut first = Box::pin(c.views());
    assert!(first.as_mut().now_or_never().is_none());
    clock.to(1_000);
    clock.to(5_000);
    assert!(unanswered(first.as_mut().now_or_never()));
    let mut second = Box::pin(c.views());
    clock.to(9_999);
    assert!(second.as_mut().now_or_never().is_none());
    clock.to(10_000);
    let ended = second
        .as_mut()
        .now_or_never()
        .expect("held longer than ten seconds");
    assert_eq!(
        ended.err(),
        Some(PlexError::Request(ErrorKind::Network { code: -1004 }))
    );
    assert!(
        stub.requests().is_empty(),
        "no token to an address that is silent"
    );
}

/// Over the limit the request fails like on a server that does not answer; the next one waits to the end of the search.
#[test]
fn a_slow_search_lets_nothing_out() {
    for found in [Some("https://new.test:32400"), None] {
        let stub = Stub::always(200, SECTIONS);
        let (shared, calls, clock) = (SharedRoute::default(), counter(), Hands::default());
        let resolver = clock.search(&calls, 7_000, found);
        let c = client(&stub, OLD, false, &shared, resolver, clock.timer());
        let mut first = Box::pin(c.views());
        assert!(first.as_mut().now_or_never().is_none());
        clock.to(4_999);
        assert!(first.as_mut().now_or_never().is_none());
        clock.to(5_000);
        assert!(unanswered(first.as_mut().now_or_never()));
        assert_eq!(c.ready_route(), None);

        let mut second = Box::pin(c.views());
        clock.to(6_999);
        assert!(second.as_mut().now_or_never().is_none());
        assert!(stub.requests().is_empty(), "nothing went out unsearched");
        clock.to(7_000);
        let views = second
            .as_mut()
            .now_or_never()
            .expect("the search has ended");
        assert_eq!(views.expect("views").len(), 2);
        assert_eq!(stub.on_host("old.test").len(), usize::from(found.is_none()));
        assert_eq!(count(&calls), 1);
    }
}

/// The limit of the whole search: whoever joins, and whenever, waits to ten seconds after its beginning at the latest. Then
/// the stored address is used as before, and nothing waits any more.
#[test]
fn no_request_is_held_longer_than_ten_seconds_after_the_search_began() {
    let never = 3_600_000;
    // The first one failed at its limit and the next ones follow it, or it was given up and nobody has failed yet.
    for given_up in [false, true] {
        let stub = Stub::always(200, SECTIONS);
        let (shared, calls, clock) = (SharedRoute::default(), counter(), Hands::default());
        let make = || {
            let resolver = clock.search(&calls, never, None);
            client(&stub, OLD, false, &shared, resolver, clock.timer())
        };
        let (a, b, c, d) = (make(), make(), make(), make());
        let mut first = Box::pin(a.views());
        assert!(first.as_mut().now_or_never().is_none());
        if given_up {
            drop(first);
        } else {
            clock.to(5_000);
            assert!(unanswered(first.as_mut().now_or_never()));
        }
        clock.to(5_500);
        let mut second = Box::pin(b.views());
        assert!(second.as_mut().now_or_never().is_none());
        clock.to(9_999);
        let mut third = Box::pin(c.views());
        assert!(second.as_mut().now_or_never().is_none());
        assert!(third.as_mut().now_or_never().is_none());
        assert!(stub.requests().is_empty(), "nothing went out unsearched");

        clock.to(10_000);
        for held in [second, third] {
            let views = held.now_or_never().expect("held longer than ten seconds");
            assert_eq!(views.expect("views").len(), 2);
        }
        assert!(
            d.views()
                .now_or_never()
                .expect("held after the end")
                .is_ok()
        );
        assert_eq!(d.access_token(), "OLDTOKEN");
        assert_eq!(stub.on_host("old.test").len(), 3);
        assert_eq!(count(&calls), 1, "no second search, so no second wait");
    }
}

/// A caller that goes away leaves the search running: it ends without anyone waiting for it.
#[test]
fn a_caller_that_left_leaves_the_search_running() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls, clock) = (SharedRoute::default(), counter(), Hands::default());
    let resolver = clock.search(&calls, 3_000, Some("https://new.test:32400"));
    let c = client(&stub, OLD, false, &shared, resolver, clock.timer());
    assert!(c.views().now_or_never().is_none());
    assert_eq!(c.ready_route(), None);
    clock.to(3_000);
    let (base, token) = c.ready_route().expect("decided");
    assert_eq!(
        (base.as_str(), token.as_str()),
        ("https://new.test:32400/", "NEW")
    );
    assert_eq!(count(&calls), 1);
}

#[test]
fn a_found_address_that_fails_is_searched_anew_and_never_given_up_for_http() {
    let stub = Stub::new(|r| match r.url.host_str() {
        Some("gone.test") => (503, String::new()),
        _ => (200, SECTIONS.into()),
    });
    let shared = SharedRoute::default();
    let answers = Arc::new(Mutex::new(vec![
        Some(at("https://alive.test:32400")),
        None,
        Some(at("https://gone.test:32400")),
    ]));
    let resolver: Resolver = Arc::new(move |_| {
        let next = answers.lock().expect("answers").pop().flatten();
        Box::pin(async move { next.ok_or(PlexError::ServerUnreachable) })
    });
    let c = client(&stub, OLD, false, &shared, resolver, real());
    // Found, but it does not get through, and the search anew finds nothing.
    assert!(block_on(c.views()).is_err());
    assert_eq!(c.base_url().host_str(), Some("gone.test"));
    // Asked again: now it moves on.
    assert_eq!(block_on(c.views()).expect("views").len(), 2);
    assert_eq!(c.base_url().host_str(), Some("alive.test"));
    assert!(stub.on_host("old.test").is_empty());
}

#[test]
fn a_forgotten_account_gets_no_token_back() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let c = client(
        &stub,
        OLD,
        false,
        &shared,
        search(&calls, 0, Some("https://new.test:32400")),
        real(),
    );
    c.forget_account();
    let _ = block_on(c.views());
    assert_eq!(c.access_token(), "");
    assert!(
        stub.requests()
            .iter()
            .all(|r| header(r, "X-Plex-Token").is_none())
    );
}

/// plex.tv lists https, and its addresses stay silent to the end of the search: known all the same, the stored http address gets
/// nothing. Not even when plex.tv does not answer the next search.
#[test]
fn a_silent_https_address_leaves_nothing_for_public_http() {
    let (shared, clock, tv) = (
        SharedRoute::default(),
        Hands::default(),
        Arc::new(AtomicBool::new(true)),
    );
    let answers = Arc::clone(&tv);
    let stub = Stub::new(move |r| match r.url.host_str() {
        Some("clients.plex.tv") if answers.load(Ordering::SeqCst) => (200, RESOURCES.into()),
        Some("clients.plex.tv") => (503, String::new()),
        _ => (200, SECTIONS.into()),
    });
    // Nobody says who it is within the hour.
    let silent = Arc::new(Late {
        stub: Arc::clone(&stub),
        clock: clock.clone(),
        ms: 3_600_000,
    });
    let (net, listed, dial) = (Arc::clone(&silent), shared.clone(), clock.clone());
    let resolver: Resolver = Arc::new(move |details| {
        let (net, listed, dial) = (Arc::clone(&net), listed.clone(), dial.clone());
        let sleep: Sleep = Arc::new(move |d| dial.sleep(d));
        Box::pin(find_route(net, identity(), sleep, details, move |https| {
            listed.set_https(https);
        }))
    });
    let c = client(&silent, OLD, false, &shared, resolver, clock.timer());
    let gone = Some(PlexError::Request(ErrorKind::Network { code: -1004 }));

    let mut first = Box::pin(c.views());
    assert!(first.as_mut().now_or_never().is_none());
    clock.to(5_000);
    assert!(unanswered(first.as_mut().now_or_never()));
    let mut second = Box::pin(c.views());
    assert!(second.as_mut().now_or_never().is_none());
    clock.to(10_000);
    assert_eq!(second.now_or_never().expect("the end").err(), gone);
    tv.store(false, Ordering::SeqCst);
    let third = c.views().now_or_never().expect("plex.tv refuses");
    assert_eq!(third.err(), gone);
    assert_eq!((c.ready_route(), c.access_token()), (None, String::new()));
    assert!(stub.on_host("old.test").is_empty());
}

/// A public http address found while plex.tv listed nothing else is given up once it lists https.
#[test]
fn a_found_public_http_address_ends_when_https_is_listed() {
    let stub = Stub::always(200, SECTIONS);
    let (shared, calls) = (SharedRoute::default(), counter());
    let resolver = search(&calls, 0, Some("http://plain.test:32400"));
    let c = client(&stub, OLD, false, &shared, resolver, real());
    assert!(block_on(c.views()).is_ok());
    assert_eq!(stub.on_host("plain.test").len(), 1);
    shared.set_https(true);
    assert_eq!(c.ready_route(), None);
    assert!(block_on(c.views()).is_err());
    assert_eq!(stub.on_host("plain.test").len(), 1);
    assert_eq!(count(&calls), 2, "searched again");
}

/// plex.tv's list, then the best address that answers as this machine, with the server's own token.
#[test]
fn the_search_takes_the_best_address_plex_tv_lists() {
    let stub = Stub::new(|r| match (r.url.host_str(), r.url.path()) {
        (Some("clients.plex.tv"), "/api/v2/resources") => (200, RESOURCES.into()),
        (Some("84-1-2-3.abc.plex.direct"), "/identity") => (200, IDENTITY.into()),
        _ => (503, String::new()),
    });
    let mut asked = details(false);
    let route = block_on(find_route(
        Arc::clone(&stub),
        identity(),
        sleeper(),
        asked.clone(),
        |_| {},
    ))
    .expect("route");
    assert_eq!(
        route.connection.uri,
        "https://84-1-2-3.abc.plex.direct:32400"
    );
    assert_eq!(route.token, "SERVERTOKEN");
    asked.machine_identifier = "UNKNOWN".into();
    assert_eq!(
        block_on(find_route(stub, identity(), sleeper(), asked, |_| {})).err(),
        Some(PlexError::NoServer)
    );
}
