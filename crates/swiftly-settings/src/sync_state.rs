//! The state of the settings sync of one account as ONE enum (replaces loose flags like "running" + "failed").
//! Every transition lives in [`reduce`]; impossible combinations (running and failed) do not exist by construction.
//! The UI of each state is the footer under "Auf allen Geräten gleich".

/// Seconds since 1970.
pub type Seconds = f64;

/// Why the sync cannot run at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The server refused to save (read-only user): "Dein Konto darf auf dem Server nichts speichern."
    ReadOnlyUser,
    /// The server cannot hold the settings (Emby that answers 404/405): "Server kann nicht abgleichen".
    NoCapability,
    /// The cloud of the device is switched off: "iCloud ist aus. ..."
    CloudOff,
    /// This device has no cloud (Plex on Windows/Linux): the row is hidden.
    NoCloud,
}

/// What went wrong in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// The server did not answer.
    Net,
    /// The server answered "not allowed" to the write.
    ReadOnly,
}

/// Where the sync of the active account is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SyncState {
    /// The switch is off: the settings stay on this device.
    Off,
    /// A run is on its way; `failures` counts the runs that failed in a row before it.
    Running {
        /// When the run started.
        since: Seconds,
        /// Failed runs in a row.
        failures: u32,
    },
    /// In sync; `last` is when a run last finished.
    Idle {
        /// When the last run finished.
        last: Option<Seconds>,
    },
    /// The last run failed; edits are kept, the next try is at `retry_at`.
    Failed {
        /// Failed runs in a row.
        failures: u32,
        /// Earliest time of the next automatic try.
        retry_at: Seconds,
    },
    /// The sync cannot run here.
    Unavailable {
        /// Why.
        why: Why,
    },
}

/// What happens to the sync.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SyncEvent {
    /// The user switched sync on.
    SwitchOn {
        /// Now.
        now: Seconds,
    },
    /// The user switched sync off (stops a run).
    SwitchOff,
    /// The clock ticks (periodic check).
    Tick {
        /// Now.
        now: Seconds,
    },
    /// A synced value changed on this device.
    LocalChange {
        /// Now.
        now: Seconds,
    },
    /// The app came to the front.
    Foreground {
        /// Now.
        now: Seconds,
    },
    /// The user pressed "Nochmal".
    Retry {
        /// Now.
        now: Seconds,
    },
    /// The server's (or cloud's) values were taken.
    Pulled {
        /// Now.
        now: Seconds,
        /// It was the first pull on this device (a toast tells it).
        first_on_device: bool,
    },
    /// The device's values were written.
    Pushed {
        /// Now.
        now: Seconds,
    },
    /// Both sides agree.
    Agreed {
        /// Now.
        now: Seconds,
    },
    /// The run failed.
    Failed {
        /// Now.
        now: Seconds,
        /// How.
        fail: Fail,
    },
    /// The server's ability to hold the settings is known.
    Capability {
        /// It can.
        available: bool,
        /// The switch is on (as stored).
        stored_on: bool,
        /// The last run (as stored).
        last: Option<Seconds>,
    },
    /// The device's cloud turned on or off.
    Cloud {
        /// How it is now.
        now_state: CloudAvailability,
        /// The switch is on (as stored).
        stored_on: bool,
        /// The last run (as stored).
        last: Option<Seconds>,
    },
    /// Another account became the active one.
    AccountSwitched {
        /// The switch of that account is on.
        stored_on: bool,
        /// Its last run.
        last: Option<Seconds>,
    },
}

/// The state of a device's cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudAvailability {
    /// Usable.
    On,
    /// Switched off by the user.
    Off,
    /// This device has none.
    NoCloud,
}

/// What the shell does besides drawing the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Nothing.
    None,
    /// Show "Einstellungen von deinem Server geholt".
    ToastFromServer,
}

