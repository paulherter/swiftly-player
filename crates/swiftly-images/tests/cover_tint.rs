//! `cover_tint` on synthetic images only. The expected values come from running the reference `tint.py`
//! (`dominant` and `tint`) on the same pixels, written to PNG with Pillow 13.

use proptest::prelude::*;
use swiftly_images::color::oklab;
use swiftly_images::{CoverTint, TintCache, cover_tint};

fn image(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let mut v = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = f(x, y);
            v.extend_from_slice(&[r, g, b, 255]);
        }
    }
    v
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn roles(t: &CoverTint) -> [String; 4] {
    [hex(t.header_top), hex(t.deep), hex(t.mini), hex(t.card)]
}

#[track_caller]
fn expect(t: &CoverTint, hue: f64, chroma: f64, k: f64, roles_hex: [&str; 4]) {
    assert!((t.hue - hue).abs() < 1e-6, "hue {} vs {hue}", t.hue);
    assert!(
        (t.chroma - chroma).abs() < 1e-9,
        "chroma {} vs {chroma}",
        t.chroma
    );
    assert!(
        (t.colourfulness - k).abs() < 1e-9,
        "k {} vs {k}",
        t.colourfulness
    );
    assert_eq!(roles(t), roles_hex.map(String::from));
}

#[test]
fn solid_colour() {
    let t = cover_tint(&image(64, 64, |_, _| [200, 60, 40]), 64, 64).unwrap();
    expect(
        &t,
        31.209394224473087,
        0.18003574260459287,
        0.1800357426045929,
        ["#5E2219", "#280804", "#4B1E17", "#4E1B13"],
    );
}

#[test]
fn vivid_green_is_walked_into_the_gamut() {
    let t = cover_tint(&image(64, 64, |_, _| [0, 255, 80]), 64, 64).unwrap();
    expect(
        &t,
        145.5243054557081,
        0.2693589636390224,
        0.2693589636390224,
        ["#104418", "#011A04", "#133716", "#0C3812"],
    );
}

#[test]
fn two_hues_the_larger_area_wins() {
    let t = cover_tint(
        &image(64, 64, |x, _| {
            if x < 40 {
                [30, 90, 200]
            } else {
                [220, 160, 30]
            }
        }),
        64,
        64,
    )
    .unwrap();
    expect(
        &t,
        261.306600871566,
        0.18230144536943138,
        0.16914433048021543,
        ["#1C3666", "#05132C", "#192D51", "#162C55"],
    );
}

#[test]
fn grey_white_and_black_covers_give_the_neutral_tint() {
    let neutral = ["#383838", "#141414", "#2E2E2E", "#2E2E2E"].map(String::from);
    for px in [[128, 128, 128], [255, 255, 255], [0, 0, 0]] {
        let t = cover_tint(&image(64, 64, |_, _| px), 64, 64).unwrap();
        assert_eq!(roles(&t), neutral, "{px:?}");
        assert!(t.chroma < 1e-9 && t.colourfulness < 1e-6, "{px:?}");
    }
}

#[test]
fn nearly_grey_cover_is_scaled_down() {
    let t = cover_tint(&image(64, 64, |_, _| [120, 124, 130]), 64, 64).unwrap();
    expect(
        &t,
        258.350664510153,
        0.0026683906747733493,
        0.010331293577811734,
        ["#373839", "#131415", "#2D2E2F", "#2D2E2F"],
    );
}

#[test]
fn larger_images_are_averaged_down_like_pillow_box() {
    // 2:1, exact averaging of a checkerboard.
    let t = cover_tint(
        &image(128, 128, |x, y| {
            if (x + y) % 2 == 0 {
                [200, 40, 40]
            } else {
                [40, 40, 200]
            }
        }),
        128,
        128,
    )
    .unwrap();
    expect(
        &t,
        327.79494220578647,
        0.1493182083420758,
        0.1493182083420758,
        ["#50244F", "#200920", "#40203F", "#421D42"],
    );
    // 100 -> 64: fractional box weights.
    let t = cover_tint(
        &image(100, 100, |x, y| {
            [(x * 255 / 99) as u8, 80, (y * 255 / 99) as u8]
        }),
        100,
        100,
    )
    .unwrap();
    assert!((t.hue - 277.0177873355244).abs() < 0.05, "hue {}", t.hue);
    assert!(
        (t.chroma - 0.1901572643543448).abs() < 0.002,
        "chroma {}",
        t.chroma
    );
    let want = ["#2D3165", "#0E102C", "#252950", "#252855"];
    for (got, want) in [t.header_top, t.deep, t.mini, t.card].iter().zip(want) {
        let w = u32::from_str_radix(&want[1..], 16).unwrap();
        let w = [(w >> 16) as i32, (w >> 8 & 0xFF) as i32, (w & 0xFF) as i32];
        for i in 0..3 {
            assert!(
                (i32::from(got[i]) - w[i]).abs() <= 1,
                "{} vs {want}",
                hex(*got)
            );
        }
    }
}

#[test]
fn wrong_buffer_sizes_give_none() {
    assert!(cover_tint(&[], 0, 0).is_none());
    assert!(cover_tint(&[0; 12], 2, 2).is_none());
}

#[test]
fn cache_is_capped_and_remembers() {
    let mut cache = TintCache::new();
    let px = image(8, 8, |_, _| [200, 60, 40]);
    let first = cache.tint_for("cover-0", &px, 8, 8).unwrap();
    assert_eq!(cache.remembered("cover-0"), Some(&first));
    // A known key does not look at the pixels again.
    assert_eq!(cache.tint_for("cover-0", &[], 0, 0), Some(first));
    for i in 1..(TintCache::AT_MOST + 20) {
        cache.insert(&format!("cover-{i}"), first);
    }
    assert_eq!(cache.len(), TintCache::AT_MOST);
    assert!(cache.remembered("cover-0").is_none());
    assert!(
        cache
            .remembered(&format!("cover-{}", TintCache::AT_MOST + 19))
            .is_some()
    );
}

proptest! {
    #[test]
    fn tint_is_deterministic_and_on_its_lightness(
        w in 1usize..40, h in 1usize..40, seed in any::<u64>(),
    ) {
        let mut s = seed | 1;
        let mut next = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 24) as u8 };
        let px: Vec<u8> = (0..w * h * 4).map(|_| next()).collect();
        let a = cover_tint(&px, w, h).unwrap();
        prop_assert_eq!(Some(a), cover_tint(&px, w, h));
        prop_assert!((0.0..360.0).contains(&a.hue));
        prop_assert!(a.chroma >= 0.0 && a.colourfulness >= 0.0);
        for (rgb, l) in [(a.header_top, 0.34), (a.deep, 0.19), (a.mini, 0.30), (a.card, 0.30)] {
            let (lab_l, _, _) = oklab(f64::from(rgb[0]) / 255.0, f64::from(rgb[1]) / 255.0, f64::from(rgb[2]) / 255.0);
            prop_assert!((lab_l - l).abs() < 0.02, "L {lab_l} for role {l}");
        }
    }
}
