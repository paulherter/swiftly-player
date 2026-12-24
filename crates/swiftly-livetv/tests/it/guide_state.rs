//! Table test for the guide state machine (plan 4.1): every accepted row plus every rejected pair.
use std::collections::BTreeSet;
use swiftly_livetv::GuideFailure as F;
use swiftly_livetv::guide_state::{
    GuideEffect, GuideEvent as E, GuideState as S, STALE_AFTER_MS, reduce,
};

const FETCH: &[GuideEffect] = &[GuideEffect::Fetch];
const NONE: &[GuideEffect] = &[];

fn s_name(s: &S) -> &'static str {
    match s {
        S::Idle => "Idle",
        S::Loading => "Loading",
        S::Cached { .. } => "Cached",
        S::Live { .. } => "Live",
        S::Stale { .. } => "Stale",
        S::Offline { .. } => "Offline",
        S::Empty => "Empty",
        S::NoLiveTv(_) => "NoLiveTv",
    }
}

fn e_name(e: &E) -> &'static str {
    match e {
        E::Open { .. } => "Open",
        E::Begin => "Begin",
        E::Answered { .. } => "Answered",
        E::CaughtUp { .. } => "CaughtUp",
        E::Cleared => "Cleared",
        E::Failed(_) => "Failed",
        E::WentOffline => "WentOffline",
        E::CameBack => "CameBack",
        E::Cancelled => "Cancelled",
        E::Reset => "Reset",
        E::Tick(_) => "Tick",
    }
}