/// Seconds until the next try after `failures` failed runs in a row: 1, 2, 4, 8, then 15 at most.
#[must_use]
pub fn backoff(failures: u32) -> Seconds {
    match failures {
        0 | 1 => 1.0,
        2 => 2.0,
        3 => 4.0,
        4 => 8.0,
        _ => 15.0,
    }
}

fn failures_of(state: SyncState) -> u32 {
    match state {
        SyncState::Running { failures, .. } | SyncState::Failed { failures, .. } => failures,
        _ => 0,
    }
}

fn stored(stored_on: bool, last: Option<Seconds>) -> SyncState {
    if stored_on {
        SyncState::Idle { last }
    } else {
        SyncState::Off
    }
}

/// The one place where the state changes.
#[must_use]
pub fn reduce(state: SyncState, event: SyncEvent) -> (SyncState, Effect) {
    use SyncEvent as E;
    use SyncState as S;
    let same = (state, Effect::None);
    match event {
        E::SwitchOff => (
            match state {
                S::Unavailable { .. } => state,
                _ => S::Off,
            },
            Effect::None,
        ),
        E::AccountSwitched { stored_on, last } => (stored(stored_on, last), Effect::None),
        E::Capability {
            available,
            stored_on,
            last,
        } => (
            if available {
                match state {
                    S::Unavailable { .. } => stored(stored_on, last),
                    _ => state,
                }
            } else {
                S::Unavailable {
                    why: Why::NoCapability,
                }
            },
            Effect::None,
        ),
        E::Cloud {
            now_state,
            stored_on,
            last,
        } => (
            match now_state {
                CloudAvailability::On => match state {
                    S::Unavailable {
                        why: Why::CloudOff | Why::NoCloud,
                    } => stored(stored_on, last),
                    _ => state,
                },
                CloudAvailability::Off => S::Unavailable { why: Why::CloudOff },
                CloudAvailability::NoCloud => S::Unavailable { why: Why::NoCloud },
            },
            Effect::None,
        ),
        E::SwitchOn { now } => match state {
            S::Off => (
                S::Running {
                    since: now,
                    failures: 0,
                },
                Effect::None,
            ),
            _ => same,
        },
        E::LocalChange { now } | E::Foreground { now } | E::Retry { now } => match state {
            S::Idle { .. } | S::Failed { .. } => (
                S::Running {
                    since: now,
                    failures: failures_of(state),
                },
                Effect::None,
            ),
            _ => same,
        },
        E::Tick { now } => match state {
            S::Idle { .. } => (
                S::Running {
                    since: now,
                    failures: 0,
                },
                Effect::None,
            ),
            S::Failed { failures, retry_at } if now >= retry_at => (
                S::Running {
                    since: now,
                    failures,
                },
                Effect::None,
            ),
            _ => same,
        },
        E::Pulled {
            now,
            first_on_device,
        } => match state {
            S::Running { .. } => (
                S::Idle { last: Some(now) },
                if first_on_device {
                    Effect::ToastFromServer
                } else {
                    Effect::None
                },
            ),
            _ => same,
        },
        E::Pushed { now } | E::Agreed { now } => match state {
            S::Running { .. } => (S::Idle { last: Some(now) }, Effect::None),
            _ => same,
        },
        E::Failed { now, fail } => match (state, fail) {
            (S::Running { .. }, Fail::ReadOnly) => (
                S::Unavailable {
                    why: Why::ReadOnlyUser,
                },
                Effect::None,
            ),
            (S::Running { failures, .. }, Fail::Net) => {
                let failures = failures + 1;
                (
                    S::Failed {
                        failures,
                        retry_at: now + backoff(failures),
                    },
                    Effect::None,
                )
            }
            _ => same,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_state() -> Vec<SyncState> {
        vec![
            SyncState::Off,
            SyncState::Running {
                since: 1.0,
                failures: 0,
            },
            SyncState::Idle { last: None },
            SyncState::Idle { last: Some(5.0) },
            SyncState::Failed {
                failures: 2,
                retry_at: 10.0,
            },
            SyncState::Unavailable {
                why: Why::ReadOnlyUser,
            },
            SyncState::Unavailable {
                why: Why::NoCapability,
            },
            SyncState::Unavailable { why: Why::CloudOff },
            SyncState::Unavailable { why: Why::NoCloud },
        ]
    }

    fn every_event() -> Vec<SyncEvent> {
        let now = 20.0;
        vec![
            SyncEvent::SwitchOn { now },
            SyncEvent::SwitchOff,
            SyncEvent::Tick { now },
            SyncEvent::LocalChange { now },
            SyncEvent::Foreground { now },
            SyncEvent::Retry { now },
            SyncEvent::Pulled {
                now,
                first_on_device: true,
            },
            SyncEvent::Pulled {
                now,
                first_on_device: false,
            },
            SyncEvent::Pushed { now },
            SyncEvent::Agreed { now },
            SyncEvent::Failed {
                now,
                fail: Fail::Net,
            },
            SyncEvent::Failed {
                now,
                fail: Fail::ReadOnly,
            },
            SyncEvent::Capability {
                available: true,
                stored_on: true,
                last: None,
            },
            SyncEvent::Capability {
                available: false,
                stored_on: true,
                last: None,
            },
            SyncEvent::Cloud {
                now_state: CloudAvailability::On,
                stored_on: true,
                last: None,
            },
            SyncEvent::Cloud {
                now_state: CloudAvailability::Off,
                stored_on: true,
                last: None,
            },
            SyncEvent::Cloud {
                now_state: CloudAvailability::NoCloud,
                stored_on: true,
                last: None,
            },
            SyncEvent::AccountSwitched {
                stored_on: true,
                last: Some(3.0),
            },
            SyncEvent::AccountSwitched {
                stored_on: false,
                last: None,
            },
        ]
    }

    #[test]
    fn transition_table() {
        // Every (state, event) pair is defined and never panics; a toast only ever comes with a first pull.
        for s in every_state() {
            for e in every_event() {
                let (next, effect) = reduce(s, e);
                if effect == Effect::ToastFromServer {
                    assert!(matches!(s, SyncState::Running { .. }), "{s:?} {e:?}");
                    assert!(
                        matches!(
                            e,
                            SyncEvent::Pulled {
                                first_on_device: true,
                                ..
                            }
                        ),
                        "{s:?} {e:?}"
                    );
                }
                // Only a started run is ever left by an answer.
                if matches!(
                    e,
                    SyncEvent::Pulled { .. }
                        | SyncEvent::Pushed { .. }
                        | SyncEvent::Agreed { .. }
                        | SyncEvent::Failed { .. }
                ) && !matches!(s, SyncState::Running { .. })
                {
                    assert_eq!(next, s, "a stale answer changed {s:?} by {e:?}");
                }
            }
        }
    }

    fn step(s: SyncState, e: SyncEvent) -> SyncState {
        reduce(s, e).0
    }

    #[test]
    fn the_rows_of_the_plan() {
        use SyncEvent as E;
        use SyncState as S;
        let run = |since| S::Running { since, failures: 0 };
        assert_eq!(step(S::Off, E::SwitchOn { now: 1.0 }), run(1.0));
        assert_eq!(step(S::Off, E::SwitchOff), S::Off);
        assert_eq!(step(S::Off, E::Tick { now: 1.0 }), S::Off);
        for e in [
            E::Tick { now: 2.0 },
            E::LocalChange { now: 2.0 },
            E::Foreground { now: 2.0 },
        ] {
            assert_eq!(step(S::Idle { last: Some(1.0) }, e), run(2.0));
        }
        assert_eq!(
            reduce(
                run(1.0),
                E::Pulled {
                    now: 3.0,
                    first_on_device: true
                }
            ),
            (S::Idle { last: Some(3.0) }, Effect::ToastFromServer)
        );
        assert_eq!(
            step(run(1.0), E::Pushed { now: 4.0 }),
            S::Idle { last: Some(4.0) }
        );
        assert_eq!(
            step(
                run(1.0),
                E::Failed {
                    now: 5.0,
                    fail: Fail::Net
                }
            ),
            S::Failed {
                failures: 1,
                retry_at: 6.0
            }
        );
        assert_eq!(
            step(
                run(1.0),
                E::Failed {
                    now: 5.0,
                    fail: Fail::ReadOnly
                }
            ),
            S::Unavailable {
                why: Why::ReadOnlyUser
            }
        );
        // Back from unavailable, as stored.
        let why = S::Unavailable {
            why: Why::NoCapability,
        };
        assert_eq!(
            step(
                why,
                E::Capability {
                    available: true,
                    stored_on: false,
                    last: None
                }
            ),
            S::Off
        );
        assert_eq!(
            step(
                why,
                E::Capability {
                    available: true,
                    stored_on: true,
                    last: Some(2.0)
                }
            ),
            S::Idle { last: Some(2.0) }
        );
        // The account switch.
        assert_eq!(
            step(
                run(1.0),
                E::AccountSwitched {
                    stored_on: true,
                    last: None
                }
            ),
            S::Idle { last: None }
        );
    }

    #[test]
    fn the_switch_off_stops_the_run() {
        let running = SyncState::Running {
            since: 1.0,
            failures: 0,
        };
        let off = step(running, SyncEvent::SwitchOff);
        assert_eq!(off, SyncState::Off);
        // The answer of the stopped run changes nothing.
        assert_eq!(step(off, SyncEvent::Pushed { now: 2.0 }), SyncState::Off);
        assert_eq!(
            step(
                off,
                SyncEvent::Pulled {
                    now: 2.0,
                    first_on_device: true
                }
            ),
            SyncState::Off
        );
    }

    #[test]
    fn failures_back_off_1_2_4_8_15_15_and_edits_retry_at_once() {
        let mut s = SyncState::Running {
            since: 0.0,
            failures: 0,
        };
        let mut waits = Vec::new();
        let mut now = 0.0;
        for _ in 0..6 {
            s = step(
                s,
                SyncEvent::Failed {
                    now,
                    fail: Fail::Net,
                },
            );
            let SyncState::Failed { retry_at, .. } = s else {
                panic!("{s:?}")
            };
            waits.push(retry_at - now);
            // A tick before the time does nothing; at the time it starts a run that keeps the count.
            assert_eq!(step(s, SyncEvent::Tick { now: now + 0.5 }), s);
            now = retry_at;
            s = step(s, SyncEvent::Tick { now });
            assert!(matches!(s, SyncState::Running { .. }));
        }
        assert_eq!(waits, [1.0, 2.0, 4.0, 8.0, 15.0, 15.0]);
        // A local change (or "Nochmal") does not wait for the time.
        let failed = SyncState::Failed {
            failures: 3,
            retry_at: 999.0,
        };
        assert!(matches!(
            step(failed, SyncEvent::LocalChange { now: 1.0 }),
            SyncState::Running { failures: 3, .. }
        ));
        assert!(matches!(
            step(failed, SyncEvent::Retry { now: 1.0 }),
            SyncState::Running { .. }
        ));
    }

    #[test]
    fn a_read_only_user_lands_in_unavailable_not_failed() {
        let (s, _) = reduce(
            SyncState::Running {
                since: 0.0,
                failures: 2,
            },
            SyncEvent::Failed {
                now: 1.0,
                fail: Fail::ReadOnly,
            },
        );
        assert_eq!(
            s,
            SyncState::Unavailable {
                why: Why::ReadOnlyUser
            }
        );
        // No automatic retry loop from there.
        assert_eq!(step(s, SyncEvent::Tick { now: 1000.0 }), s);
        assert_eq!(step(s, SyncEvent::LocalChange { now: 1000.0 }), s);
    }
}
