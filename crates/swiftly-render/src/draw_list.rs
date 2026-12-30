// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The frame's quads in painter's order. Views fill a [`DrawList`]; a renderer draws it.
//!
//! The data model comes from the Sequence Studio draw list (one instanced quad per primitive, clip rectangle baked into
//! every quad); the quad itself is new: per-corner radii, border, gradient, analytic shadow, atlas image and glyph.

use crate::geometry::{Color, Corners, Fill, LinearGradient, Rect};

/// What a quad draws; the discriminant is the kind number the shader reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadKind {
    /// Rounded rectangle with a solid fill and an optional inside border.
    Shape = 0,
    /// Rounded rectangle filled with a linear gradient, optional inside border.
    Gradient = 1,
    /// Analytic soft shadow of a rounded rectangle (gaussian, no offscreen pass).
    Shadow = 2,
    /// Rounded rectangle showing a region of the RGBA image atlas, tinted.
    Image = 3,
    /// A glyph: coverage from the R8 glyph atlas times the colour. Rect is pixel-aligned by the text layer.
    Glyph = 4,
    /// Frosted glass: blurs what is behind (three box passes). The software renderer blurs in place; `WgpuRenderer::render_to_image`/`render_to_surface` run the same passes on the GPU over the quad's region (`gpu_blur`).
    BackdropBlur = 5,
    /// Rounded rectangle filled with one band of a radial (elliptical) gradient, see [`DrawList::radial_stops`].
    Radial = 6,
    /// A colour glyph (emoji): premultiplied RGBA from the colour page of the glyph atlas ([`Atlas::color_page`]), drawn
    /// untinted; only the alpha of the quad colour (and the group opacity) applies.
    ColorGlyph = 7,
    /// A picture of the image atlas in a plane turned in depth ([`DrawList::plane`]). The rect is what the plane covers;
    /// `color2`, `border_color` and `gradient[0]` lead from there back to the picture, `gradient[1..]` is the light on it.
    Plane = 8,
}

impl QuadKind {
    /// The kind from its number.
    pub fn from_index(i: u32) -> Option<QuadKind> {
        Some(match i {
            0 => QuadKind::Shape,
            1 => QuadKind::Gradient,
            2 => QuadKind::Shadow,
            3 => QuadKind::Image,
            4 => QuadKind::Glyph,
            5 => QuadKind::BackdropBlur,
            6 => QuadKind::Radial,
            7 => QuadKind::ColorGlyph,
            8 => QuadKind::Plane,
            _ => return None,
        })
    }
}

/// An inside border: it takes `width` points from the inside edge of the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// Border colour.
    pub color: Color,
    /// Width in points.
    pub width: f32,
}

/// A soft shadow. `blur` is the SwiftUI `radius` (the gaussian sigma is `blur / 2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowStyle {
    /// Shadow colour including alpha.
    pub color: Color,
    /// Horizontal offset in points.
    pub dx: f32,
    /// Vertical offset in points.
    pub dy: f32,
    /// Blur radius in points.
    pub blur: f32,
    /// Growth of the casting rectangle in points (negative shrinks).
    pub spread: f32,
}

/// One GPU instance: every primitive is a quad. All lengths are points. On the GPU an instance is 176 bytes, see
/// [`DrawQuad::write_bytes`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawQuad {
    /// The shape's rectangle (for a shadow: the casting rectangle, offset and spread already applied).
    pub rect: Rect,
    /// Clip as `(x0, y0, x1, y1)`.
    pub clip: [f32; 4],
    /// Rounded clip as `(x0, y0, x1, y1, radius)`: the picture of the quad is cut to this rounded rectangle, with an
    /// anti-aliased edge (a card that clips its children, SwiftUI `clipShape(RoundedRectangle)`). Radius 0 = none.
    pub round_clip: [f32; 5],
    /// Runs out to the right per pixel: `(x, depth)`, gone at `x`, whole from `depth` points before it on
    /// ([`DrawList::run_out_right`]). Depth 0 = none.
    pub run_out: [f32; 2],
    /// Fill, gradient start, image tint, glyph colour, shadow colour or glass tint.
    pub color: Color,
    /// Gradient end colour.
    pub color2: Color,
    /// Border colour.
    pub border_color: Color,
    /// Corner radii.
    pub radii: Corners,
    /// Image and glyph: normalised source rectangle `(u0, v0, u1, v1)` in the atlas page.
    pub uv: [f32; 4],
    /// Border width (0 = none).
    pub border_width: f32,
    /// Shadow: gaussian sigma. Backdrop blur: blur radius.
    pub blur: f32,
    /// Backdrop blur: how much of the blur is there (1 whole, 0 none; the rest is the sharp backdrop). A glass fades by this
    /// and keeps its radius: the box passes count the radius in whole pixels, so a shrinking one ended in a jump (F-241).
    pub blur_share: f32,
    /// Multiplier on the whole quad (group opacity; see [`DrawList::push_opacity`]).
    pub opacity: f32,
    /// The primitive.
    pub kind: QuadKind,
    /// Gradient line `(x0, y0, x1, y1)` in the unit square of `rect`.
    pub gradient: [f32; 4],
    /// The quad belongs to an opacity group (set between `push_opacity` and `pop_opacity`).
    pub grouped: bool,
    /// Noise of one level is added to the output, so a slow ramp does not band in 8 bits. Always on for gradients; images
    /// opt in (a pre-computed gradient picture).
    pub dither: bool,
    /// For pictures and solid fills only, `gradient` maps the quad to a shared top-right ellipse.
    pub corner_fade: bool,
    /// Only with `corner_fade`: how much of the quad the layers of its stack over it hide (0 nothing, 1 all). The mask counts
    /// once for the whole stack then ([`DrawList::settle_corner_fades`]).
    pub covered: f32,
    /// Belongs to a layer over the whole window (an open menu, a sheet, a tooltip): what the window draws over its pages goes
    /// below it ([`DrawList::insert_below_front`]). Only the order of the list knows it, the renderers do not.
    pub front: bool,
    /// Turn about the centre of `rect` in radians, clockwise ([`DrawList::turn_from`]). A backdrop blur does not turn.
    pub turn: f32,
}

impl DrawQuad {
    /// Bytes of one instance in the GPU buffer.
    pub const SIZE: usize = 176;

    /// Multiplies the quad's opacity by `alpha`, and its glass with it.
    pub fn fade(&mut self, alpha: f32) {
        self.opacity *= alpha;
        self.fade_glass(alpha);
    }

    /// Leaves `k` of a glass quad (1 whole, 0 none); other quads stay as they are. The renderers blur and tone what lies under
    /// a glass quad whatever its opacity, so a list faded to nothing kept its dark glass until it was gone (F-241, F-357).
    /// Every layer goes down to the bare backdrop, the same way as in a faded group (`Paint::Glass` in swiftly-ui).
    fn fade_glass(&mut self, k: f32) {
        if self.kind != QuadKind::BackdropBlur || k >= 1.0 {
            return;
        }
        let k = if k < 0.01 { 0.0 } else { k };
        let to = |v: f32, none: f32| none + (v - none) * k;
        self.blur_share *= k;
        if self.blur_share <= 0.0 {
            self.blur = 0.0;
        }
        self.color2.a *= k;
        if self.uv[3] > 0.0 {
            self.uv[3] = to(self.uv[3], 1.0);
        }
        let [multiply, scale, _, lift] = self.gradient;
        // Only the shared glass has tone layers (`DrawList::backdrop_glass`); a plain blur keeps its zero.
        if multiply > 0.0 && self.uv[3] > 0.0 && self.border_color.a > 0.0 {
            self.gradient = [
                to(multiply, 1.0),
                scale * k,
                0.5 * (1.0 - scale * k),
                lift * k,
            ];
            self.border_color.r = to(self.border_color.r, 1.0);
            self.border_color.g = to(self.border_color.g, 1.0);
            self.border_color.b = to(self.border_color.b, 1.0);
        }
    }

    fn base(rect: Rect, clip: Rect, kind: QuadKind) -> DrawQuad {
        DrawQuad {
            rect,
            clip: [clip.x, clip.y, clip.max_x(), clip.max_y()],
            round_clip: [0.0; 5],
            run_out: [0.0; 2],
            color: Color::CLEAR,
            color2: Color::CLEAR,
            border_color: Color::CLEAR,
            radii: Corners::ZERO,
            uv: [0.0; 4],
            border_width: 0.0,
            blur: 0.0,
            blur_share: 1.0,
            opacity: 1.0,
            kind,
            gradient: [0.0, 0.5, 1.0, 0.5],
            grouped: false,
            dither: false,
            corner_fade: false,
            covered: 0.0,
            front: false,
            turn: 0.0,
        }
    }

