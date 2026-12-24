//! The silent move at the start: a session an earlier search left on http next to a media server on https goes over to the
//! Seerr on https. When Seerr is there, the session is not used over http any more, however the move ends; when it is not,
//! nothing changes. The one rule for every host; they only store what comes back ([`MoveEnd`]).

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use futures_util::future::{Either, select};
use futures_util::stream::{FuturesOrdered, StreamExt};
use swiftly_jellyfin::OwnHeader;
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method, Url};

use crate::client::CookieJar;
use crate::link::{
    SeerrMode, candidates, has_scheme, is_leftover_of_search, is_seerr_within, same_address,
};
use crate::models::SeerrAccess;
use crate::setup::{SeerrServerConfig, SignInCause, SignInKind, sign_in};

/// Where a refusal is remembered: the https address that refused this server's account, and nothing else (never the
/// password or anything made from it). The slot is [`move_refused_slot`], in the device's settings, not synced.
pub trait RefusedMoves {
    /// The address that refused the account the last time.
    fn refused_at(&self) -> Option<String>;
    /// Seerr at `address` refused the account.
    fn remember(&self, address: &str);
}

/// The settings key of [`RefusedMoves`], per server and user (user names are not case sensitive). A host removes it when
/// the account's password is saved again and when the Seerr page opens: the next start then tries again.
#[must_use]
pub fn move_refused_slot(server: &str, user: &str) -> String {
    format!("seerrMoveRefused|{server}|{}", user.trim().to_lowercase())
}

/// The session on https and the address to store for the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpsMove {
    /// The new session.
    pub access: SeerrAccess,
    /// Where Seerr is now.
    pub config: SeerrServerConfig,
}

/// Whether the start has something to move ([`is_leftover_of_search`]); in the automatic mode only.
pub fn needs_https_move(
    mode: SeerrMode,
    media_address: Option<&str>,
    config: Option<&SeerrServerConfig>,
    session_address: &str,
) -> bool {
    mode == SeerrMode::Auto && is_leftover_of_search(media_address, config, session_address)
}

/// What the move ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveEnd {
    /// The session to store in place of the old one, and the address of the server.
    Moved(HttpsMove),
    /// Seerr is on https, takes neither the old session nor the account, and said so: the old session is not used any more,
    /// the person signs in again. The stored password stays.
    SignInAgain,
    /// Seerr is on https and gave no clear answer. The old session stays stored; until the next start its requests go only
    /// here, over https ([`MovedSessions`]).
    Waits(SeerrAccess),
    /// No Seerr on https: the old session goes on as it is.
    Stays,
}

/// How long one address may take to say that Seerr is there, or whose session this is.
const PROBE: Duration = Duration::from_secs(8);

fn host_of(address: &str) -> Option<String> {
    Url::parse(address.trim())
        .ok()?
        .host_str()
        .map(str::to_owned)
}

/// The same machine name; only there the old session may go.
fn same_host(a: &str, b: &str) -> bool {
    host_of(a).is_some_and(|host| host_of(b) == Some(host))
}

impl SeerrAccess {
    /// The person's own headers of this session for a sign-in at `address`: at the same address, or on https on the same host.
    /// No other host gets them, and none that were meant for https go over http.
    #[must_use]
    pub fn headers_for(&self, address: &str) -> &[OwnHeader] {
        let here = same_address(address, &self.address)
            || (has_scheme(address, "https") && same_host(address, &self.address));
        if here { &self.headers } else { &[] }
    }
}

/// Where Seerr answers on https: the old session's own host first, the others in the order of [`candidates`]. All are asked at
/// once, so nobody waits for silent ones in a row.
async fn on_https<T: HttpTransport>(
    transport: &T,
    media_address: &str,
    old: &str,
) -> Option<String> {
    let mut places = candidates(media_address);
    places.sort_by_key(|place| !same_host(place, old));
    let mut asked = FuturesOrdered::new();
    for place in &places {
        asked.push_back(is_seerr_within(transport, place, Some(PROBE)));
    }
    for place in &places {
        if asked.next().await == Some(true) {
            return Some(place.clone());
        }
    }
    None
}

