//! The live player's session machine: tune, zap, retune, close (plan 4.2).
//!
//! One phase enum plus a settled record, one `reduce`, effects returned as data, no I/O. This
//! machine is the only closer of live streams: every handle it is given gets exactly one `Close`
//! effect, and an `Open` effect is only emitted once every known older stream has reported
//! `Closed` (so an open never overlaps a close on one tuner). The host supplies the clock and a fresh generation with every call ([`Ctx`]).
//!
//! Visibility, backgrounding, PiP, AirPlay and background audio never close anything (rule 13);
//! `Visible` and `Background` events exist so the host can forward them, and they are always ignored.

use std::collections::VecDeque;

use crate::model::{ChannelId, CloseRef, LiveLostCause, LiveStreamHandle, TuneFailure, UtcMs};

/// Zap debounce (Z-3).
pub const DEBOUNCE_MS: u32 = 350;
/// An open that takes longer fails with `Timeout`.
pub const OPEN_TIMEOUT_MS: u32 = 20_000;
/// A loaded stream that shows no first frame within this time (Jellyfin needs up to ~19 s for the first
/// segments of a TS channel) is retuned once, then fails with `Timeout`.
pub const FIRST_FRAME_TIMEOUT_MS: u32 = 25_000;
/// The same wait for a stream the server converts: it must start an encoder first, and on the test server
/// channel 105 missed the 25 s rule on 2 of 3 tries.
pub const TRANSCODE_FIRST_FRAME_TIMEOUT_MS: u32 = 40_000;

/// How long a loaded stream may stay without a first frame before the session retunes or fails.
#[must_use]
pub fn first_frame_timeout_ms(method: &crate::model::PlayMethod) -> u32 {
    match method {
        crate::model::PlayMethod::DirectPlay => FIRST_FRAME_TIMEOUT_MS,
        crate::model::PlayMethod::Transcode { .. } => TRANSCODE_FIRST_FRAME_TIMEOUT_MS,
    }
}
/// Delay of the single automatic retry of an open.
pub const RETRY_DELAY_MS: u32 = 300;
/// Retune ladder: delay before the open of attempt 1, 2, 3.
pub const RETUNE_LADDER_MS: [u32; 3] = [0, 2_000, 5_000];
/// Losses on one channel within this window, `LOSS_CAP` of them, mean the source is down.
pub const LOSS_WINDOW_MS: i64 = 120_000;
pub const LOSS_CAP: usize = 3;
/// Playing this long without a loss clears the loss count (a successful retune alone does not).
pub const STABLE_MS: i64 = 30_000;
/// Jellyfin frees the tuner slightly after the close returned: a 500 within this time retries once.
pub const JELLYFIN_RETRY_AFTER_CLOSE_MS: i64 = 3_000;
/// Plex answers an empty container shortly after a stop: retry once within this time.
pub const PLEX_RETRY_AFTER_STOP_MS: i64 = 2_000;

/// How many closed generations the session remembers. The host reports a handful of opens per
/// zap burst, so this is far more than a late or repeated `Opened` can reach back.
pub const SETTLED_CAP: usize = 32;

/// Host-supplied inputs of one `reduce` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ctx {
    pub now: UtcMs,
    /// A generation never used before in this session; used only if this call opens a stream.
    pub fresh: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseVia {
    /// Jellyfin `Sessions/Playing/Stopped` (the user stopped a stream whose start was acknowledged).
    Stopped,
    /// Jellyfin `POST /LiveStreams/Close` (zaps, aborts, retunes, timeouts). Plex has one stop call.
    LiveStreams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseFamily {
    Jellyfin,
    Plex,
    Engine,
}

/// The close that came before an open: the retry rules depend on how long ago it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterClose {
    pub family: CloseFamily,
    pub issued: UtcMs,
    pub finished: Option<UtcMs>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    pub handle: LiveStreamHandle,
    pub since: UtcMs,
    /// Loss times on this channel; cleared on a channel change, kept over retunes.
    pub losses: Vec<UtcMs>,
    pub start_acked: bool,
    /// The channel before this one (LT-10).
    pub previous: Option<ChannelId>,
    /// Generations whose `Closed` is still outstanding.
    pub awaiting: Vec<u64>,
}

/// One open request: sent at once, or held back until every `awaiting` close has finished.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub channel: ChannelId,
    pub generation: u64,
    pub awaiting: Vec<u64>,
    pub sent: bool,
    pub delay_ms: u32,
    pub after_close: Option<AfterClose>,
    pub previous: Option<ChannelId>,
}