    /// The rectangle the turned quad covers (`rect` itself without a turn).
    pub fn turned_bounds(&self) -> Rect {
        if self.turn == 0.0 {
            return self.rect;
        }
        let r = &self.rect;
        let (n, c) = (self.turn.sin().abs(), self.turn.cos().abs());
        let (w, h) = (r.w * c + r.h * n, r.w * n + r.h * c);
        Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h)
    }

    /// Appends the 176-byte little-endian instance: rect, clip, colour, colour2, border colour, radii, uv,
    /// `(border_width, blur, opacity, kind + 16 * flags)`, gradient, rounded clip rectangle, `(radius, blur share of a backdrop
    /// blur, covered share under a corner fade, turn)`. A quad that is neither a blur nor under a corner fade has the two free
    /// middle ones for its `run_out`.
    pub fn write_bytes(&self, out: &mut Vec<u8>) {
        let r = &self.rect;
        let flags =
            u32::from(self.grouped) + 2 * u32::from(self.dither) + 4 * u32::from(self.corner_fade);
        let (second, third) = if self.kind == QuadKind::BackdropBlur {
            (self.blur_share, self.covered)
        } else if self.corner_fade {
            (0.0, self.covered)
        } else {
            (self.run_out[0], self.run_out[1])
        };
        let floats: [f32; 44] = {
            let (c, c2, bc, ra) = (self.color, self.color2, self.border_color, self.radii);
            [
                r.x,
                r.y,
                r.w,
                r.h,
                self.clip[0],
                self.clip[1],
                self.clip[2],
                self.clip[3],
                c.r,
                c.g,
                c.b,
                c.a,
                c2.r,
                c2.g,
                c2.b,
                c2.a,
                bc.r,
                bc.g,
                bc.b,
                bc.a,
                ra.tl,
                ra.tr,
                ra.br,
                ra.bl,
                self.uv[0],
                self.uv[1],
                self.uv[2],
                self.uv[3],
                self.border_width,
                self.blur,
                self.opacity,
                (self.kind as u32 + 16 * flags) as f32,
                self.gradient[0],
                self.gradient[1],
                self.gradient[2],
                self.gradient[3],
                self.round_clip[0],
                self.round_clip[1],
                self.round_clip[2],
                self.round_clip[3],
                self.round_clip[4],
                second,
                third,
                self.turn,
            ]
        };
        for f in floats {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
}

/// The frame's quads in painter's order, with a clip stack and an opacity stack.
///
/// Coordinates are points, y down; `scale` is pixels per point (2.0 on a typical phone). The pixel size of the frame is
/// [`DrawList::pixel_size`].
#[derive(Clone, Debug)]
pub struct DrawList {
    quads: Vec<DrawQuad>,
    width: f32,
    height: f32,
    scale: f32,
    clips: Vec<Clip>,
    opacities: Vec<f32>,
    front: bool,
    held: bool,
}

/// One entry of the clip stack: the rectangle and the innermost rounded clip in force (`(x0, y0, x1, y1, radius)`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clip {
    rect: Rect,
    round: [f32; 5],
}

impl DrawList {
    /// An empty list for a `width x height` point canvas drawn at `scale` pixels per point.
    pub fn new(width: f32, height: f32, scale: f32) -> DrawList {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        DrawList {
            quads: Vec::new(),
            width,
            height,
            scale,
            clips: vec![Clip {
                rect: Rect::new(0.0, 0.0, width, height),
                round: [0.0; 5],
            }],
            opacities: Vec::new(),
            front: false,
            held: false,
        }
    }

    /// Fade a stack of pictures and their solid ground toward the left and bottom of `frame`.
    /// Store the mapping in quad-local units so scrolling, cropping and later transforms preserve it.
    pub fn fade_top_right(&mut self, first: usize, frame: Rect) {
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        for q in &mut self.quads[first..] {
            if matches!(q.kind, QuadKind::Shape | QuadKind::Image) {
                q.corner_fade = true;
                q.gradient = [
                    (q.rect.x - frame.max_x()) / frame.w,
                    (q.rect.y - frame.y) / frame.h,
                    q.rect.w / frame.w,
                    q.rect.h / frame.h,
                ];
            }
        }
        self.settle_corner_fades();
    }

    /// Tells every layer of a corner-faded stack how much the layers over it hide. A mask on each layer alone let the lower
    /// ones shine through in the run-out: there the picture grew stronger while the next one faded in over it and fell back in
    /// one step when the lower one went. With this share the stack is masked as one picture, whatever it is made of. Call it
    /// again after changing the alpha of a layer.
    pub fn settle_corner_fades(&mut self) {
        let mut over: Option<Rect> = None;
        let mut hidden = 0.0_f32;
        for q in self.quads.iter_mut().rev() {
            if !q.corner_fade {
                over = None;
                continue;
            }
            // The frame of the stack, back from the quad's own share of it.
            let [dx, dy, sx, sy] = q.gradient;
            let (w, h) = (q.rect.w / sx, q.rect.h / sy);
            let frame = Rect::new(q.rect.x - dx * w - w, q.rect.y - dy * h, w, h);
            let near = |a: f32, b: f32| (a - b).abs() < 0.5;
            let same = over.is_some_and(|o| {
                near(o.x, frame.x) && near(o.y, frame.y) && near(o.w, frame.w) && near(o.h, frame.h)
            });
            if !same {
                hidden = 0.0;
            }
            over = Some(frame);
            q.covered = hidden;
            // Pixel snapping moves an edge by less than a point.
            let whole = q.rect.x <= frame.x + 1.0
                && q.rect.y <= frame.y + 1.0
                && q.rect.max_x() >= frame.max_x() - 1.0
                && q.rect.max_y() >= frame.max_y() - 1.0;
            if whole {
                hidden = 1.0 - (1.0 - hidden) * (1.0 - q.color.a.clamp(0.0, 1.0));
            }
        }
    }

    /// Fade the quads from `first` on toward the top and bottom end of `frame`: what stands at an end is gone at the
    /// strength `ends` (top, bottom; 0 = clean end, 1 = nothing left), what stands `depth` inside is whole. For a list over
    /// glass, where no ground can be painted over it; each quad takes one opacity, from its middle.
    pub fn fade_ends(&mut self, first: usize, frame: Rect, depth: f32, ends: (f32, f32)) {
        if depth <= 0.0 {
            return;
        }
        for q in self.quads.iter_mut().skip(first) {
            let middle = q.rect.y + q.rect.h / 2.0;
            let left = |inside: f32, strength: f32| {
                1.0 - strength * (1.0 - (inside / depth).clamp(0.0, 1.0))
            };
            q.opacity *= left(middle - frame.y, ends.0) * left(frame.max_y() - middle, ends.1);
        }
    }

    /// The quads from `first` on run out to the right: gone at `x`, whole from `depth` points before it on, pixel by pixel. For a
    /// rail over a ground that changes, where no ramp in one colour can lie over it. A glass quad has no ramp of its own and takes
    /// the share at its middle.
    pub fn run_out_right(&mut self, first: usize, x: f32, depth: f32) {
        if depth <= 0.0 {
            return;
        }
        for q in self.quads.iter_mut().skip(first) {
            if q.kind == QuadKind::BackdropBlur {
                q.fade(((x - q.rect.x - q.rect.w / 2.0) / depth).clamp(0.0, 1.0));
            } else if q.run_out[1] <= 0.0 && q.clip[2] > x - depth {
                q.run_out = [x, depth];
            }
        }
    }

    /// The quads for in-place edits (the image hub blanks stale picture rectangles).
    pub fn quads_mut(&mut self) -> &mut [DrawQuad] {
        &mut self.quads
    }

    /// The quads, painter's order.
    pub fn quads(&self) -> &[DrawQuad] {
        &self.quads
    }
    /// Canvas width in points.
    pub fn width(&self) -> f32 {
        self.width
    }
    /// Canvas height in points.
    pub fn height(&self) -> f32 {
        self.height
    }
    /// Pixels per point.
    pub fn scale(&self) -> f32 {
        self.scale
    }
    /// Frame size in pixels (rounded up).
    pub fn pixel_size(&self) -> (u32, u32) {
        (
            (self.width * self.scale).ceil().max(1.0) as u32,
            (self.height * self.scale).ceil().max(1.0) as u32,
        )
    }

