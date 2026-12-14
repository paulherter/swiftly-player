//! The app lifecycle decision for the shells (`swiftly_vm::lifecycle_gate`): the shell forwards events (locked,
//! background, active, route lost, a press) and does what the answer says. No rule lives in the shell.

use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use swiftly_vm::lifecycle_gate::{AppState, Decision, Event, Gate, Route};

/// What the shell does.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum LifecycleDecision {
    /// Nothing.
    Nothing,
    /// Pause now.
    Pause,
    /// Play now, first `jump_back` seconds back.
    Play {
        /// Seconds to go back before playing (0 for none).
        jump_back: f64,
    },
    /// Live channel away longer than the limit: stop it and free the tuner.
    Stop,
    /// Live channel back in time: jump to the live edge and play.
    JumpToLive,
}

impl From<Decision> for LifecycleDecision {
    fn from(d: Decision) -> Self {
        match d {
            Decision::Nothing => Self::Nothing,
            Decision::Pause => Self::Pause,
            Decision::Play { jump_back } => Self::Play { jump_back },
            Decision::Stop => Self::Stop,
            Decision::JumpToLive => Self::JumpToLive,
        }
    }
}

/// Seconds on a WALL clock (counts device sleep). The shells pass this as `now` to every call below.
#[uniffi::export]
pub fn lifecycle_wall_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// What a lost remote route does when it happens right now: plays on the device only if the app is in front.
#[uniffi::export]
pub fn lifecycle_route_lost(app_active: bool) -> LifecycleDecision {
    let mut gate = Gate::new();
    gate.app = if app_active {
        AppState::Active
    } else {
        AppState::Background
    };
    gate.reduce(Event::RouteLost {
        now: lifecycle_wall_now(),
    })
    .into()
}

/// The lifecycle state of one player.
#[derive(uniffi::Object)]
pub struct AppLifecycle {
    gate: Mutex<Gate>,
}

#[uniffi::export]
impl AppLifecycle {
    /// A machine for a title that starts in front on the device.
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self {
            gate: Mutex::new(Gate::new()),
        }
    }

    /// Only inactive (Notification Center, an alert): nothing is touched.
    pub fn became_inactive(&self) -> LifecycleDecision {
        self.run(Event::Inactive)
    }

    /// The app entered the background. `playing` is the core's report, `locked` whether the device is locked, `kept_alive` Picture
    /// in Picture or AirPlay.
    pub fn entered_background(
        &self,
        playing: bool,
        locked: bool,
        kept_alive: bool,
        now: f64,
    ) -> LifecycleDecision {
        let state = if locked {
            AppState::Locked
        } else {
            AppState::Background
        };
        self.run(Event::Left {
            state,
            playing,
            kept_alive,
            now,
        })
    }

    /// The app is active again.
    pub fn returned(&self, now: f64) -> LifecycleDecision {
        self.run(Event::Returned { now })
    }

    /// Picture in Picture opened after the app left.
    pub fn picture_started(&self) -> LifecycleDecision {
        self.run(Event::PictureStarted)
    }

    /// The remote route went away.
    pub fn route_lost(&self, now: f64) -> LifecycleDecision {
        self.run(Event::RouteLost { now })
    }

    /// The user moved the sound to a remote route (true) or back (false) on purpose.
    pub fn route_set(&self, remote: bool) {
        let _ = self.run(Event::RouteSet(if remote {
            Route::AirPlay
        } else {
            Route::Local
        }));
    }

    /// The user pressed Play or Pause, or opened another title.
    pub fn user_chose(&self) {
        let _ = self.run(Event::UserChose);
    }

    /// Whether the app paused the title itself and the return may end it.
    pub fn app_paused(&self) -> bool {
        self.gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .app_paused()
    }
}

impl Default for AppLifecycle {
    fn default() -> Self {
        Self::new()
    }
}

impl AppLifecycle {
    fn run(&self, event: Event) -> LifecycleDecision {
        self.gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reduce(event)
            .into()
    }
}
