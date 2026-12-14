//! The mood colour of a title page must not wait for the sharp picture: the BlurHash of the head picture (a 20 to 30
//! character string the server sends with the item) gives the same kind of hues at once (ledger row d-page1).
#![allow(clippy::unwrap_used)]

use swiftly_images::blurhash;
use swiftly_images::decode::downscale;
use swiftly_images::tone::{tones_from_blurhash, tones_from_rgba};

/// A reddish picture (the example hash of the BlurHash algorithm).
const RED: &str = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";
/// The hash the fixture gives its posters and backdrops.
const BLUE: &str = "L6PZfSi_.AyE_3t7t7R**0o#DgR4";

fn hue_gap(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

#[test]
fn a_blurhash_gives_hues_without_any_picture() {
    for hash in [RED, BLUE] {
        let tones = tones_from_blurhash(hash);
        assert!(!tones.is_empty(), "{hash}: no hues");
        assert!(tones.len() <= 5);
        assert!(tones.iter().all(|h| (0.0..360.0).contains(h)), "{tones:?}");
    }
}

#[test]
fn the_hues_match_those_counted_on_the_decoded_picture_itself() {
    // What the sharp path does: decode, downscale to 48, count. The hash route must land on the same dominant hue.
    for hash in [RED, BLUE] {
        let big = blurhash::decode(hash, 256, 144).unwrap();
        let sharp = tones_from_rgba(&downscale(big, 48).rgba);
        let fast = tones_from_blurhash(hash);
        assert!(!sharp.is_empty() && !fast.is_empty());
        assert!(
            hue_gap(sharp[0], fast[0]) < 12.0,
            "{hash}: sharp {sharp:?} vs hash {fast:?}"
        );
    }
}

#[test]
fn a_broken_hash_gives_no_hues() {
    assert!(tones_from_blurhash("").is_empty());
    assert!(tones_from_blurhash("short").is_empty());
    assert!(tones_from_blurhash("this is not a blurhash!!!").is_empty());
}
