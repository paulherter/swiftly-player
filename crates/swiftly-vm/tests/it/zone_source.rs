//! The host's time zone reaches the guide: UTC until it is installed, then the platform's zone, DST included.

use swiftly_livetv::time::{HOUR_MS, ZoneOffset};
use swiftly_livetv::{GuideWindow, UtcMs};
use swiftly_vm::{set_zone_source, system_zone};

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

#[test]
fn the_ruler_follows_the_installed_zone_through_a_dst_day() {
    let zone = system_zone();
    let noon = utc(2026, 3, 29, 12);
    let hours =
        |w: &GuideWindow| -> Vec<u8> { w.ruler(&*zone).iter().map(|t| t.local_hour).collect() };

    // Nothing installed: UTC.
    set_zone_source(None);
    let w = GuideWindow::at(utc(2026, 3, 28, 4) + 12 * 60_000, &*zone);
    assert_eq!(hours(&w)[0], 4);

    // Installed after the zone was handed out: the same handle now answers in local time.
    set_zone_source(Some(std::sync::Arc::new(Berlin)));
    let w = GuideWindow::at(utc(2026, 3, 28, 4) + 12 * 60_000, &*zone);
    assert_eq!(hours(&w)[0], 5, "winter: UTC+1");
    let day = GuideWindow::for_day(noon, noon, &*zone);
    let h = hours(&day);
    assert_eq!(h.len(), 46, "23 h on the day the clock jumps");
    assert!(!h.contains(&2), "02:00 does not exist on 29 March");
    let summer = GuideWindow::at(utc(2026, 7, 1, 4) + 12 * 60_000, &*zone);
    assert_eq!(hours(&summer)[0], 6, "summer: UTC+2");

    set_zone_source(None);
    assert_eq!(zone.offset_minutes(noon), 0);
}
