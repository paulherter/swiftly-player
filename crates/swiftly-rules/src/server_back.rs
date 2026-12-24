//! When a page that says "the server does not answer" asks again by itself.
//!
//! A server that comes back tells nobody: without this rule the notice stood until someone pressed "Erneut versuchen". The
//! page asks only while it is on screen and the app is in front (the shell knows that); this is the schedule.

/// Seconds between two tries once the server has been away for a while.
pub const STEADY: f64 = 30.0;

/// Seconds to wait before the next try, after `tries` tries in a row that found no server: 3, 6, 12, 24, then every 30.
pub fn retry_after(tries: u32) -> f64 {
    match tries {
        0 => 3.0,
        1 => 6.0,
        2 => 12.0,
        3 => 24.0,
        _ => STEADY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_a_server_asks_soon_and_then_every_half_minute() {
        let waits: Vec<f64> = (0..7).map(retry_after).collect();
        assert_eq!(waits, [3.0, 6.0, 12.0, 24.0, 30.0, 30.0, 30.0]);
        assert!((retry_after(u32::MAX) - STEADY).abs() < f64::EPSILON);
    }
}
