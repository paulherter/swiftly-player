//! The guide screen's data state: one enum, one `reduce`, effects as data (plan 4.1).
//!
//! The generation check of answers (G-5) stays with the guide view model, which drops stale answers
//! before they reach this machine.

use crate::model::{GuideFailure, UtcMs};

/// A live guide older than this is shown as cached and refreshed (15 min).
pub const STALE_AFTER_MS: i64 = 15 * 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideState {
    Idle,
    Loading,
    Cached {
        refreshing: bool,
        fetched: UtcMs,
    },
    Live {
        fetched: UtcMs,
    },
    Stale {
        fetched: UtcMs,
        failure: GuideFailure,
    },
    /// `fetched` is the age of the cache that stays readable (0 without cache).
    Offline {
        has_cache: bool,
        fetched: UtcMs,
    },
    Empty,
    /// `NoLiveTv` or `NeedsPremiere`.
    NoLiveTv(GuideFailure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideEvent {
    Open {
        cache_rows: usize,
        fetched: Option<UtcMs>,
    },
    Begin,
    Answered {
        rows: usize,
        at: UtcMs,
    },
    /// A later try brought the programs a failed load left out.
    CaughtUp {
        at: UtcMs,
    },
    /// A second empty answer in a row: the server really has nothing, the cache goes.
    Cleared,
    Failed(GuideFailure),
    WentOffline,
    CameBack,
    Cancelled,
    Reset,
    Tick(UtcMs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideEffect {
    /// Start a network refresh of the guide.
    Fetch,
}

pub fn reduce(state: &GuideState, event: GuideEvent) -> (GuideState, Vec<GuideEffect>) {
    use GuideEffect::Fetch;
    use GuideEvent as E;
    use GuideState as S;
    match (state, event) {
        (_, E::Reset) => (S::Idle, vec![]),
        (S::Idle, E::Open { cache_rows: 0, .. }) => (S::Loading, vec![Fetch]),
        (S::Idle, E::Open { fetched, .. }) => (
            S::Cached {
                refreshing: false,
                fetched: fetched.unwrap_or(0),
            },
            vec![],
        ),
        (S::Cached { fetched, .. } | S::Live { fetched } | S::Stale { fetched, .. }, E::Begin) => (
            S::Cached {
                refreshing: true,
                fetched: *fetched,
            },
            vec![Fetch],
        ),
        (S::Loading, E::Answered { rows: 0, .. }) => (S::Empty, vec![]),
        (S::Stale { .. }, E::CaughtUp { at }) => (S::Live { fetched: at }, vec![]),
        // An empty answer while the cache holds rows is no update (the server may be refreshing
        // its own guide): the cache stays and the refresh is over.
        (
            S::Cached {
                refreshing: true,
                fetched,
            },
            E::Answered { rows: 0, .. },
        ) => (
            S::Cached {
                refreshing: false,
                fetched: *fetched,
            },
            vec![],
        ),
        (
            S::Loading
            | S::Cached {
                refreshing: true, ..
            },
            E::Answered { at, .. },
        ) => (S::Live { fetched: at }, vec![]),
        (
            S::Cached {
                refreshing: true, ..
            },
            E::Cleared,
        ) => (S::Empty, vec![]),
        (S::Loading, E::Failed(f @ (GuideFailure::NoLiveTv | GuideFailure::NeedsPremiere))) => {
            (S::NoLiveTv(f), vec![])
        }
        (S::Loading, E::Failed(f)) => (
            S::Stale {
                fetched: 0,
                failure: f,
            },
            vec![],
        ),
        (S::Cached { fetched, .. }, E::Failed(f)) => (
            S::Stale {
                fetched: *fetched,
                failure: f,
            },
            vec![],
        ),
        (S::Loading, E::WentOffline) => (
            S::Offline {
                has_cache: false,
                fetched: 0,
            },
            vec![],
        ),
        (
            S::Cached { fetched, .. } | S::Live { fetched } | S::Stale { fetched, .. },
            E::WentOffline,
        ) => (
            S::Offline {
                has_cache: true,
                fetched: *fetched,
            },
            vec![],
        ),
        (
            S::Offline {
                has_cache: true,
                fetched,
            },
            E::CameBack,
        ) => (
            S::Cached {
                refreshing: true,
                fetched: *fetched,
            },
            vec![Fetch],
        ),
        (
            S::Offline {
                has_cache: false, ..
            },
            E::CameBack,
        ) => (S::Loading, vec![Fetch]),
        (S::Loading, E::Cancelled) => (S::Idle, vec![]),
        (
            S::Cached {
                refreshing: true,
                fetched,
            },
            E::Cancelled,
        ) => (
            S::Cached {
                refreshing: false,
                fetched: *fetched,
            },
            vec![],
        ),
        (S::Live { fetched }, E::Tick(now)) if now - fetched > STALE_AFTER_MS => (
            S::Cached {
                refreshing: false,
                fetched: *fetched,
            },
            vec![],
        ),
        (s, _) => (s.clone(), vec![]),
    }
}
