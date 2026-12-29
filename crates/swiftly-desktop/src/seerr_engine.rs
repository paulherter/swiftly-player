//! Requests at a Swiftly Engine (`AppModel.refreshServerFacts`, `SeerrModel.useEngine`): the Engine's administrator switches them
//! on and off for everybody, and while they are on, the Engine answers them itself with the account's own token. So "Anfragen"
//! needs no Seerr address and no second sign-in there; a Seerr a person connected by hand keeps the upper hand as long as its
//! session is good. Once that Seerr clearly said that it is not, the Engine answers, and the connection stays stored.
//!
//! Off hides the whole requests side and deletes nothing. An Engine that does not answer changes nothing: what it said last
//! stays. A Jellyfin account may be an Engine's (its address given under "Jellyfin"): that server is asked once what it is, like
//! `EngineMark` on the iPhone, and nothing changes for a real Jellyfin. Every other server is never asked.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_jellyfin::ServerKind;
use swiftly_net::ErrorKind;
use swiftly_seerr::SeerrAccess;

use crate::live::Core;
use crate::live_accounts::Entry;

/// How often an open app asks again, at most (milliseconds).
pub const ASK_AGAIN_MS: f64 = 60_000.0;

/// The Engine the account in front lives on.
struct Seat {
    address: String,
    /// The Engine takes the account's own token as the session. In memory only: neither stored nor synced.
    access: SeerrAccess,
}

/// What the Engines said about requests, and which one is in front.
#[derive(Default)]
pub struct EngineRequests {
    seat: Mutex<Option<Seat>>,
    /// By address, as long as the app runs.
    said: Mutex<BTreeMap<String, bool>>,
    /// Servers of Jellyfin accounts that said what they are, by address: `true` for an Engine.
    engines: Mutex<BTreeMap<String, bool>>,
    /// The session of a Seerr of one's own its Seerr refused, when signing in again did not help either. In memory only: every
    /// start asks anew, and another session is another matter.
    refused: Mutex<Option<SeerrAccess>>,
    /// The one its Seerr took: it is not asked about again.
    good: Mutex<Option<SeerrAccess>>,
    /// Questions on their way.
    asking: AtomicUsize,
}

/// Counts one question while it is on its way, also when it is given up.
struct Asking<'a>(&'a AtomicUsize);

impl<'a> Asking<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl EngineRequests {
    /// Whether the server at `address`, signed in to as `kind`, is a Swiftly Engine.
    fn is_engine(&self, kind: ServerKind, address: &str) -> bool {
        kind == ServerKind::Swiftly
            || kind == ServerKind::Jellyfin && lock(&self.engines).get(address) == Some(&true)
    }

    /// The account in front, looked up with its token: an Engine's takes the seat, any other leaves it empty.
    pub(crate) fn follow(&self, entry: Option<&Entry>, token: impl FnOnce() -> Option<String>) {
        let entry = entry.filter(|e| self.is_engine(e.kind, &e.server));
        let mut seat = lock(&self.seat);
        let Some(e) = entry else {
            *seat = None;
            return;
        };
        let Some(token) = token().filter(|t| !t.is_empty()) else {
            *seat = None;
            return;
        };
        *seat = Some(Seat {
            address: e.server.clone(),
            access: SeerrAccess::new(&e.server, &format!("connect.sid={token}"), &[]),
        });
    }

    /// What the Engine in front said last; `None` for another server, or before its first answer.
    pub(crate) fn said(&self) -> Option<bool> {
        let seat = lock(&self.seat);
        lock(&self.said).get(&seat.as_ref()?.address).copied()
    }

    /// What Seerr says about a stored session: `good`, or clearly not. No answer is neither and is not told here.
    pub(crate) fn heard(&self, session: &SeerrAccess, good: bool) {
        let (now, before) = if good {
            (&self.good, &self.refused)
        } else {
            (&self.refused, &self.good)
        };
        *lock(now) = Some(session.clone());
        let _ = lock(before).take_if(|s| *s == *session);
    }

    /// The connection requests go over now, given the stored one.
    fn choose(&self, stored: Option<SeerrAccess>) -> Option<SeerrAccess> {
        let seat = lock(&self.seat);
        let Some(seat) = &*seat else { return stored };
        match lock(&self.said).get(&seat.address) {
            Some(false) => None,
            // A session an earlier sign-in left at the Engine itself says the same less surely: it runs out, the token does not.
            Some(true) => stored
                .filter(|s| !swiftly_seerr::same_address(&s.address, &seat.address))
                .filter(|s| lock(&self.refused).as_ref() != Some(s))
                .or_else(|| Some(seat.access.clone())),
            None => stored,
        }
    }
}

