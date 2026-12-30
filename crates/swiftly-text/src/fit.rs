// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Heights of glyph points fitted to whole pixels, by the automatic hinter FreeType's light hinting uses as well.
//!
//! swash leaves the choice of the hinter to the font, and Onest names hinting instructions of its own that do nothing. So the
//! automatic one is asked here, and only its heights are taken: across, a glyph keeps the shape and place of the layout.

use std::ops::Range;

use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{
    DrawSettings, Engine, GlyphStyles, HintingInstance, HintingOptions, OutlinePen, SmoothMode,
};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use swash::scale::outline::Outline;
use swash::zeno::{Point, Verb};

/// Sizes and weights that are kept. A page uses about ten.
const KEPT: usize = 24;

/// What a fitted size belongs to: font (data id, index), pixel size times 64 and the variation of the font.
type SizeKey = ((u64, u32), u32, u64);

/// The hinter's work that is worth keeping between glyphs.
#[derive(Default)]
pub struct HeightFitter {
    /// Which script every glyph of a font belongs to, the slow part.
    styles: Vec<((u64, u32), GlyphStyles)>,
    sizes: Vec<(SizeKey, Option<HintingInstance>)>,
}

impl HeightFitter {
    /// Moves the points of `outline`, the `glyph` scaled but not hinted, to their fitted heights. Leaves them alone if the hinter
    /// cannot read the glyph.
    pub fn fit(
        &mut self,
        data: &[u8],
        key: SizeKey,
        coords: &[i16],
        glyph: u32,
        outline: &mut Outline,
    ) {
        let (font_key, size, _) = key;
        let Ok(font) = FontRef::from_index(data, font_key.1) else {
            return;
        };
        let outlines = font.outline_glyphs();
        let at = self.sizes.iter().position(|(k, _)| *k == key);
        let at = at.unwrap_or_else(|| {
            let styles = match self.styles.iter().find(|(k, _)| *k == font_key) {
                Some((_, styles)) => styles.clone(),
                None => {
                    let styles = GlyphStyles::new(&outlines);
                    self.styles.push((font_key, styles.clone()));
                    styles
                }
            };
            let coords: Vec<_> = coords
                .iter()
                .map(|c| NormalizedCoord::from_bits(*c))
                .collect();
            let options = HintingOptions {
                engine: Engine::Auto(Some(styles)),
                target: SmoothMode::Light.into(),
            };
            let size = Size::new(size as f32 / 64.0);
            let hinter =
                HintingInstance::new(&outlines, size, LocationRef::new(&coords), options).ok();
            if self.sizes.len() == KEPT {
                self.sizes.remove(0);
            }
            self.sizes.push((key, hinter));
            self.sizes.len() - 1
        });
        let (Some(hinter), Some(glyph)) = (&self.sizes[at].1, outlines.get(GlyphId::new(glyph)))
        else {
            return;
        };
        let mut heights = Heights(Vec::with_capacity(outline.points().len()));
        let drawn = glyph.draw(DrawSettings::hinted(hinter, false), &mut heights);
        // The same pen calls as the outline that was not hinted, so point for point the same glyph.
        if drawn.is_ok() && heights.0.len() == outline.points().len() {
            keep_apart(outline.verbs(), outline.points(), &mut heights.0);
            for (p, y) in outline.points_mut().iter_mut().zip(heights.0) {
                p.y = y;
            }
        }
    }
}

/// A gap that was at least this high, in pixels, has to stay one.
const GAP: f32 = 0.3;

/// One part of a glyph over the other: the points it is made of and its lowest and highest one.
struct Part {
    ranges: Vec<Range<usize>>,
    low: f32,
    high: f32,
}

/// Fitted by themselves, the dot of an i and its stem can end up in neighbouring rows, and the i reads as an l. FreeType
/// moves such parts on, and so does this: away from the part that stands on the line, until a row between them is free.
fn keep_apart(verbs: &[Verb], points: &[Point], heights: &mut [f32]) {
    let mut contours = Vec::new();
    let mut at = 0;
    for contour in verbs.split_inclusive(|v| *v == Verb::Close) {
        let start = at;
        at += contour
            .iter()
            .map(|v| match v {
                Verb::MoveTo | Verb::LineTo => 1,
                Verb::QuadTo => 2,
                Verb::CurveTo => 3,
                Verb::Close => 0,
            })
            .sum::<usize>();
        let Some(contour) = points.get(start..at).filter(|c| !c.is_empty()) else {
            continue;
        };
        let (low, high) = range(contour.iter().map(|p| p.y));
        contours.push(Part {
            ranges: std::iter::once(start..at).collect(),
            low,
            high,
        });
    }
    // Whatever shares a row belongs together: both dots of an ä, the bowl of an e and its counter.
    contours.sort_by(|a, b| a.low.total_cmp(&b.low));
    let mut parts: Vec<Part> = Vec::new();
    for contour in contours {
        match parts.last_mut() {
            Some(part) if contour.low <= part.high => {
                part.high = part.high.max(contour.high);
                part.ranges.extend(contour.ranges);
            }
            _ => parts.push(contour),
        }
    }
    if parts.len() < 2 {
        return;
    }
    let Some(stands) = parts.iter().position(|p| p.high > 0.5) else {
        return;
    };
    let mut pull = |fixed: &Part, moved: &Part, up: bool| {
        let fitted = |part: &Part, heights: &[f32]| {
            range(
                part.ranges
                    .iter()
                    .flat_map(|r| &heights[r.clone()])
                    .copied(),
            )
        };
        let (was, is) = {
            let (f, m) = (fitted(fixed, heights), fitted(moved, heights));
            if up {
                (moved.low - fixed.high, m.0 - f.1)
            } else {
                (fixed.low - moved.high, f.0 - m.1)
            }
        };
        if was < GAP || is >= 1.0 {
            return;
        }
        // To exactly one free row, so the edges stay on whole pixels.
        let rows = if up { 1.0 - is } else { is - 1.0 };
        for r in &moved.ranges {
            heights[r.clone()].iter_mut().for_each(|y| *y += rows);
        }
    };
    for i in stands + 1..parts.len() {
        pull(&parts[i - 1], &parts[i], true);
    }
    for i in (0..stands).rev() {
        pull(&parts[i + 1], &parts[i], false);
    }
}

/// The lowest and the highest of `values`.
fn range(values: impl Iterator<Item = f32>) -> (f32, f32) {
    values.fold((f32::MAX, f32::MIN), |(low, high), v| {
        (low.min(v), high.max(v))
    })
}

/// Collects the height of every point.
struct Heights(Vec<f32>);

impl OutlinePen for Heights {
    fn move_to(&mut self, _: f32, y: f32) {
        self.0.push(y);
    }

    fn line_to(&mut self, _: f32, y: f32) {
        self.0.push(y);
    }

    fn quad_to(&mut self, _: f32, cy: f32, _: f32, y: f32) {
        self.0.extend([cy, y]);
    }

    fn curve_to(&mut self, _: f32, cy0: f32, _: f32, cy1: f32, _: f32, y: f32) {
        self.0.extend([cy0, cy1, y]);
    }

    fn close(&mut self) {}
}
