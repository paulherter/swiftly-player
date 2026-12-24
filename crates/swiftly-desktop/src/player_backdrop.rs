//! The ground under the player's ring until the first picture is there (`PlayerBackdrop.swift`): the title's own picture,
//! blurred and dimmed, running out into black towards the bottom.
//!
//! The picture is fetched once, made small and blurred on a worker thread, and lies in one small region of the image page
//! that every title writes again. Drawing it costs one stretched picture.

use crate::detail_screen::{fill_frame, ins};
use crate::player_card::{StillSource, tween};
use std::sync::{Arc, Mutex, PoisonError};
use swiftly_design::tokens_generated::color;
use swiftly_layout::Alignment;
use swiftly_motion::catalogue::Id;
use swiftly_render::{Color, LinearGradient};
use swiftly_ui::components::color;
use swiftly_ui::{Cx, ImageId, Motion, Node, Paint};

/// The small picture's size in pixels; everything finer is blurred away.
const WIDE: usize = 160;
const HIGH: usize = 90;
/// `PlayerBackdrop`: the picture is this much wider than the window and this share of its height.
const REACH: f32 = 1.3;
const SHARE: f32 = 0.62;
/// `SwiftlyTokens.Blur.genreImage.radius` in points.
const BLUR: f32 = 18.0;
/// The window width the blur is baked for; the small picture is stretched with the window.
const BAKED_AT: f32 = 1280.0;
/// Where the run-out to black starts and ends (shares of the window's height).
const OUT_FROM: f32 = 0.35;
const OUT_TO: f32 = 0.8;

enum Fetch {
    Idle,
    Loading,
    Failed,
    Ready(Vec<u8>),
}

/// The blurred picture of one title.
pub struct Backdrop {
    source: StillSource,
    fetch: Arc<Mutex<Fetch>>,
    shown: Option<(ImageId, f64)>,
}

impl Backdrop {
    /// For the title's own picture; nothing is fetched before the first [`poll`](Self::poll).
    pub fn new(source: StillSource) -> Backdrop {
        Backdrop {
            source,
            fetch: Arc::new(Mutex::new(Fetch::Idle)),
            shown: None,
        }
    }

    /// The picture and its opacity at `now` (seconds); the first call starts the fetch.
    pub fn poll(&mut self, cx: &Cx, now: f64, reduce: bool) -> Option<(ImageId, f32)> {
        if self.shown.is_none() {
            let mut f = self.fetch.lock().unwrap_or_else(PoisonError::into_inner);
            match &*f {
                Fetch::Idle => {
                    *f = Fetch::Loading;
                    let (state, source) = (Arc::clone(&self.fetch), Arc::clone(&self.source));
                    std::thread::spawn(move || {
                        let done = source()
                            .and_then(|b| swiftly_images::decode::decode(&b, 0).ok())
                            .and_then(|d| small(d.width as usize, d.height as usize, &d.rgba))
                            .map_or(Fetch::Failed, |px| Fetch::Ready(blurred(&px)));
                        *state.lock().unwrap_or_else(PoisonError::into_inner) = done;
                    });
                }
                Fetch::Ready(px) => {
                    self.shown = place(cx, px).map(|id| (id, now));
                    *f = Fetch::Failed;
                }
                Fetch::Loading | Fetch::Failed => {}
            }
        }
        self.look(now, reduce)
    }

    /// The picture as it stands at `now`, without asking for it.
    pub fn look(&self, now: f64, reduce: bool) -> Option<(ImageId, f32)> {
        self.shown
            .map(|(id, at)| (id, tween(Id::Picture, now - at, reduce) as f32))
    }
}

/// Writes the pixels into the one region the backdrop keeps in the image page.
fn place(cx: &Cx, px: &[u8]) -> Option<ImageId> {
    let key = ("player-backdrop".to_owned(), 0);
    let kept = cx.icon_cache.borrow().get(&key).copied().flatten();
    if let Some(id) = kept {
        let done = cx
            .images
            .borrow_mut()
            .rewrite_in(&id, WIDE as u32, HIGH as u32, px);
        return done.then_some(id);
    }
    let id = cx.add_image(WIDE as u32, HIGH as u32, px);
    cx.icon_cache.borrow_mut().insert(key, id);
    id
}

/// The middle of a `w x h` RGBA picture as `WIDE x HIGH` averaged colours, `None` for a picture without pixels.
fn small(w: usize, h: usize, rgba: &[u8]) -> Option<Vec<[f32; 3]>> {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    // The largest centred part with the small picture's shape.
    let (cw, ch) = if w * HIGH > h * WIDE {
        ((h * WIDE / HIGH).max(1), h)
    } else {
        (w, (w * HIGH / WIDE).max(1))
    };
    let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
    let mut out = Vec::with_capacity(WIDE * HIGH);
    for row in 0..HIGH {
        let (top, end) = (row * ch / HIGH, ((row + 1) * ch / HIGH).min(ch));
        let end = end.max(top + 1);
        for col in 0..WIDE {
            let (left, right) = (col * cw / WIDE, ((col + 1) * cw / WIDE).min(cw));
            let right = right.max(left + 1);
            let mut sum = [0.0_f32; 3];
            for y in top..end {
                for x in left..right {
                    let at = ((y0 + y) * w + x0 + x) * 4;
                    for (k, s) in sum.iter_mut().enumerate() {
                        *s += f32::from(rgba[at + k]);
                    }
                }
            }
            let n = ((end - top) * (right - left)) as f32;
            out.push(sum.map(|s| s / n));
        }
    }
    Some(out)
}

