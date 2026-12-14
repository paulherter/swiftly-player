//! Table test for the live session machine (plan 4.2): every accepted row, plus one "unchanged, no
//! effects" row for every rejected state x event pair.
use std::collections::BTreeSet;
use swiftly_livetv::live_session::{
    AfterClose, Attempt, CloseFamily, CloseVia, Ctx, LastChannel, LiveSession, Phase as S, Playing,
    SessionEffect as X, SessionEvent as E, SessionNotice,
};
use swiftly_livetv::{
    ChannelId, CloseRef, LiveLostCause as L, LiveStreamHandle, SecretUrl, SeekInfo,
    TuneFailure as T,
};

fn c(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}
fn jf(g: u64) -> CloseRef {
    CloseRef::Jellyfin {
        item_id: "i".into(),
        live_stream_id: format!("ls{g}"),
        play_session_id: "p".into(),
        media_source_id: "m".into(),
    }
}
fn plex(g: u64) -> CloseRef {
    CloseRef::Plex {
        transcode_uuid: format!("u{g}"),
        session_id: "s".into(),
    }
}
fn handle_with(ch: &str, g: u64, close: CloseRef) -> LiveStreamHandle {
    LiveStreamHandle {
        channel: c(ch),
        generation: g,
        close,
        url: SecretUrl::new("http://x/?ApiKey=k"),
        container: None,
        seekable: SeekInfo::SinceTuneIn,
        tracks: vec![],
        method: swiftly_livetv::PlayMethod::DirectPlay,
    }
}
fn handle(ch: &str, g: u64) -> LiveStreamHandle {
    handle_with(ch, g, jf(g))
}
fn playing(ch: &str, g: u64) -> Playing {
    Playing {
        handle: handle(ch, g),
        since: 0,
        losses: vec![],
        start_acked: false,
        previous: None,
        awaiting: vec![],
    }
}
fn after_jf(finished: Option<i64>) -> Option<AfterClose> {
    Some(AfterClose {
        family: CloseFamily::Jellyfin,
        issued: 1_000,
        finished,
    })
}
fn att(
    ch: &str,
    g: u64,
    awaiting: &[u64],
    sent: bool,
    delay: u32,
    after: Option<AfterClose>,
) -> Attempt {
    Attempt {
        channel: c(ch),
        generation: g,
        awaiting: awaiting.to_vec(),
        sent,
        delay_ms: delay,
        after_close: after,
        previous: Some(c("a")),
    }
}
fn opening(a: Attempt, retried: bool) -> S {
    S::Opening {
        attempt: a,
        started: 500,
        retried,
    }
}
fn retuning(a: Attempt, number: u8, losses: &[i64]) -> S {
    S::Retuning {
        attempt: a,
        number,
        cause: L::Network,
        losses: losses.to_vec(),
    }
}
fn selecting(
    ch: &str,
    since: i64,
    prior: Option<Playing>,
    awaiting: &[u64],
    previous: Option<&str>,
) -> S {
    S::Selecting {
        channel: c(ch),
        since,
        prior,
        awaiting: awaiting.to_vec(),
        after_close: None,
        previous: previous.map(c),
    }
}
fn failed(ch: &str, cause: T, awaiting: &[u64]) -> S {
    S::Failed {
        channel: c(ch),
        cause,
        previous: Some(c("a")),
        awaiting: awaiting.to_vec(),
    }
}
fn ctx(now: i64, fresh: u64) -> Ctx {
    Ctx { now, fresh }
}

fn debounce(ch: &str) -> X {
    X::StartDebounce {
        channel: c(ch),
        ms: 350,
    }
}
fn info(ch: &str) -> X {
    X::Emit(SessionNotice::ShowInfoBar(c(ch)))
}
fn open(ch: &str, g: u64, after: u32) -> X {
    X::Open {
        channel: c(ch),
        generation: g,
        after_ms: after,
    }
}
fn arm(g: u64, ms: u32) -> X {
    X::ArmTimeout { generation: g, ms }
}
fn close(g: u64, via: CloseVia) -> X {
    X::Close {
        generation: g,
        close: jf(g),
        via,
    }
}
fn abandon(g: u64) -> X {
    X::AbandonOpen { generation: g }
}
fn tune_failed(ch: &str, cause: T) -> X {
    X::Emit(SessionNotice::TuneFailed {
        channel: c(ch),
        cause,
    })
}
fn retune_notice(ch: &str, n: u8) -> X {
    X::Emit(SessionNotice::Retuning {
        channel: c(ch),
        attempt: n,
    })
}

