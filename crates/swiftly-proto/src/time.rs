// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Jellyfin's date format without a date library: ISO 8601 UTC with seven fractional digits.

/// `2026-11-29T12:00:00.0000000Z` for a Unix time in milliseconds.
pub fn format_unix_ms(unix_ms: i64) -> String {
    let secs = unix_ms.div_euclid(1000);
    let millis = unix_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let in_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}0000Z",
        in_day / 3600,
        in_day % 3600 / 60,
        in_day % 60,
        millis
    )
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::format_unix_ms;

    #[test]
    fn formats_like_jellyfin() {
        assert_eq!(format_unix_ms(0), "1970-01-01T00:00:00.0000000Z");
        assert_eq!(
            format_unix_ms(1_795_953_600_000),
            "2026-11-29T12:00:00.0000000Z"
        );
        assert_eq!(
            format_unix_ms(1_795_953_600_123),
            "2026-11-29T12:00:00.1230000Z"
        );
        assert_eq!(
            format_unix_ms(951_782_400_000),
            "2000-02-29T00:00:00.0000000Z"
        );
        assert_eq!(format_unix_ms(-1), "1969-12-31T23:59:59.9990000Z");
    }
}