    /// The same list drawn at another scale (pixels per point).
    pub fn with_scale(&self, scale: f32) -> DrawList {
        DrawList {
            scale: if scale > 0.0 { scale } else { 1.0 },
            ..self.clone()
        }
    }

    /// Appends the quads of `other` moved right by `dx` points and clipped to this canvas (a page of a navigation
    /// stack drawn by another UI). The way is a whole number of pixels: glyphs and icons already stand on the pixel grid, and
    /// 193.6 pixels (the sidebar at 0.88) put every letter of the page between two of them.
    pub fn append_shifted(&mut self, other: &DrawList, dx: f32) {
        let dx = (dx * self.scale).round() / self.scale;
        self.held |= other.held;
        for q in other.quads() {
            let mut q = *q;
            q.rect.x += dx;
            q.clip[0] = (q.clip[0] + dx).max(0.0);
            q.clip[2] = (q.clip[2] + dx).min(self.width);
            q.round_clip[0] += dx;
            q.round_clip[2] += dx;
            q.run_out[0] += dx;
            if q.clip[2] > q.clip[0] {
                self.quads.push(q);
            }
        }
    }

    /// Appends the quads of `other` (a page drawn by another UI) with its corner at `(at.x, at.y)`, cut to `at`. A quad without a
    /// rounded clip of its own is cut to the rounded rectangle `window` with corner `radius` as well: the page stands in a window
    /// whose corners it must not leave.
    pub fn append_into(&mut self, other: &DrawList, at: Rect, window: Rect, radius: f32) {
        let clip = [
            at.x.max(0.0),
            at.y.max(0.0),
            at.max_x().min(self.width),
            at.max_y().min(self.height),
        ];
        self.held |= other.held;
        // Its letters and icons stand on the pixel grid of its own corner, so the way there is a whole number of pixels too.
        let whole = |v: f32| (v * self.scale).round() / self.scale;
        let (dx, dy) = (whole(at.x), whole(at.y));
        for q in other.quads() {
            let mut q = *q;
            q.rect.x += dx;
            q.run_out[0] += dx;
            q.rect.y += dy;
            for (i, d) in [dx, dy, dx, dy].into_iter().enumerate() {
                q.clip[i] += d;
                q.round_clip[i] += d;
            }
            q.clip[0] = q.clip[0].max(clip[0]);
            q.clip[1] = q.clip[1].max(clip[1]);
            q.clip[2] = q.clip[2].min(clip[2]);
            q.clip[3] = q.clip[3].min(clip[3]);
            if q.round_clip[4] <= 0.0 {
                q.round_clip = [window.x, window.y, window.max_x(), window.max_y(), radius];
            }
            if q.clip[2] > q.clip[0] && q.clip[3] > q.clip[1] {
                self.quads.push(q);
            }
        }
    }

    /// How many letters stand between two device pixels, of how many. Such a letter is drawn from two pixels at once and looks
    /// soft; a picture at rest has none.
    pub fn soft_letters(&self) -> (usize, usize) {
        let off = |v: f32| {
            let px = v * self.scale;
            (px - px.round()).abs() > 0.03
        };
        let letters = self.quads.iter().filter(|q| q.kind == QuadKind::Glyph);
        letters.fold((0, 0), |(soft, all), q| {
            (soft + usize::from(off(q.rect.x) || off(q.rect.y)), all + 1)
        })
    }

