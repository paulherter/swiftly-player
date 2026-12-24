//! The Winter snow field (Rust-Pool/abn9-schnee-belege/REZEPT.md): where every flake stands at a moment. Nothing is
//! stepped or stored: a flake's place is a formula of the snow's own clock and a seeded hash, so a pause, a slow frame
//! or a new width never makes it jump, stand still or start anew, and the same moment always draws the same picture.
//! The same steps as `Werkzeuge/gen-snow-recipe.py` (its probe values are this module's test), `SnowFall.swift` and
//! `WinterSnow.kt`.
use crate::snow_generated::*;
use std::f64::consts::PI;

/// lowbias32: one 32-bit integer hash.
fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

/// A repeatable number in [0, 1) for flake (or gust) `i` and a salt, from the recipe's seed.
pub fn unit(i: u32, salt: u32) -> f64 {
    f64::from(mix(
        SNOW_SEED ^ mix(i.wrapping_mul(0x9E37_79B9).wrapping_add(salt))
    )) / 4_294_967_296.0
}

fn lerp((a, b): (f32, f32), t: f64) -> f64 {
    f64::from(a) + (f64::from(b) - f64::from(a)) * t
}

/// What a flake is: all of it follows from one share `t` (big = near: fast, sharp, bright, most wind).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowFlake {
    pub size: f32,
    pub speed: f32,
    pub opacity: f32,
    pub blur: f32,
    pub wind_share: f32,
    /// Whole falls per loop: its period is `loop / falls`.
    pub falls: u32,
    /// A six-armed crystal in front of the content; otherwise a soft dot behind it.
    pub crystal: bool,
}

/// The way down: from `-edge` to `reach + edge`.
fn travel() -> f64 {
    f64::from(SNOW_REACH) + 2.0 * f64::from(SNOW_EDGE)
}

/// How many whole falls a flake of this speed makes per loop (at least one), so the field repeats every loop.
fn falls(speed: f64) -> u32 {
    ((SNOW_LOOP * speed / travel()).round() as u32).max(1)
}

/// Flake numbers from here on are the crystals in front; below it the soft dots behind the content.
pub const CRYSTAL: u32 = 65_536;

pub fn flake(i: u32) -> SnowFlake {
    if i >= CRYSTAL {
        // The crystals: their own few, evenly spread between their bounds, sharp.
        let t = unit(i, 1);
        let falls = falls(lerp(SNOW_CRYSTAL_SPEED, t));
        return SnowFlake {
            size: lerp(SNOW_CRYSTAL_SIZE, t) as f32,
            speed: (f64::from(falls) * travel() / SNOW_LOOP) as f32,
            falls,
            opacity: lerp(SNOW_CRYSTAL_OPACITY, t) as f32,
            blur: 0.0,
            wind_share: lerp(SNOW_CRYSTAL_WIND_SHARE, t) as f32,
            crystal: true,
        };
    }
    let t = unit(i, 1).powf(f64::from(SNOW_SIZE_POWER));
    let size = lerp(SNOW_SIZE, t);
    let falls = falls(lerp(SNOW_SPEED, t));
    SnowFlake {
        size: size as f32,
        speed: (f64::from(falls) * travel() / SNOW_LOOP) as f32,
        falls,
        opacity: lerp(SNOW_OPACITY, t) as f32,
        blur: lerp(SNOW_BLUR, t) as f32,
        wind_share: lerp(SNOW_WIND_SHARE, t) as f32,
        crystal: false,
    }
}

/// How many dots a page of this width shows: grows slower than the width (`widthPower`), so a TV or a wide window is
/// calmer than a phone, not just wider.
pub fn count(width: f32) -> u32 {
    ((SNOW_COUNT as f32 * (width / SNOW_PER_WIDTH).powf(SNOW_WIDTH_POWER)).round() as u32).max(1)
}

/// How many crystals a page of this width shows (the same curve).
pub fn crystal_count(width: f32) -> u32 {
    ((SNOW_CRYSTAL_COUNT as f32 * (width / SNOW_CRYSTAL_PER_WIDTH).powf(SNOW_WIDTH_POWER)).round()
        as u32)
        .max(1)
}

/// Every flake number of a page this wide: the dots, then the crystals.
pub fn flakes(width: f32) -> impl Iterator<Item = u32> {
    (0..count(width)).chain(CRYSTAL..CRYSTAL + crystal_count(width))
}

/// The sideways way gust `j` has carried a flake of full wind share by `t`: rare, soft, fading in and out.
fn gust_at(j: i64, t: f64) -> f64 {
    let (every, length) = (SNOW_GUST_EVERY, SNOW_GUST_LENGTH);
    // The gusts repeat with the loop.
    let j32 = j.rem_euclid((SNOW_LOOP / SNOW_GUST_EVERY).round() as i64) as u32;
    let start = j as f64 * every + unit(j32, 6) * (every - length);
    let sign = if unit(j32, 7) < 0.5 { -1.0 } else { 1.0 };
    let strength = SNOW_GUST_STRENGTH * (0.5 + 0.5 * unit(j32, 8));
    let tau = (t - start).clamp(0.0, length);
    sign * strength * (tau / 2.0 - length / (4.0 * PI) * (2.0 * PI * tau / length).sin())
}

