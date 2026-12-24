//! How long a player waits for a stream that delivers no picture before it gives up.
//!
//! The one place for "when is it over": the core's own player asks it, and an app that runs its own engine (Android) asks it
//! through its door in `swiftly-uniffi` instead of trying again for ever.

/// Seconds without a picture before the player gives up: the same patience as for a start
/// (`START_WATCHDOG_SECONDS` in swiftly-playback).
pub const GIVE_UP_AFTER: f64 = 30.0;
/// New data within this many seconds: the stream is slow, not gone.
pub const DATA_FRESH: f64 = 4.0;

/// Whether the player stops waiting and shows "Verbindung unterbrochen" with "Erneut versuchen".
///
/// - `without_picture`: seconds since the title should play and no new picture came. Attempts to connect again do not reset
///   it; only a picture, a pause or a jump of the viewer does.
/// - `data_ago`: seconds since the last new bytes of the stream arrived; `None` when the engine cannot tell.
pub fn gives_up(without_picture: f64, data_ago: Option<f64>) -> bool {
    without_picture >= GIVE_UP_AFTER && data_ago.is_none_or(|ago| ago.is_nan() || ago >= DATA_FRESH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_stream_is_given_up_after_the_patience_of_a_start() {
        assert!(!gives_up(29.9, None));
        assert!(gives_up(30.0, None));
        assert!(gives_up(30.0, Some(30.0)));
        assert!(gives_up(300.0, Some(f64::INFINITY)));
        assert!(!gives_up(f64::NAN, None));
    }

    #[test]
    fn a_slow_stream_that_still_delivers_is_waited_for() {
        assert!(!gives_up(45.0, Some(1.0)));
        assert!(gives_up(45.0, Some(4.0)));
    }
}