/// One gaussian blur over the small picture, the edges held; straight RGBA, opaque.
fn blurred(px: &[[f32; 3]]) -> Vec<u8> {
    let sigma = BLUR * WIDE as f32 / (REACH * BAKED_AT);
    let reach = (sigma * 3.0).ceil() as usize;
    let weights: Vec<f32> = (0..=2 * reach)
        .map(|i| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let pass = |from: &[[f32; 3]], down: bool| {
        let mut out = Vec::with_capacity(WIDE * HIGH);
        for row in 0..HIGH {
            for col in 0..WIDE {
                let mut sum = [0.0_f32; 3];
                for (i, w) in weights.iter().enumerate() {
                    let held = |at: usize, max: usize| (at + i).saturating_sub(reach).min(max - 1);
                    let (x, y) = if down {
                        (col, held(row, HIGH))
                    } else {
                        (held(col, WIDE), row)
                    };
                    for (s, v) in sum.iter_mut().zip(from[y * WIDE + x]) {
                        *s += w * v / total;
                    }
                }
                out.push(sum);
            }
        }
        out
    };
    let both = pass(&pass(px, false), true);
    let mut rgba = Vec::with_capacity(WIDE * HIGH * 4);
    for p in both {
        rgba.extend(p.map(|c| c.round().clamp(0.0, 255.0) as u8));
        rgba.push(255);
    }
    rgba
}

/// The layer over a `w x h` window: the picture at the top, the dimming, and the run-out to black.
pub fn node(image: ImageId, alpha: f32, w: f32, h: f32) -> Node {
    let base = color(color::SURFACE_BASE);
    let clear = |c: Color| Color::new(c.r, c.g, c.b, 0.0);
    let ramp = |from: Color, to: Color, top: f32, high: f32| {
        fill_frame(
            Node::rect(Color::CLEAR, 0.0)
                .paint(Paint::Linear {
                    gradient: LinearGradient {
                        start: from,
                        end: to,
                        from: [0.0, 0.0],
                        to: [0.0, 1.0],
                    },
                    radius: 0.0,
                })
                .frame(Some(w), Some(high), Alignment::CENTER)
                .padding(ins(top, 0.0, 0.0, 0.0)),
            Alignment::TOP,
        )
    };
    // The blur softens the picture's lower edge too: it runs on by one and a half radii and fades over three.
    let soft = 1.5 * BLUR;
    let (pw, ph) = (w * REACH, h * SHARE + soft);
    let k = (pw / WIDE as f32).max(ph / HIGH as f32);
    let picture = Node::zstack(
        Alignment::CENTER,
        vec![Node::image(image, WIDE as f32 * k, HIGH as f32 * k, 0.0)],
    )
    .frame(Some(w), Some(ph), Alignment::CENTER)
    .clipped()
    .opacity(alpha, Motion::Instant);
    let from = h * OUT_FROM;
    let to = h * OUT_TO;
    Node::zstack(
        Alignment::TOP_LEADING,
        vec![
            fill_frame(picture, Alignment::TOP),
            ramp(
                clear(Color::BLACK),
                Color::BLACK,
                (ph - 2.0 * soft).max(0.0),
                2.0 * soft,
            ),
            Node::rect(color(color::SURFACE_OVERLAY), 0.0),
            ramp(clear(base), base, from, to - from),
            fill_frame(
                Node::rect(base, 0.0).frame(Some(w), Some(h - to), Alignment::CENTER),
                Alignment::BOTTOM,
            ),
        ],
    )
    .frame(Some(w), Some(h), Alignment::TOP_LEADING)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_picture_keeps_its_colour_in_every_shape() {
        for (w, h) in [(320_usize, 180_usize), (200, 300), (40, 10), (1, 1)] {
            let rgba = [200_u8, 100, 50, 255].repeat(w * h);
            let px = small(w, h, &rgba).unwrap_or_default();
            assert_eq!(px.len(), WIDE * HIGH);
            let out = blurred(&px);
            assert_eq!(out.len(), WIDE * HIGH * 4);
            assert!(
                out.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [200, 100, 50, 255]),
                "{w} x {h}"
            );
        }
        assert!(small(0, 4, &[]).is_none());
    }

    #[test]
    fn the_blur_softens_an_edge_and_leaves_the_far_sides() {
        let px: Vec<[f32; 3]> = (0..WIDE * HIGH)
            .map(|i| {
                if i % WIDE < WIDE / 2 {
                    [0.0; 3]
                } else {
                    [255.0; 3]
                }
            })
            .collect();
        let out = blurred(&px);
        let at = |x: usize| out[(HIGH / 2 * WIDE + x) * 4];
        assert_eq!((at(0), at(WIDE - 1)), (0, 255));
        assert!(at(WIDE / 2 - 1) > 60 && at(WIDE / 2) < 195);
        assert!((1..WIDE).all(|x| at(x) >= at(x - 1)));
    }
}
