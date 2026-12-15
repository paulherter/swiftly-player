//! The bitrate limit per network: mobile data against Wi-Fi.

use swiftly_rules::playback_levels::{
    BITRATE_OPENED, MOBILE_LIMIT_FOLLOWS_WIFI,
    NetworkKind::{Mobile, Wifi},
    max_bitrate,
};

const MB: i64 = 1_000_000;

#[test]
fn wifi_ignores_the_mobile_limit() {
    assert_eq!(max_bitrate(Wifi, false, 20, 2), 20 * MB);
    assert_eq!(
        max_bitrate(Wifi, false, 20, MOBILE_LIMIT_FOLLOWS_WIFI),
        20 * MB
    );
    assert_eq!(max_bitrate(Wifi, false, 0, 2), BITRATE_OPENED);
}

#[test]
fn mobile_uses_its_own_limit_or_follows_wifi() {
    assert_eq!(max_bitrate(Mobile, false, 20, 2), 2 * MB);
    assert_eq!(
        max_bitrate(Mobile, false, 20, MOBILE_LIMIT_FOLLOWS_WIFI),
        20 * MB
    );
    assert_eq!(
        max_bitrate(Mobile, false, 0, MOBILE_LIMIT_FOLLOWS_WIFI),
        BITRATE_OPENED
    );
}

#[test]
fn mobile_zero_means_unlimited_even_when_wifi_is_capped() {
    assert_eq!(max_bitrate(Mobile, false, 8, 0), BITRATE_OPENED);
}

#[test]
fn always_direct_play_lifts_both_networks() {
    for n in [Wifi, Mobile] {
        assert_eq!(max_bitrate(n, true, 8, 2), BITRATE_OPENED);
    }
}

#[test]
fn a_negative_mobile_value_other_than_follow_is_unlimited_not_a_negative_rate() {
    assert_eq!(max_bitrate(Mobile, false, 20, -5), BITRATE_OPENED);
}

#[test]
fn huge_values_saturate_instead_of_overflowing() {
    assert_eq!(max_bitrate(Wifi, false, i64::MAX, 0), i64::MAX);
    assert_eq!(max_bitrate(Mobile, false, 1, i64::MAX), i64::MAX);
}