/// Whether Seerr at this address takes the session. `None`: no clear answer.
async fn takes<T: HttpTransport>(transport: &T, access: &SeerrAccess) -> Option<bool> {
    let url = format!("{}/api/v1/auth/me", access.address.trim_end_matches('/'));
    let mut request = HttpRequest::new(Method::Get, Url::parse(&url).ok()?);
    request.timeout = Some(PROBE);
    for header in &access.headers {
        request.set_header(&header.name, &header.value);
    }
    request.set_header("Cookie", &access.cookie);
    let answer = transport.send(request).await.ok()?;
    let from = answer
        .url
        .as_ref()
        .map_or(access.address.as_str(), Url::as_str);
    if !has_scheme(from, "https") || !same_host(from, &access.address) {
        return None;
    }
    match answer.status {
        // A login page of a gateway answers 200 as well.
        200 => serde_json::from_slice::<serde_json::Value>(&answer.body)
            .is_ok_and(|me| me.get("id").is_some())
            .then_some(true),
        401 | 403 => Some(false),
        _ => None,
    }
}

/// `address` with https in place of http.
fn over_https(address: &str) -> String {
    let address = address.trim();
    match address.split_once(':') {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => format!("https:{rest}"),
        _ => address.to_owned(),
    }
}

/// Looks for Seerr on https and takes the session `stored` there: as it is when Seerr is on the same host (it is the same
/// server, and no other host ever gets the session), else with the media server's account. A refused account is not sent to
/// the same address again ([`RefusedMoves`]). No answer, a timeout or a failing server is no refusal: nothing is given up
/// then, and the next start tries again. An invalid certificate is no https: the transport gives no answer there.
pub async fn move_to_https<T: HttpTransport, J: CookieJar>(
    transport: &T,
    jar: &J,
    media_address: &str,
    config: Option<&SeerrServerConfig>,
    stored: &SeerrAccess,
    refused: &(impl RefusedMoves + Sync),
    credentials: impl FnOnce() -> Option<SignInKind> + Send,
) -> MoveEnd {
    if !has_scheme(media_address, "https") {
        return MoveEnd::Stays;
    }
    let refused_at = refused.refused_at();
    let waits = |address: Option<&str>| {
        let here = address.filter(|a| has_scheme(a, "https") && same_host(a, &stored.address));
        MoveEnd::Waits(SeerrAccess {
            address: here.map_or_else(|| over_https(&stored.address), str::to_owned),
            ..stored.clone()
        })
    };
    let Some(address) = on_https(transport, media_address, &stored.address).await else {
        // It was on https before: it is down now, not gone.
        let known = config
            .map(|c| c.address.as_str())
            .into_iter()
            .chain(refused_at.as_deref())
            .find(|a| has_scheme(a, "https"));
        return match known {
            Some(known) => waits(Some(known)),
            None => MoveEnd::Stays,
        };
    };
    let mut unclear = false;
    let mut headers: &[OwnHeader] = &[];
    if same_host(&address, &stored.address) {
        headers = &stored.headers;
        let same = SeerrAccess {
            address: address.clone(),
            ..stored.clone()
        };
        match takes(transport, &same).await {
            Some(true) => {
                if let Some(config) = SeerrServerConfig::found(&address) {
                    return MoveEnd::Moved(HttpsMove {
                        access: same,
                        config,
                    });
                }
            }
            Some(false) => {}
            None => unclear = true,
        }
    }
    let known_refusal = refused_at.is_some_and(|at| same_address(&at, &address));
    if !known_refusal && let Some(kind) = credentials() {
        match sign_in(transport, jar, &address, &kind, headers).await {
            Ok(access) if has_scheme(&access.address, "https") => {
                if let Some(config) = SeerrServerConfig::found(&access.address) {
                    return MoveEnd::Moved(HttpsMove { access, config });
                }
            }
            Err(
                SignInCause::Wrong(_)
                | SignInCause::NoAccess(_)
                | SignInCause::Disabled(_)
                | SignInCause::NotViaMediaServer,
            ) => refused.remember(&address),
            Ok(_) | Err(_) => unclear = true,
        }
    }
    if unclear {
        waits(Some(&address))
    } else {
        MoveEnd::SignInAgain
    }
}

/// How long a request waits for the end of a move at most. After it the request fails as one that got no answer; it does not
/// go out over http.
pub const MOVE_WAIT: Duration = Duration::from_secs(20);

/// What became of the http sessions of this run, for every request that carries one: while a move is being decided it waits
/// ([`begin`](Self::begin)), and none goes over http once Seerr is known to be on https. In memory only.
#[derive(Default)]
pub struct MovedSessions(Mutex<Moves>);

#[derive(Default)]
struct Moves {
    kept: Vec<(SeerrAccess, Option<SeerrAccess>)>,
    deciding: Vec<(u64, SeerrAccess)>,
    last: u64,
    waiting: Vec<Waker>,
}