struct Row {
    from: S,
    event: E,
    ctx: Ctx,
    to: S,
    fx: Vec<X>,
}
fn row(from: S, event: E, ctx: Ctx, to: S, fx: Vec<X>) -> Row {
    Row {
        from,
        event,
        ctx,
        to,
        fx,
    }
}
fn rej(from: S, event: E) -> Row {
    row(from.clone(), event, ctx(5_000, 99), from, vec![])
}

fn s_name(s: &S) -> &'static str {
    match s {
        S::Idle => "Idle",
        S::Selecting { .. } => "Selecting",
        S::Opening { .. } => "Opening",
        S::Playing(_) => "Playing",
        S::Retuning { .. } => "Retuning",
        S::Failed { .. } => "Failed",
        S::Closing { .. } => "Closing",
    }
}
fn e_name(e: &E) -> &'static str {
    match e {
        E::Select(_) => "Select",
        E::DebounceElapsed(_) => "DebounceElapsed",
        E::Opened(_) => "Opened",
        E::OpenFailed { .. } => "OpenFailed",
        E::Timeout { .. } => "Timeout",
        E::StartAcked { .. } => "StartAcked",
        E::EngineFirstFrame => "EngineFirstFrame",
        E::EngineLost(_) => "EngineLost",
        E::Stop => "Stop",
        E::Closed { .. } => "Closed",
        E::Previous => "Previous",
        E::Retry => "Retry",
        E::Visible(_) => "Visible",
        E::Background(_) => "Background",
    }
}

fn busy() -> T {
    T::TunerBusy {
        holder: None,
        can_end: false,
    }
}

/// Opening of `b` (gen 2) with the old stream (gen 1) closed.
fn opening_b(sent: bool, awaiting: &[u64], after: Option<AfterClose>, retried: bool) -> S {
    opening(att("b", 2, awaiting, sent, 0, after), retried)
}

