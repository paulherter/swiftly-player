//! Guard: the UI thread (the winit event loop) must never wait on the network or on a worker.
//!
//! The app marks its event-loop thread once ([`mark_ui_thread`]); every helper that blocks the calling thread on an
//! outside answer calls [`assert_not_ui_thread`] first. In debug builds and tests that panics when the caller is the
//! UI thread, so a blocking call reachable from a click handler fails in the test run and in dev builds, not as a
//! frozen window in the field. Release builds do nothing.

use std::cell::Cell;

thread_local! {
    static UI: Cell<bool> = const { Cell::new(false) };
}

/// Marks the calling thread as the UI thread.
pub fn mark_ui_thread() {
    UI.with(|c| c.set(true));
}

/// Whether the calling thread is the UI thread.
#[must_use]
pub fn is_ui_thread() -> bool {
    UI.with(Cell::get)
}

/// Debug builds: panics when the calling thread is the UI thread. `what` names the blocking call.
#[inline]
pub fn assert_not_ui_thread(what: &str) {
    debug_assert!(
        !is_ui_thread(),
        "{what} blocks the UI thread: run it on a worker and post the answer back"
    );
}

/// Waits for `rx` for at most `timeout`; refuses (debug) to do so on the UI thread.
///
/// # Errors
/// The channel closed or the time ran out.
pub fn blocking_recv<T>(
    what: &str,
    rx: &std::sync::mpsc::Receiver<T>,
    timeout: std::time::Duration,
) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
    assert_not_ui_thread(what);
    rx.recv_timeout(timeout)
}