    /// From here on quads belong to a layer over the window (or no longer). Returns what was set before.
    pub fn set_front(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.front, on)
    }

    /// An open menu or sheet holds the window: a click goes to it wherever it lands.
    pub fn hold_window(&mut self) {
        self.held = true;
    }

    /// Whether a layer of this list holds the window ([`Self::hold_window`]).
    pub fn holds_window(&self) -> bool {
        self.held
    }

    /// Puts `other` over the pages and below the first layer over the window. Returns where its quads stand now.
    pub fn insert_below_front(&mut self, other: &DrawList) -> std::ops::Range<usize> {
        let at = self
            .quads
            .iter()
            .position(|q| q.front)
            .unwrap_or(self.quads.len());
        let above = self.quads.split_off(at);
        self.append_shifted(other, 0.0);
        let end = self.quads.len();
        self.quads.extend(above);
        at..end
    }

    /// Moves every quad (and its clip) right by `dx` points, clipped to the canvas: the page below a pushed page that
    /// slides back (the parallax of a navigation push).
    pub fn shift_all(&mut self, dx: f32) {
        let width = self.width;
        self.quads.retain_mut(|q| {
            q.rect.x += dx;
            q.clip[0] = (q.clip[0] + dx).max(0.0);
            q.clip[2] = (q.clip[2] + dx).min(width);
            q.round_clip[0] += dx;
            q.round_clip[2] += dx;
            q.run_out[0] += dx;
            q.clip[2] > q.clip[0]
        });
    }

    /// Express this layer in its parent's points without changing physical pixels.
    /// UVs, gradient coordinates and opacity are dimensionless.
    pub fn rebase_scale(&mut self, scale: f32) {
        if scale <= 0.0 || !scale.is_finite() || scale == self.scale {
            return;
        }
        let k = self.scale / scale;
        self.scale = scale;
        self.width *= k;
        self.height *= k;
        let resize = |r: &mut Rect| {
            r.x *= k;
            r.y *= k;
            r.w *= k;
            r.h *= k;
        };
        for clip in &mut self.clips {
            resize(&mut clip.rect);
            clip.round = clip.round.map(|v| v * k);
        }
        for q in &mut self.quads {
            resize(&mut q.rect);
            q.clip = q.clip.map(|v| v * k);
            q.round_clip = q.round_clip.map(|v| v * k);
            q.run_out = q.run_out.map(|v| v * k);
            q.radii.tl *= k;
            q.radii.tr *= k;
            q.radii.bl *= k;
            q.radii.br *= k;
            q.border_width *= k;
            q.blur *= k;
        }
    }

    /// Draws everything `k` times as large around the middle of the canvas (a window that grows into its place).
    pub fn zoom(&mut self, k: f32) {
        if k <= 0.0 || !k.is_finite() || k == 1.0 {
            return;
        }
        let (scale, w, h) = (self.scale, self.width, self.height);
        self.rebase_scale(scale / k);
        (self.scale, self.width, self.height) = (scale, w, h);
        let (dx, dy) = (w * (1.0 - k) / 2.0, h * (1.0 - k) / 2.0);
        for q in &mut self.quads {
            q.rect.x += dx;
            q.rect.y += dy;
            q.run_out[0] += dx;
            for (i, d) in [dx, dy, dx, dy].into_iter().enumerate() {
                q.clip[i] += d;
                q.round_clip[i] += d;
            }
        }
    }

    /// Moves a full-window cover down with its scissor and rounded clip.
    pub fn shift_down(&mut self, dy: f32) {
        let height = self.height;
        self.quads.retain_mut(|q| {
            q.rect.y += dy;
            q.clip[1] = (q.clip[1] + dy).max(0.0);
            q.clip[3] = (q.clip[3] + dy).min(height);
            q.round_clip[1] += dy;
            q.round_clip[3] += dy;
            q.clip[3] > q.clip[1]
        });
    }

    /// Keeps only what lies in the columns `x0 .. x1`: every quad is clipped to them and those outside are dropped (the
    /// sidebar and the content column of a window are drawn apart).
    pub fn clip_x(&mut self, x0: f32, x1: f32) {
        self.quads.retain_mut(|q| {
            q.clip[0] = q.clip[0].max(x0);
            q.clip[2] = q.clip[2].min(x1);
            q.clip[2] > q.clip[0]
        });
    }

    /// Leaves the share `k` of the blur in the glass quads from `first` on ([`DrawQuad::blur_share`]): a glass whose tint and
    /// tone already stand at `k` (`paint_one` in swiftly-ui).
    pub fn share_blur(&mut self, first: usize, k: f32) {
        for q in self.quads.iter_mut().skip(first) {
            if q.kind == QuadKind::BackdropBlur {
                q.blur_share *= k;
            }
        }
    }

    /// Multiplies the opacity of every quad by `alpha` (a cross fade between two pages); glass goes with it
    /// ([`DrawQuad::fade`]).
    pub fn fade(&mut self, alpha: f32) {
        for q in &mut self.quads {
            q.fade(alpha);
        }
    }

    /// A black veil of `alpha` over the whole canvas (the dim of the page below a pushed page).
    pub fn veil(&mut self, alpha: f32) {
        let full = Rect::new(0.0, 0.0, self.width, self.height);
        self.fill(full, Color::new(0.0, 0.0, 0.0, alpha), 0.0);
    }

    /// Removes all quads and pushed state, keeping the canvas.
    pub fn clear(&mut self) {
        self.quads.clear();
        self.clips.truncate(1);
        self.opacities.clear();
    }

    /// The innermost clip.
    pub fn clip(&self) -> Rect {
        self.clips.last().map_or(Rect::ZERO, |c| c.rect)
    }
    fn round(&self) -> [f32; 5] {
        self.clips.last().map_or([0.0; 5], |c| c.round)
    }
    /// Intersects the clip with `r` until [`pop_clip`](Self::pop_clip).
    pub fn push_clip(&mut self, r: Rect) {
        let c = self.clip().intersection(r);
        let round = self.round();
        self.clips.push(Clip { rect: c, round });
    }
    /// Like [`push_clip`](Self::push_clip), and the picture inside is cut to the rounded rectangle `r` with corner
    /// `radius` (anti-aliased, drawn in the shader: no offscreen pass), SwiftUI `clipShape(RoundedRectangle)`. Closed
    /// with [`pop_clip`](Self::pop_clip). One rounded clip applies at a time: a quad inside two nested rounded clips is
    /// cut to the inner one only (and to the rectangle of both).
    pub fn push_round_clip(&mut self, r: Rect, radius: f32) {
        let c = self.clip().intersection(r);
        let round = if radius > 0.0 {
            [r.x, r.y, r.max_x(), r.max_y(), radius]
        } else {
            self.round()
        };
        self.clips.push(Clip { rect: c, round });
    }
    /// Drops the innermost pushed clip (the canvas clip stays).
    pub fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    /// Multiplies the opacity of everything drawn until [`pop_opacity`](Self::pop_opacity) by `opacity` and flags the
    /// quads as one group. Each quad is faded on its own (correct unless quads of the group overlap, which needs an
    /// offscreen pass that is not built yet).
    pub fn push_opacity(&mut self, opacity: f32) {
        self.opacities
            .push(self.current_opacity() * opacity.clamp(0.0, 1.0));
    }
    /// Ends the innermost opacity group.
    pub fn pop_opacity(&mut self) {
        self.opacities.pop();
    }
    fn current_opacity(&self) -> f32 {
        self.opacities.last().copied().unwrap_or(1.0)
    }

    fn push(&mut self, mut q: DrawQuad) {
        q.opacity = self.current_opacity();
        q.grouped = !self.opacities.is_empty();
        self.quads.push(q);
    }

    fn quad(&self, rect: Rect, kind: QuadKind) -> DrawQuad {
        let mut q = DrawQuad::base(rect, self.clip(), kind);
        q.round_clip = self.round();
        q.front = self.front;
        q
    }

    /// `r` with every edge on a whole device pixel (at least one pixel wide and high). On a 1.5 scale half of all
    /// edges fall between two pixels; the shader then covers the edge pixels partly, so two touching shapes leave a
    /// seam of the picture behind them and a picture shows a rim of the page. Core Animation snaps layers to the pixel
    /// grid the same way.
    pub fn snapped(&self, r: Rect) -> Rect {
        let s = self.scale;
        let edge = |v: f32| (v * s).round() / s;
        let (x0, y0) = (edge(r.x), edge(r.y));
        let (mut x1, mut y1) = (edge(r.x + r.w), edge(r.y + r.h));
        if x1 <= x0 {
            x1 = x0 + 1.0 / s;
        }
        if y1 <= y0 {
            y1 = y0 + 1.0 / s;
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// `r` with its origin and its size on whole device pixels (at least one pixel): a picture is drawn one texel to one
    /// pixel when its texture was made at that size (`round(size * scale)`, what the image hub does), and a raster made
    /// at the device size (icons, the wordmark) never lands between two pixels. This is the only place that snaps
    /// pictures; gradient seams use [`snapped`](Self::snapped), which rounds the edges so touching bands share them.
    pub fn snapped_picture(&self, r: Rect) -> Rect {
        let s = self.scale;
        let px = |v: f32| (v * s).round() / s;
        Rect::new(px(r.x), px(r.y), px(r.w).max(1.0 / s), px(r.h).max(1.0 / s))
    }

    /// A rounded rectangle with a fill and an optional inside border.
    pub fn rect(
        &mut self,
        r: Rect,
        fill: impl Into<Fill>,
        border: Option<Border>,
        radii: impl Into<Corners>,
    ) {
        self.rect_exact(r, fill, border, radii);
    }

    /// [`rect`](Self::rect) at exactly `r`, anti-aliased on its edges.
    fn rect_exact(
        &mut self,
        r: Rect,
        fill: impl Into<Fill>,
        border: Option<Border>,
        radii: impl Into<Corners>,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::Shape);
        q.radii = radii.into();
        match fill.into() {
            Fill::None => {}
            Fill::Solid(c) => q.color = c,
            Fill::Linear(g) => {
                q.kind = QuadKind::Gradient;
                q.color = g.start;
                q.color2 = g.end;
                q.gradient = [g.from[0], g.from[1], g.to[0], g.to[1]];
            }
        }
        if let Some(b) = border.filter(|b| b.width > 0.0) {
            q.border_color = b.color;
            q.border_width = b.width;
        }
        let visible =
            q.color.a > 0.0 || q.color2.a > 0.0 || q.border_width > 0.0 && q.border_color.a > 0.0;
        if visible {
            self.push(q);
        }
    }

    /// A filled rounded rectangle.
    pub fn fill(&mut self, r: Rect, fill: impl Into<Fill>, radii: impl Into<Corners>) {
        self.rect(r, fill, None, radii);
    }

    /// A fill with any number of colour stops along one axis (the Mac header backdrop has 10), drawn as one two-stop
    /// gradient band per pair of neighbouring stops. `stops` are `(position 0..1, colour)`, sorted by position.
    /// Rounded corners (`radius`) apply to the outer ends only. Fewer than two stops fill with the single colour.
    pub fn fill_stops(&mut self, r: Rect, vertical: bool, stops: &[(f32, Color)], radius: f32) {
        match stops {
            [] => {}
            [(_, c)] => self.fill(r, *c, radius),
            _ => {
                let last = stops.len() - 2;
                // The seams between bands lie on whole device pixels: a seam inside a pixel is covered twice by half and
                // lets the picture behind show through as a thin line.
                let whole = self.snapped(r);
                let s = self.scale;
                let at = |from: f32, len: f32, p: f32| {
                    if p <= 0.0 {
                        from
                    } else if p >= 1.0 {
                        from + len
                    } else {
                        ((from + len * p) * s).round() / s
                    }
                };
                for (i, w) in stops.windows(2).enumerate() {
                    let (p0, c0) = (w[0].0.clamp(0.0, 1.0), w[0].1);
                    let (p1, c1) = (w[1].0.clamp(0.0, 1.0), w[1].1);
                    if p1 <= p0 {
                        continue;
                    }
                    let (band, g) = if vertical {
                        let (y0, y1) = (at(whole.y, whole.h, p0), at(whole.y, whole.h, p1));
                        (
                            Rect::new(whole.x, y0, whole.w, y1 - y0),
                            LinearGradient::vertical(c0, c1),
                        )
                    } else {
                        let (x0, x1) = (at(whole.x, whole.w, p0), at(whole.x, whole.w, p1));
                        (
                            Rect::new(x0, whole.y, x1 - x0, whole.h),
                            LinearGradient::horizontal(c0, c1),
                        )
                    };
                    let (a, b) = (
                        if i == 0 { radius } else { 0.0 },
                        if i == last { radius } else { 0.0 },
                    );
                    let corners = if vertical {
                        Corners::new(a, a, b, b)
                    } else {
                        Corners::new(a, b, b, a)
                    };
                    self.fill(band, g, corners);
                }
            }
        }
    }

    /// An elliptical gradient inside `r` (SwiftUI `EllipticalGradient`, `RadialGradient`): the colour at distance `t` from
    /// `center` (points) is read from `stops` (`(position, colour)`, sorted, positions 0..1), where `t` is 1 on the
    /// ellipse with the half axes `radii` (points). Inside the first stop and beyond the last the end colours extend.
    /// Drawn as one quad per pair of neighbouring stops, each covering `r` but painting only its own band, so a band
    /// costs one cheap shader pass and no stop count limits the quad. Dithered like the linear gradient.
    pub fn radial_stops(
        &mut self,
        r: Rect,
        center: [f32; 2],
        radii: [f32; 2],
        stops: &[(f32, Color)],
    ) {
        if r.w <= 0.0 || r.h <= 0.0 || radii[0] <= 0.0 || radii[1] <= 0.0 {
            return;
        }
        let unit = [
            (center[0] - r.x) / r.w,
            (center[1] - r.y) / r.h,
            radii[0] / r.w,
            radii[1] / r.h,
        ];
        let last = stops.len().saturating_sub(2);
        match stops {
            [] => {}
            [(_, c)] => self.fill(r, *c, 0.0),
            _ => {
                for (i, w) in stops.windows(2).enumerate() {
                    let (p0, p1) = (w[0].0, w[1].0);
                    if p1 <= p0 || w[0].1.a <= 0.0 && w[1].1.a <= 0.0 {
                        continue;
                    }
                    let mut q = self.quad(r, QuadKind::Radial);
                    q.color = w[0].1;
                    q.color2 = w[1].1;
                    q.gradient = unit;
                    // The band; the outermost ones extend to infinity (a huge number keeps the shader branch-free).
                    q.uv = [
                        if i == 0 { -1.0e9 } else { p0 },
                        p0,
                        p1,
                        if i == last { 1.0e9 } else { p1 },
                    ];
                    q.dither = true;
                    self.push(q);
                }
            }
        }
    }

    /// An inside border only (the fill stays untouched).
    pub fn stroke(&mut self, r: Rect, color: Color, width: f32, radii: impl Into<Corners>) {
        self.rect(r, Fill::None, Some(Border { color, width }), radii);
    }

    /// A progress arc inside the square `r`: a ring stroke of `width` points from 12 o'clock clockwise, `from`..`to` in turns
    /// (0..1), round caps (SwiftUI `Circle().trim(from:to:).stroke(style: round).rotationEffect(-90)`). Drawn as a chain of
    /// round dots, so the software and GPU renderers give the same pixels without a new shader kind.
    pub fn arc(&mut self, r: Rect, color: Color, width: f32, from: f32, to: f32) {
        let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
        if r.w <= 0.0 || r.h <= 0.0 || width <= 0.0 || color.a <= 0.0 || to <= from {
            return;
        }
        let radius = (r.w.min(r.h) - width) / 2.0;
        if radius <= 0.0 {
            return;
        }
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let length = (to - from) * std::f32::consts::TAU * radius;
        let steps = ((length / (width * 0.2)).ceil() as usize).clamp(1, 4000);
        for i in 0..=steps {
            let t = from + (to - from) * i as f32 / steps as f32;
            let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let (x, y) = (cx + radius * a.cos(), cy + radius * a.sin());
            self.fill(
                Rect::new(x - width / 2.0, y - width / 2.0, width, width),
                color,
                width / 2.0,
            );
        }
    }

    /// A trimmed rounded-rectangle stroke: the outline of `r` (corner radius `radius`) from `from` to `to` in turns of its
    /// length (0..1), starting after the top-left corner and running clockwise (SVG `rect` with `pathLength=1` and a
    /// `stroke-dasharray`), round caps. The stroke lies inside `r`. Drawn as a chain of round dots like [`arc`](Self::arc).
    pub fn trimmed_stroke(
        &mut self,
        r: Rect,
        color: Color,
        width: f32,
        radius: f32,
        from: f32,
        to: f32,
    ) {
        let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
        if r.w <= 0.0 || r.h <= 0.0 || width <= 0.0 || color.a <= 0.0 || to <= from {
            return;
        }
        let inner = Rect::new(
            r.x + width / 2.0,
            r.y + width / 2.0,
            r.w - width,
            r.h - width,
        );
        if inner.w <= 0.0 || inner.h <= 0.0 {
            return;
        }
        let rad = (radius - width / 2.0).clamp(0.0, inner.w.min(inner.h) / 2.0);
        let total = rounded_perimeter(inner, rad);
        let steps = (((to - from) * total / (width * 0.2)).ceil() as usize).clamp(1, 4000);
        for i in 0..=steps {
            let t = from + (to - from) * i as f32 / steps as f32;
            let (x, y) = point_on_rounded_rect(inner, rad, t * total);
            self.fill(
                Rect::new(x - width / 2.0, y - width / 2.0, width, width),
                color,
                width / 2.0,
            );
        }
    }

    /// The soft shadow of a rounded rectangle `r` (the casting shape; draw the shape itself afterwards).
    pub fn shadow(&mut self, r: Rect, s: ShadowStyle, radii: impl Into<Corners>) {
        let cast = r.offset(s.dx, s.dy).outset(s.spread);
        if cast.w <= 0.0 || cast.h <= 0.0 || s.color.a <= 0.0 {
            return;
        }
        let mut q = self.quad(cast, QuadKind::Shadow);
        q.color = s.color;
        q.blur = (s.blur / 2.0).max(0.0);
        let grow = s.spread;
        q.radii = radii.into().inset(-grow);
        self.push(q);
    }

    /// Part `uv` (normalised `u0, v0, u1, v1`) of the image atlas into `r` with rounded corners; `tint` multiplies
    /// every channel (white = unchanged).
    pub fn image(&mut self, r: Rect, uv: [f32; 4], tint: Color, radii: impl Into<Corners>) {
        if r.w <= 0.0 || r.h <= 0.0 || tint.a <= 0.0 {
            return;
        }
        let mut q = self.quad(self.snapped_picture(r), QuadKind::Image);
        q.uv = uv;
        q.color = tint;
        q.radii = radii.into();
        self.push(q);
    }

    /// A picture of the image page in a plane turned in depth. `to` leads from the picture's unit square to points (rows of a
    /// projective matrix: `x = (to[0] * (u, v, 1)) / (to[2] * (u, v, 1))`). The picture's own clear rim is its smooth edge.
    /// `light` is a band of light `(a, b, c)` over it, strongest where `a * u + b * v + c` is 0 and gone at 1 and -1, laid on as
    /// soft light. Nothing is drawn of a plane that reaches behind the eye.
    pub fn plane(&mut self, uv: [f32; 4], to: [[f32; 3]; 3], tint: Color, light: Option<[f32; 3]>) {
        let at = |u: f32, v: f32| {
            let [x, y, w] = to.map(|r| r[0] * u + r[1] * v + r[2]);
            (w > 1e-4).then(|| (x / w, y / w))
        };
        let (Some(a), Some(b), Some(c), Some(d)) =
            (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0))
        else {
            return;
        };
        let all = [a, b, c, d];
        let (mut lo, mut hi) = (a, a);
        for p in all {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        let r = Rect::new(lo.0, lo.1, hi.0 - lo.0, hi.1 - lo.1);
        // From the rect's unit square to points first, so moving or growing the list later keeps the picture in its place.
        let unit = [[r.w, 0.0, r.x], [0.0, r.h, r.y], [0.0, 0.0, 1.0]];
        let Some(back) = inverse(to) else { return };
        let mut m = [[0.0_f32; 3]; 3];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| back[i][k] * unit[k][j]).sum();
            }
        }
        // In front of the eye `w` is positive all over the plane; its size is free, so the middle gets 1.
        let middle = (m[2][0] + m[2][1]) / 2.0 + m[2][2];
        if r.w <= 0.0 || r.h <= 0.0 || tint.a <= 0.0 || middle.abs() < 1e-9 {
            return;
        }
        let m = m.map(|row| row.map(|v| v / middle));
        let mut q = self.quad(r, QuadKind::Plane);
        q.uv = uv;
        q.color = tint;
        q.color2 = Color::new(m[0][0], m[0][1], m[0][2], m[1][0]);
        q.border_color = Color::new(m[1][1], m[1][2], m[2][0], m[2][1]);
        let [a, b, c] = light.unwrap_or([0.0; 3]);
        q.gradient = [m[2][2], a, b, c];
        self.push(q);
    }

    /// Turns everything drawn since `from` (the number of [`quads`](Self::quads) before) by `radians` clockwise about `pivot`, as one
    /// picture. Clips stay upright.
    pub fn turn_from(&mut self, from: usize, radians: f32, pivot: [f32; 2]) {
        let (n, c) = radians.sin_cos();
        for q in self.quads.iter_mut().skip(from) {
            let (x, y) = (
                q.rect.x + q.rect.w / 2.0 - pivot[0],
                q.rect.y + q.rect.h / 2.0 - pivot[1],
            );
            q.rect.x += x * c - y * n - x;
            q.rect.y += x * n + y * c - y;
            q.turn += radians;
        }
    }

    /// Like [`image`](Self::image), with one level of noise added so a pre-computed slow ramp (a faded backdrop) does not
    /// band in 8 bits.
    pub fn image_dithered(
        &mut self,
        r: Rect,
        uv: [f32; 4],
        tint: Color,
        radii: impl Into<Corners>,
    ) {
        let before = self.quads.len();
        self.image(r, uv, tint, radii);
        if let Some(q) = self.quads[before..].last_mut() {
            q.dither = true;
        }
    }

    /// A glyph from the R8 glyph atlas (`uv` normalised) into `r`, in `color`.
    pub fn glyph(&mut self, r: Rect, uv: [f32; 4], color: Color) {
        if r.w <= 0.0 || r.h <= 0.0 || color.a <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::Glyph);
        q.uv = uv;
        q.color = color;
        self.push(q);
    }

    /// A colour glyph (emoji) from the colour page of the glyph atlas (`uv` normalised) into `r`. The picture keeps its own
    /// colours; of `color` only the alpha is used (so a faded row fades its emoji too).
    pub fn color_glyph(&mut self, r: Rect, uv: [f32; 4], color: Color) {
        if r.w <= 0.0 || r.h <= 0.0 || color.a <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::ColorGlyph);
        q.uv = uv;
        q.color = color;
        self.push(q);
    }

    /// Backdrop blur that fades out downwards, the mask of one `SwiftlyEdgeBlur` layer: full up to `full` (share of the height of
    /// `r` from its top), none from `end`, linear between. Both renderers read the mask (`blur.wgsl` on the GPU).
    pub fn backdrop_blur_fade(&mut self, r: Rect, radius: f32, full: f32, end: f32) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::BackdropBlur);
        q.blur = radius;
        q.uv = [full, end, 1.0, 0.0];
        self.push(q);
    }

    /// Frosted glass over `r`: blur of the backdrop (`radius` points) under `tint`. Both renderers blur with the same box passes (the GPU one in its texture entry points).
    pub fn backdrop_blur(&mut self, r: Rect, radius: f32, tint: Color, radii: impl Into<Corners>) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::BackdropBlur);
        q.blur = radius;
        q.color = tint;
        q.radii = radii.into();
        self.push(q);
    }

    /// [`DrawList::backdrop_blur`] with the system material's saturation: the blurred backdrop's colour is scaled away from its
    /// luma by `saturation` (1.0 = none) before the tint is laid over it (`uv[3]` of the quad; 0 reads as 1, so every other
    /// glass is unchanged). Both renderers apply both in the glass pass (`blur.wgsl` on the GPU); the tint rides in `color2`.
    pub fn backdrop_blur_saturated(
        &mut self,
        r: Rect,
        radius: f32,
        saturation: f32,
        tint: Color,
        radii: impl Into<Corners>,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::BackdropBlur);
        q.blur = radius;
        // The tint is laid over the saturated blur inside the glass pass (`color2`), before anything is clamped: the system
        // material keeps the channels the saturation pushes below zero until the tint is on (no flat quad of its own).
        q.color = Color::new(0.0, 0.0, 0.0, 0.0);
        q.color2 = tint;
        q.radii = radii.into();
        q.uv[3] = saturation;
        self.push(q);
    }
}