#[allow(clippy::too_many_lines)]
fn accepted() -> Vec<Row> {
    let a1 = playing("a", 1);
    let mut acked = a1.clone();
    acked.start_acked = true;
    let mut a1_prev = a1.clone();
    a1_prev.previous = Some(c("z"));
    let acked_again = acked.clone();
    let sel_b_prior = selecting("b", 100, Some(a1.clone()), &[], Some("a"));
    let mut rows = vec![
        // Rule 1.
        row(
            S::Idle,
            E::Select(c("b")),
            ctx(1_000, 9),
            selecting("b", 1_000, None, &[], None),
            vec![debounce("b"), info("b")],
        ),
        row(
            S::Playing(a1.clone()),
            E::Select(c("b")),
            ctx(1_000, 9),
            selecting("b", 1_000, Some(a1.clone()), &[], Some("a")),
            vec![debounce("b"), info("b")],
        ),
        row(
            failed("b", T::NotFound, &[]),
            E::Select(c("d")),
            ctx(1_000, 9),
            selecting("d", 1_000, None, &[], Some("b")),
            vec![debounce("d"), info("d")],
        ),
        row(
            S::Closing { awaiting: vec![1] },
            E::Select(c("d")),
            ctx(1_000, 9),
            selecting("d", 1_000, None, &[1], None),
            vec![debounce("d"), info("d")],
        ),
        // Rule 2.
        row(
            sel_b_prior.clone(),
            E::Select(c("d")),
            ctx(700, 9),
            selecting("d", 700, Some(a1.clone()), &[], Some("a")),
            vec![debounce("d"), info("d")],
        ),
        // Rule 3: no old stream, open at once.
        row(
            selecting("b", 100, None, &[], None),
            E::DebounceElapsed(c("b")),
            ctx(450, 2),
            opening(
                Attempt {
                    previous: None,
                    ..att("b", 2, &[], true, 0, None)
                },
                false,
            )
            .with_started(450),
            vec![open("b", 2, 0), arm(2, 20_000)],
        ),
        // Rule 3: old stream, close first (fast path), open held back.
        row(
            sel_b_prior.clone(),
            E::DebounceElapsed(c("b")),
            ctx(450, 2),
            opening(
                att(
                    "b",
                    2,
                    &[1],
                    false,
                    0,
                    Some(AfterClose {
                        family: CloseFamily::Jellyfin,
                        issued: 450,
                        finished: None,
                    }),
                ),
                false,
            )
            .with_started(450),
            vec![X::StopEngine, close(1, CloseVia::LiveStreams)],
        ),
        // An old stream that is still closing from before also has to finish.
        row(
            selecting("b", 100, None, &[4], None),
            E::DebounceElapsed(c("b")),
            ctx(450, 2),
            opening(
                Attempt {
                    previous: None,
                    ..att("b", 2, &[4], false, 0, None)
                },
                false,
            )
            .with_started(450),
            vec![],
        ),
        // Rule 3b.
        row(
            opening_b(false, &[1], after_jf(None), false),
            E::Closed { generation: 1 },
            ctx(1_100, 99),
            opening_b(true, &[], after_jf(Some(1_100)), false),
            vec![open("b", 2, 0), arm(2, 20_000)],
        ),
        row(
            opening_b(false, &[1, 5], after_jf(None), false),
            E::Closed { generation: 1 },
            ctx(1_100, 99),
            opening_b(false, &[5], after_jf(Some(1_100)), false),
            vec![],
        ),
        // Rule 4: a stale open is closed at once, in every state.
        row(
            opening_b(true, &[], None, false),
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            opening_b(true, &[9], None, false),
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            S::Idle,
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            S::Closing { awaiting: vec![9] },
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            S::Playing(a1.clone()),
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            S::Playing(Playing {
                awaiting: vec![9],
                ..a1.clone()
            }),
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            selecting("b", 1, None, &[], None),
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            selecting("b", 1, None, &[9], None),
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[]),
            E::Opened(handle("a", 9)),
            ctx(5_000, 99),
            retuning(att("a", 3, &[9], true, 0, None), 1, &[]),
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            failed("b", T::Timeout, &[]),
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            failed("b", T::Timeout, &[9]),
            vec![close(9, CloseVia::LiveStreams)],
        ),
        row(
            S::Closing { awaiting: vec![1] },
            E::Opened(handle("b", 9)),
            ctx(5_000, 99),
            S::Closing {
                awaiting: vec![1, 9],
            },
            vec![close(9, CloseVia::LiveStreams)],
        ),
        // A handle the machine already knows is never closed twice.
        rej(S::Closing { awaiting: vec![9] }, E::Opened(handle("b", 9))),
        rej(S::Playing(a1.clone()), E::Opened(handle("a", 1))),
        rej(
            opening_b(true, &[9], None, false),
            E::Opened(handle("b", 9)),
        ),
        // Rule 5.
        row(
            opening_b(true, &[], None, false),
            E::Opened(handle("b", 2)),
            ctx(2_000, 99),
            S::Playing(Playing {
                handle: handle("b", 2),
                since: 2_000,
                losses: vec![],
                start_acked: false,
                previous: Some(c("a")),
                awaiting: vec![],
            }),
            vec![
                X::LoadEngine(handle("b", 2)),
                X::Persist(LastChannel {
                    last: c("b"),
                    previous: Some(c("a")),
                }),
            ],
        ),
        // A late answer for a request that was never sent is stale.
        row(
            opening_b(false, &[1], None, false),
            E::Opened(handle("b", 2)),
            ctx(2_000, 99),
            opening_b(false, &[1, 2], None, false),
            vec![close(2, CloseVia::LiveStreams)],
        ),
        // Rule 6: Jellyfin 500 within 3 s after the close returned: one retry.
        row(
            opening_b(true, &[], after_jf(Some(1_100)), false),
            E::OpenFailed {
                generation: 2,
                cause: busy(),
            },
            ctx(2_000, 3),
            opening_b(true, &[], after_jf(Some(1_100)), true).retry_as(3, 300),
            vec![open("b", 3, 300), arm(3, 20_300)],
        ),
        row(
            opening_b(true, &[], after_jf(Some(1_100)), false),
            E::OpenFailed {
                generation: 2,
                cause: busy(),
            },
            ctx(4_100, 3),
            failed("b", busy(), &[]),
            vec![tune_failed("b", busy())],
        ),
        row(
            opening_b(true, &[], after_jf(Some(1_100)), true),
            E::OpenFailed {
                generation: 2,
                cause: busy(),
            },
            ctx(2_000, 3),
            failed("b", busy(), &[]),
            vec![tune_failed("b", busy())],
        ),
        row(
            opening_b(true, &[], None, false),
            E::OpenFailed {
                generation: 2,
                cause: busy(),
            },
            ctx(2_000, 3),
            failed("b", busy(), &[]),
            vec![tune_failed("b", busy())],
        ),
        row(
            opening_b(true, &[], after_jf(None), false),
            E::OpenFailed {
                generation: 2,
                cause: busy(),
            },
            ctx(2_000, 3),
            failed("b", busy(), &[]),
            vec![tune_failed("b", busy())],
        ),
        row(
            opening_b(true, &[], after_jf(Some(1_100)), false),
            E::OpenFailed {
                generation: 2,
                cause: T::TunerBusy {
                    holder: Some("Recording".into()),
                    can_end: false,
                },
            },
            ctx(2_000, 3),
            failed(
                "b",
                T::TunerBusy {
                    holder: Some("Recording".into()),
                    can_end: false,
                },
                &[],
            ),
            vec![tune_failed(
                "b",
                T::TunerBusy {
                    holder: Some("Recording".into()),
                    can_end: false,
                },
            )],
        ),
        row(
            opening_b(true, &[], after_jf(Some(1_100)), false),
            E::OpenFailed {
                generation: 2,
                cause: T::NotFound,
            },
            ctx(2_000, 3),
            failed("b", T::NotFound, &[]),
            vec![tune_failed("b", T::NotFound)],
        ),
        // Rule 6: Plex empty container within 2 s after the stop: one retry.
        row(
            opening(
                att(
                    "b",
                    2,
                    &[],
                    true,
                    0,
                    Some(AfterClose {
                        family: CloseFamily::Plex,
                        issued: 1_000,
                        finished: Some(1_050),
                    }),
                ),
                false,
            ),
            E::OpenFailed {
                generation: 2,
                cause: T::Server(0),
            },
            ctx(2_500, 3),
            opening(
                att(
                    "b",
                    3,
                    &[],
                    true,
                    300,
                    Some(AfterClose {
                        family: CloseFamily::Plex,
                        issued: 1_000,
                        finished: Some(1_050),
                    }),
                ),
                true,
            ),
            vec![open("b", 3, 300), arm(3, 20_300)],
        ),
        row(
            opening(
                att(
                    "b",
                    2,
                    &[],
                    true,
                    0,
                    Some(AfterClose {
                        family: CloseFamily::Plex,
                        issued: 1_000,
                        finished: Some(1_050),
                    }),
                ),
                false,
            ),
            E::OpenFailed {
                generation: 2,
                cause: T::Server(0),
            },
            ctx(3_000, 3),
            failed("b", T::Server(0), &[]),
            vec![tune_failed("b", T::Server(0))],
        ),
        row(
            opening_b(true, &[], after_jf(Some(1_100)), false),
            E::OpenFailed {
                generation: 2,
                cause: T::Server(500),
            },
            ctx(2_000, 3),
            failed("b", T::Server(500), &[]),
            vec![tune_failed("b", T::Server(500))],
        ),
        // Rule 7.
        row(
            opening_b(true, &[], None, false),
            E::Timeout { generation: 2 },
            ctx(22_000, 99),
            failed("b", T::Timeout, &[]),
            vec![abandon(2), tune_failed("b", T::Timeout)],
        ),
        // Rule 8.
        row(
            opening_b(true, &[], None, false),
            E::Select(c("d")),
            ctx(3_000, 99),
            selecting("d", 3_000, None, &[], Some("a")),
            vec![abandon(2), debounce("d"), info("d")],
        ),
        row(
            opening_b(false, &[1], None, false),
            E::Select(c("d")),
            ctx(3_000, 99),
            selecting("d", 3_000, None, &[1], Some("a")),
            vec![debounce("d"), info("d")],
        ),
        // Rule 9: a lost stream is closed, then retuned on the ladder.
        row(
            S::Playing(a1.clone()),
            E::EngineLost(L::Network),
            ctx(10_000, 3),
            retuning(
                att(
                    "a",
                    3,
                    &[1],
                    false,
                    0,
                    Some(AfterClose {
                        family: CloseFamily::Jellyfin,
                        issued: 10_000,
                        finished: None,
                    }),
                )
                .no_prev(),
                1,
                &[10_000],
            ),
            vec![
                X::StopEngine,
                close(1, CloseVia::LiveStreams),
                retune_notice("a", 1),
            ],
        ),
        row(
            S::Playing(Playing {
                since: 95_000,
                losses: vec![0, 60_000],
                ..a1.clone()
            }),
            E::EngineLost(L::Ended),
            ctx(100_000, 3),
            failed_no_prev("a", T::SourceDown, &[1]),
            vec![
                X::StopEngine,
                close(1, CloseVia::LiveStreams),
                tune_failed("a", T::SourceDown),
            ],
        ),
        row(
            S::Playing(Playing {
                since: 100_000,
                losses: vec![0, 60_000],
                ..a1.clone()
            }),
            E::EngineLost(L::Network),
            ctx(121_000, 3),
            retuning(
                att(
                    "a",
                    3,
                    &[1],
                    false,
                    0,
                    Some(AfterClose {
                        family: CloseFamily::Jellyfin,
                        issued: 121_000,
                        finished: None,
                    }),
                )
                .no_prev(),
                1,
                &[60_000, 121_000],
            ),
            vec![
                X::StopEngine,
                close(1, CloseVia::LiveStreams),
                retune_notice("a", 1),
            ],
        ),
        row(
            retuning(att("a", 3, &[1], false, 0, after_jf(None)), 1, &[10_000]),
            E::Closed { generation: 1 },
            ctx(10_030, 99),
            retuning(
                att("a", 3, &[], true, 0, after_jf(Some(10_030))),
                1,
                &[10_000],
            ),
            vec![open("a", 3, 0), arm(3, 20_000)],
        ),
        // Rule 10: a retune that works keeps the loss list (the cap is not reset).
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[10_000]),
            E::Opened(handle("a", 3)),
            ctx(11_000, 99),
            S::Playing(Playing {
                handle: handle("a", 3),
                since: 11_000,
                losses: vec![10_000],
                start_acked: false,
                previous: Some(c("a")),
                awaiting: vec![],
            }),
            vec![X::LoadEngine(handle("a", 3))],
        ),
        // Retune ladder 0 / 2 / 5 s, then Failed.
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[1]),
            E::OpenFailed {
                generation: 3,
                cause: T::Offline,
            },
            ctx(12_000, 4),
            retuning(att("a", 4, &[], true, 2_000, None), 2, &[1]),
            vec![open("a", 4, 2_000), arm(4, 22_000), retune_notice("a", 2)],
        ),
        row(
            retuning(att("a", 4, &[], true, 2_000, None), 2, &[1]),
            E::OpenFailed {
                generation: 4,
                cause: T::Offline,
            },
            ctx(16_000, 5),
            retuning(att("a", 5, &[], true, 5_000, None), 3, &[1]),
            vec![open("a", 5, 5_000), arm(5, 25_000), retune_notice("a", 3)],
        ),
        row(
            retuning(att("a", 5, &[], true, 5_000, None), 3, &[1]),
            E::OpenFailed {
                generation: 5,
                cause: T::Offline,
            },
            ctx(30_000, 6),
            failed("a", T::SourceDown, &[]),
            vec![tune_failed("a", T::SourceDown)],
        ),
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[1]),
            E::Timeout { generation: 3 },
            ctx(32_000, 4),
            retuning(att("a", 4, &[], true, 2_000, None), 2, &[1]),
            vec![
                abandon(3),
                open("a", 4, 2_000),
                arm(4, 22_000),
                retune_notice("a", 2),
            ],
        ),
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[1]),
            E::Select(c("d")),
            ctx(12_000, 99),
            selecting("d", 12_000, None, &[], Some("a")),
            vec![abandon(3), debounce("d"), info("d")],
        ),
        // Start acknowledged.
        row(
            S::Playing(a1.clone()),
            E::StartAcked { generation: 1 },
            ctx(5_000, 99),
            S::Playing(acked.clone()),
            vec![],
        ),
        // Rule 11: stop. `Stopped` only when the start was acknowledged.
        row(
            S::Playing(a1.clone()),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![1] },
            vec![X::StopEngine, close(1, CloseVia::LiveStreams)],
        ),
        row(
            S::Playing(acked.clone()),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![1] },
            vec![X::StopEngine, close(1, CloseVia::Stopped)],
        ),
        row(
            sel_b_prior.clone(),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![1] },
            vec![X::StopEngine, close(1, CloseVia::LiveStreams)],
        ),
        row(
            selecting("b", 1, None, &[], None),
            E::Stop,
            ctx(5_000, 99),
            S::Idle,
            vec![],
        ),
        row(
            selecting("b", 1, None, &[4], None),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![4] },
            vec![],
        ),
        row(
            opening_b(true, &[], None, false),
            E::Stop,
            ctx(5_000, 99),
            S::Idle,
            vec![abandon(2)],
        ),
        row(
            opening_b(false, &[1], None, false),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![1] },
            vec![],
        ),
        row(
            retuning(att("a", 3, &[], true, 0, None), 1, &[]),
            E::Stop,
            ctx(5_000, 99),
            S::Idle,
            vec![abandon(3)],
        ),
        row(
            retuning(att("a", 3, &[1], false, 0, None), 1, &[]),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![1] },
            vec![],
        ),
        row(
            failed("b", T::Timeout, &[]),
            E::Stop,
            ctx(5_000, 99),
            S::Idle,
            vec![],
        ),
        row(
            failed("b", T::Timeout, &[3]),
            E::Stop,
            ctx(5_000, 99),
            S::Closing { awaiting: vec![3] },
            vec![],
        ),
        row(
            S::Closing { awaiting: vec![1] },
            E::Closed { generation: 1 },
            ctx(5_000, 99),
            S::Idle,
            vec![],
        ),
        row(
            S::Closing {
                awaiting: vec![1, 2],
            },
            E::Closed { generation: 1 },
            ctx(5_000, 99),
            S::Closing { awaiting: vec![2] },
            vec![],
        ),
        // Rule 12.
        row(
            failed("b", T::Timeout, &[]),
            E::Retry,
            ctx(5_000, 7),
            opening(att("b", 7, &[], true, 0, None), false).with_started(5_000),
            vec![open("b", 7, 0), arm(7, 20_000)],
        ),
        row(
            failed("b", T::Timeout, &[3]),
            E::Retry,
            ctx(5_000, 7),
            opening(att("b", 7, &[3], false, 0, None), false).with_started(5_000),
            vec![],
        ),
        row(
            S::Playing(a1_prev.clone()),
            E::Previous,
            ctx(5_000, 9),
            selecting("z", 5_000, Some(a1_prev.clone()), &[], Some("a")),
            vec![debounce("z"), info("z")],
        ),
        row(
            failed("b", T::Timeout, &[]),
            E::Previous,
            ctx(5_000, 9),
            selecting("a", 5_000, None, &[], Some("b")),
            vec![debounce("a"), info("a")],
        ),
    ];
    // Plex handles close with their own reference (one stop call), and the zap remembers the family.
    let px = Playing {
        handle: handle_with("a", 1, plex(1)),
        ..playing("a", 1)
    };
    rows.push(row(
        S::Playing(px.clone()),
        E::Stop,
        ctx(5_000, 99),
        S::Closing { awaiting: vec![1] },
        vec![
            X::StopEngine,
            X::Close {
                generation: 1,
                close: plex(1),
                via: CloseVia::LiveStreams,
            },
        ],
    ));
    rows.push(row(
        selecting("b", 100, Some(px), &[], Some("a")),
        E::DebounceElapsed(c("b")),
        ctx(450, 2),
        opening(
            att(
                "b",
                2,
                &[1],
                false,
                0,
                Some(AfterClose {
                    family: CloseFamily::Plex,
                    issued: 450,
                    finished: None,
                }),
            ),
            false,
        )
        .with_started(450),
        vec![
            X::StopEngine,
            X::Close {
                generation: 1,
                close: plex(1),
                via: CloseVia::LiveStreams,
            },
        ],
    ));
    // Rule 13: visibility and backgrounding never close anything, whatever the state.
    for s in [
        S::Playing(acked),
        sel_b_prior,
        opening_b(true, &[], None, false),
        retuning(att("a", 3, &[], true, 0, None), 1, &[]),
    ] {
        rows.push(rej(s.clone(), E::Visible(false)));
        rows.push(rej(s, E::Background(true)));
    }
    // Plus a few specific rejections.
    rows.push(rej(S::Playing(a1.clone()), E::Select(c("a"))));
    rows.push(rej(
        S::Playing(acked_again),
        E::StartAcked { generation: 1 },
    ));
    rows.push(rej(S::Playing(a1), E::StartAcked { generation: 7 }));
    rows.push(rej(
        selecting("b", 1, None, &[], None),
        E::DebounceElapsed(c("other")),
    ));
    rows.push(rej(
        opening_b(false, &[1], None, false),
        E::Closed { generation: 77 },
    ));
    rows.push(rej(
        opening_b(false, &[1], None, false),
        E::Timeout { generation: 2 },
    ));
    rows.push(rej(
        opening_b(true, &[], None, false),
        E::OpenFailed {
            generation: 77,
            cause: T::NotFound,
        },
    ));
    rows.push(rej(
        S::Closing { awaiting: vec![1] },
        E::Closed { generation: 9 },
    ));
    rows
}

