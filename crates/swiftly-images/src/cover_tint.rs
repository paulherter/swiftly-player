//! Cover tint: the one rule the music app uses to colour the mini player, the now-playing sheet and
//! the album header from a cover. Port of the design reference `tint.py`, step for step.
//!
//! 1. Shrink the cover to 64 x 64 (area average, like Pillow's `BOX` filter) and convert every pixel to OKLCH.
//! 2. Dominant hue: 24 hue bins of 15 degrees, every pixel weighted by its chroma `C` (grey pixels count
//!    almost nothing). The winning bin is the one with the largest weight summed with its two neighbours. The hue is
//!    the chroma-weighted circular mean of the pixels within +-30 degrees of that bin; `Cdom` is the
//!    chroma-weighted mean `C` of the same pixels.
//! 3. Grey covers: colourfulness `k` is the mean `C` of all pixels. Below 0.04, `Cdom` is scaled by `k / 0.04`, so a
//!    black or white cover gives a near-neutral tint instead of a loud accent from a few pixels.
//! 4. Every role has a fixed lightness and a chroma cap: `C = min(Cdom * 0.8, Cmax)`, then lowered in steps of
//!    0.002 until the colour fits sRGB. The hue is kept.
//!
//! The pixels come from the platform (a 64 x 64 thumbnail, or any size: it is averaged down here); the
//! maths is shared. Alpha is ignored, as the reference converts to RGB.

use std::collections::HashMap;

use crate::color::{gamma, oklab, srgb_from_lab};

/// Side of the working image.
const SIDE: usize = 64;
/// Hue bins of the dominant-hue search.
const BINS: usize = 24;
/// Below this mean chroma a cover counts as grey.
const GREY_K: f64 = 0.04;
/// Share of the dominant chroma a tint keeps.
const C_SCALE: f64 = 0.8;
/// Chroma step of the gamut walk.
const GAMUT_STEP: f64 = 0.002;

/// A role's fixed lightness and chroma cap `(L, Cmax)`.
type Role = (f64, f64);
/// Album header top and now-playing top.
const HEADER_TOP: Role = (0.34, 0.090);
/// Now-playing bottom (runs out towards the surface).
const DEEP: Role = (0.19, 0.055);
/// Mini player fill.
const MINI: Role = (0.30, 0.070);
/// Start card caption.
const CARD: Role = (0.30, 0.080);

/// The tint of one cover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverTint {
    /// Dominant hue in degrees, 0..360.
    pub hue: f64,
    /// Dominant chroma `Cdom` (after the grey scaling).
    pub chroma: f64,
    /// Colourfulness `k`: mean chroma of all pixels.
    pub colourfulness: f64,
    /// Album header top, now-playing top (sRGB).
    pub header_top: [u8; 3],
    /// Now-playing bottom (sRGB).
    pub deep: [u8; 3],
    /// Mini player fill (sRGB).
    pub mini: [u8; 3],
    /// Start card caption (sRGB).
    pub card: [u8; 3],
}

/// Tint of a cover from RGBA pixels (four bytes each, row by row), any size; `None` when the buffer does not
/// hold `width * height` pixels or is empty.
pub fn cover_tint(rgba: &[u8], width: usize, height: usize) -> Option<CoverTint> {
    if width == 0 || height == 0 || rgba.len() != width * height * 4 {
        return None;
    }
    let small = box_resize(rgba, width, height);
    let (hue, chroma, colourfulness) = dominant(&small);
    let role = |(l, cmax): Role| tint(hue, chroma, l, cmax);
    Some(CoverTint {
        hue,
        chroma,
        colourfulness,
        header_top: role(HEADER_TOP),
        deep: role(DEEP),
        mini: role(MINI),
        card: role(CARD),
    })
}

/// Area average to 64 x 64, Pillow's `Image.BOX`: horizontal pass first, each pass rounded to 8 bit.
/// Returns RGB, three bytes a pixel.
fn box_resize(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let xs = box_weights(w, SIDE);
    let ys = box_weights(h, SIDE);
    // Horizontal pass: h rows of 64 pixels.
    let mut mid = vec![0u8; h * SIDE * 3];
    for y in 0..h {
        for (ox, (start, ws)) in xs.iter().enumerate() {
            for c in 0..3 {
                let mut acc = 0.0;
                for (i, wt) in ws.iter().enumerate() {
                    acc += wt * f64::from(rgba[(y * w + start + i) * 4 + c]);
                }
                mid[(y * SIDE + ox) * 3 + c] = round8(acc);
            }
        }
    }
    // Vertical pass.
    let mut out = vec![0u8; SIDE * SIDE * 3];
    for (oy, (start, ws)) in ys.iter().enumerate() {
        for x in 0..SIDE {
            for c in 0..3 {
                let mut acc = 0.0;
                for (i, wt) in ws.iter().enumerate() {
                    acc += wt * f64::from(mid[((start + i) * SIDE + x) * 3 + c]);
                }
                out[(oy * SIDE + x) * 3 + c] = round8(acc);
            }
        }
    }
    out
}

fn round8(v: f64) -> u8 {
    (v + 0.5).floor().clamp(0.0, 255.0) as u8
}

