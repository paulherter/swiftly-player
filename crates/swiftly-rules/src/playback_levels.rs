//! Port of PlaybackLevels.swift.
//!
//! The playback speeds, sleep timer steps and the running-time text of the player.

use crate::whole_number::capped;

/// The playback speeds the player offers. (`SpeedLevels.values`)
pub const SPEED_VALUES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

/// The sleep timer steps, in minutes. (`SleepTimes.values`)
pub const SLEEP_TIMES: [i64; 5] = [15, 30, 45, 60, 90];

/// "1,25×" / "1.25×" / "1×": the number as `value.formatted(.number)` writes it (up to three
/// fraction digits, trailing zeros trimmed) with the given decimal separator, then "×".
/// (`PlaybackLevels.swift:20-22`)
///
/// Foundation note: `.number` also applies the locale's digits and grouping; for the five
/// speeds only the decimal separator matters, which is why only that is a parameter.
pub fn speed_label(value: f32, decimal_separator: &str) -> String {
    let fixed = format!("{:.3}", f64::from(value));
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    let number = if trimmed == "-0" { "0" } else { trimmed };
    format!("{}×", number.replace('.', decimal_separator))
}

/// The running time in the player: "1:23" or "1:23:45". Deliberately not locale-aware.
/// Nonsense (NaN, infinite, negative) gives "0:00". (`PlaybackLevels.swift:36-44`)
pub fn play_time_text(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".to_owned();
    }
    let whole = capped(seconds);
    let (s, m, h) = (whole % 60, (whole / 60) % 60, whole / 3600);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "One billion effectively means unlimited" (`BitratesLimit.opened`).
pub const BITRATE_OPENED: i64 = 1_000_000_000;

/// The bitrate limit reported to the server (`BitratesLimit.of`): none when "Always Direct
/// Play" is on or the configured limit is zero or less, otherwise Mbit/s as bit/s.
pub fn bitrate_limit_of(always_direct_play: bool, megabit: i64) -> i64 {
    if always_direct_play || megabit <= 0 {
        BITRATE_OPENED
    } else {
        megabit.saturating_mul(1_000_000)
    }
}

/// The kind of network the device is on right now. Hosts report it; desktop and TV always say `Wifi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    /// Wi-Fi, Ethernet or any other unmetered link.
    Wifi,
    /// Mobile data (metered).
    Mobile,
}

/// "As on Wi-Fi": the stored value of the mobile limit when the user never set one.
pub const MOBILE_LIMIT_FOLLOWS_WIFI: i64 = -1;

/// The bitrate limit for a request on `network`. On Wi-Fi it is [`bitrate_limit_of`] of the
/// normal limit; on mobile data the mobile limit counts unless it is [`MOBILE_LIMIT_FOLLOWS_WIFI`]
/// (then nothing changes). "Always Direct Play" means no limit on either network.
pub fn max_bitrate(
    network: NetworkKind,
    always_direct_play: bool,
    wifi_megabit: i64,
    mobile_megabit: i64,
) -> i64 {
    let megabit = match network {
        NetworkKind::Wifi => wifi_megabit,
        NetworkKind::Mobile if mobile_megabit == MOBILE_LIMIT_FOLLOWS_WIFI => wifi_megabit,
        NetworkKind::Mobile => mobile_megabit,
    };
    bitrate_limit_of(always_direct_play, megabit)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Swift: levels()
    #[test]
    fn levels() {
        assert_eq!(SPEED_VALUES, [0.75, 1.0, 1.25, 1.5, 2.0]);
        assert_eq!(SLEEP_TIMES, [15, 30, 45, 60, 90]);
    }

    // Swift: wholeNumber()
    #[test]
    fn whole_number() {
        assert_eq!(speed_label(1.0, ","), "1×");
        assert_eq!(speed_label(2.0, ","), "2×");
    }

    // Swift: separatorCharacter()
    #[test]
    fn separator_character() {
        let text = speed_label(1.25, ",");
        assert!(text.ends_with('×'));
        assert!(!text.contains("125"));
        assert_eq!(text, "1,25×");
        assert_eq!(speed_label(1.25, "."), "1.25×");
        assert_eq!(speed_label(0.75, "."), "0.75×");
    }

    // Swift: short()
    #[test]
    fn short() {
        assert_eq!(play_time_text(0.0), "0:00");
        assert_eq!(play_time_text(65.0), "1:05");
        assert_eq!(play_time_text(3599.0), "59:59");
    }

    // Swift: long()
    #[test]
    fn long() {
        assert_eq!(play_time_text(3600.0), "1:00:00");
        assert_eq!(play_time_text(5025.0), "1:23:45");
    }

    // Swift: unsinn()
    #[test]
    fn nonsense() {
        assert_eq!(play_time_text(-5.0), "0:00");
        assert_eq!(play_time_text(f64::NAN), "0:00");
        assert_eq!(play_time_text(f64::INFINITY), "0:00");
    }

    #[test]
    fn network_picks_the_limit() {
        use NetworkKind::{Mobile, Wifi};
        let mb = 1_000_000;
        // Unset mobile limit: same as today on both networks.
        assert_eq!(max_bitrate(Wifi, false, 20, -1), 20 * mb);
        assert_eq!(max_bitrate(Mobile, false, 20, -1), 20 * mb);
        assert_eq!(max_bitrate(Mobile, false, 0, -1), BITRATE_OPENED);
        // Own mobile limit; Wi-Fi is untouched.
        assert_eq!(max_bitrate(Mobile, false, 20, 4), 4 * mb);
        assert_eq!(max_bitrate(Wifi, false, 20, 4), 20 * mb);
        // Mobile "unlimited" while Wi-Fi is capped.
        assert_eq!(max_bitrate(Mobile, false, 8, 0), BITRATE_OPENED);
        // Always Direct Play opens both.
        assert_eq!(max_bitrate(Mobile, true, 8, 4), BITRATE_OPENED);
        assert_eq!(max_bitrate(Wifi, true, 8, 4), BITRATE_OPENED);
    }

    #[test]
    fn bitrate_limit_table() {
        // (always direct play, configured Mbit/s, expected bit/s). Wi-Fi and mobile pass their own Mbit/s value.
        let cases: [(bool, i64, i64); 12] = [
            (false, 20, 20_000_000),
            (false, 8, 8_000_000),
            (false, 1, 1_000_000),
            (false, 0, BITRATE_OPENED),
            (false, -1, BITRATE_OPENED),
            (false, i64::MIN, BITRATE_OPENED),
            (true, 20, BITRATE_OPENED),
            (true, 0, BITRATE_OPENED),
            (true, -1, BITRATE_OPENED),
            (false, 1000, 1_000_000_000),
            (false, i64::MAX, i64::MAX),
            (true, i64::MAX, BITRATE_OPENED),
        ];
        for (direct, mbit, want) in cases {
            assert_eq!(
                bitrate_limit_of(direct, mbit),
                want,
                "direct={direct} mbit={mbit}"
            );
        }
    }
}
