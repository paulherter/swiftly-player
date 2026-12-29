//! "Open the settings", asked from anywhere in the app: the profile menu, a page that names a setting. The suite opens the
//! window with its next frame, over whatever is in front ([`crate::suite::Suite::open_settings`]).

use std::cell::Cell;

thread_local! {
    static WANTED: Cell<bool> = const { Cell::new(false) };
}

/// Asks for the settings window.
pub fn request_settings() {
    WANTED.set(true);
}

/// Whether it was asked for, once.
pub(crate) fn take() -> bool {
    WANTED.take()
}