/// The tone layers of the shared Swiftly glass, in the order Apple's `Glass.swift` draws them over blur and tint: multiply,
/// the bright knee (colour dodge, then overlay), the darken cap, the even light breath. All values 0...1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTone {
    /// Grey of the multiply layer.
    pub multiply: f32,
    /// Grey of the colour dodge that stretches the glass value (0 = none).
    pub bright_scale: f32,
    /// Grey of the overlay that bends it at that same grey.
    pub bright_knee: f32,
    /// The brightest the glass may get before the light breath.
    pub cap: [f32; 3],
    /// Share of white laid over everything.
    pub lift: f32,
}

impl DrawList {
    /// The shared Swiftly glass: [`DrawList::backdrop_blur_saturated`] with the tone layers applied in the same pass
    /// (`gradient` carries the four greys, `border_color` the cap; a blur quad uses neither otherwise).
    pub fn backdrop_glass(
        &mut self,
        r: Rect,
        radius: f32,
        saturation: f32,
        tint: Color,
        tone: &GlassTone,
        radii: impl Into<Corners>,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mut q = self.quad(r, QuadKind::BackdropBlur);
        q.blur = radius;
        q.color = Color::CLEAR;
        q.color2 = tint;
        q.radii = radii.into();
        q.uv[3] = saturation;
        q.gradient = [
            tone.multiply,
            tone.bright_scale,
            tone.bright_knee,
            tone.lift,
        ];
        q.border_color = Color::new(tone.cap[0], tone.cap[1], tone.cap[2], 1.0);
        self.push(q);
    }
}

