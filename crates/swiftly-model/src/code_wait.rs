//! `CodeWait` (CORE-PLAN 3.4): waiting for a code to be approved elsewhere, as one pure machine.
//!
//! Used by Jellyfin Quick Connect and the Plex PIN poll (and the sign-in flow's code steps). The
//! clock is passed in (seconds on any steady clock), so tests never sleep. One poll is in flight
//! at a time; every poll has a ticket, and an answer with an old ticket, or after a cancel, is
//! dropped.
//!
//! Timing: a healthy poll repeats every `poll_s`; a network error doubles the wait
//! (1, 2, 4, 8, then 15 s, never below `poll_s`); a 429 waits for its `Retry-After`; the fifth
//! failure in a row ends the wait ([`FAILURES_ALLOWED`]); a code that reaches its expiry asks for
//! a new one, at most once a minute.

/// Failures in a row that end the wait (`PlexRun.poll`, `POLL_FAILURES_ALLOWED`).
pub const FAILURES_ALLOWED: u8 = 5;

/// The longest wait after a network error, in seconds.
pub const BACKOFF_MAX_S: u8 = 15;

/// At least this long between two asks for a new code, in seconds.
pub const NEW_CODE_EVERY_S: f64 = 60.0;

/// The wait after the `failures`-th failure in a row: 1, 2, 4, 8, 15, 15 ...
pub fn backoff_after(failures: u8) -> u8 {
    let doubled = 1u32 << u32::from(failures.saturating_sub(1)).min(7);
    doubled.min(u32::from(BACKOFF_MAX_S)) as u8
}

/// Where the wait stands.
#[derive(Debug, Clone, PartialEq)]
pub enum WaitState {
    /// No code yet.
    Fresh,
    /// A code is out and waits for its approval.
    Waiting {
        /// The code to show.
        code: String,
        /// When it runs out.
        expires_at: f64,
        /// The earliest time of the next poll.
        next_poll_at: f64,
        /// Failed polls in a row.
        failures: u8,
        /// The wait the last failure asked for (1 when healthy).
        backoff_s: u8,
    },
    /// Approved elsewhere.
    Approved,
    /// The code ran out (on the clock, or the server says it is gone).
    Expired,
    /// Too many failures in a row.
    GaveUp,
    /// Stopped by the user; late answers are ignored.
    Cancelled,
}

/// What the server said to one poll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PollAnswer {
    /// Not approved yet.
    Pending,
    /// Approved.
    Approved,
    /// The server says the code is gone.
    Gone,
    /// The request failed (network, server error).
    Net,
    /// 429: ask again after this many seconds.
    RateLimited {
        /// The `Retry-After` seconds.
        retry_after: f64,
    },
}

/// Input of the machine.
#[derive(Debug, Clone, PartialEq)]
pub enum CodeEvent {
    /// A code arrived (the first one, or a new one).
    Started {
        /// The code.
        code: String,
        /// The time now.
        now: f64,
        /// When the code runs out.
        expires_at: f64,
    },
    /// The clock moved.
    Tick {
        /// The time now.
        now: f64,
    },
    /// Poll now, even if the beat is not due (the caller runs its own loop); needs no poll in flight.
    PollNow {
        /// The time now.
        now: f64,
    },
    /// The answer to the poll with this ticket.
    Answer {
        /// Which poll.
        ticket: u32,
        /// The time now.
        now: f64,
        /// What came back.
        answer: PollAnswer,
    },
    /// The user left.
    Cancel,
}

/// What the host does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeEffect {
    /// Ask the server; answer with [`CodeEvent::Answer`] and this ticket.
    Poll {
        /// The ticket of this poll.
        ticket: u32,
    },
    /// Ask for a new code.
    NewCode,
}

/// The machine.
#[derive(Debug, Clone)]
pub struct CodeWait {
    state: WaitState,
    poll_s: f64,
    ticket: u32,
    in_flight: bool,
    last_new_code: Option<f64>,
}

impl CodeWait {
    /// A fresh wait that polls every `poll_s` seconds while healthy.
    pub fn new(poll_s: f64) -> Self {
        Self {
            state: WaitState::Fresh,
            poll_s,
            ticket: 0,
            in_flight: false,
            last_new_code: None,
        }
    }

    /// The state.
    pub fn state(&self) -> &WaitState {
        &self.state
    }

    /// Is a code out and waiting?
    pub fn is_waiting(&self) -> bool {
        matches!(self.state, WaitState::Waiting { .. })
    }

