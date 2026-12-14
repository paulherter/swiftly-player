//! The time ruler on the two days a year the local clock steps (Europe/Berlin, 2026).
use swiftly_livetv::GuideWindow;
use swiftly_livetv::UtcMs;
use swiftly_livetv::time::{HOUR_MS, MINUTE_MS, ZoneOffset};

/// Milliseconds since 1970 for a UTC date and time.
fn utc(y: i64, m: i64, d: i64, h: i64) -> UtcMs {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    ((era * 146_097 + doe - 719_468) * 24 + h) * HOUR_MS
}

/// +1 h, +2 h from 29 March 01:00 UTC to 25 October 01:00 UTC.
struct Berlin;
impl ZoneOffset for Berlin {
    fn offset_minutes(&self, t: UtcMs) -> i32 {
        if (utc(2026, 3, 29, 1)..utc(2026, 10, 25, 1)).contains(&t) {
            120
        } else {
            60
        }
    }
}

/// `(hour, minute)` of every tick of the ruler.
fn labels(w: &GuideWindow) -> Vec<(u8, u8)> {
    w.ruler(&Berlin)
        .iter()
        .map(|t| (t.local_hour, t.local_minute))
        .collect()
}

/// The labels of a local day whose clock jumps by `jump_min` after tick `at_tick`.
fn expected(ticks: i64, at_tick: i64, jump_min: i64) -> Vec<(u8, u8)> {
    (0..ticks)
        .map(|i| {
            let m = i * 30 + if i >= at_tick { jump_min } else { 0 };
            ((m / 60) as u8, (m % 60) as u8)
        })
        .collect()
}

#[test]
fn the_ruler_skips_the_missing_hour_on_29_march() {
    // 23 hours: 00:00, 00:30, 01:00, 01:30, then 03:00 (the clock jumped from 02:00).
    let w = GuideWindow::for_day(utc(2026, 3, 29, 12), utc(2026, 3, 29, 12), &Berlin);
    assert_eq!((w.end - w.origin) / MINUTE_MS, 23 * 60);
    assert_eq!(labels(&w), expected(46, 4, 60));
}

#[test]
fn the_ruler_repeats_the_hour_on_25_october() {
    // 25 hours: 00:00 .. 02:30 in summer time, then 02:00 again in winter time.
    let w = GuideWindow::for_day(utc(2026, 10, 25, 12), utc(2026, 10, 25, 12), &Berlin);
    assert_eq!((w.end - w.origin) / MINUTE_MS, 25 * 60);
    assert_eq!(labels(&w), expected(50, 6, -60));
}