/// Per output pixel: first input index and normalised weights (Pillow's `precompute_coeffs` with the box filter).
fn box_weights(input: usize, output: usize) -> Vec<(usize, Vec<f64>)> {
    let scale = input as f64 / output as f64;
    let filterscale = scale.max(1.0);
    let support = 0.5 * filterscale;
    (0..output)
        .map(|o| {
            let center = (o as f64 + 0.5) * scale;
            let xmin = ((center - support + 0.5) as i64).max(0) as usize;
            let xmax = (((center + support + 0.5) as i64).max(0) as usize).min(input);
            let mut ws: Vec<f64> = (xmin..xmax)
                .map(|x| {
                    let d = (x as f64 - center + 0.5) / filterscale;
                    if d > -0.5 && d <= 0.5 { 1.0 } else { 0.0 }
                })
                .collect();
            let sum: f64 = ws.iter().sum();
            if sum != 0.0 {
                ws.iter_mut().for_each(|w| *w /= sum);
            }
            (xmin, ws)
        })
        .collect()
}

/// Dominant hue (degrees), dominant chroma and colourfulness of a 64 x 64 RGB image.
fn dominant(rgb: &[u8]) -> (f64, f64, f64) {
    let (pixels, _) = rgb.as_chunks::<3>();
    let lch: Vec<(f64, f64)> = pixels
        .iter()
        .map(|p| {
            let (_, a, b) = oklab(
                f64::from(p[0]) / 255.0,
                f64::from(p[1]) / 255.0,
                f64::from(p[2]) / 255.0,
            );
            (b.hypot(a), b.atan2(a).to_degrees().rem_euclid(360.0))
        })
        .collect();
    let mut bins = [0.0f64; BINS];
    for &(c, h) in &lch {
        bins[(h / 15.0).floor() as usize % BINS] += c;
    }
    // First maximum wins on a tie, as Python's `max`.
    let mut best = 0;
    let mut best_sum = f64::NEG_INFINITY;
    for i in 0..BINS {
        let s = bins[(i + BINS - 1) % BINS] + bins[i] + bins[(i + 1) % BINS];
        if s > best_sum {
            best_sum = s;
            best = i;
        }
    }
    let centre = best as f64 * 15.0 + 7.5;
    let sel: Vec<(f64, f64)> = lch
        .iter()
        .copied()
        .filter(|&(_, h)| ((h - centre + 180.0).rem_euclid(360.0) - 180.0).abs() <= 30.0)
        .collect();
    let w = {
        let s: f64 = sel.iter().map(|&(c, _)| c).sum();
        if s == 0.0 { 1e-9 } else { s }
    };
    let sin: f64 = sel.iter().map(|&(c, x)| c * x.to_radians().sin()).sum();
    let cos: f64 = sel.iter().map(|&(c, x)| c * x.to_radians().cos()).sum();
    let hue = sin.atan2(cos).to_degrees().rem_euclid(360.0);
    let mut cdom = sel.iter().map(|&(c, _)| c * c).sum::<f64>() / w;
    let k = lch.iter().map(|&(c, _)| c).sum::<f64>() / lch.len() as f64;
    if k < GREY_K {
        cdom *= k / GREY_K;
    }
    (hue, cdom, k)
}

/// One role's colour: fixed lightness, chroma capped and walked into the sRGB gamut.
fn tint(hue: f64, cdom: f64, l: f64, cmax: f64) -> [u8; 3] {
    let w = hue.to_radians();
    let mut c = (cdom * C_SCALE).min(cmax);
    let mut found = None;
    while c > 0.0 {
        found = srgb_from_lab(l, c * w.cos(), c * w.sin());
        if found.is_some() {
            break;
        }
        c -= GAMUT_STEP;
    }
    // Only reached without a fit when the walk ran out (chroma 0): the neutral colour of this lightness.
    let (r, g, b) =
        found
            .or_else(|| srgb_from_lab(l, 0.0, 0.0))
            .unwrap_or((gamma(l), gamma(l), gamma(l)));
    [r, g, b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8)
}

/// Computed once per cover, then remembered, so returning to a page does not recompute and the tint does
/// not fade in again. Capped like [`ToneCache`](crate::tone::ToneCache): the oldest entries drop out. Keyed by
/// the image address (the UI decides which string).
#[derive(Debug, Default)]
pub struct TintCache {
    known: HashMap<String, CoverTint>,
    order: Vec<String>,
}

impl TintCache {
    /// The most results kept.
    pub const AT_MOST: usize = 300;

    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The remembered tint, `None` if never computed.
    pub fn remembered(&self, key: &str) -> Option<&CoverTint> {
        self.known.get(key)
    }

    /// Stores a result; past [`AT_MOST`](Self::AT_MOST) the oldest entries are dropped.
    pub fn insert(&mut self, key: &str, tint: CoverTint) {
        if !self.known.contains_key(key) {
            self.order.push(key.to_string());
        }
        self.known.insert(key.to_string(), tint);
        if self.order.len() > Self::AT_MOST {
            let excess = self.order.len() - Self::AT_MOST;
            for old in self.order.drain(..excess) {
                self.known.remove(&old);
            }
        }
    }

    /// The remembered tint, or computed from the pixels and remembered. `None` if the buffer is not
    /// `width * height` RGBA pixels.
    pub fn tint_for(
        &mut self,
        key: &str,
        rgba: &[u8],
        width: usize,
        height: usize,
    ) -> Option<CoverTint> {
        if let Some(t) = self.known.get(key) {
            return Some(*t);
        }
        let t = cover_tint(rgba, width, height)?;
        self.insert(key, t);
        Some(t)
    }

    /// Number of results held.
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}
