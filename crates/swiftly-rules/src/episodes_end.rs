//! Port of EpisodesEnd.swift (`EpisodeEnd`).
//!
//! When an episode counts as "finished", and what happens then: the **button** (an offer) and
//! the **automatic advance** (an action) are different questions.

/// Below this runtime (seconds) nothing is checked.
pub const MIN_RUNTIME: f64 = 300.0;
/// From here an episode counts as nearly done: this many seconds before the end ...
pub const SECONDS_LEFT: f64 = 150.0;
/// ... or at this share of the runtime, whichever comes first.
pub const SHARE: f64 = 0.96;
/// How long after opening playback does not advance by itself (seconds).
pub const RAMP_UP_IDLE: f64 = 5.0;

/// Whether the "Next episode" button is offered. (`EpisodesEnd.swift:33-36`)
pub fn button_show(position: f64, duration: f64) -> bool {
    if duration <= MIN_RUNTIME {
        return false;
    }
    (duration - position) <= SECONDS_LEFT || (position / duration) >= SHARE
}

/// Is playback at the end of the file? (`EpisodesEnd.swift:56-58`)
pub fn at_end(position: f64, duration: f64) -> bool {
    duration > 60.0 && position >= duration - 1.0
}

/// A file of a minute or less that has played to its end ([`at_end`] ignores those, so a card
/// opened in the last seconds of a very short episode still finishes its countdown).
pub fn short_at_end(position: f64, duration: f64) -> bool {
    duration > 0.0 && duration <= 60.0 && position >= duration - 1.0
}

/// Whether playback advances to the next episode by itself: not while the card counts down
/// (`card_counts`), not within [`RAMP_UP_IDLE`] seconds of opening, only for files longer
/// than a minute and at the end. (`EpisodesEnd.swift:70-77`)
pub fn advance(position: f64, duration: f64, since_open: f64, card_counts: bool) -> bool {
    // Swift guards are `sinceOpen > ramp` and `duration > 60`: NaN fails them.
    if card_counts
        || since_open.is_nan()
        || since_open <= RAMP_UP_IDLE
        || duration.is_nan()
        || duration <= 60.0
    {
        return false;
    }
    position >= duration - 1.0
}

/// A title that stops this share of its length early did not run out ...
const CUT_SHORT_SHARE: f64 = 0.1;
/// ... with at least this many seconds of tolerance (a clock that reports late) ...
const CUT_SHORT_MIN: f64 = 2.0;
/// ... and at most this many (a length the server wrote down a little too long).
const CUT_SHORT_MAX: f64 = 30.0;

/// Whether playback stopped well before the known length: the stream broke off, this is no end. `reached` is the last
/// position really played (or jumped to), not the length an engine shows once it stopped. Without a known length there
/// is nothing to compare, and the end counts.
pub fn cut_short(reached: f64, length: f64) -> bool {
    if !length.is_finite() || length <= 0.0 {
        return false;
    }
    let slack = (length * CUT_SHORT_SHARE).clamp(CUT_SHORT_MIN, CUT_SHORT_MAX);
    reached.is_nan() || reached < length - slack
}

/// What stands when a title has run out: the question of [`closes_at_end`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleEnd {
    /// The last position really played or jumped to.
    pub reached: f64,
    /// The known length (0: unknown).
    pub length: f64,
    /// A live channel.
    pub live: bool,
    /// A next episode exists, whether or not it starts by itself.
    pub follows: bool,
    /// Something must not be taken away: a finger on the timeline, an open menu.
    pub kept_open: bool,
}

/// **The one rule for the end of a title:** it ran out, nothing follows, so the player closes by itself, back to the page
/// before it. Asked once the engine is at the end; never for a channel, a broken stream, or while someone is at it.
pub fn closes_at_end(end: &TitleEnd) -> bool {
    !end.live && !end.follows && !end.kept_open && !cut_short(end.reached, end.length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_that_ran_out_closes_the_player() {
        let end = TitleEnd {
            reached: 3599.8,
            length: 3600.0,
            live: false,
            follows: false,
            kept_open: false,
        };
        assert!(closes_at_end(&end));
        assert!(!closes_at_end(&TitleEnd { live: true, ..end }));
        assert!(!closes_at_end(&TitleEnd {
            follows: true,
            ..end
        }));
        assert!(!closes_at_end(&TitleEnd {
            kept_open: true,
            ..end
        }));
        assert!(!closes_at_end(&TitleEnd {
            reached: 1800.0,
            ..end
        }));
    }

    #[test]
    fn an_end_long_before_the_length_is_a_broken_stream() {
        assert!(cut_short(3500.0, 3600.0));
        assert!(
            !cut_short(3580.0, 3600.0),
            "a runtime written down too long"
        );
        assert!(cut_short(9.0, 12.0));
        assert!(!cut_short(11.5, 12.0));
        assert!(!cut_short(5.0, 0.0), "no known length");
        assert!(!cut_short(5.0, f64::NAN));
        assert!(cut_short(f64::NAN, 3600.0));
    }

    // Swift: EpisodesEndTests.button
    #[test]
    fn button() {
        assert!(button_show(3500.0, 3600.0));
        assert!(!button_show(1800.0, 3600.0));
    }

    // Swift: short()
    #[test]
    fn short() {
        assert!(!button_show(200.0, 240.0));
    }

    // Swift: advance()
    #[test]
    fn advance_only_at_end() {
        assert!(!advance(3500.0, 3600.0, 600.0, false));
        assert!(advance(3599.5, 3600.0, 600.0, false));
        // The case with `:start-time`: no advance within the settling period.
        assert!(!advance(3721.0, 3721.0, 0.6, false));
        assert!(advance(3721.0, 3721.0, 6.0, false));
    }

    // Swift: EpisodesCardTests.endDoesNotSwitchPastCountdown (the `OfferingLayer` part is
    // not ported; the card counting is passed in as `true`).
    #[test]
    fn end_does_not_switch_past_countdown() {
        assert!(!advance(1500.0, 1500.0, 600.0, true));
        // Without a card (cancelled or none) as before.
        assert!(advance(1500.0, 1500.0, 600.0, false));
    }

    #[test]
    fn short_files_end_too() {
        assert!(short_at_end(4.5, 5.0));
        assert!(!short_at_end(3.0, 5.0));
        assert!(!short_at_end(3599.5, 3600.0), "long files have at_end");
        assert!(!short_at_end(0.0, 0.0));
    }

    // Swift: EpisodesCardTests.atEndLimit
    #[test]
    fn at_end_limit() {
        assert!(at_end(1499.0, 1500.0));
        assert!(!at_end(1498.0, 1500.0));
    }
}