/// The gusts' sideways way between two moments.
fn gust_shift(t0: f64, t: f64) -> f64 {
    let every = SNOW_GUST_EVERY;
    let first = (t0 / every).floor() as i64 - 1;
    let last = (t / every).floor() as i64;
    (first..=last).map(|j| gust_at(j, t) - gust_at(j, t0)).sum()
}

/// Where flake `i` stands at `t` seconds of the snow's clock on a page `width` points wide: x from the left edge,
/// y from the top (it falls from `-edge` to `reach + edge`, then starts again at a new place).
pub fn position(i: u32, t: f64, width: f32) -> (f32, f32) {
    let f = flake(i);
    let edge = f64::from(SNOW_EDGE);
    let period = SNOW_LOOP / f64::from(f.falls);
    let speed = travel() / period;
    let s = t + unit(i, 2) * period;
    let k = (s / period).floor();
    let into = s - k * period;
    let y = -edge + into * speed;
    let span = f64::from(width) + 2.0 * edge;
    let salt =
        3u32.wrapping_add(7919u32.wrapping_mul((k as i64).rem_euclid(i64::from(f.falls)) as u32));
    let x = unit(i, salt) * span + f64::from(f.wind_share) * gust_shift(t - into, t);
    (((x.rem_euclid(span)) - edge) as f32, y as f32)
}

/// A crystal's turn at `t` (radians).
pub fn turn(i: u32, t: f64) -> f32 {
    let spin = f64::from(SNOW_SPIN);
    (unit(i, 4) * 2.0 * PI + (unit(i, 5) * 2.0 - 1.0) * spin * t) as f32
}

/// The fade toward the reach: full until 62 % of it, gone at the reach.
pub fn fade(y: f32) -> f32 {
    ((SNOW_REACH - y) / (SNOW_REACH * 0.38)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same flakes as the reference field in the generator (and so as Swift and Kotlin).
    #[test]
    fn lands_on_the_reference_probes() {
        for (i, t, w, x, y, size) in SNOW_PROBES {
            let (px, py) = position(i, t, w);
            assert!(
                (px - x).abs() < 0.01 && (py - y).abs() < 0.01,
                "flake {i} at {t} s, {w} wide: {px},{py} vs {x},{y}"
            );
            assert!((flake(i).size - size).abs() < 0.001);
        }
    }

    /// Wider pages get more flakes, but slower than the width: a TV is calmer than a phone.
    #[test]
    fn counts_follow_the_width_curve() {
        for (w, dots, crystals) in SNOW_COUNT_PROBES {
            assert_eq!(count(w), dots, "dots at {w}");
            assert_eq!(crystal_count(w), crystals, "crystals at {w}");
        }
        assert!(crystal_count(1920.) < 2 * crystal_count(402.));
    }

    /// The crystal picture of a phone never comes back within five minutes (0.5 s steps, at least 2 s apart): a repeat
    /// would be every crystal within 8 pt of where it stood before.
    #[test]
    fn no_crystal_picture_repeats_within_five_minutes() {
        let crystals: Vec<u32> = flakes(402.).filter(|&i| i >= CRYSTAL).collect();
        let pics: Vec<Vec<(f32, f32)>> = (0..=600)
            .map(|k| {
                crystals
                    .iter()
                    .map(|&i| position(i, k as f64 * 0.5, 402.))
                    .collect()
            })
            .collect();
        for b in 0..pics.len() {
            for a in 0..b.saturating_sub(3) {
                let same = pics[a]
                    .iter()
                    .zip(&pics[b])
                    .all(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1) < 8.);
                assert!(
                    !same,
                    "the picture at {} s comes back at {} s",
                    a as f64 * 0.5,
                    b as f64 * 0.5
                );
            }
        }
    }

    #[test]
    fn many_small_few_big_and_big_is_fast_sharp_bright() {
        let all: Vec<SnowFlake> = (0..1000).map(flake).collect();
        // The dots behind are never crystals; the crystals in front are their own few, big, sharp and bright.
        assert!(all.iter().all(|f| !f.crystal));
        for c in (CRYSTAL..CRYSTAL + 50).map(flake) {
            assert!(
                c.crystal
                    && (10.0..=16.0).contains(&c.size)
                    && c.blur == 0.0
                    && c.opacity >= 0.7
                    && c.speed <= 50.0,
                "{c:?}"
            );
        }
        assert_eq!(
            flakes(430.).filter(|&i| i >= CRYSTAL).count(),
            SNOW_CRYSTAL_COUNT
        );
        let small = all.iter().filter(|f| f.size < 5.0).count();
        assert!(small > 400, "{small}");
        let (a, b) = (flake(5), flake(11));
        assert!(a.size < b.size && a.speed < b.speed && a.opacity < b.opacity && a.blur > b.blur);
    }

    #[test]
    fn moves_smoothly_and_never_freezes() {
        // Between two frames 1/120 s apart a flake moves by its speed alone (or starts again at the top).
        for i in 0..40 {
            let f = flake(i);
            let (_, y0) = position(i, 12.0, 800.0);
            let (_, y1) = position(i, 12.0 + 1.0 / 120.0, 800.0);
            let dy = y1 - y0;
            assert!(
                (dy - f.speed / 120.0).abs() < 0.01 || dy < 0.0,
                "flake {i}: {dy}"
            );
        }
    }

    #[test]
    fn a_new_width_never_moves_a_flake_down_or_up() {
        for i in 0..20 {
            assert_eq!(position(i, 33.3, 430.0).1, position(i, 33.3, 1920.0).1);
        }
    }
}