impl Core {
    /// The Seerr connection the app uses now: the stored one, at a Swiftly Engine the Engine itself, none while its requests are
    /// off. [`Core::seerr_stored`] is what is kept, whatever the switch says.
    pub fn seerr_access(&self) -> Option<SeerrAccess> {
        // Looks the account in front up as well.
        let stored = self.seerr_stored();
        self.seerr_engine.choose(stored)
    }

    /// Whether the account's server has requests: `false` only while a Swiftly Engine says they are off.
    pub fn requests_offered(&self) -> bool {
        let _ = self.seerr_suffix();
        self.seerr_engine.said() != Some(false)
    }

    /// Whether the settings show the "Anfragen" switch and the Seerr row. A Swiftly Engine has them once it says that requests
    /// work there; until its first answer only a Seerr of one's own does. Every other server has them: Seerr is connected there.
    pub fn requests_in_settings(&self) -> bool {
        let stored = self.seerr_stored();
        !self.account_at_engine() || self.seerr_engine.said().unwrap_or(stored.is_some())
    }

    /// Whether `access` is the Engine's own session: it is never stored.
    pub(crate) fn seerr_is_engines(&self, access: &SeerrAccess) -> bool {
        lock(&self.seerr_engine.seat)
            .as_ref()
            .is_some_and(|s| s.access == *access)
    }

    /// The Seerr of one's own requests go to although the Engine offers them, while nobody knows whether its session is good.
    pub(crate) fn seerr_unproven(&self) -> Option<SeerrAccess> {
        let own = self.seerr_access()?;
        (self.seerr_engine.said() == Some(true)
            && !self.seerr_is_engines(&own)
            && lock(&self.seerr_engine.good).as_ref() != Some(&own))
        .then_some(own)
    }

    /// Whether the requests side is there: a connection, and not one whose session Seerr refuses. That word is about a stored
    /// session, never about the Engine's own.
    pub(crate) fn requests_connected(&self) -> bool {
        self.seerr_access()
            .is_some_and(|a| self.seerr_is_engines(&a) || !crate::seerr_link::session_refused())
    }

    /// Whether the account `e` lives on a Swiftly Engine, whatever it was signed in as.
    pub(crate) fn lives_at_engine(&self, e: &Entry) -> bool {
        self.seerr_engine.is_engine(e.kind, &e.server)
    }

    /// Whether the account in front has a server to ask: an Engine, or a Jellyfin that has not said yet what it is.
    fn requests_to_ask(&self) -> bool {
        self.account_at_engine()
            || self.active_entry().is_some_and(|e| {
                e.kind == ServerKind::Jellyfin
                    && !lock(&self.seerr_engine.engines).contains_key(&e.server)
            })
    }

    /// A question to the Engine is on its way: the app draws on until it is answered.
    pub(crate) fn requests_asking(&self) -> bool {
        self.seerr_engine.asking.load(Ordering::SeqCst) > 0
    }

    /// Whether the account in front lives on a Swiftly Engine.
    pub(crate) fn account_at_engine(&self) -> bool {
        lock(&self.seerr_engine.seat).is_some()
    }

    /// Whether requests go to the Engine with the account's own token.
    pub(crate) fn seerr_at_engine(&self) -> Option<SeerrAccess> {
        self.seerr_access().filter(|a| self.seerr_is_engines(a))
    }