trait Fix {
    fn with_started(self, t: i64) -> S;
    fn retry_as(self, generation: u64, delay: u32) -> S;
}
impl Fix for S {
    fn with_started(self, t: i64) -> S {
        match self {
            S::Opening {
                attempt, retried, ..
            } => S::Opening {
                attempt,
                started: t,
                retried,
            },
            o => o,
        }
    }
    fn retry_as(self, generation: u64, delay: u32) -> S {
        match self {
            S::Opening {
                mut attempt,
                retried,
                started,
            } => {
                attempt.generation = generation;
                attempt.delay_ms = delay;
                S::Opening {
                    attempt,
                    started,
                    retried,
                }
            }
            o => o,
        }
    }
}
trait AttemptExt {
    fn no_prev(self) -> Attempt;
}
impl AttemptExt for Attempt {
    fn no_prev(self) -> Attempt {
        Attempt {
            previous: None,
            ..self
        }
    }
}
fn failed_no_prev(ch: &str, cause: T, awaiting: &[u64]) -> S {
    S::Failed {
        channel: c(ch),
        cause,
        previous: None,
        awaiting: awaiting.to_vec(),
    }
}

/// Representative states and events whose ids match nothing: every pair that does not move on
/// such an event is rejected and must stay unchanged without effects.
fn rejected() -> Vec<Row> {
    let states = [
        S::Idle,
        selecting("b", 100, None, &[], None),
        opening_b(true, &[], None, false),
        S::Playing(playing("a", 1)),
        retuning(att("a", 3, &[], true, 0, None), 1, &[]),
        failed_no_prev("b", T::Timeout, &[]),
        S::Closing { awaiting: vec![1] },
    ];
    let events = [
        E::DebounceElapsed(c("zz")),
        E::OpenFailed {
            generation: 99,
            cause: T::NotFound,
        },
        E::Timeout { generation: 99 },
        E::StartAcked { generation: 99 },
        E::EngineFirstFrame,
        E::EngineLost(L::Network),
        E::Stop,
        E::Closed { generation: 99 },
        E::Previous,
        E::Retry,
        E::Visible(false),
        E::Background(true),
    ];
    let mut rows = Vec::new();
    for s in &states {
        for e in &events {
            let moves = matches!(
                (s_name(s), e_name(e)),
                ("Playing", "EngineLost")
                    | ("Failed", "Retry")
                    | (
                        "Playing" | "Selecting" | "Opening" | "Retuning" | "Failed",
                        "Stop"
                    )
            );
            if !moves {
                rows.push(rej(s.clone(), e.clone()));
            }
        }
    }
    rows
}