/// One channel of the glass through the tone layers of [`GlassTone`] (`cap` is that channel's cap). Twin of `glass_tone` in
/// `blur.wgsl`.
pub(crate) fn glass_tone(v: f32, tone: [f32; 4], cap: f32) -> f32 {
    let [multiply, scale, knee, lift] = tone;
    let m = v * multiply;
    let d = (m / (1.0 - scale).max(1e-3)).min(1.0);
    let o = if d <= 0.5 {
        2.0 * d * knee
    } else {
        1.0 - 2.0 * (1.0 - d) * (1.0 - knee)
    };
    let c = o.min(cap);
    c + (1.0 - c) * lift
}

/// The saturation a `BackdropBlur` quad asks for (`uv[3]`; 0 = not set = 1).
pub(crate) fn blur_saturation(q: &DrawQuad) -> f32 {
    if q.uv[3] > 0.0 { q.uv[3] } else { 1.0 }
}

/// The length of the outline of `r` with corner radius `rad`.
fn rounded_perimeter(r: Rect, rad: f32) -> f32 {
    2.0 * (r.w - 2.0 * rad) + 2.0 * (r.h - 2.0 * rad) + std::f32::consts::TAU * rad
}

/// The point `d` points along the outline of `r` (corner radius `rad`), from the end of the top-left corner, clockwise.
fn point_on_rounded_rect(r: Rect, rad: f32, d: f32) -> (f32, f32) {
    let (top, side) = (r.w - 2.0 * rad, r.h - 2.0 * rad);
    let quarter = std::f32::consts::FRAC_PI_2 * rad;
    let total = rounded_perimeter(r, rad);
    let mut d = d.rem_euclid(total.max(f32::EPSILON));
    let corner = |cx: f32, cy: f32, start: f32, d: f32| {
        let a = start + if rad > 0.0 { d / rad } else { 0.0 };
        (cx + rad * a.cos(), cy + rad * a.sin())
    };
    let pi = std::f32::consts::PI;
    if d <= top {
        return (r.x + rad + d, r.y);
    }
    d -= top;
    if d <= quarter {
        return corner(r.x + r.w - rad, r.y + rad, -pi / 2.0, d);
    }
    d -= quarter;
    if d <= side {
        return (r.x + r.w, r.y + rad + d);
    }
    d -= side;
    if d <= quarter {
        return corner(r.x + r.w - rad, r.y + r.h - rad, 0.0, d);
    }
    d -= quarter;
    if d <= top {
        return (r.x + r.w - rad - d, r.y + r.h);
    }
    d -= top;
    if d <= quarter {
        return corner(r.x + rad, r.y + r.h - rad, pi / 2.0, d);
    }
    d -= quarter;
    if d <= side {
        return (r.x, r.y + r.h - rad - d);
    }
    d -= side;
    corner(r.x + rad, r.y + rad, pi, d)
}

