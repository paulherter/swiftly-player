//! What the app does with a title when the device locks, the app leaves the screen, the route changes or the
//! user comes back, as ONE state machine.
//!
//! The Apple shells used to decide this on their own (a Swift twin, a route watcher, a muted frame step read as
//! "playing"). They now only forward events here and do what the answer says. Everything that can start sound by
//! itself goes through [`Gate::reduce`], so one rule set holds on every platform:
//!
//! * Nothing starts by itself while the app is not in front (locked, background): [`Decision::Play`] is only
//!   ever returned while the app is [`AppState::Active`], with one exception, the system's Picture in Picture
//!   window that opens after the app left (it is on screen, so it is allowed).
//! * A pause the APP made when it left (the title was playing) ends on the return only if the app was away no
//!   longer than [`RESUME_LIMIT`], exactly where it stopped: Notification Center or Control Center pulled down can
//!   arrive as a real background, and a jump back there set the film back five seconds at every glance. The jump back
//!   belongs to a pause longer than that limit (`pause_jump_back`), which ends with the user's Play.
//! * What the user paused stays paused. A press ([`Event::UserChose`]) cancels any pending app pause.
//! * Time is a WALL clock in seconds that keeps counting while the device sleeps (`Date` / `SystemTime` /
//!   `System.currentTimeMillis`), never a monotonic one that stands still in sleep.
//!
//! The limit: Apple publishes no number. Apple's own players resume a system-made pause (call, Siri, alarm) only
//! when it was short and treat a long absence as "the user left"; we take the same ten minutes the core already
//! uses for the jump-back after a pause (`pause_jump_back::THRESHOLD`), so "away longer than ten minutes" is one
//! idea everywhere.

use swiftly_playback::pause_jump_back;

/// An app-made pause resumes on the return only within this many seconds (ten minutes).
pub const RESUME_LIMIT: f64 = pause_jump_back::THRESHOLD;

/// Where the app is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppState {
    /// In front and usable.
    #[default]
    Active,
    /// In front but covered for a moment (Notification Center, Control Center, a system alert).
    Inactive,
    /// Not on screen.
    Background,
    /// The device is locked.
    Locked,
}

/// Where the sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    /// The device itself.
    #[default]
    Local,
    /// A TV or speaker over AirPlay (or another remote target).
    AirPlay,
}

/// Whether the app paused the title itself.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Phase {
    /// Nothing is pending.
    #[default]
    Idle,
    /// The app paused a playing title when it left, at wall time `since`; it may resume it on the return.
    AppPaused {
        /// Wall clock seconds when the app paused it.
        since: f64,
    },
}

/// What the shell tells the machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The app is only inactive: nothing is touched.
    Inactive,
    /// The app left the foreground. `playing` is what the CORE says (a muted frame step is not playing);
    /// `kept_alive` is true while Picture in Picture or an external route carries the picture.
    Left {
        /// Locked or background.
        state: AppState,
        /// The core reports the title as running.
        playing: bool,
        /// Picture in Picture or AirPlay keeps it going.
        kept_alive: bool,
        /// Wall clock seconds.
        now: f64,
    },
    /// The app is active again.
    Returned {
        /// Wall clock seconds.
        now: f64,
    },
    /// The system opened Picture in Picture after the app left.
    PictureStarted,
    /// The remote route went away (TV off, out of Wi-Fi) and the title would come back to the device.
    RouteLost {
        /// Wall clock seconds.
        now: f64,
    },
    /// The route changed without a loss (AirPlay taken or given back by the user).
    RouteSet(Route),
    /// The user pressed Play or Pause, or opened another title.
    UserChose,
    /// A timer ran while the app was away (live only: ends an absence longer than [`RESUME_LIMIT`]).
    Tick {
        /// Wall clock seconds.
        now: f64,
    },
}

/// What the shell does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decision {
    /// Nothing.
    Nothing,
    /// Pause now.
    Pause,
    /// Play now; first jump back `jump_back` seconds (0 for none).
    Play {
        /// Seconds to go back before playing.
        jump_back: f64,
    },
    /// Live only: the app was away longer than [`RESUME_LIMIT`] with no Picture in Picture and no audio or
    /// AirPlay route. Stop the channel (the live session closes the stream and frees the tuner).
    Stop,
    /// Live only: back within [`RESUME_LIMIT`]; jump to the live edge and play.
    JumpToLive,
}

/// The machine.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Gate {
    /// Where the app is.
    pub app: AppState,
    /// Where the sound goes.
    pub route: Route,
    /// What the app paused itself.
    pub phase: Phase,
    /// The title is a live channel: a long absence stops it and a short one jumps to the live edge.
    pub live: bool,
}

impl Gate {
    /// A machine for a title that starts in the foreground on the device.
    pub fn new() -> Self {
        Self::default()
    }

    /// A machine for a live channel.
    pub fn live() -> Self {
        Self {
            live: true,
            ..Self::default()
        }
    }