type Row = (S, E, S, &'static [GuideEffect]);

fn cached(refreshing: bool, fetched: i64) -> S {
    S::Cached {
        refreshing,
        fetched,
    }
}
fn stale(fetched: i64, failure: F) -> S {
    S::Stale { fetched, failure }
}
fn offline(has_cache: bool, fetched: i64) -> S {
    S::Offline { has_cache, fetched }
}
fn open(rows: usize, fetched: Option<i64>) -> E {
    E::Open {
        cache_rows: rows,
        fetched,
    }
}
fn answered(rows: usize, at: i64) -> E {
    E::Answered { rows, at }
}
/// "Unchanged, no effects".
fn rej(from: S, ev: E) -> Row {
    (from.clone(), ev, from, NONE)
}

fn accepted() -> Vec<Row> {
    let all = [
        S::Idle,
        S::Loading,
        cached(false, 100),
        cached(true, 100),
        S::Live { fetched: 100 },
        stale(100, F::Server),
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ];
    let mut rows: Vec<Row> = Vec::new();
    for s in all {
        rows.push((s, E::Reset, S::Idle, NONE));
    }
    rows.extend([
        (S::Idle, open(40, Some(100)), cached(false, 100), NONE),
        (S::Idle, open(40, None), cached(false, 0), NONE),
        (S::Idle, open(0, None), S::Loading, FETCH),
        (S::Idle, open(0, Some(100)), S::Loading, FETCH),
        (cached(false, 100), E::Begin, cached(true, 100), FETCH),
        (cached(true, 100), E::Begin, cached(true, 100), FETCH),
        (S::Live { fetched: 100 }, E::Begin, cached(true, 100), FETCH),
        (stale(100, F::Server), E::Begin, cached(true, 100), FETCH),
        (
            S::Loading,
            answered(12, 500),
            S::Live { fetched: 500 },
            NONE,
        ),
        (
            cached(true, 100),
            answered(12, 500),
            S::Live { fetched: 500 },
            NONE,
        ),
        (S::Loading, answered(0, 500), S::Empty, NONE),
        (cached(true, 100), E::Cleared, S::Empty, NONE),
        (
            stale(100, F::Server),
            E::CaughtUp { at: 9 },
            S::Live { fetched: 9 },
            NONE,
        ),
        // An empty answer never wipes a cache that holds rows: no update, cache stays.
        (
            cached(true, 100),
            answered(0, 500),
            cached(false, 100),
            NONE,
        ),
        (
            S::Loading,
            E::Failed(F::NoLiveTv),
            S::NoLiveTv(F::NoLiveTv),
            NONE,
        ),
        (
            S::Loading,
            E::Failed(F::NeedsPremiere),
            S::NoLiveTv(F::NeedsPremiere),
            NONE,
        ),
        (S::Loading, E::Failed(F::Server), stale(0, F::Server), NONE),
        (
            S::Loading,
            E::Failed(F::Offline),
            stale(0, F::Offline),
            NONE,
        ),
        (
            S::Loading,
            E::Failed(F::Unreadable),
            stale(0, F::Unreadable),
            NONE,
        ),
        (
            cached(true, 100),
            E::Failed(F::Server),
            stale(100, F::Server),
            NONE,
        ),
        (
            cached(false, 100),
            E::Failed(F::Unreadable),
            stale(100, F::Unreadable),
            NONE,
        ),
        (S::Loading, E::WentOffline, offline(false, 0), NONE),
        (cached(true, 100), E::WentOffline, offline(true, 100), NONE),
        (
            S::Live { fetched: 100 },
            E::WentOffline,
            offline(true, 100),
            NONE,
        ),
        (
            stale(100, F::Server),
            E::WentOffline,
            offline(true, 100),
            NONE,
        ),
        (offline(true, 100), E::CameBack, cached(true, 100), FETCH),
        (offline(false, 0), E::CameBack, S::Loading, FETCH),
        (S::Loading, E::Cancelled, S::Idle, NONE),
        (cached(true, 100), E::Cancelled, cached(false, 100), NONE),
        (
            S::Live { fetched: 100 },
            E::Tick(100 + STALE_AFTER_MS + 1),
            cached(false, 100),
            NONE,
        ),
    ]);
    rows
}

/// Pairs that are rejected on purpose, one row each.
fn rejected() -> Vec<Row> {
    let all = [
        S::Idle,
        S::Loading,
        cached(false, 100),
        cached(true, 100),
        S::Live { fetched: 100 },
        stale(100, F::Server),
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ];
    let mut rows: Vec<Row> = Vec::new();
    // Open only starts from Idle.
    for s in all.iter().filter(|s| **s != S::Idle) {
        rows.push(rej(s.clone(), open(10, Some(1))));
    }
    // Begin only refreshes data we already have.
    for s in [
        S::Idle,
        S::Loading,
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ] {
        rows.push(rej(s, E::Begin));
    }
    // Answers only land while a fetch runs.
    for s in [
        S::Idle,
        cached(false, 100),
        S::Live { fetched: 100 },
        stale(100, F::Server),
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ] {
        rows.push(rej(s.clone(), answered(5, 9)));
        rows.push(rej(s, answered(0, 9)));
    }
    // Failures: Live, Idle, Offline, Empty, NoLiveTv, Stale ignore them.
    for s in [
        S::Idle,
        S::Live { fetched: 100 },
        stale(100, F::Server),
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ] {
        rows.push(rej(s, E::Failed(F::Server)));
    }
    for s in [
        S::Idle,
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ] {
        rows.push(rej(s, E::WentOffline));
    }
    for s in all.iter().filter(|s| !matches!(s, S::Offline { .. })) {
        rows.push(rej(s.clone(), E::CameBack));
    }
    for s in [
        S::Idle,
        cached(false, 100),
        S::Live { fetched: 100 },
        stale(100, F::Server),
        offline(true, 100),
        S::Empty,
        S::NoLiveTv(F::NoLiveTv),
    ] {
        rows.push(rej(s, E::Cancelled));
    }
    // Only a stale guide catches up.
    for s in all.iter().filter(|s| !matches!(s, S::Stale { .. })) {
        rows.push(rej(s.clone(), E::CaughtUp { at: 9 }));
    }
    // A second empty answer in a row clears a refreshing cache; nothing else moves.
    for s in all.iter().filter(|s| **s != cached(true, 100)) {
        rows.push(rej(s.clone(), E::Cleared));
    }
    // Tick: only a Live guide older than 15 minutes moves (the boundary itself does not).
    for s in all.iter().filter(|s| !matches!(s, S::Live { .. })) {
        rows.push(rej(s.clone(), E::Tick(100 + STALE_AFTER_MS + 1)));
    }
    rows.push(rej(S::Live { fetched: 100 }, E::Tick(100 + STALE_AFTER_MS)));
    rows.push(rej(S::Live { fetched: 100 }, E::Tick(50)));
    rows
}

#[test]
fn guide_state_table() {
    let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    let rows: Vec<Row> = accepted().into_iter().chain(rejected()).collect();
    for (from, ev, to, fx) in &rows {
        pairs.insert((s_name(from), e_name(ev)));
        let (got, effects) = reduce(from, ev.clone());
        assert_eq!(&got, to, "{from:?} + {ev:?}");
        assert_eq!(effects.as_slice(), *fx, "{from:?} + {ev:?} effects");
    }
    // Every state x event pair has at least one row.
    let states = [
        "Idle", "Loading", "Cached", "Live", "Stale", "Offline", "Empty", "NoLiveTv",
    ];
    let events = [
        "Open",
        "Begin",
        "Answered",
        "CaughtUp",
        "Cleared",
        "Failed",
        "WentOffline",
        "CameBack",
        "Cancelled",
        "Reset",
        "Tick",
    ];
    for s in states {
        for e in events {
            assert!(pairs.contains(&(s, e)), "no row for {s} + {e}");
        }
    }
    assert_eq!(rows.len(), 117, "{} rows", rows.len());
}