/// The inverse of a 3 x 3 matrix, `None` when it has none (a plane seen exactly on its edge).
fn inverse(m: [[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let m = m.map(|r| r.map(f64::from));
    let part = |a: usize, b: usize, c: usize, d: usize| m[a][c] * m[b][d] - m[a][d] * m[b][c];
    let det = m[0][0] * part(1, 2, 1, 2) - m[0][1] * part(1, 2, 0, 2) + m[0][2] * part(1, 2, 0, 1);
    if det.abs() < 1e-6 {
        return None;
    }
    let rows = [
        [part(1, 2, 1, 2), -part(0, 2, 1, 2), part(0, 1, 1, 2)],
        [-part(1, 2, 0, 2), part(0, 2, 0, 2), -part(0, 1, 0, 2)],
        [part(1, 2, 0, 1), -part(0, 2, 0, 1), part(0, 1, 0, 1)],
    ];
    Some(rows.map(|r| r.map(|v| (v / det) as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F-241: a faded list takes its glass along, all of it is gone at 0 and nothing changes at 1; other quads only lose
    /// opacity. The blur keeps its radius and fades by its share.
    #[test]
    fn glass_fades_with_its_list() {
        let mut l = DrawList::new(100.0, 100.0, 1.0);
        let tone = GlassTone {
            multiply: 0.8,
            bright_scale: 0.5,
            bright_knee: 0.25,
            cap: [0.4; 3],
            lift: 0.1,
        };
        let r = Rect::new(10.0, 10.0, 40.0, 40.0);
        let tint = Color::new(0.1, 0.1, 0.1, 0.6);
        l.backdrop_glass(r, 16.0, 1.6, tint, &tone, 20.0);
        l.backdrop_blur(r, 8.0, tint, 0.0);
        l.fill(r, Color::WHITE, 0.0);
        let mut same = l.clone();
        same.fade(1.0);
        assert_eq!(same.quads(), l.quads());
        let mut half = l.clone();
        half.fade(0.5);
        let q = &half.quads()[0];
        assert_eq!((q.blur, q.blur_share, q.color2.a), (16.0, 0.5, 0.3));
        assert!(
            (q.uv[3] - 1.3).abs() < 1e-6
                && (q.gradient[0] - 0.9).abs() < 1e-6
                && (q.border_color.g - 0.7).abs() < 1e-6
        );
        assert_eq!(q.gradient[1..], [0.25, 0.375, 0.05]);
        // A plain blur carries its tint in the quad's own colour, which goes with the opacity.
        let q = &half.quads()[1];
        assert_eq!((q.blur, q.blur_share), (8.0, 0.5));
        assert_eq!((q.opacity, q.color.a), (0.5, 0.6));
        assert_eq!(q.gradient, l.quads()[1].gradient);
        let q = &half.quads()[2];
        assert_eq!((q.opacity, q.color), (0.5, Color::WHITE));
        let mut none = l;
        none.fade(0.0);
        let q = &none.quads()[0];
        assert_eq!((q.blur, q.color2.a, q.uv[3]), (0.0, 0.0, 1.0));
        assert_eq!(q.blur_share, 0.0);
        assert_eq!(q.gradient, [1.0, 0.0, 0.5, 0.0]);
        assert_eq!(q.border_color, Color::WHITE);
    }

    /// F-667: a page beside the sidebar kept its letters between two pixels wherever 220 points were no whole pixels.
    #[test]
    fn a_page_beside_the_sidebar_stays_on_the_pixel_grid() {
        for os in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let scale = os * 0.88;
            let mut page = DrawList::new(400., 100., scale);
            page.fill(
                Rect::new(10. / scale, 0., 20. / scale, 5.),
                Color::BLACK,
                0.,
            );
            let mut window = DrawList::new(800., 100., scale);
            window.append_shifted(&page, 220.);
            let left = window.quads()[0].rect.x * scale;
            assert!((left - left.round()).abs() < 1e-2, "{os}: {left}");
            assert!((left - (220. * scale + 10.)).abs() <= 0.51);
        }
    }

    /// The settings stand in the middle of the window, so their corner falls anywhere: their letters stay on the grid too.
    #[test]
    fn a_window_in_the_middle_stays_on_the_pixel_grid() {
        for os in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let scale = os * 0.88;
            let mut page = DrawList::new(400., 100., scale);
            let letter = Rect::new(10. / scale, 7. / scale, 9. / scale, 12. / scale);
            page.glyph(letter, [0.0, 0.0, 0.1, 0.1], Color::WHITE);
            let mut window = DrawList::new(1454.5454, 900., scale);
            let at = Rect::new(527.27, 133.35, 400., 100.);
            window.append_into(&page, at, at, 10.);
            assert_eq!(window.soft_letters(), (0, 1), "{os}");
            let q = &window.quads()[0].rect;
            assert!((q.x - at.x - letter.x).abs() * scale <= 0.51);
            assert!((q.y - at.y - letter.y).abs() * scale <= 0.51);
            window.shift_all(0.5 / scale);
            assert_eq!(window.soft_letters(), (1, 1));
        }
    }

    #[test]
    fn profile_layer_rebases_without_resizing_the_window_or_its_textures() {
        let mut layer = DrawList::new(1100., 660., 1.5);
        let disc = Rect::new(1030., 34., 40., 40.);
        layer.push_round_clip(disc, 20.);
        let uv = [0.05, 0.1, 0.65, 0.5];
        layer.image(disc, uv, Color::WHITE, 20.);
        layer.pop_clip();
        layer.rebase_scale(1.32);
        assert!((layer.width() - 1250.).abs() < 0.001);
        assert!((layer.height() - 750.).abs() < 0.001);
        layer.shift_down(175.);
        let q = &layer.quads()[0];
        assert!((q.rect.w * layer.scale() - 60.).abs() < 0.001);
        assert!((q.rect.y - (34. / 0.88 + 175.)).abs() < 0.001);
        assert_eq!(q.clip[1], q.rect.y);
        assert_eq!(q.round_clip[1], q.rect.y);
        assert_eq!(q.round_clip[4], q.radii.tl);
        assert_eq!(q.uv, uv);
    }

    #[test]
    fn quad_is_176_bytes_with_kind_and_flags() {
        let mut l = DrawList::new(10.0, 10.0, 1.0);
        l.push_opacity(0.5);
        l.image(
            Rect::new(0.0, 0.0, 4.0, 4.0),
            [0.0, 0.0, 1.0, 1.0],
            Color::WHITE,
            0.0,
        );
        let mut b = Vec::new();
        l.quads()[0].write_bytes(&mut b);
        assert_eq!(b.len(), DrawQuad::SIZE);
        let f = |i: usize| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        assert_eq!(f(30), 0.5, "opacity");
        assert_eq!(f(31), 3.0 + 16.0, "image kind and the group flag");
        assert_eq!(f(40), 0.0, "no rounded clip");
    }

    #[test]
    fn arc_starts_at_the_top_and_runs_clockwise() {
        let mut l = DrawList::new(60.0, 60.0, 1.0);
        l.arc(
            Rect::new(0.0, 0.0, 60.0, 60.0),
            Color::WHITE,
            4.0,
            0.0,
            0.25,
        );
        let q = l.quads();
        assert!(!q.is_empty());
        let first = q[0].rect;
        let last = q[q.len() - 1].rect;
        assert!(
            (first.x + 2.0 - 30.0).abs() < 0.01 && (first.y + 2.0 - 2.0).abs() < 0.01,
            "top centre"
        );
        assert!(
            (last.x + 2.0 - 58.0).abs() < 0.01 && (last.y + 2.0 - 30.0).abs() < 0.01,
            "right centre after a quarter"
        );
        let mut none = DrawList::new(60.0, 60.0, 1.0);
        none.arc(Rect::new(0.0, 0.0, 60.0, 60.0), Color::WHITE, 4.0, 0.3, 0.3);
        assert!(none.quads().is_empty());
    }

    #[test]
    fn trimmed_stroke_starts_after_the_top_left_corner_and_follows_the_outline() {
        let r = Rect::new(0.0, 0.0, 100.0, 60.0);
        let mut l = DrawList::new(100.0, 60.0, 1.0);
        l.trimmed_stroke(r, Color::WHITE, 4.0, 20.0, 0.0, 0.25);
        let q = l.quads();
        assert!(q.len() > 10);
        // First dot: top edge, right after the corner (inner rect starts at 2, radius 18).
        let first = q.first().unwrap().rect;
        assert!((first.x + 2.0 - 20.0).abs() < 0.01 && (first.y + 2.0 - 2.0).abs() < 0.01);
        // Every dot lies on the outline, none outside the rectangle.
        for d in q {
            let b = d.rect;
            assert!(b.x >= -0.01 && b.y >= -0.01 && b.x + b.w <= 100.01 && b.y + b.h <= 60.01);
        }
        // A full trim ends where it began.
        let mut full = DrawList::new(100.0, 60.0, 1.0);
        full.trimmed_stroke(r, Color::WHITE, 4.0, 20.0, 0.0, 1.0);
        let (a, z) = (
            full.quads().first().unwrap().rect,
            full.quads().last().unwrap().rect,
        );
        assert!((a.x - z.x).abs() < 0.1 && (a.y - z.y).abs() < 0.1);
        let mut none = DrawList::new(100.0, 60.0, 1.0);
        none.trimmed_stroke(r, Color::WHITE, 4.0, 20.0, 0.4, 0.4);
        assert!(none.quads().is_empty());
    }

    #[test]
    fn empty_and_invisible_draws_add_nothing() {
        let mut l = DrawList::new(10.0, 10.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 0.0, 5.0), Color::WHITE, 0.0);
        l.fill(Rect::new(0.0, 0.0, 5.0, 5.0), Color::CLEAR, 0.0);
        l.stroke(Rect::new(0.0, 0.0, 5.0, 5.0), Color::WHITE, 0.0, 0.0);
        l.glyph(Rect::new(0.0, 0.0, 5.0, 5.0), [0.0; 4], Color::CLEAR);
        assert!(l.quads().is_empty());
    }

    #[test]
    fn clip_stack_intersects_and_pops() {
        let mut l = DrawList::new(100.0, 100.0, 2.0);
        l.push_clip(Rect::new(10.0, 10.0, 50.0, 50.0));
        l.push_clip(Rect::new(30.0, 0.0, 100.0, 100.0));
        assert_eq!(l.clip(), Rect::new(30.0, 10.0, 30.0, 50.0));
        l.fill(Rect::new(0.0, 0.0, 100.0, 100.0), Color::WHITE, 0.0);
        assert_eq!(l.quads()[0].clip, [30.0, 10.0, 60.0, 60.0]);
        l.pop_clip();
        l.pop_clip();
        l.pop_clip();
        assert_eq!(l.clip(), Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(l.pixel_size(), (200, 200));
    }

    #[test]
    fn round_clip_is_stored_on_the_quads_and_follows_shifts() {
        let mut l = DrawList::new(100.0, 100.0, 1.0);
        l.push_round_clip(Rect::new(10.0, 10.0, 50.0, 40.0), 8.0);
        l.push_clip(Rect::new(0.0, 0.0, 30.0, 100.0));
        l.fill(Rect::new(0.0, 0.0, 100.0, 100.0), Color::WHITE, 0.0);
        l.pop_clip();
        l.pop_clip();
        l.fill(Rect::new(0.0, 0.0, 5.0, 5.0), Color::WHITE, 0.0);
        assert_eq!(l.quads()[0].round_clip, [10.0, 10.0, 60.0, 50.0, 8.0]);
        assert_eq!(
            l.quads()[0].clip,
            [10.0, 10.0, 30.0, 50.0],
            "the rectangle clip still applies"
        );
        assert_eq!(l.quads()[1].round_clip[4], 0.0, "popped");
        let mut b = Vec::new();
        l.quads()[0].write_bytes(&mut b);
        let f = |i: usize| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        assert_eq!((f(36), f(38), f(40)), (10.0, 60.0, 8.0));
        l.shift_all(5.0);
        assert_eq!(
            (l.quads()[0].round_clip[0], l.quads()[0].round_clip[2]),
            (15.0, 65.0)
        );
    }

    #[test]
    fn radial_stops_make_one_band_per_pair_with_open_ends() {
        let mut l = DrawList::new(100.0, 100.0, 1.0);
        let c = |a: f32| Color::new(1.0, 1.0, 1.0, a);
        l.radial_stops(
            Rect::new(0.0, 0.0, 100.0, 50.0),
            [50.0, 0.0],
            [50.0, 25.0],
            &[(0.0, c(0.2)), (0.35, c(0.12)), (1.0, c(0.0))],
        );
        let q = l.quads();
        assert_eq!(q.len(), 2);
        assert!(q.iter().all(|q| q.kind == QuadKind::Radial));
        assert_eq!(
            q[0].gradient,
            [0.5, 0.0, 0.5, 0.5],
            "centre and radii in the unit square"
        );
        assert!(
            q[0].uv[0] < -1.0e8 && q[0].uv[3] == 0.35,
            "first band reaches inwards"
        );
        assert!(
            q[1].uv[3] > 1.0e8 && q[1].uv[1] == 0.35 && q[1].uv[2] == 1.0,
            "last band reaches outwards"
        );
        let mut none = DrawList::new(10.0, 10.0, 1.0);
        none.radial_stops(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            [0.0; 2],
            [0.0, 5.0],
            &[(0.0, c(1.0)), (1.0, c(0.0))],
        );
        assert!(none.quads().is_empty(), "a flat ellipse draws nothing");
    }

    #[test]
    fn opacity_groups_nest() {
        let mut l = DrawList::new(10.0, 10.0, 1.0);
        l.push_opacity(0.5);
        l.push_opacity(0.5);
        l.fill(Rect::new(0.0, 0.0, 5.0, 5.0), Color::WHITE, 0.0);
        l.pop_opacity();
        l.fill(Rect::new(0.0, 0.0, 5.0, 5.0), Color::WHITE, 0.0);
        l.pop_opacity();
        l.fill(Rect::new(0.0, 0.0, 5.0, 5.0), Color::WHITE, 0.0);
        let o: Vec<f32> = l.quads().iter().map(|q| q.opacity).collect();
        assert_eq!(o, [0.25, 0.5, 1.0]);
        assert!(l.quads()[0].grouped && !l.quads()[2].grouped);
    }

    #[test]
    fn a_list_over_glass_runs_out_at_its_ends() {
        let mut l = DrawList::new(100.0, 200.0, 1.0);
        for y in [0.0, 95.0, 110.0, 150.0, 195.0] {
            l.fill(Rect::new(0.0, y, 10.0, 10.0), Color::WHITE, 0.0);
        }
        l.fade_ends(1, Rect::new(0.0, 100.0, 100.0, 100.0), 30.0, (1.0, 0.0));
        let o: Vec<f32> = l.quads().iter().map(|q| q.opacity).collect();
        assert_eq!(
            (o[0], o[1]),
            (1.0, 0.0),
            "outside untouched, at the edge gone"
        );
        assert!((o[2] - 0.5).abs() < 1e-3, "half way in: {}", o[2]);
        assert_eq!((o[3], o[4]), (1.0, 1.0), "whole inside, a clean end below");
    }

    #[test]
    fn a_rail_runs_out_pixel_by_pixel_and_follows_its_page() {
        let mut l = DrawList::new(100.0, 10.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 100.0, 5.0), Color::WHITE, 0.0);
        l.push_clip(Rect::new(0.0, 5.0, 80.0, 5.0));
        l.fill(Rect::new(40.0, 5.0, 60.0, 5.0), Color::WHITE, 0.0);
        l.pop_clip();
        l.run_out_right(1, 80.0, 20.0);
        let run = |l: &DrawList| l.quads().iter().map(|q| q.run_out).collect::<Vec<_>>();
        assert_eq!(run(&l), [[0.0, 0.0], [80.0, 20.0]], "only from `first` on");
        let mut b = Vec::new();
        l.quads()[1].write_bytes(&mut b);
        let f = |i: usize| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        assert_eq!((f(41), f(42)), (80.0, 20.0), "what the shader reads");
        l.shift_all(5.0);
        assert_eq!(run(&l)[1], [85.0, 20.0], "it moves with the page");
        l.rebase_scale(2.0);
        assert_eq!(run(&l)[1], [42.5, 10.0], "and grows with it");
    }

    #[test]
    fn stops_become_one_band_per_pair_and_cover_the_rect_exactly() {
        let mut l = DrawList::new(100.0, 150.0, 1.0);
        let c = |a: f32| Color::new(0.0627, 0.0627, 0.0627, a);
        let stops = [
            (0.0, c(0.97)),
            (0.15, c(0.93)),
            (0.58, c(0.64)),
            (1.0, c(0.0)),
        ];
        l.fill_stops(Rect::new(0.0, 0.0, 100.0, 150.0), true, &stops, 0.0);
        let q = l.quads();
        assert_eq!(q.len(), 3);
        // The seam lies on a whole pixel (22.5 rounds to 23).
        assert!((q[0].rect.h - 22.5).abs() <= 0.5);
        let end = q[2].rect.y + q[2].rect.h;
        assert!((end - 150.0).abs() < 1e-3, "{end}");
        assert_eq!(q[1].color.a, 0.93);
        assert_eq!(q[1].color2.a, 0.64);
    }
}
