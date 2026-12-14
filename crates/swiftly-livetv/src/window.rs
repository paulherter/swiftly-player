//! The guide window: origin, end, rebase and the time ruler (G-1, G-4, G-6).

use crate::model::{GuideWindow, UtcMs};
use crate::time::{
    HALF_HOUR_MS, HOUR_MS, MINUTE_MS, ZoneOffset, day_start_in, next_day_start_in,
    round_down_30_local,
};

/// One tick of the time ruler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulerTick {
    pub at: UtcMs,
    /// Minutes from the window origin.
    pub minute: u32,
    /// Local clock at the tick.
    pub local_hour: u8,
    pub local_minute: u8,
}

impl RulerTick {
    /// The label as the ruler shows it: the local clock as `05:00`.
    pub fn label(&self) -> String {
        format!("{:02}:{:02}", self.local_hour, self.local_minute)
    }
}

impl GuideWindow {
    /// G-1: origin is `now` rounded down to :00/:30; the window runs to the later of 12 hours
    /// after the origin and the end of that local day.
    pub fn at(now: UtcMs, zone: &dyn ZoneOffset) -> Self {
        let tz = zone.offset_minutes(now);
        let origin = round_down_30_local(now, tz);
        let end = (origin + 12 * HOUR_MS).max(next_day_start_in(zone, now));
        Self {
            origin,
            end,
            now,
            day_start_local: day_start_in(zone, now),
            tz_offset_min: tz,
        }
    }

    /// G-1, another day: origin is the day start, the window covers that local day.
    pub fn for_day(day_utc_ms: UtcMs, now: UtcMs, zone: &dyn ZoneOffset) -> Self {
        let origin = day_start_in(zone, day_utc_ms);
        Self {
            origin,
            end: next_day_start_in(zone, origin),
            now,
            day_start_local: origin,
            tz_offset_min: zone.offset_minutes(origin),
        }
    }

    /// The same window with a new clock value (the 60 s tick).
    pub fn with_now(self, now: UtcMs) -> Self {
        Self { now, ..self }
    }

    /// G-4: a new window when `now` has left this one or the local day changed; `None` while it
    /// still holds. A window for a future day (`now < origin`) never rebases.
    pub fn rebase(&self, now: UtcMs, zone: &dyn ZoneOffset) -> Option<Self> {
        if now < self.origin {
            return None;
        }
        let left = now >= self.end;
        let day_changed = day_start_in(zone, now) != self.day_start_local;
        (left || day_changed).then(|| Self::at(now, zone))
    }

    /// Duration in minutes.
    pub fn minutes(&self) -> u32 {
        u32::try_from((self.end - self.origin).div_euclid(MINUTE_MS)).unwrap_or(0)
    }

    /// G-4: whether `now` lies inside the window (the now line is drawn).
    pub fn contains_now(&self) -> bool {
        self.now >= self.origin && self.now < self.end
    }

    /// G-6: ticks every 30 minutes from the origin up to (not including) the end. The local clock
    /// of each tick uses the zone offset at that tick, so a DST step inside the window shows.
    pub fn ruler(&self, zone: &dyn ZoneOffset) -> Vec<RulerTick> {
        let mut ticks = Vec::new();
        let mut at = self.origin;
        let mut minute = 0u32;
        while at < self.end {
            let local = (at + i64::from(zone.offset_minutes(at)) * MINUTE_MS)
                .rem_euclid(24 * HOUR_MS)
                / MINUTE_MS;
            ticks.push(RulerTick {
                at,
                minute,
                local_hour: (local / 60) as u8,
                local_minute: (local % 60) as u8,
            });
            at += HALF_HOUR_MS;
            minute += 30;
        }
        ticks
    }

    /// G-6: the minute to centre on at the start (the now line, clamped into the window).
    pub fn initial_scroll_minute(&self) -> u32 {
        let now = self.now.clamp(self.origin, self.end);
        u32::try_from((now - self.origin).div_euclid(MINUTE_MS)).unwrap_or(0)
    }
}
