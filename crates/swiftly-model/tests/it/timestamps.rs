//! Timestamps as servers send them: with `Z`, with an offset, without any zone (Jellyfin's own
//! format, read as UTC) and with up to seven fractional digits all give the same instant.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use proptest::prelude::*;
use swiftly_model::parse_timestamp;

const BASE: &str = "2026-11-29T22:15:30";

#[test]
fn zone_suffix_offset_no_zone_and_fractions_give_the_same_utc() {
    let z = parse_timestamp(&format!("{BASE}Z")).expect("Z");
    assert_eq!(parse_timestamp("2026-11-30T00:15:30+02:00"), Some(z));
    assert_eq!(parse_timestamp("2026-11-29T17:15:30-05:00"), Some(z));
    assert_eq!(parse_timestamp(BASE), Some(z), "no zone is UTC");
    for frac in ["", ".0", ".0000000", ".5", ".1234567"] {
        let want = z + format!("0{frac}").parse::<f64>().unwrap_or(0.0);
        for zone in ["Z", ""] {
            let got = parse_timestamp(&format!("{BASE}{frac}{zone}")).expect(frac);
            assert!((got - want).abs() < 1e-6, "{frac}{zone}");
        }
    }
    assert_eq!(parse_timestamp(&format!("{BASE}.")), None);
    assert_eq!(parse_timestamp(&format!("{BASE}Zjunk")), None);
}

/// Days since 1970 for a civil date (test-side reference, independent of the crate).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let r = secs.rem_euclid(86_400);
    (y, m, d, r / 3600, r % 3600 / 60, r % 60)
}

fn text(secs: i64, offset_min: i64, frac: &str, zone: &str) -> String {
    let (y, mo, d, h, mi, s) = civil(secs + offset_min * 60);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}{frac}{zone}")
}

proptest! {
    #[test]
    fn every_spelling_of_an_instant_reads_to_the_same_utc(
        secs in days(2000, 1, 1) * 86_400..days(2100, 1, 1) * 86_400,
        digits in 0usize..=7,
        frac_value in 0u32..10_000_000,
        offset in -14i64 * 4..=14 * 4,
    ) {
        let offset_min = offset * 15;
        let frac = if digits == 0 {
            String::new()
        } else {
            let all = format!("{frac_value:07}");
            format!(".{}", &all[..digits])
        };
        let sign = if offset_min < 0 { '-' } else { '+' };
        let zone = format!("{sign}{:02}:{:02}", offset_min.abs() / 60, offset_min.abs() % 60);
        let want = secs as f64 + format!("0{frac}").parse::<f64>().unwrap_or(0.0);
        let utc_z = parse_timestamp(&text(secs, 0, &frac, "Z")).expect("Z");
        let utc_bare = parse_timestamp(&text(secs, 0, &frac, "")).expect("bare");
        let shifted = parse_timestamp(&text(secs, offset_min, &frac, &zone)).expect("offset");
        prop_assert!((utc_z - want).abs() < 1e-6);
        prop_assert_eq!(utc_z, utc_bare);
        prop_assert_eq!(utc_z, shifted);
    }
}
