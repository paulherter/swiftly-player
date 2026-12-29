//! When a loaded page reads itself again because the server said something changed.
//!
//! The first message loads at once. What comes in the seconds after it (a season marked watched, "watched" switched off and on
//! again, a scan that adds forty films) loads once more when the pause is over, so the last message is never lost and a stream
//! of them loads every [`PAUSE`] seconds, not once per message. A load that still runs is not cut off by a message: the page
//! loads again when it is done. Used by every view model that listens to the cache.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use swiftly_cache::Scope;
use swiftly_plex::Sleep;

use crate::host::{Clock, Host, Spawner};

/// Which load the answer on the page came from. Loads are numbered as they start; on a slow server an older one can answer
/// last, and then it must not put the old state back. It does count while no later one has answered: with the server
/// talking all the time the page would otherwise never show anything.
#[derive(Default)]
pub(crate) struct Answered(u64);

impl Answered {
    /// A later load than this one has answered already.
    pub(crate) fn after(&self, load: u64) -> bool {
        self.0 > load
    }

    /// The answer of this load stands on the page now.
    pub(crate) fn by(&mut self, load: u64) {
        self.0 = self.0.max(load);
    }
}

/// The least time between two loads of one page, in seconds.
const PAUSE: f64 = 3.0;
/// How soon a page that was still loading is asked again, in seconds.
const BUSY: f64 = 1.0;

struct State {
    /// When a message last loaded the page.
    last: f64,
    /// Whose message waits for the next load.
    waiting: Option<Scope>,
    /// A timer runs; there is never more than one.
    timer: bool,
}

/// The pause of one page. A timer that still runs when the page closes finds it gone and does nothing.
pub(crate) struct ReloadPause {
    clock: Arc<dyn Clock>,
    spawner: Arc<dyn Spawner>,
    sleep: Sleep,
    state: Mutex<State>,
    load: Box<dyn Fn(&Scope) -> bool + Send + Sync>,
}

impl ReloadPause {
    /// `load` gets the account the message was for. It answers `false` when the page still loads, then it is asked again; a
    /// page that is gone or shows another account by now does nothing and answers `true`.
    pub(crate) fn new(
        host: &Host,
        load: impl Fn(&Scope) -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        Self::with_timer(host, crate::timer::sleep(), load)
    }

    fn with_timer(
        host: &Host,
        sleep: Sleep,
        load: impl Fn(&Scope) -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            clock: Arc::clone(&host.clock),
            spawner: Arc::clone(&host.spawner),
            sleep,
            state: Mutex::new(State {
                last: f64::NEG_INFINITY,
                waiting: None,
                timer: false,
            }),
            load: Box::new(load),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The server said something about `scope`, the account the page shows now.
    pub(crate) fn heard(self: &Arc<Self>, scope: &Scope) {
        let now = self.clock.now();
        let mut state = self.state();
        // A clock that was set back must not hold the page for longer than the pause.
        let left = (state.last + PAUSE - now).min(PAUSE);
        if left > 0.0 {
            self.wait(state, scope.clone(), left);
            return;
        }
        state.last = now;
        state.waiting = None;
        drop(state);
        self.load_or_wait(scope);
    }

    /// The page loads for another reason: that answers a message that waited, and the pause begins anew.
    pub(crate) fn loaded(&self) {
        let now = self.clock.now();
        let mut state = self.state();
        state.last = now;
        state.waiting = None;
    }

    fn load_or_wait(self: &Arc<Self>, scope: &Scope) {
        if !(self.load)(scope) {
            self.wait(self.state(), scope.clone(), BUSY);
        }
    }

    /// Keeps the message; the newest account wins, a timer that runs already serves both.
    fn wait(self: &Arc<Self>, mut state: MutexGuard<'_, State>, scope: Scope, seconds: f64) {
        state.waiting = Some(scope);
        if std::mem::replace(&mut state.timer, true) {
            return;
        }
        drop(state);
        let rest = (self.sleep)(Duration::from_secs_f64(seconds));
        let own = Arc::clone(self);
        self.spawner.spawn(Box::pin(async move {
            rest.await;
            own.time_is_up();
        }));
    }

    fn time_is_up(self: &Arc<Self>) {
        let now = self.clock.now();
        let mut state = self.state();
        state.timer = false;
        let Some(scope) = state.waiting.take() else {
            return;
        };
        state.last = now;
        drop(state);
        self.load_or_wait(&scope);
    }
}

#[cfg(test)]
#[path = "reload_pause_tests.rs"]
mod tests;