#[test]
fn live_session_table() {
    let rows: Vec<Row> = accepted().into_iter().chain(rejected()).collect();
    let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    for r in &rows {
        pairs.insert((s_name(&r.from), e_name(&r.event)));
        let (to, fx) = LiveSession::from(r.from.clone()).reduce(r.event.clone(), r.ctx);
        assert_eq!(*to.phase(), r.to, "{:?} + {:?}", r.from, r.event);
        assert_eq!(fx, r.fx, "{:?} + {:?} effects", r.from, r.event);
    }
    let states = [
        "Idle",
        "Selecting",
        "Opening",
        "Playing",
        "Retuning",
        "Failed",
        "Closing",
    ];
    let events = [
        "Select",
        "DebounceElapsed",
        "Opened",
        "OpenFailed",
        "Timeout",
        "StartAcked",
        "EngineFirstFrame",
        "EngineLost",
        "Stop",
        "Closed",
        "Previous",
        "Retry",
        "Visible",
        "Background",
    ];
    for s in states {
        for e in events {
            assert!(pairs.contains(&(s, e)), "no row for {s} + {e}");
        }
    }
    assert_eq!(rows.len(), 158, "row count");
}

/// A stream that was closed is settled: a repeated `Opened` for it is ignored, so the server never
/// sees a second close (it would free another viewer's tuner). Rows run from several states.
#[test]
fn opened_again_after_closed_has_no_effects() {
    let starts = [
        (S::Closing { awaiting: vec![9] }, "Closing"),
        (selecting("b", 1, None, &[9], None), "Selecting"),
        (opening_b(true, &[9], None, false), "Opening"),
        (
            S::Playing(Playing {
                awaiting: vec![9],
                ..playing("a", 1)
            }),
            "Playing",
        ),
        (failed("b", T::Timeout, &[9]), "Failed"),
    ];
    for (from, name) in starts {
        let (settled, _) =
            LiveSession::from(from).reduce(E::Closed { generation: 9 }, ctx(5_000, 99));
        let (again, fx) = settled.reduce(E::Opened(handle("b", 9)), ctx(5_000, 100));
        assert_eq!(again, settled, "{name}: state after the repeated Opened");
        assert!(fx.is_empty(), "{name}: repeated Opened emitted {fx:?}");
    }
    // The plain Idle case: the last close finished, then the same open lands again.
    let (idle, _) = LiveSession::from(S::Closing { awaiting: vec![9] })
        .reduce(E::Closed { generation: 9 }, ctx(5_000, 99));
    assert_eq!(*idle.phase(), S::Idle);
    let (idle, fx) = idle.reduce(E::Opened(handle("b", 9)), ctx(5_000, 100));
    assert_eq!((idle.phase(), fx), (&S::Idle, vec![]));
    // A late open of a generation that was never closed is still closed, exactly once.
    let (late, fx) = LiveSession::idle().reduce(E::Opened(handle("b", 8)), ctx(5_000, 101));
    assert_eq!(fx, vec![close(8, CloseVia::LiveStreams)]);
    let (late, fx) = late.reduce(E::Opened(handle("b", 8)), ctx(5_000, 102));
    assert_eq!(*late.phase(), S::Closing { awaiting: vec![8] });
    assert!(fx.is_empty());
}
