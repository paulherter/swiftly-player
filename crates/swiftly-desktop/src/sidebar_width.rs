//! The one sidebar width every page reads: open (`SIZE_SIDEBAR_WIDTH`, 220) or folded away (0), animated between the two.
//!
//! The Mac folds its sidebar with the View menu item "Seitenleiste ausblenden" (Ctrl-Cmd-S, `SwiftlyApp.swift:134-141`):
//! `withAnimation(Theme.tokenPage) { sidebarHidden.toggle() }`, the sidebar leaves with `.move(edge: .leading)` and the
//! page column slides left with it (`MainView.swift:145-166`). `Theme.tokenPage` is the page curve `easeOut(0.18)`
//! (`feel::page`). The state is kept in `macSidebarHidden` (an `@AppStorage`), here in the app's settings store.
//!
//! Every page that draws a sidebar, offsets its content by it or places the window's arrows next to it reads [`width`];
//! the suite advances the value once per frame ([`tick`]) so all of them see the same number in that frame.

use std::cell::RefCell;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_ui::{Animated, Motion};

/// The settings key of the Mac's `@AppStorage` (`MainView.sidebarHiddenKey`).
pub const KEY: &str = "macSidebarHidden";

/// The width of the open sidebar.
pub const OPEN: f32 = dsk::SIZE_SIDEBAR_WIDTH;

thread_local! {
    static WIDTH: RefCell<Animated> = RefCell::new(Animated::new(f64::from(OPEN)));
    /// The View-menu state (what `macSidebarHidden` stores).
    static FOLDED: RefCell<bool> = const { RefCell::new(false) };
}

fn target_now() -> f64 {
    if hidden() { 0.0 } else { f64::from(OPEN) }
}

/// The sidebar's width now (0 folded away, [`OPEN`] open, in between while it moves), as of the last [`tick`].
#[must_use]
pub fn width() -> f32 {
    WIDTH.with(|w| w.borrow().value() as f32)
}

/// Whether the sidebar is folded away (or on its way there).
#[must_use]
pub fn hidden() -> bool {
    FOLDED.with(|f| *f.borrow())
}

/// Whether the sidebar is moving.
#[must_use]
pub fn animating() -> bool {
    WIDTH.with(|w| w.borrow().is_active())
}

/// Moves the value to the time `now` (ms, the app clock).
pub fn tick(now: f64) {
    WIDTH.with(|w| w.borrow_mut().advance(now));
}

/// Folds the sidebar away or brings it back with the page curve (`reduce`: Reduce Motion, a short linear fade of the width).
pub fn set_hidden(hidden: bool, now: f64, reduce: bool) {
    FOLDED.with(|f| *f.borrow_mut() = hidden);
    let target = target_now();
    WIDTH.with(|w| {
        w.borrow_mut()
            .set_target(target, now, swiftly_ui::feel::page().resolved(reduce));
    });
}

/// Sets the state without an animation (what was stored at the start).
pub fn restore(hidden: bool) {
    FOLDED.with(|f| *f.borrow_mut() = hidden);
    let target = target_now();
    WIDTH.with(|w| *w.borrow_mut() = Animated::new(target));
}

/// Toggles it; returns whether it is folded away afterwards.
pub fn toggle(now: f64, reduce: bool) -> bool {
    let to = !hidden();
    set_hidden(to, now, reduce);
    to
}

/// The `Motion` of the fold (for tests).
#[doc(hidden)]
#[must_use]
pub fn motion() -> Motion {
    swiftly_ui::feel::page()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_away_and_back_with_one_shared_value() {
        restore(false);
        assert_eq!(width(), OPEN);
        assert!(!hidden());
        assert!(toggle(1000.0, false));
        assert!(hidden());
        tick(1090.0);
        let mid = width();
        assert!(mid > 0.0 && mid < OPEN, "half way at 90 ms: {mid}");
        assert!(animating());
        // `motion.page` is a spring: over the 220 points it stands still a little over half a second after the start.
        tick(1000.0 + 700.0);
        assert_eq!(width(), 0.0);
        assert!(!animating());
        assert!(!toggle(2000.0, false));
        tick(2700.0);
        assert_eq!(width(), OPEN);
        restore(false);
    }

    #[test]
    fn reduce_motion_does_not_spring() {
        restore(false);
        set_hidden(true, 0.0, true);
        tick(10.0);
        assert!(width() > 0.0 && width() <= OPEN);
        tick(1000.0);
        assert_eq!(width(), 0.0);
        restore(false);
    }
}