/// A move under way: requests with its session wait until it ends, also when it is dropped half way (then the session goes on
/// as before).
#[must_use]
pub struct Deciding<'a> {
    sessions: &'a MovedSessions,
    old: SeerrAccess,
    round: u64,
}

impl Deciding<'_> {
    /// Keeps what the move ended with; the requests go on.
    pub fn end(self, end: &MoveEnd) {
        self.sessions.keep(&self.old, end);
    }
}

impl Drop for Deciding<'_> {
    fn drop(&mut self) {
        let waiting = {
            let mut moves = self.sessions.lock();
            moves.deciding.retain(|(round, _)| *round != self.round);
            std::mem::take(&mut moves.waiting)
        };
        waiting.into_iter().for_each(Waker::wake);
    }
}

/// The part after the address when `request` carries the session `old` to its address.
fn rest_of<'a>(request: &'a HttpRequest, old: &SeerrAccess) -> Option<&'a str> {
    if request.header("Cookie") != Some(old.cookie.as_str()) {
        return None;
    }
    let base = Url::parse(old.address.trim()).ok()?;
    request
        .url
        .as_str()
        .strip_prefix(base.as_str().trim_end_matches('/'))
        .filter(|rest| rest.starts_with('/'))
}

impl MovedSessions {
    fn lock(&self) -> MutexGuard<'_, Moves> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The move of `old` begins: from now on every request with it waits in [`settle`](Self::settle).
    pub fn begin(&self, old: &SeerrAccess) -> Deciding<'_> {
        let mut moves = self.lock();
        moves.last += 1;
        let round = moves.last;
        moves.deciding.push((round, old.clone()));
        Deciding {
            sessions: self,
            old: old.clone(),
            round,
        }
    }

    /// Before a request goes out: waits while the move of its session is being decided, then [`follow`](Self::follow)s it.
    /// `limit` is the host's clock for [`MOVE_WAIT`], started only when there is something to wait for.
    ///
    /// # Errors
    /// The session was given up, or the move was not decided in time: the request must not go out.
    pub async fn settle<F: Future<Output = ()> + Send>(
        &self,
        request: &mut HttpRequest,
        limit: impl FnOnce() -> F + Send,
    ) -> Result<(), ErrorKind> {
        if self.decides(request) {
            let decided = poll_fn(|cx| {
                let mut moves = self.lock();
                if !moves.decides(request) {
                    return Poll::Ready(());
                }
                moves.waiting.push(cx.waker().clone());
                Poll::Pending
            });
            let late = matches!(select(pin!(decided), pin!(limit())).await, Either::Right(_));
            if late {
                return Err(ErrorKind::Network { code: -1001 });
            }
        }
        self.follow(request)
    }

    fn decides(&self, request: &HttpRequest) -> bool {
        self.lock().decides(request)
    }

    /// Keeps what the move of `old` ended with; the last end counts.
    pub fn keep(&self, old: &SeerrAccess, end: &MoveEnd) {
        let instead = match end {
            MoveEnd::Moved(moved) => Some(Some(moved.access.clone())),
            MoveEnd::Waits(access) => Some(Some(access.clone())),
            MoveEnd::SignInAgain => Some(None),
            MoveEnd::Stays => None,
        };
        let mut moves = self.lock();
        moves.kept.retain(|(known, _)| known != old);
        if let Some(instead) = instead {
            moves.kept.push((old.clone(), instead));
        }
    }

    /// Sends a request with an old session to its address on https, with the session that counts there. Every other request
    /// (another profile's session, another address) stays as it is.
    ///
    /// # Errors
    /// The session was given up: the request must not go out.
    pub fn follow(&self, request: &mut HttpRequest) -> Result<(), ErrorKind> {
        let moves = self.lock();
        for (old, new) in &moves.kept {
            let Some(rest) = rest_of(request, old) else {
                continue;
            };
            let gone = ErrorKind::Network { code: -1004 };
            let Some(new) = new else { return Err(gone) };
            let url = format!("{}{rest}", new.address.trim_end_matches('/'));
            request.url = Url::parse(&url).map_err(|_| gone)?;
            // The headers for the old address stay with it.
            request.headers.retain(|(name, _)| {
                !old.headers
                    .iter()
                    .any(|h| h.name.eq_ignore_ascii_case(name))
            });
            for header in &new.headers {
                request.set_header(&header.name, &header.value);
            }
            request.set_header("Cookie", &new.cookie);
            return Ok(());
        }
        Ok(())
    }
}

impl Moves {
    fn decides(&self, request: &HttpRequest) -> bool {
        self.deciding
            .iter()
            .any(|(_, old)| rest_of(request, old).is_some())
    }
}
