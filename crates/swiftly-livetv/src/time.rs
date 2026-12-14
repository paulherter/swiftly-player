//! Time helpers: 30-minute rounding and local day boundaries over UTC milliseconds.

use crate::model::UtcMs;

pub const MINUTE_MS: i64 = 60_000;
pub const HALF_HOUR_MS: i64 = 30 * MINUTE_MS;
pub const HOUR_MS: i64 = 60 * MINUTE_MS;
pub const DAY_MS: i64 = 24 * HOUR_MS;

/// The local zone, supplied by the platform (DST-correct).
pub trait ZoneOffset {
    /// Offset of local time from UTC, in minutes, at the given instant.
    fn offset_minutes(&self, utc_ms: UtcMs) -> i32;
}

/// A zone with one constant offset (tests, zones without DST).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedOffset(pub i32);

impl ZoneOffset for FixedOffset {
    fn offset_minutes(&self, _utc_ms: UtcMs) -> i32 {
        self.0
    }
}

/// Rounds down to a multiple of 30 minutes on the UTC clock.
pub fn round_down_30(ms: UtcMs) -> UtcMs {
    ms.div_euclid(HALF_HOUR_MS) * HALF_HOUR_MS
}

/// Rounds down to :00 or :30 of the local clock (differs from UTC rounding only for zones whose
/// offset is not a multiple of 30 minutes).
pub fn round_down_30_local(ms: UtcMs, offset_min: i32) -> UtcMs {
    let off = i64::from(offset_min) * MINUTE_MS;
    round_down_30(ms + off) - off
}

/// Start of the local day containing `utc_ms` for one fixed offset, as UTC ms.
pub fn day_start_local(utc_ms: UtcMs, offset_min: i32) -> UtcMs {
    let off = i64::from(offset_min) * MINUTE_MS;
    (utc_ms + off).div_euclid(DAY_MS) * DAY_MS - off
}

/// Start of the local day containing `utc_ms` in a zone whose offset may change inside the day:
/// the earliest instant whose local date is that day's date.
pub fn day_start_in(zone: &dyn ZoneOffset, utc_ms: UtcMs) -> UtcMs {
    let local_day =
        |u: UtcMs| (u + i64::from(zone.offset_minutes(u)) * MINUTE_MS).div_euclid(DAY_MS);
    let day = local_day(utc_ms);
    // That date's midnight under each offset of the last day; it counts only if that offset is
    // really in effect at the instant (a DST step may sit in between).
    let midnight = [0, DAY_MS, DAY_MS + HOUR_MS]
        .into_iter()
        .map(|back| zone.offset_minutes(utc_ms - back))
        .map(|off| day * DAY_MS - i64::from(off) * MINUTE_MS)
        .filter(|&m| m <= utc_ms && local_day(m) == day && local_day(m - 1) < day)
        .min();
    midnight.unwrap_or_else(|| {
        // A step forward skipped midnight: the day starts at the step. Local dates only grow
        // across a forward step, so search for the first instant of `day`.
        let (mut lo, mut hi) = (utc_ms - DAY_MS - 2 * HOUR_MS, utc_ms);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if local_day(mid) >= day {
                hi = mid
            } else {
                lo = mid
            }
        }
        hi
    })
}

/// Start of the next local day after the one containing `utc_ms`.
pub fn next_day_start_in(zone: &dyn ZoneOffset, utc_ms: UtcMs) -> UtcMs {
    // Days are 23 to 25 hours long: 30 hours after local midnight is always inside the next day.
    day_start_in(zone, day_start_in(zone, utc_ms) + 30 * HOUR_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_start_after_a_step_back_is_the_real_midnight() {
        // Offset +5:01 until hour 524, then +4:01: local midnight 528:00 happens once, at 522:59 UTC.
        struct Z;
        impl ZoneOffset for Z {
            fn offset_minutes(&self, t: UtcMs) -> i32 {
                if t >= 524 * HOUR_MS { 241 } else { 301 }
            }
        }
        let t = 547 * HOUR_MS + 17 * MINUTE_MS;
        let s = day_start_in(&Z, t);
        assert_eq!(s, 522 * HOUR_MS + 59 * MINUTE_MS);
        assert_eq!(day_start_in(&Z, s), s);
    }

    #[test]
    fn rounds_down_including_negative() {
        assert_eq!(round_down_30(0), 0);
        assert_eq!(round_down_30(HALF_HOUR_MS - 1), 0);
        assert_eq!(round_down_30(HALF_HOUR_MS), HALF_HOUR_MS);
        assert_eq!(round_down_30(-1), -HALF_HOUR_MS);
    }

    #[test]
    fn local_rounding_for_odd_offset() {
        // Nepal +05:45: 00:10 UTC is 05:55 local, so :30 local is 05:30 local = 23:45 UTC the day before.
        let r = round_down_30_local(10 * MINUTE_MS, 345);
        assert_eq!(r, -15 * MINUTE_MS);
    }

    #[test]
    fn day_start_basic() {
        assert_eq!(day_start_local(5 * HOUR_MS, 0), 0);
        // UTC+2: 23:00 UTC is 01:00 next local day; that day began at 22:00 UTC.
        assert_eq!(day_start_local(23 * HOUR_MS, 120), 22 * HOUR_MS);
    }
}