    /// Whether the app made a pause that the return may end.
    pub fn app_paused(&self) -> bool {
        matches!(self.phase, Phase::AppPaused { .. })
    }

    /// The only place that decides.
    pub fn reduce(&mut self, event: Event) -> Decision {
        match event {
            Event::Inactive => {
                self.app = AppState::Inactive;
                Decision::Nothing
            }
            Event::Left {
                state,
                playing,
                kept_alive,
                now,
            } => {
                self.app = if state == AppState::Locked {
                    AppState::Locked
                } else {
                    AppState::Background
                };
                if self.phase == Phase::Idle && playing && !kept_alive {
                    self.phase = Phase::AppPaused { since: now };
                    Decision::Pause
                } else {
                    Decision::Nothing
                }
            }
            Event::Returned { now } => {
                self.app = AppState::Active;
                match std::mem::take(&mut self.phase) {
                    Phase::AppPaused { since } if self.live && now - since <= RESUME_LIMIT => {
                        Decision::JumpToLive
                    }
                    Phase::AppPaused { .. } if self.live => Decision::Stop,
                    Phase::AppPaused { since } if now - since <= RESUME_LIMIT => {
                        Decision::Play { jump_back: 0.0 }
                    }
                    _ => Decision::Nothing,
                }
            }
            Event::PictureStarted => match std::mem::take(&mut self.phase) {
                // The window is on screen, so playing there is allowed; the app was away for moments only.
                Phase::AppPaused { .. } if self.app != AppState::Locked => {
                    Decision::Play { jump_back: 0.0 }
                }
                other => {
                    self.phase = other;
                    Decision::Nothing
                }
            },
            Event::RouteLost { .. } => {
                self.route = Route::Local;
                if self.app == AppState::Active {
                    Decision::Play { jump_back: 0.0 }
                } else {
                    // Nobody is looking at the phone: it stays paused, and nothing waits to resume later.
                    self.phase = Phase::Idle;
                    Decision::Nothing
                }
            }
            Event::RouteSet(route) => {
                self.route = route;
                Decision::Nothing
            }
            Event::UserChose => {
                self.phase = Phase::Idle;
                Decision::Nothing
            }
            Event::Tick { now } => match self.phase {
                Phase::AppPaused { since } if self.live && now - since > RESUME_LIMIT => {
                    self.phase = Phase::Idle;
                    Decision::Stop
                }
                _ => Decision::Nothing,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(playing: bool, now: f64) -> Event {
        Event::Left {
            state: AppState::Locked,
            playing,
            kept_alive: false,
            now,
        }
    }

    #[test]
    fn a_short_lock_resumes_where_it_stopped() {
        let mut g = Gate::new();
        assert_eq!(g.reduce(left(true, 100.0)), Decision::Pause);
        assert_eq!(
            g.reduce(Event::Returned { now: 160.0 }),
            Decision::Play { jump_back: 0.0 }
        );
    }

    #[test]
    fn a_long_lock_stays_paused() {
        let mut g = Gate::new();
        assert_eq!(g.reduce(left(true, 100.0)), Decision::Pause);
        assert_eq!(
            g.reduce(Event::Returned {
                now: 100.0 + 9.0 * 3600.0
            }),
            Decision::Nothing
        );
        assert_eq!(g.phase, Phase::Idle);
    }

    #[test]
    fn a_paused_title_is_not_touched() {
        let mut g = Gate::new();
        assert_eq!(g.reduce(left(false, 100.0)), Decision::Nothing);
        assert_eq!(g.reduce(Event::Returned { now: 110.0 }), Decision::Nothing);
    }

    #[test]
    fn route_lost_while_locked_stays_paused_and_active_plays() {
        let mut g = Gate::new();
        g.reduce(Event::RouteSet(Route::AirPlay));
        g.reduce(left(false, 100.0));
        assert_eq!(
            g.reduce(Event::RouteLost { now: 1300.0 }),
            Decision::Nothing
        );
        assert_eq!(g.reduce(Event::Returned { now: 1400.0 }), Decision::Nothing);
        assert_eq!(
            g.reduce(Event::RouteLost { now: 1500.0 }),
            Decision::Play { jump_back: 0.0 }
        );
    }

    #[test]
    fn a_press_cancels_the_pending_resume() {
        let mut g = Gate::new();
        g.reduce(left(true, 100.0));
        g.reduce(Event::UserChose);
        assert_eq!(g.reduce(Event::Returned { now: 120.0 }), Decision::Nothing);
    }

    #[test]
    fn picture_in_picture_after_leaving_plays_unless_locked() {
        let mut g = Gate::new();
        g.reduce(Event::Left {
            state: AppState::Background,
            playing: true,
            kept_alive: false,
            now: 1.0,
        });
        assert_eq!(
            g.reduce(Event::PictureStarted),
            Decision::Play { jump_back: 0.0 }
        );
        let mut g = Gate::new();
        g.reduce(left(true, 1.0));
        assert_eq!(g.reduce(Event::PictureStarted), Decision::Nothing);
    }
}
