//! **Where the server of a stored http address outside the home network is really asked.** One place per account
//! ([`SharedRoute`]), shared by every client of the account ([`crate::PlexClient::with_shared_route`]): the pages each build
//! their own client, and each would search plex.tv for itself.
//!
//! Until the search has ended nothing with the token goes to the stored address: requests wait, and
//! [`crate::PlexClient::ready_route`] gives no address to build a picture or a video from. What it ends with holds for all:
//! the address it found, or, when it ran to its end without one (plex.tv does not answer), the stored address as before.
//!
//! **A server plex.tv lists on https** ([`SharedRoute::set_https`]) never gets the token over http outside the home network,
//! also while none of its https addresses answers: then nothing goes out, and the next request searches again.
//!
//! **An http address in the home network** proves itself first: in another network the same address can be another device.
//! It is asked who it is, without the token, and only the right machine gets the token, for [`HOME_PROOF`]; then a request
//! asks again. Any other answer, or none, starts the search. Without a proof and without another address nothing goes out.
//! A change of network the app reports ([`SharedRoute::forget_proof`]) ends the proof at once.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::{BoxFuture, Either, FutureExt, Shared, select};
use swiftly_net::{ErrorKind, HttpTransport};
use url::Url;

use crate::account::PlexAccountService;
use crate::client::{PlexResolvedRoute, Resolver};
use crate::connections::{PlexConnector, Sleep};
use crate::identity::{PlexError, PlexIdentity};
use crate::session::PlexSessionDetails;

/// How long a search may take, from its beginning. Then it has ended without an address, and no request is held any longer.
pub(crate) const SEARCH_LIMIT: Duration = Duration::from_secs(10);

/// How long one address may take to answer the question who it is.
const PROBE_LIMIT: Duration = Duration::from_secs(3);

/// How long an address in the home network may take before plex.tv is asked alongside.
const HOME_HEAD_START: Duration = Duration::from_secs(1);

/// How many seconds the proof of an http address in the home network counts when nobody reports a change of network: the
/// device may have moved to another one.
const HOME_PROOF: f64 = 60.0;

/// What a search ended with.
#[derive(Clone)]
enum Ended {
    /// This address answered as the right machine.
    Found(PlexResolvedRoute),
    /// The home address in use is the right machine.
    Proven,
    Nothing,
}

type Search = Shared<BoxFuture<'static, Ended>>;

/// Seconds on a clock that also runs while the device sleeps.
pub type Now = Arc<dyn Fn() -> f64 + Send + Sync>;

/// Asks an address, without the token, whether it is the account's machine.
pub(crate) type Check = Arc<dyn Fn(Url) -> BoxFuture<'static, bool> + Send + Sync>;