    /// Asks the Engine of the account in front whether requests are on. `true` when it says so for the first time, or again
    /// after they were off.
    pub(crate) async fn requests_ask(&self) -> bool {
        let Some(account) = self.account() else {
            return false;
        };
        let jellyfin = account.server_kind == ServerKind::Jellyfin;
        if !jellyfin && account.server_kind != ServerKind::Swiftly {
            return false;
        }
        let engines = &self.seerr_engine.engines;
        let known = self.seerr_start.sessions();
        let Ok(client) = self.client_for(&account) else {
            return false;
        };
        let _asking = Asking::new(&self.seerr_engine.asking);
        let system = match client.engine_system().await {
            Ok(system) => system,
            // A Jellyfin does not know the question. Whoever does not get through says nothing, a known Engine neither.
            Err(e @ (ErrorKind::Http { status: 404, .. } | ErrorKind::Decoding(_))) if jellyfin => {
                // A page instead of data may be a gateway's.
                if !matches!(e, ErrorKind::Decoding(_)) {
                    known.note_server(&account.base_url, false);
                }
                lock(engines).entry(account.base_url).or_insert(false);
                return false;
            }
            Err(_) => return false,
        };
        if !system.is_engine() {
            if jellyfin {
                known.note_server(&account.base_url, false);
                lock(engines).entry(account.base_url).or_insert(false);
            }
            return false;
        }
        known.note_server(&account.base_url, true);
        let on = system.requests_on();
        let before = lock(&self.seerr_engine.said).insert(account.base_url.clone(), on);
        if jellyfin && lock(engines).insert(account.base_url, true) != Some(true) {
            // The account takes its seat at the Engine now.
            self.seerr_suffix_renew();
        }
        before != Some(true) && on
    }
}

/// Asks again behind the app, not while a question is on its way.
pub fn refresh(core: &Arc<Core>) {
    let _ = core.seerr_suffix();
    if core.requests_asking() || !core.requests_to_ask() {
        return;
    }
    let mine = Arc::clone(core);
    core.spawn(async move {
        if mine.requests_ask().await {
            // What waited until now: a Seerr an earlier search found gives way to the Engine.
            crate::seerr_start::look(&mine, false);
        }
        crate::seerr_link::LiveSeerr::prove(&mine).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINE: &str = "https://tv.example.de";

    fn entry(kind: ServerKind) -> Entry {
        Entry {
            key: format!("{ENGINE}|1"),
            name: "tester".into(),
            server: ENGINE.into(),
            kind,
            suffix: format!("|{ENGINE}"),
            active: true,
        }
    }

    fn at(kind: ServerKind, said: Option<bool>) -> EngineRequests {
        let e = EngineRequests::default();
        e.follow(Some(&entry(kind)), || Some("t".into()));
        if let Some(on) = said {
            lock(&e.said).insert(ENGINE.into(), on);
        }
        e
    }

    #[test]
    fn the_switch_of_the_engine_decides_and_only_there() {
        let typed = Some(SeerrAccess::new(
            "https://seerr.example.de",
            "connect.sid=a",
            &[],
        ));
        let left = Some(SeerrAccess::new(ENGINE, "connect.sid=b", &[]));
        let own = Some(SeerrAccess::new(ENGINE, "connect.sid=t", &[]));

        let on = at(ServerKind::Swiftly, Some(true));
        assert_eq!(on.choose(None), own, "no address, no second sign-in");
        assert_eq!(on.choose(typed.clone()), typed, "a person's Seerr stays");
        assert_eq!(on.choose(left), own);

        // Refused by its Seerr it steps aside, until it is good again or another session is there.
        let old = typed.clone().unwrap();
        on.heard(&old, false);
        assert_eq!(on.choose(typed.clone()), own);
        let new = Some(SeerrAccess::new(&old.address, "connect.sid=new", &[]));
        assert_eq!(on.choose(new.clone()), new);
        on.heard(&old, true);
        assert_eq!(on.choose(typed.clone()), typed);

        let off = at(ServerKind::Swiftly, Some(false));
        assert_eq!(off.choose(None), None);
        assert_eq!(off.choose(typed.clone()), None);

        // Before the first answer, and at every other server: the stored one, as ever.
        for e in [
            at(ServerKind::Swiftly, None),
            at(ServerKind::Jellyfin, Some(false)),
            at(ServerKind::Plex, Some(false)),
        ] {
            assert_eq!(e.choose(typed.clone()), typed);
            assert_eq!(e.choose(None), None);
            assert_ne!(e.said(), Some(false));
        }
    }
}