    /// The code on show, while waiting.
    pub fn code(&self) -> Option<&str> {
        match &self.state {
            WaitState::Waiting { code, .. } => Some(code),
            _ => None,
        }
    }

    /// Seconds left for the ring, rounded up ("0:01" shows until the expiry has really passed).
    pub fn seconds_left(&self, now: f64) -> i64 {
        match &self.state {
            WaitState::Waiting { expires_at, .. } => {
                let d = expires_at - now;
                if d <= 0.0 { 0 } else { d.ceil() as i64 }
            }
            _ => 0,
        }
    }

    /// The one place that moves the machine.
    pub fn reduce(&mut self, event: CodeEvent) -> Option<CodeEffect> {
        match event {
            CodeEvent::Started {
                code,
                now,
                expires_at,
            } => {
                self.ticket = self.ticket.wrapping_add(1);
                self.in_flight = false;
                self.state = WaitState::Waiting {
                    code,
                    expires_at,
                    next_poll_at: now + self.poll_s,
                    failures: 0,
                    backoff_s: 1,
                };
                None
            }
            CodeEvent::Tick { now } => {
                if let Some(effect) = self.expire_if_due(now) {
                    return effect;
                }
                match &self.state {
                    WaitState::Waiting { next_poll_at, .. }
                        if now >= *next_poll_at && !self.in_flight =>
                    {
                        Some(self.issue(now))
                    }
                    _ => None,
                }
            }
            CodeEvent::PollNow { now } => {
                if let Some(effect) = self.expire_if_due(now) {
                    return effect;
                }
                if self.is_waiting() && !self.in_flight {
                    Some(self.issue(now))
                } else {
                    None
                }
            }
            CodeEvent::Answer {
                ticket,
                now,
                answer,
            } => {
                if ticket != self.ticket || !self.in_flight || !self.is_waiting() {
                    return None;
                }
                self.in_flight = false;
                self.answered(now, answer)
            }
            CodeEvent::Cancel => {
                self.in_flight = false;
                self.state = WaitState::Cancelled;
                None
            }
        }
    }

    /// `Some(effect)` when the clock ended the wait.
    fn expire_if_due(&mut self, now: f64) -> Option<Option<CodeEffect>> {
        let WaitState::Waiting { expires_at, .. } = &self.state else {
            return None;
        };
        if now < *expires_at {
            return None;
        }
        Some(self.expired(now))
    }

    fn expired(&mut self, now: f64) -> Option<CodeEffect> {
        self.state = WaitState::Expired;
        self.in_flight = false;
        let allowed = self
            .last_new_code
            .is_none_or(|at| now - at >= NEW_CODE_EVERY_S);
        if allowed {
            self.last_new_code = Some(now);
            Some(CodeEffect::NewCode)
        } else {
            None
        }
    }

    fn issue(&mut self, now: f64) -> CodeEffect {
        self.ticket = self.ticket.wrapping_add(1);
        self.in_flight = true;
        if let WaitState::Waiting { next_poll_at, .. } = &mut self.state {
            *next_poll_at = now + self.poll_s;
        }
        CodeEffect::Poll {
            ticket: self.ticket,
        }
    }

    fn answered(&mut self, now: f64, answer: PollAnswer) -> Option<CodeEffect> {
        let poll_s = self.poll_s;
        let WaitState::Waiting {
            next_poll_at,
            failures,
            backoff_s,
            expires_at,
            ..
        } = &mut self.state
        else {
            return None;
        };
        match answer {
            PollAnswer::Pending => {
                *failures = 0;
                *backoff_s = 1;
                None
            }
            PollAnswer::Approved => {
                self.state = WaitState::Approved;
                None
            }
            PollAnswer::Gone => self.expired(now),
            PollAnswer::Net => {
                *failures += 1;
                if *failures >= FAILURES_ALLOWED {
                    self.state = WaitState::GaveUp;
                } else {
                    *backoff_s = backoff_after(*failures);
                    let backed_off = now + poll_s.max(f64::from(*backoff_s));
                    // A back-off that would sleep past the code's expiry is dropped: the beat asks
                    // once more before the deadline, so one failed poll never costs the approval.
                    *next_poll_at = if backed_off >= *expires_at {
                        now + poll_s
                    } else {
                        backed_off
                    };
                }
                None
            }
            PollAnswer::RateLimited { retry_after } => {
                *next_poll_at = now + retry_after.max(0.0);
                None
            }
        }
    }
}