/// Runs a search to its end, whether or not a caller still waits for it. The task must not be polled inside the call.
pub type Drive = Arc<dyn Fn(BoxFuture<'static, ()>) + Send + Sync>;

/// What is known about the way to the server.
#[derive(Clone, Default)]
enum Known {
    /// Not searched to the end yet: nothing may go to the stored address.
    #[default]
    Nothing,
    /// The address and token to use; the stored address is not asked any more.
    Route(PlexResolvedRoute),
    /// The search ended without an address: the stored one stays.
    Stored,
}

struct Running {
    number: u64,
    search: Search,
}

/// A search a request waits for.
struct Joined {
    number: u64,
    search: Search,
    /// The one before took longer than the limit.
    slow: bool,
    /// [`State::network`] when it was joined.
    network: u64,
}

#[derive(Default)]
struct State {
    known: Known,
    /// When the address in use last answered as the right machine. Only an http address in the home network needs it.
    proven: Option<f64>,
    running: Option<Running>,
    /// Number of the last search.
    last: u64,
    /// A search took longer than the limit: the next one is waited for to its end.
    slow: bool,
    /// plex.tv lists the server on https.
    https: bool,
    /// How often the network changed. What a search from before the change ended with does not count.
    network: u64,
}

/// The search for one account's server and what it ended with. Clones are the same place.
#[derive(Clone, Default)]
pub struct SharedRoute(Arc<Mutex<State>>);

/// What a client needs to search: the account, who asks plex.tv, a timer for the limits, and who drives the search.
#[derive(Clone)]
pub(crate) struct Guard {
    pub(crate) shared: SharedRoute,
    pub(crate) details: PlexSessionDetails,
    pub(crate) resolver: Resolver,
    pub(crate) sleep: Sleep,
    pub(crate) drive: Drive,
    pub(crate) now: Now,
    pub(crate) check: Check,
    /// The stored address when it is in the home network (http).
    pub(crate) home: Option<Url>,
}

/// The http address in the home network that is in use, if it is one: it has to prove itself.
fn home_address(known: &Known, home: Option<&Url>) -> Option<Url> {
    match known {
        Known::Route(route) => Url::parse(&route.connection.uri)
            .ok()
            .filter(|url| route.connection.is_local && url.scheme() == "http"),
        Known::Nothing | Known::Stored => home.cloned(),
    }
}

impl State {
    /// The address in use is http outside the home network, and plex.tv lists the server on https: it must not be asked.
    fn withheld(&self, home: Option<&Url>) -> bool {
        let public_http = match &self.known {
            Known::Nothing => false,
            // Only an account stored on http has this place.
            Known::Stored => home.is_none(),
            Known::Route(route) => {
                !route.connection.is_local
                    && Url::parse(&route.connection.uri).is_ok_and(|url| url.scheme() == "http")
            }
        };
        self.https && public_http
    }
}

/// One search: the home address in use (`check`) has a head start, then `ask` looks for the best address.
async fn look(
    check: Option<BoxFuture<'static, bool>>,
    head_start: BoxFuture<'static, ()>,
    ask: impl FnOnce() -> BoxFuture<'static, Result<PlexResolvedRoute, PlexError>>,
) -> Ended {
    let found = |asked: Result<_, PlexError>| asked.map_or(Ended::Nothing, Ended::Found);
    let Some(check) = check else {
        return found(ask().await);
    };
    let check = match select(check, head_start).await {
        Either::Left((true, _)) => return Ended::Proven,
        Either::Left((false, _)) => return found(ask().await),
        Either::Right(((), check)) => check,
    };
    match select(check, ask()).await {
        Either::Left((true, _)) => Ended::Proven,
        Either::Left((false, asked)) => found(asked.await),
        Either::Right((Ok(route), _)) => Ended::Found(route),
        Either::Right((Err(_), check)) => {
            if check.await {
                Ended::Proven
            } else {
                Ended::Nothing
            }
        }
    }
}

/// What a client may use now.
pub(crate) enum Way {
    /// Nothing yet.
    Held,
    /// This route instead of the stored one.
    Route(PlexResolvedRoute),
    /// The stored one.
    Stored,
}

impl SharedRoute {
    /// Tells this place from every other one, for as long as it exists.
    pub(crate) fn number(&self) -> u64 {
        Arc::as_ptr(&self.0) as u64
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The device is in another network, or may be: the home address has to prove itself again before it gets the token, and a
    /// search that still runs says nothing about the new network. Whoever waits for it asks anew.
    pub fn forget_proof(&self) {
        let mut s = self.lock();
        s.network += 1;
        s.proven = None;
        s.running = None;
        s.slow = false;
    }

    /// Whether plex.tv lists the server on https, each time it answers. Counts from this moment, also when the search ends
    /// at its limit or a later one does not reach plex.tv.
    pub fn set_https(&self, https: bool) {
        let mut s = self.lock();
        s.https = https;
    }

    pub(crate) fn way(&self, guard: &Guard) -> Way {
        let s = self.lock();
        if s.withheld(guard.home.as_ref()) {
            return Way::Held;
        }
        if s.proven.is_none() && home_address(&s.known, guard.home.as_ref()).is_some() {
            return Way::Held;
        }
        match &s.known {
            Known::Nothing => Way::Held,
            Known::Route(route) => Way::Route(route.clone()),
            Known::Stored => Way::Stored,
        }
    }

    /// Joins the search that runs, or starts one. `None`: there is nothing to search. `failed` is the found address a
    /// request did not get through to.
    fn join(&self, guard: &Guard, failed: Option<&Url>) -> Option<Joined> {
        let mut s = self.lock();
        let home = home_address(&s.known, guard.home.as_ref());
        let used = match &s.known {
            Known::Route(route) => Url::parse(&route.connection.uri).ok(),
            Known::Nothing | Known::Stored => home.clone(),
        };
        let lost = failed.is_some() && failed == used.as_ref();
        let old = |at: f64| !(0.0..HOME_PROOF).contains(&((guard.now)() - at));
        let due = matches!(s.known, Known::Nothing)
            || s.withheld(guard.home.as_ref())
            || lost
            || (home.is_some() && s.proven.is_none_or(old));
        if !due {
            return None;
        }
        if let Some(running) = &s.running {
            return Some(Joined {
                number: running.number,
                search: running.search.clone(),
                slow: s.slow,
                network: s.network,
            });
        }
        s.last += 1;
        let (number, slow, network) = (s.last, s.slow, s.network);
        let (resolver, details) = (Arc::clone(&guard.resolver), guard.details.clone());
        let looked = look(
            home.filter(|_| !lost).map(|url| (guard.check)(url)),
            (guard.sleep)(HOME_HEAD_START),
            move || resolver(details),
        )
        .boxed();
        let end = (guard.sleep)(SEARCH_LIMIT);
        let search: Search = async move {
            match select(looked, end).await {
                Either::Left((ended, _)) => ended,
                Either::Right(_) => Ended::Nothing,
            }
        }
        .boxed()
        .shared();
        s.running = Some(Running {
            number,
            search: search.clone(),
        });
        drop(s);
        // A caller that goes away, or fails at its limit, leaves the search running: the next one finds it further on.
        let (shared, driven) = (self.clone(), search.clone());
        let (now, home) = (Arc::clone(&guard.now), guard.home.clone());
        (guard.drive)(Box::pin(async move {
            let ended = driven.await;
            shared.finish(number, ended, now(), home.as_ref());
        }));
        Some(Joined {
            number,
            search,
            slow,
            network,
        })
    }

    /// Writes down what search `number` ended with. The driver and everyone who waited come by here; the first one counts.
    fn finish(&self, number: u64, ended: Ended, now: f64, home: Option<&Url>) {
        let mut s = self.lock();
        if s.running.as_ref().is_none_or(|r| r.number != number) {
            return;
        }
        s.running = None;
        s.slow = false;
        match ended {
            Ended::Found(route) if Url::parse(&route.connection.uri).is_ok() => {
                s.known = Known::Route(route);
                s.proven = Some(now);
            }
            Ended::Proven => {
                if matches!(s.known, Known::Nothing) {
                    s.known = Known::Stored;
                }
                s.proven = Some(now);
            }
            // Nobody proved to be the server: the home address gets nothing, and the next request asks again.
            _ if home_address(&s.known, home).is_some() => s.proven = None,
            // An address found before stays: never back to the stored one.
            _ if matches!(s.known, Known::Nothing) => s.known = Known::Stored,
            _ => {}
        }
    }

    /// Waits until it is known where the server is asked. `Err`: not known within `limit`; nothing may go out. The next
    /// caller waits to the end of the search, at most [`SEARCH_LIMIT`] after its beginning. Also `Err`: the search has ended,
    /// and the home address did not prove to be the server.
    pub(crate) async fn decide(
        &self,
        guard: &Guard,
        failed: Option<&Url>,
        limit: Duration,
    ) -> Result<(), PlexError> {
        let Some(mut joined) = self.join(guard, failed) else {
            return Ok(());
        };
        // One clock for the whole wait, however often the network changes meanwhile.
        let limit = if joined.slow { SEARCH_LIMIT } else { limit };
        let mut end = (guard.sleep)(limit);
        loop {
            let ended = match select(joined.search, end).await {
                Either::Left((ended, rest)) => {
                    end = rest;
                    ended
                }
                Either::Right(_) => {
                    self.lock().slow = true;
                    return Err(ErrorKind::Network { code: -1001 }.into());
                }
            };
            self.finish(joined.number, ended, (guard.now)(), guard.home.as_ref());
            if !matches!(self.way(guard), Way::Held) {
                return Ok(());
            }
            if self.lock().network == joined.network {
                return Err(ErrorKind::Network { code: -1004 }.into());
            }
            // The answer is from the network before: asked again in this one.
            match self.join(guard, None) {
                Some(again) => joined = again,
                None => return Ok(()),
            }
        }
    }
}

/// The best address of the server a stored account uses, with the token for it: plex.tv's list, then the same choice as at
/// sign-in. `https` hears whether that list has an https address, before any address is asked ([`SharedRoute::set_https`]).
///
/// # Errors
/// plex.tv does not answer or does not list the server, or none of its addresses answers.
pub async fn find_route<T: HttpTransport + 'static>(
    transport: Arc<T>,
    identity: PlexIdentity,
    sleep: Sleep,
    details: PlexSessionDetails,
    https: impl Fn(bool),
) -> Result<PlexResolvedRoute, PlexError> {
    let service = match crate::fixture::fixture_base() {
        Some(base) => PlexAccountService::with_bases(
            identity.clone(),
            Arc::clone(&transport),
            &base,
            &base,
            &base,
        ),
        None => PlexAccountService::new(identity.clone(), Arc::clone(&transport)),
    };
    let server = service
        .servers(&details.account_token)
        .await?
        .into_iter()
        .find(|s| s.machine_identifier == details.machine_identifier)
        .ok_or(PlexError::NoServer)?;
    https(server.https_required || server.connections.iter().any(|c| c.is_https));
    let token = server
        .access_token
        .clone()
        .unwrap_or_else(|| details.account_token.clone());
    let connection = PlexConnector::with_transport(
        transport,
        identity,
        server.machine_identifier.clone(),
        PROBE_LIMIT,
        sleep,
    )
    .choose(&server, None)
    .await?;
    Ok(PlexResolvedRoute { connection, token })
}
