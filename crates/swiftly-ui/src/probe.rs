//! Where a frame of the interface spends its time: how often a view was built again and how long its phases took. The app's
//! frame statistics (`--stats`) and the page-opening frame budget read it; the counters cost two clock reads per phase.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// One phase of building the tree again after the inputs changed.
#[derive(Clone, Copy)]
pub enum Phase {
    /// The page's view function: the node tree, text measured and shaped.
    View,
    /// Matching the new tree to the old one (state carried over).
    Reconcile,
    /// Layout of the whole tree.
    Layout,
    /// Placing the layout into the nodes and building the lazy items near the window.
    Apply,
    /// Everything else of the rebuild: exits, ghosts, focus.
    Rest,
    /// Painting the tree into a draw list.
    Paint,
}

static COUNT: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static TOTAL_REBUILDS: AtomicU64 = AtomicU64::new(0);
static TOTAL_REBUILD_US: AtomicU64 = AtomicU64::new(0);
static US: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Counts a rebuild.
pub(crate) fn rebuilt() {
    COUNT.fetch_add(1, Ordering::Relaxed);
    TOTAL_REBUILDS.fetch_add(1, Ordering::Relaxed);
}

/// Rebuilds since the start and the milliseconds they took (view, reconcile, layout, apply, rest). Never reset, so two
/// readings give what one frame did, next to [`take`] which the frame statistics reset.
pub fn totals() -> (u64, f64) {
    (
        TOTAL_REBUILDS.load(Ordering::Relaxed),
        TOTAL_REBUILD_US.load(Ordering::Relaxed) as f64 / 1000.0,
    )
}

/// Counts a painted frame.
pub(crate) fn painted() {
    FRAMES.fetch_add(1, Ordering::Relaxed);
}

/// Adds the time since `since` to `phase` and returns the new instant.
pub(crate) fn lap(phase: Phase, since: Instant) -> Instant {
    let now = Instant::now();
    let us = now.duration_since(since).as_micros() as u64;
    US[phase as usize].fetch_add(us, Ordering::Relaxed);
    if !matches!(phase, Phase::Paint) {
        TOTAL_REBUILD_US.fetch_add(us, Ordering::Relaxed);
    }
    now
}

/// What the counters hold.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Times a view was built again.
    pub rebuilds: u64,
    /// Frames painted.
    pub frames: u64,
    /// Milliseconds in the phases of a rebuild: view, reconcile, layout, apply, rest.
    pub rebuild_ms: [f64; 5],
    /// Milliseconds painting.
    pub paint_ms: f64,
}

impl Snapshot {
    /// The sum of the rebuild phases.
    pub fn rebuild_total_ms(&self) -> f64 {
        self.rebuild_ms.iter().sum()
    }
}

/// Reads the counters and sets them back to zero.
pub fn take() -> Snapshot {
    let ms = |i: usize| US[i].swap(0, Ordering::Relaxed) as f64 / 1000.0;
    Snapshot {
        rebuilds: COUNT.swap(0, Ordering::Relaxed),
        frames: FRAMES.swap(0, Ordering::Relaxed),
        rebuild_ms: [ms(0), ms(1), ms(2), ms(3), ms(4)],
        paint_ms: ms(5),
    }
}

static KINDS: std::sync::Mutex<Vec<(&'static str, u64, u64)>> = std::sync::Mutex::new(Vec::new());

/// Counts one rebuild of the view with inputs of type `kind` that took `us` microseconds.
pub(crate) fn rebuilt_kind(kind: &'static str, us: u64) {
    if let Ok(mut k) = KINDS.lock() {
        match k.iter_mut().find(|(n, _, _)| *n == kind) {
            Some(e) => {
                e.1 += 1;
                e.2 += us;
            }
            None => k.push((kind, 1, us)),
        }
    }
}

/// Rebuilds since the last call by the type of the view's inputs: `(type name, count, milliseconds)`. Tells which of
/// the screens rebuilt, not just how often.
pub fn take_kinds() -> Vec<(&'static str, u64, f64)> {
    KINDS
        .lock()
        .map(|mut k| {
            std::mem::take(&mut *k)
                .into_iter()
                .map(|(n, c, us)| (n, c, us as f64 / 1000.0))
                .collect()
        })
        .unwrap_or_default()
}

thread_local! {
    static DRAWN: std::cell::RefCell<Option<std::collections::BTreeSet<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Collects every text this thread paints from now on, for the test that looks for the wrong language on a screen.
/// Release builds never collect.
#[doc(hidden)]
pub fn collect_drawn_texts() {
    DRAWN.with(|d| *d.borrow_mut() = Some(std::collections::BTreeSet::new()));
}

/// The texts painted since [`collect_drawn_texts`]; collecting ends.
#[doc(hidden)]
pub fn drawn_texts() -> std::collections::BTreeSet<String> {
    DRAWN.with(|d| d.borrow_mut().take()).unwrap_or_default()
}

/// A text was painted.
#[inline]
pub(crate) fn drew(text: &str) {
    if cfg!(debug_assertions) {
        DRAWN.with(|d| {
            if let Some(all) = d.borrow_mut().as_mut()
                && !all.contains(text)
            {
                all.insert(text.to_owned());
            }
        });
    }
}