/// The last [`SETTLED_CAP`] generations whose `Closed` was reported, oldest first. A repeated
/// `Opened` for one of them is ignored: a second `LiveStreams/Close` would free another viewer's
/// tuner. This is deliberately not a high-water mark: an `Opened` for a lower generation that was
/// never closed (an abandoned open that lands late) must still be closed, exactly once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled(VecDeque<u64>);

impl Settled {
    pub fn contains(&self, generation: u64) -> bool {
        self.0.contains(&generation)
    }

    fn record(&mut self, generation: u64) {
        if !self.contains(generation) {
            if self.0.len() == SETTLED_CAP {
                self.0.pop_front();
            }
            self.0.push_back(generation);
        }
    }
}

/// What the live player is doing right now. Plain data: two phases are equal when every field is.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    /// Debounce running; `prior` keeps playing until it ends.
    Selecting {
        channel: ChannelId,
        since: UtcMs,
        prior: Option<Playing>,
        awaiting: Vec<u64>,
        after_close: Option<AfterClose>,
        previous: Option<ChannelId>,
    },
    Opening {
        attempt: Attempt,
        started: UtcMs,
        retried: bool,
    },
    Playing(Playing),
    Retuning {
        attempt: Attempt,
        number: u8,
        cause: LiveLostCause,
        losses: Vec<UtcMs>,
    },
    Failed {
        channel: ChannelId,
        cause: TuneFailure,
        previous: Option<ChannelId>,
        awaiting: Vec<u64>,
    },
    /// Stopped; waiting for the outstanding closes.
    Closing {
        awaiting: Vec<u64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    Select(ChannelId),
    DebounceElapsed(ChannelId),
    /// The adapter opened a stream; `handle.generation` says which request it answers.
    Opened(LiveStreamHandle),
    OpenFailed {
        generation: u64,
        cause: TuneFailure,
    },
    Timeout {
        generation: u64,
    },
    /// The player view model's `Start` report was answered.
    StartAcked {
        generation: u64,
    },
    /// No state change: the first frame is the player's concern.
    EngineFirstFrame,
    EngineLost(LiveLostCause),
    Stop,
    Closed {
        generation: u64,
    },
    Previous,
    Retry,
    /// Never closes anything (rule 13).
    Visible(bool),
    /// Never closes anything (rule 13).
    Background(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastChannel {
    pub last: ChannelId,
    pub previous: Option<ChannelId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionNotice {
    /// LT-11: the shell shows logo and title from the cache at once.
    ShowInfoBar(ChannelId),
    TuneFailed {
        channel: ChannelId,
        cause: TuneFailure,
    },
    Retuning {
        channel: ChannelId,
        attempt: u8,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionEffect {
    StartDebounce {
        channel: ChannelId,
        ms: u32,
    },
    /// Send the open request after `after_ms`.
    Open {
        channel: ChannelId,
        generation: u64,
        after_ms: u32,
    },
    /// Close one handle; the host answers with `Closed { generation }` (it never fails).
    Close {
        generation: u64,
        close: CloseRef,
        via: CloseVia,
    },
    /// Drop an open request that is no longer wanted. No server call: if the open still lands,
    /// `Opened` is closed as a stale stream.
    AbandonOpen {
        generation: u64,
    },
    LoadEngine(LiveStreamHandle),
    StopEngine,
    Emit(SessionNotice),
    ArmTimeout {
        generation: u64,
        ms: u32,
    },
    Persist(LastChannel),
}

impl Attempt {
    fn new(
        channel: ChannelId,
        generation: u64,
        awaiting: Vec<u64>,
        delay_ms: u32,
        after_close: Option<AfterClose>,
        previous: Option<ChannelId>,
        fx: &mut Vec<SessionEffect>,
    ) -> Self {
        let mut a = Self {
            channel,
            generation,
            awaiting,
            sent: false,
            delay_ms,
            after_close,
            previous,
        };
        a.release(fx);
        a
    }

    /// Sends the open once no known stream is left to close.
    fn release(&mut self, fx: &mut Vec<SessionEffect>) {
        if !self.sent && self.awaiting.is_empty() {
            self.sent = true;
            fx.push(SessionEffect::Open {
                channel: self.channel.clone(),
                generation: self.generation,
                after_ms: self.delay_ms,
            });
            fx.push(SessionEffect::ArmTimeout {
                generation: self.generation,
                ms: OPEN_TIMEOUT_MS + self.delay_ms,
            });
        }
    }
}

fn family(close: &CloseRef) -> CloseFamily {
    match close {
        CloseRef::Jellyfin { .. } => CloseFamily::Jellyfin,
        CloseRef::Plex { .. } => CloseFamily::Plex,
        CloseRef::Engine { .. } => CloseFamily::Engine,
    }
}

/// Closes `p` (zap or loss: the fast path) and returns its pending generations plus its own.
fn close_playing(p: &Playing, via: CloseVia, fx: &mut Vec<SessionEffect>) -> Vec<u64> {
    fx.push(SessionEffect::StopEngine);
    fx.push(SessionEffect::Close {
        generation: p.handle.generation,
        close: p.handle.close.clone(),
        via,
    });
    let mut awaiting = p.awaiting.clone();
    awaiting.push(p.handle.generation);
    awaiting
}

fn settle(awaiting: Vec<u64>) -> Phase {
    if awaiting.is_empty() {
        Phase::Idle
    } else {
        Phase::Closing { awaiting }
    }
}

fn selecting(
    channel: ChannelId,
    prior: Option<Playing>,
    awaiting: Vec<u64>,
    after_close: Option<AfterClose>,
    previous: Option<ChannelId>,
    ctx: Ctx,
    fx: &mut Vec<SessionEffect>,
) -> Phase {
    fx.push(SessionEffect::StartDebounce {
        channel: channel.clone(),
        ms: DEBOUNCE_MS,
    });
    fx.push(SessionEffect::Emit(SessionNotice::ShowInfoBar(
        channel.clone(),
    )));
    Phase::Selecting {
        channel,
        since: ctx.now,
        prior,
        awaiting,
        after_close,
        previous,
    }
}

fn playing_from(handle: LiveStreamHandle, a: Attempt, losses: Vec<UtcMs>, now: UtcMs) -> Phase {
    Phase::Playing(Playing {
        handle,
        since: now,
        losses,
        start_acked: false,
        previous: a.previous,
        awaiting: a.awaiting,
    })
}

fn failed(
    channel: ChannelId,
    cause: TuneFailure,
    previous: Option<ChannelId>,
    awaiting: Vec<u64>,
    fx: &mut Vec<SessionEffect>,
) -> Phase {
    fx.push(SessionEffect::Emit(SessionNotice::TuneFailed {
        channel: channel.clone(),
        cause: cause.clone(),
    }));
    Phase::Failed {
        channel,
        cause,
        previous,
        awaiting,
    }
}

/// The live session: the current [`Phase`] plus the record of closed generations. The record is
/// bookkeeping beside the phase, not a phase of its own, so no phase can nest another.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveSession {
    phase: Phase,
    settled: Settled,
}

impl From<Phase> for LiveSession {
    /// A session in `phase` with an empty settled record.
    fn from(phase: Phase) -> Self {
        Self {
            phase,
            settled: Settled::default(),
        }
    }
}

impl LiveSession {
    pub fn idle() -> Self {
        Self::from(Phase::Idle)
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn settled(&self) -> &Settled {
        &self.settled
    }

    /// All transitions. Unknown or rejected pairs return the session unchanged and no effects.
    pub fn reduce(&self, event: SessionEvent, ctx: Ctx) -> (LiveSession, Vec<SessionEffect>) {
        // A stream that was closed is settled: its repeated `Opened` must not be closed again.
        if matches!(&event, SessionEvent::Opened(h) if self.settled.contains(h.generation)) {
            return (self.clone(), Vec::new());
        }
        let closed = match &event {
            SessionEvent::Closed { generation } => Some(*generation),
            _ => None,
        };
        let mut fx = Vec::new();
        let Some(phase) = self.phase.step(event, ctx, &mut fx) else {
            return (self.clone(), Vec::new());
        };
        let mut settled = self.settled.clone();
        // `step` accepts a `Closed` only for a generation it was awaiting.
        if let Some(generation) = closed {
            settled.record(generation);
        }
        (LiveSession { phase, settled }, fx)
    }
}

impl Phase {
    fn awaiting_mut(&mut self) -> Option<&mut Vec<u64>> {
        match self {
            Self::Idle => None,
            Self::Selecting { awaiting, .. }
            | Self::Failed { awaiting, .. }
            | Self::Closing { awaiting } => Some(awaiting),
            Self::Opening { attempt, .. } | Self::Retuning { attempt, .. } => {
                Some(&mut attempt.awaiting)
            }
            Self::Playing(p) => Some(&mut p.awaiting),
        }
    }

    fn knows(&self, generation: u64) -> bool {
        match self {
            Self::Idle => false,
            Self::Playing(p) if p.handle.generation == generation => true,
            Self::Selecting { prior: Some(p), .. } if p.handle.generation == generation => true,
            _ => {
                let mut s = self.clone();
                s.awaiting_mut().is_some_and(|a| a.contains(&generation))
            }
        }
    }

    fn retune_next(&self, ctx: Ctx, fx: &mut Vec<SessionEffect>) -> Option<Phase> {
        let Self::Retuning {
            attempt,
            number,
            cause,
            losses,
        } = self
        else {
            return None;
        };
        if usize::from(*number) >= RETUNE_LADDER_MS.len() {
            return Some(failed(
                attempt.channel.clone(),
                TuneFailure::SourceDown,
                attempt.previous.clone(),
                attempt.awaiting.clone(),
                fx,
            ));
        }
        let next = *number + 1;
        let attempt = Attempt::new(
            attempt.channel.clone(),
            ctx.fresh,
            attempt.awaiting.clone(),
            RETUNE_LADDER_MS[usize::from(*number)],
            attempt.after_close.clone(),
            attempt.previous.clone(),
            fx,
        );
        fx.push(SessionEffect::Emit(SessionNotice::Retuning {
            channel: attempt.channel.clone(),
            attempt: next,
        }));
        Some(Self::Retuning {
            attempt,
            number: next,
            cause: cause.clone(),
            losses: losses.clone(),
        })
    }

    fn step(&self, event: SessionEvent, ctx: Ctx, fx: &mut Vec<SessionEffect>) -> Option<Phase> {
        use Phase as S;
        use SessionEvent as E;
        match (self, event) {
            // Rule 5 and 10: the open we wait for came back.
            (S::Opening { attempt, .. }, E::Opened(h))
                if attempt.sent && h.generation == attempt.generation =>
            {
                fx.push(SessionEffect::LoadEngine(h.clone()));
                fx.push(SessionEffect::Persist(LastChannel {
                    last: attempt.channel.clone(),
                    previous: attempt.previous.clone(),
                }));
                Some(playing_from(h, attempt.clone(), Vec::new(), ctx.now))
            }
            (
                S::Retuning {
                    attempt, losses, ..
                },
                E::Opened(h),
            ) if attempt.sent && h.generation == attempt.generation => {
                fx.push(SessionEffect::LoadEngine(h.clone()));
                Some(playing_from(h, attempt.clone(), losses.clone(), ctx.now))
            }
            // Rule 4: any other open is stale and is closed at once, never played.
            (s, E::Opened(h)) => {
                if s.knows(h.generation) {
                    return None;
                }
                fx.push(SessionEffect::Close {
                    generation: h.generation,
                    close: h.close,
                    via: CloseVia::LiveStreams,
                });
                let mut next = s.clone();
                match next.awaiting_mut() {
                    Some(a) => a.push(h.generation),
                    None => {
                        next = S::Closing {
                            awaiting: vec![h.generation],
                        }
                    }
                }
                Some(next)
            }
            // Rule 3b: a close finished; release the held-back open when it was the last one.
            (s, E::Closed { generation }) => {
                let mut next = s.clone();
                if !next.awaiting_mut()?.contains(&generation) {
                    return None;
                }
                next.awaiting_mut()?.retain(|g| *g != generation);
                match &mut next {
                    S::Opening { attempt, .. } | S::Retuning { attempt, .. } => {
                        if let Some(c) = &mut attempt.after_close {
                            c.finished = Some(ctx.now);
                        }
                        attempt.release(fx);
                    }
                    S::Closing { awaiting } if awaiting.is_empty() => next = S::Idle,
                    _ => {}
                }
                Some(next)
            }

            // Rules 1, 2, 8, 12: a new channel.
            (S::Idle, E::Select(c)) => Some(selecting(c, None, vec![], None, None, ctx, fx)),
            (S::Playing(p), E::Select(c)) if p.handle.channel != c => {
                // Pending closes of earlier streams move to the selection; the prior's own is
                // added when it is closed.
                let previous = Some(p.handle.channel.clone());
                let prior = Playing {
                    awaiting: Vec::new(),
                    ..p.clone()
                };
                Some(selecting(
                    c,
                    Some(prior),
                    p.awaiting.clone(),
                    None,
                    previous,
                    ctx,
                    fx,
                ))
            }
            (
                S::Selecting {
                    prior,
                    awaiting,
                    after_close,
                    previous,
                    ..
                },
                E::Select(c),
            ) => Some(selecting(
                c,
                prior.clone(),
                awaiting.clone(),
                after_close.clone(),
                previous.clone(),
                ctx,
                fx,
            )),
            (S::Opening { attempt: a, .. } | S::Retuning { attempt: a, .. }, E::Select(c)) => {
                if a.sent {
                    fx.push(SessionEffect::AbandonOpen {
                        generation: a.generation,
                    });
                }
                Some(selecting(
                    c,
                    None,
                    a.awaiting.clone(),
                    a.after_close.clone(),
                    a.previous.clone(),
                    ctx,
                    fx,
                ))
            }
            (
                S::Failed {
                    channel,
                    previous: _,
                    awaiting,
                    ..
                },
                E::Select(c),
            ) => Some(selecting(
                c,
                None,
                awaiting.clone(),
                None,
                Some(channel.clone()),
                ctx,
                fx,
            )),
            (S::Closing { awaiting }, E::Select(c)) => {
                Some(selecting(c, None, awaiting.clone(), None, None, ctx, fx))
            }
            (S::Playing(p), E::Previous) => {
                let prev = p.previous.clone()?;
                self.step(E::Select(prev), ctx, fx)
            }
            (
                S::Failed {
                    previous: Some(prev),
                    ..
                },
                E::Previous,
            ) => self.step(E::Select(prev.clone()), ctx, fx),

            // Rule 3: the debounce ended; close the old stream first, open once it is closed.
            (
                S::Selecting {
                    channel,
                    prior,
                    awaiting,
                    after_close,
                    previous,
                    ..
                },
                E::DebounceElapsed(c),
            ) if *channel == c => {
                let mut wait = awaiting.clone();
                let mut after = after_close.clone();
                if let Some(p) = prior {
                    wait.extend(close_playing(p, CloseVia::LiveStreams, fx));
                    after = Some(AfterClose {
                        family: family(&p.handle.close),
                        issued: ctx.now,
                        finished: None,
                    });
                }
                let attempt = Attempt::new(c, ctx.fresh, wait, 0, after, previous.clone(), fx);
                Some(S::Opening {
                    attempt,
                    started: ctx.now,
                    retried: false,
                })
            }
            // Rule 12: try the failed channel again, without debounce.
            (
                S::Failed {
                    channel,
                    previous,
                    awaiting,
                    ..
                },
                E::Retry,
            ) => {
                let attempt = Attempt::new(
                    channel.clone(),
                    ctx.fresh,
                    awaiting.clone(),
                    0,
                    None,
                    previous.clone(),
                    fx,
                );
                Some(S::Opening {
                    attempt,
                    started: ctx.now,
                    retried: false,
                })
            }

            // Rule 6: the open failed; retry once in the two known cases.
            (
                S::Opening {
                    attempt,
                    started,
                    retried,
                },
                E::OpenFailed { generation, cause },
            ) if attempt.sent && generation == attempt.generation => {
                if !retried && should_retry(attempt.after_close.as_ref(), &cause, ctx.now) {
                    let attempt = Attempt::new(
                        attempt.channel.clone(),
                        ctx.fresh,
                        attempt.awaiting.clone(),
                        RETRY_DELAY_MS,
                        attempt.after_close.clone(),
                        attempt.previous.clone(),
                        fx,
                    );
                    return Some(S::Opening {
                        attempt,
                        started: *started,
                        retried: true,
                    });
                }
                Some(failed(
                    attempt.channel.clone(),
                    cause,
                    attempt.previous.clone(),
                    attempt.awaiting.clone(),
                    fx,
                ))
            }
            // Rule 7: no answer in time. The late answer, if any, is closed by rule 4.
            (S::Opening { attempt, .. }, E::Timeout { generation })
                if attempt.sent && generation == attempt.generation =>
            {
                fx.push(SessionEffect::AbandonOpen { generation });
                Some(failed(
                    attempt.channel.clone(),
                    TuneFailure::Timeout,
                    attempt.previous.clone(),
                    attempt.awaiting.clone(),
                    fx,
                ))
            }
            // Rule 10: a retune open failed; next rung of the ladder or give up.
            (S::Retuning { attempt, .. }, E::OpenFailed { generation, .. })
                if attempt.sent && generation == attempt.generation =>
            {
                self.retune_next(ctx, fx)
            }
            (S::Retuning { attempt, .. }, E::Timeout { generation })
                if attempt.sent && generation == attempt.generation =>
            {
                fx.push(SessionEffect::AbandonOpen { generation });
                self.retune_next(ctx, fx)
            }

            // No first frame in time (the host arms `Timeout` for the loaded generation and drops it when
            // a picture is up): retune once; a second miss within the loss window fails the channel.
            (S::Playing(p), E::Timeout { generation }) if generation == p.handle.generation => {
                let retried = p.losses.iter().any(|t| ctx.now - t <= LOSS_WINDOW_MS);
                if !retried {
                    return self.step(
                        E::EngineLost(LiveLostCause::EngineError("no first frame".into())),
                        ctx,
                        fx,
                    );
                }
                let awaiting = close_playing(p, CloseVia::LiveStreams, fx);
                Some(failed(
                    p.handle.channel.clone(),
                    TuneFailure::Timeout,
                    p.previous.clone(),
                    awaiting,
                    fx,
                ))
            }

            // Rule 10: the start report was answered.
            (S::Playing(p), E::StartAcked { generation })
                if generation == p.handle.generation && !p.start_acked =>
            {
                Some(S::Playing(Playing {
                    start_acked: true,
                    ..p.clone()
                }))
            }

            // Rule 9: the engine lost the stream.
            (S::Playing(p), E::EngineLost(cause)) => {
                let stable = ctx.now - p.since >= STABLE_MS;
                let mut losses: Vec<UtcMs> = p
                    .losses
                    .iter()
                    .copied()
                    .filter(|t| !stable && ctx.now - t <= LOSS_WINDOW_MS)
                    .collect();
                losses.push(ctx.now);
                let channel = p.handle.channel.clone();
                let awaiting = close_playing(p, CloseVia::LiveStreams, fx);
                if losses.len() >= LOSS_CAP {
                    return Some(failed(
                        channel,
                        TuneFailure::SourceDown,
                        p.previous.clone(),
                        awaiting,
                        fx,
                    ));
                }
                fx.push(SessionEffect::Emit(SessionNotice::Retuning {
                    channel: channel.clone(),
                    attempt: 1,
                }));
                let after = Some(AfterClose {
                    family: family(&p.handle.close),
                    issued: ctx.now,
                    finished: None,
                });
                let attempt = Attempt::new(
                    channel,
                    ctx.fresh,
                    awaiting,
                    RETUNE_LADDER_MS[0],
                    after,
                    p.previous.clone(),
                    fx,
                );
                Some(S::Retuning {
                    attempt,
                    number: 1,
                    cause,
                    losses,
                })
            }

            // Rule 11: the user leaves.
            (S::Playing(p), E::Stop) => {
                let via = if p.start_acked {
                    CloseVia::Stopped
                } else {
                    CloseVia::LiveStreams
                };
                Some(settle(close_playing(p, via, fx)))
            }
            (
                S::Selecting {
                    prior, awaiting, ..
                },
                E::Stop,
            ) => {
                let mut wait = awaiting.clone();
                if let Some(p) = prior {
                    wait.extend(close_playing(p, CloseVia::LiveStreams, fx));
                }
                Some(settle(wait))
            }
            (S::Opening { attempt: a, .. } | S::Retuning { attempt: a, .. }, E::Stop) => {
                if a.sent {
                    fx.push(SessionEffect::AbandonOpen {
                        generation: a.generation,
                    });
                }
                Some(settle(a.awaiting.clone()))
            }
            (S::Failed { awaiting, .. }, E::Stop) => Some(settle(awaiting.clone())),

            // Everything else, including Visible/Background/EngineFirstFrame: unchanged.
            _ => None,
        }
    }
}

/// Rule 6: the two cases where one automatic retry is allowed.
fn should_retry(after: Option<&AfterClose>, cause: &TuneFailure, now: UtcMs) -> bool {
    let Some(after) = after else { return false };
    match (after.family, cause) {
        // Jellyfin: 500 "Error processing request" shortly after a close returned.
        (CloseFamily::Jellyfin, TuneFailure::TunerBusy { holder: None, .. }) => after
            .finished
            .is_some_and(|t| now - t < JELLYFIN_RETRY_AFTER_CLOSE_MS),
        // Plex: an empty container shortly after the stop went out.
        (CloseFamily::Plex, TuneFailure::Server(_)) => {
            now - after.issued < PLEX_RETRY_AFTER_STOP_MS
        }
        _ => false,
    }
}
