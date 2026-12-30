// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The CPU reference renderer of a [`DrawList`]: the same per-pixel math as `quad.wgsl`, in `f32`, evaluated at pixel
//! centres. It is the oracle of the golden images and of [`crate::WgpuRenderer`]; change both together.
//!
//! The painter's-order idea and the float buffer come from the Sequence Studio `SoftwareRenderer`; the shapes are new.

use crate::atlas::{Atlas, AtlasFormat};
use crate::draw_list::{DrawList, DrawQuad, QuadKind, blur_saturation, glass_tone};
use crate::geometry::{CORNER_REACH as SMOOTH_REACH, Color};
use crate::image::RgbaImage;

/// The atlas pages a list refers to.
#[derive(Clone, Copy, Default)]
pub struct Sources<'a> {
    /// The R8 glyph page (glyph quads).
    pub glyphs: Option<&'a dyn Atlas>,
    /// The RGBA8 image page (image quads).
    pub images: Option<&'a dyn Atlas>,
}

/// Software rendering of a draw list.
pub struct SoftwareRenderer;

type Rgba = [f32; 4];

/// Number of scan-line steps of the shadow integral (mirrored by `SHADOW_STEPS` in the shader).
const SHADOW_STEPS: usize = 8;

fn erf_approx(x: f32) -> f32 {
    let s = if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    };
    let a = x.abs();
    let mut y = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    y *= y;
    s - s / (y * y)
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    (-(x * x) / (2.0 * sigma * sigma)).exp() / (2.506_628_3 * sigma)
}

fn radius_at(px: f32, py: f32, r: [f32; 4]) -> f32 {
    if px < 0.0 {
        if py < 0.0 { r[0] } else { r[3] }
    } else if py < 0.0 {
        r[1]
    } else {
        r[2]
    }
}

/// Signed distance to a box with circular corners of radius `r` (negative inside, in pixels).
fn sd_circle_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let (qx, qy) = (px.abs() - hx + r, py.abs() - hy + r);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    (mx * mx + my * my).sqrt() + qx.max(qy).min(0.0) - r
}

/// Signed distance to a box whose corners have radius `r` and are smoothed by 60 % (Figma "iOS", Apple's continuous
/// corner): a superellipse of exponent 3 whose zone reaches `SMOOTH_REACH * r` along each edge (at most half the short
/// side), joined tangentially to the straight edges. A capsule (radius within half a pixel of half the short side) and a
/// radius under one pixel keep the circular formula. First-order estimate (the superellipse norm over its gradient
/// length), good for one pixel of anti-aliasing. The oracle of `sd_round_box` in `quad.wgsl`.
fn sd_round_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let m = hx.min(hy);
    if r < 1.0 || r >= m - 0.5 {
        return sd_circle_box(px, py, hx, hy, r);
    }
    let k = (r * SMOOTH_REACH).min(m);
    let (qx, qy) = (px.abs() - hx + k, py.abs() - hy + k);
    let inside = qx.max(qy).min(0.0);
    let (ux, uy) = (qx.max(0.0), qy.max(0.0));
    let (cx, cy) = (ux * ux * ux, uy * uy * uy);
    let total = cx + cy;
    if total <= 1e-9 {
        return inside - k;
    }
    let n = total.powf(1.0 / 3.0);
    let grad = (ux * cx + uy * cy).sqrt() / (n * n);
    (n - k) / grad + inside
}

fn blur_along_x(x: f32, y: f32, sigma: f32, corner: f32, hx: f32, hy: f32) -> f32 {
    let delta = (hy - corner - y.abs()).min(0.0);
    let curved = hx - corner + (corner * corner - delta * delta).max(0.0).sqrt();
    let k = std::f32::consts::FRAC_1_SQRT_2 / sigma;
    let lo = 0.5 + 0.5 * erf_approx((x - curved) * k);
    let hi = 0.5 + 0.5 * erf_approx((x + curved) * k);
    hi - lo
}

fn shadow_value(px: f32, py: f32, hx: f32, hy: f32, corner_in: f32, sigma_in: f32) -> f32 {
    let sigma = sigma_in.max(0.01);
    let corner = corner_in.min(hx.min(hy));
    let (low, high) = (py - hy, py + hy);
    let start = (-3.0 * sigma).clamp(low, high);
    let stop = (3.0 * sigma).clamp(low, high);
    let dstep = (stop - start) / SHADOW_STEPS as f32;
    let mut y = start + dstep * 0.5;
    let mut value = 0.0;
    for _ in 0..SHADOW_STEPS {
        value += blur_along_x(px, py - y, sigma, corner, hx, hy) * gaussian(y, sigma) * dstep;
        y += dstep;
    }
    value
}

/// Bilinear sample at normalised `(u, v)`; texel centres at `(i + 0.5) / size`, edges clamped. R8 pages give `(r, 0, 0, 1)`.
fn sample(page: &dyn Atlas, u: f32, v: f32) -> Rgba {
    let (w, h) = page.size();
    let (fx, fy) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (ax, ay) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as i32, y0 as i32);
    let bpt = page.format().bytes_per_texel();
    let data = page.pixels();
    let texel = |x: i32, y: i32| -> Rgba {
        let cx = x.clamp(0, w as i32 - 1) as usize;
        let cy = y.clamp(0, h as i32 - 1) as usize;
        let i = (cy * w as usize + cx) * bpt;
        match page.format() {
            AtlasFormat::R8 => [data[i] as f32 / 255.0, 0.0, 0.0, 1.0],
            AtlasFormat::Rgba8 => [0, 1, 2, 3].map(|c| data[i + c] as f32 / 255.0),
        }
    };
    let (t00, t10, t01, t11) = (
        texel(x0, y0),
        texel(x0 + 1, y0),
        texel(x0, y0 + 1),
        texel(x0 + 1, y0 + 1),
    );
    let mut o = [0.0; 4];
    for (c, out) in o.iter_mut().enumerate() {
        let top = t00[c] * (1.0 - ax) + t10[c] * ax;
        let bottom = t01[c] * (1.0 - ax) + t11[c] * ax;
        *out = top * (1.0 - ay) + bottom * ay;
    }
    o
}

/// The point `(tx, ty)` (0..1 across the quad) of an image quad as a normalised page position, mirroring
/// `region_clamped` of the shader: the uv rectangle is snapped to whole texels (a sub-texel offset up to 0.4 only tells
/// handed-out rectangles apart) and the position stays on the texel centres inside it, so filtering never reaches the
/// neighbouring picture of the page.
fn region_uv(uv: [f32; 4], tx: f32, ty: f32, page_w: u32, page_h: u32) -> (f32, f32) {
    let dims = [page_w as f32, page_h as f32];
    let lo = [
        (uv[0] * dims[0] + 0.5).floor(),
        (uv[1] * dims[1] + 0.5).floor(),
    ];
    let hi = [
        (uv[2] * dims[0] + 0.5).floor(),
        (uv[3] * dims[1] + 0.5).floor(),
    ];
    let at = |i: usize, t: f32| {
        let first = lo[i] + 0.5;
        let last = first.max(hi[i] - 0.5);
        (lo[i] + (hi[i] - lo[i]) * t).clamp(first, last) / dims[i]
    };
    (at(0, tx), at(1, ty))
}

/// Interleaved gradient noise in [0, 1), the dither of `quad.wgsl`.
fn dither_noise(x: f32, y: f32) -> f32 {
    let inner = (x * 0.067_110_56 + y * 0.005_837_15).fract();
    (52.982_92 * inner).fract()
}

fn premul(c: [f32; 4]) -> Rgba {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

fn lerp4(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [0, 1, 2, 3].map(|i| a[i] * (1.0 - t) + b[i] * t)
}

/// Coverage of the rounded clip of `q` at pixel centre `(x, y)`, the oracle of `round_clip_mask` in `quad.wgsl`.
fn round_clip_mask(q: &DrawQuad, x: f32, y: f32, s: f32) -> f32 {
    let r = q.round_clip[4];
    if r <= 0.0 {
        return 1.0;
    }
    let c = q.round_clip;
    let (lx, ly) = (c[0] * s, c[1] * s);
    let (hx, hy) = ((c[2] - c[0]) * s * 0.5, (c[3] - c[1]) * s * 0.5);
    (0.5 - sd_round_box(x - lx - hx, y - ly - hy, hx, hy, (r * s).min(hx.min(hy)))).clamp(0.0, 1.0)
}

/// What is left of a quad that runs out to the right, the oracle of `run_out_mask` in `quad.wgsl`.
fn run_out_mask(q: &DrawQuad, x: f32, s: f32) -> f32 {
    let [end, depth] = q.run_out;
    if depth <= 0.0 || q.corner_fade {
        return 1.0;
    }
    ((end * s - x) / (depth * s)).clamp(0.0, 1.0)
}

/// How strong the band of light of a [`QuadKind::Plane`] is at its middle.
const PLANE_LIGHT: f32 = 0.42;

/// White laid over `v` as soft light (W3C compositing).
fn soft_white(v: f32) -> f32 {
    if v <= 0.25 {
        ((16.0 * v - 12.0) * v + 4.0) * v
    } else {
        v.sqrt()
    }
}

/// Premultiplied colour of quad `q` at pixel centre `(x, y)`; `None` = untouched.
fn shade(q: &DrawQuad, x: f32, y: f32, s: f32, src: &Sources) -> Option<Rgba> {
    let mask = round_clip_mask(q, x, y, s) * run_out_mask(q, x, s);
    if mask <= 0.0 {
        return None;
    }
    let c = shade_unmasked(q, x, y, s, src)?;
    Some(if mask < 1.0 { c.map(|v| v * mask) } else { c })
}

fn shade_unmasked(q: &DrawQuad, x: f32, y: f32, s: f32, src: &Sources) -> Option<Rgba> {
    if x < q.clip[0] * s || x >= q.clip[2] * s || y < q.clip[1] * s || y >= q.clip[3] * s {
        return None;
    }
    let (ox, oy) = (q.rect.x * s, q.rect.y * s);
    let (w, h) = (q.rect.w * s, q.rect.h * s);
    let (hx, hy) = (w * 0.5, h * 0.5);
    let (mut rx, mut ry) = (x - ox - hx, y - oy - hy);
    let (mut x, mut y) = (x, y);
    if q.turn != 0.0 {
        // Turned back into the quad's own frame: everything below draws it upright.
        let (n, c) = q.turn.sin_cos();
        (rx, ry) = (rx * c + ry * n, ry * c - rx * n);
        (x, y) = (ox + hx + rx, oy + hy + ry);
    }
    let corner = (radius_at(rx, ry, q.radii.to_array()) * s).min(hx.min(hy));
    let c = q.color.to_array();

    match q.kind {
        QuadKind::Shadow => {
            let v = shadow_value(rx, ry, hx, hy, corner, q.blur * s);
            let a = c[3] * v * q.opacity;
            return Some([c[0] * a, c[1] * a, c[2] * a, a]);
        }
        QuadKind::Glyph => {
            if x < ox || y < oy || x >= ox + w || y >= oy + h {
                return None;
            }
            let page = src.glyphs?;
            let (u, v) = (
                q.uv[0] + (q.uv[2] - q.uv[0]) * ((x - ox) / w),
                q.uv[1] + (q.uv[3] - q.uv[1]) * ((y - oy) / h),
            );
            let a = c[3] * sample(page, u, v)[0] * q.opacity;
            return Some([c[0] * a, c[1] * a, c[2] * a, a]);
        }
        QuadKind::ColorGlyph => {
            if x < ox || y < oy || x >= ox + w || y >= oy + h {
                return None;
            }
            let page = src.glyphs?.color_page()?;
            let (u, v) = (
                q.uv[0] + (q.uv[2] - q.uv[0]) * ((x - ox) / w),
                q.uv[1] + (q.uv[3] - q.uv[1]) * ((y - oy) / h),
            );
            // The page holds premultiplied texels: the sample is already the premultiplied colour.
            let k = c[3] * q.opacity;
            let t = sample(page, u, v);
            return Some(t.map(|v| v * k));
        }
        QuadKind::Plane => {
            let page = src.images?;
            let (nx, ny) = ((x - ox) / w, (y - oy) / h);
            let (a, b, g) = (q.color2, q.border_color, q.gradient);
            let depth = b.b * nx + b.a * ny + g[0];
            if depth <= 0.0 {
                return None;
            }
            let (u, v) = (
                (a.r * nx + a.g * ny + a.b) / depth,
                (a.a * nx + b.r * ny + b.g) / depth,
            );
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                return None;
            }
            let (pw, ph) = page.size();
            let (tu, tv) = region_uv(q.uv, u, v, pw, ph);
            let mut t = sample(page, tu, tv);
            for (v, tint) in t.iter_mut().zip(c) {
                *v *= tint;
            }
            if g[1] != 0.0 || g[2] != 0.0 {
                let shine = (1.0 - (g[1] * u + g[2] * v + g[3]).abs()).max(0.0) * PLANE_LIGHT;
                for v in &mut t[..3] {
                    *v += (soft_white(*v) - *v) * shine;
                }
            }
            t[3] *= q.opacity;
            return Some(premul(t));
        }
        _ => {}
    }

    let mut fill = premul(c);
    match q.kind {
        QuadKind::Gradient => {
            let (dx, dy) = (q.gradient[2] - q.gradient[0], q.gradient[3] - q.gradient[1]);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                let (nx, ny) = ((x - ox) / w - q.gradient[0], (y - oy) / h - q.gradient[1]);
                ((nx * dx + ny * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            fill = lerp4(premul(c), premul(q.color2.to_array()), t);
        }
        QuadKind::Radial => {
            let (nx, ny) = (
                ((x - ox) / w - q.gradient[0]) / q.gradient[2].max(0.0001),
                ((y - oy) / h - q.gradient[1]) / q.gradient[3].max(0.0001),
            );
            let t = (nx * nx + ny * ny).sqrt();
            if t < q.uv[0] || t >= q.uv[3] {
                return None;
            }
            let span = (q.uv[2] - q.uv[1]).max(0.00001);
            fill = lerp4(
                premul(c),
                premul(q.color2.to_array()),
                ((t - q.uv[1]) / span).clamp(0.0, 1.0),
            );
        }
        QuadKind::Image => {
            let page = src.images?;
            let (pw, ph) = page.size();
            let (u, v) = region_uv(q.uv, (x - ox) / w, (y - oy) / h, pw, ph);
            let t = sample(page, u, v);
            fill = premul([t[0] * c[0], t[1] * c[1], t[2] * c[2], t[3] * c[3]]);
        }
        QuadKind::BackdropBlur => {}
        _ => {}
    }

    let cov_outer = (0.5 - sd_round_box(rx, ry, hx, hy, corner)).clamp(0.0, 1.0);
    let mut result = fill.map(|v| v * cov_outer);
    let bw = q.border_width * s;
    if bw > 0.0 {
        let mut cov_inner = 0.0;
        let (ix, iy) = (hx - bw, hy - bw);
        if ix > 0.0 && iy > 0.0 {
            cov_inner =
                (0.5 - sd_round_box(rx, ry, ix, iy, (corner - bw).max(0.0))).clamp(0.0, 1.0);
        }
        let ring_cov = (cov_outer - cov_inner).max(0.0);
        let ring = premul(q.border_color.to_array()).map(|v| v * ring_cov);
        result = [0, 1, 2, 3].map(|i| ring[i] + result[i] * (1.0 - ring[3]));
    }
    if q.corner_fade {
        let [dx, dy, sx, sy] = q.gradient;
        let d = (dx + (x - ox) / w * sx).hypot(dy + (y - oy) / h * sy);
        let t = ((d - 0.4) / 0.6).clamp(0.0, 1.0);
        let mask = 1.0 - t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        // What the layers over it hide does not shine through the mask (`DrawList::settle_corner_fades`).
        let share = (1.0 - q.covered) / (1.0 - mask * q.opacity * q.covered).max(0.0001);
        result = result.map(|v| v * mask * share);
    }
    let mut result = result.map(|v| v * q.opacity);
    if q.kind == QuadKind::Gradient || q.kind == QuadKind::Radial || q.dither {
        let n = dither_noise(x, y) - 0.5;
        let w = (result[3].min(1.0 - result[3]) * 255.0).clamp(0.0, 1.0);
        let a = result[3];
        result = [
            result[0] + n * a / 255.0,
            result[1] + n * a / 255.0,
            result[2] + n * a / 255.0,
            a + n * w / 255.0,
        ];
    }
    Some(result)
}

impl SoftwareRenderer {
    /// Draws `list` onto an opaque image of the list's pixel size, cleared to `clear`.
    pub fn render(list: &DrawList, clear: Color, src: &Sources) -> RgbaImage {
        Self::render_over_video(list, clear, src, None)
    }

    /// Like [`SoftwareRenderer::render`], with a video frame as the layer between the ground and the first quad (the
    /// GPU renderer's bottom layer, for lists whose frosted glass must blur the film too).
    pub fn render_over_video(
        list: &DrawList,
        clear: Color,
        src: &Sources,
        video: Option<VideoBase<'_>>,
    ) -> RgbaImage {
        let (wpx, hpx) = list.pixel_size();
        let (width, height) = (wpx as usize, hpx as usize);
        let mut buf: Vec<f32> = (0..width * height)
            .flat_map(|_| [clear.r, clear.g, clear.b])
            .collect();
        if let Some(v) = video {
            draw_video(&v, &mut buf, width, height);
        }
        let s = list.scale();
        for q in list.quads() {
            if q.kind == QuadKind::BackdropBlur {
                blur_backdrop(q, &mut buf, width, height, s);
            }
            draw_quad(q, &mut buf, width, height, s, src);
        }
        let mut pixels = vec![255u8; width * height * 4];
        for i in 0..width * height {
            for k in 0..3 {
                pixels[i * 4 + k] = (buf[i * 3 + k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        RgbaImage {
            width,
            height,
            pixels,
        }
    }
}

/// One box-blur pass over `w x h` RGB texels of `data` along x (`horizontal`) or y, half-width `b`, edges clamped.
fn box_pass(data: &mut [f32], w: usize, h: usize, b: usize, horizontal: bool) {
    if !horizontal {
        // Down the columns all at once: running sums for every column, read row by row (a column-by-column walk strides
        // through memory and cost three times as much).
        let src = data.to_vec();
        let row = w * 3;
        let at = |i: isize| -> &[f32] {
            let r = i.clamp(0, h as isize - 1) as usize;
            &src[r * row..(r + 1) * row]
        };
        let mut acc = vec![0.0_f32; row];
        for i in -(b as isize)..=b as isize {
            for (a, v) in acc.iter_mut().zip(at(i)) {
                *a += v;
            }
        }
        let n = (2 * b + 1) as f32;
        for i in 0..h {
            for (o, a) in data[i * row..(i + 1) * row].iter_mut().zip(&acc) {
                *o = a / n;
            }
            let (add, sub) = (at(i as isize + b as isize + 1), at(i as isize - b as isize));
            for ((a, p), q) in acc.iter_mut().zip(add).zip(sub) {
                *a += p - q;
            }
        }
        return;
    }
    let (lines, len, step, stride) = if horizontal {
        (h, w, 3, w * 3)
    } else {
        (w, h, w * 3, 3)
    };
    let mut line = vec![0.0_f32; len];
    for l in 0..lines {
        for k in 0..3 {
            let base = l * stride + k;
            for (i, v) in line.iter_mut().enumerate() {
                *v = data[base + i * step];
            }
            let at = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
            let n = (2 * b + 1) as f32;
            let mut acc: f32 = (-(b as isize)..=b as isize).map(at).sum();
            for i in 0..len {
                data[base + i * step] = acc / n;
                acc += at(i as isize + b as isize + 1) - at(i as isize - b as isize);
            }
        }
    }
}

/// Frosted glass: replaces the pixels under a `BackdropBlur` quad by a blurred copy (three box passes approximate the
/// gaussian of sigma `blur / 2`), weighted by the quad's rounded-corner coverage. The tint is drawn afterwards.
fn blur_backdrop(q: &DrawQuad, buf: &mut [f32], width: usize, height: usize, s: f32) {
    let sigma = (q.blur * s * 0.5).max(0.0);
    let b = (sigma * 0.9).round() as usize;
    let r = &q.rect;
    let x0 = (r.x * s).max(q.clip[0] * s).floor().max(0.0) as usize;
    let y0 = (r.y * s).max(q.clip[1] * s).floor().max(0.0) as usize;
    let x1 = (r.max_x() * s)
        .min(q.clip[2] * s)
        .ceil()
        .min(width as f32)
        .max(0.0) as usize;
    let y1 = (r.max_y() * s)
        .min(q.clip[3] * s)
        .ceil()
        .min(height as f32)
        .max(0.0) as usize;
    if b == 0 || q.blur_share <= 0.0 || x1 <= x0 || y1 <= y0 {
        return;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut region = vec![0.0_f32; w * h * 3];
    for y in 0..h {
        let src = ((y0 + y) * width + x0) * 3;
        region[y * w * 3..(y + 1) * w * 3].copy_from_slice(&buf[src..src + w * 3]);
    }
    for _ in 0..3 {
        box_pass(&mut region, w, h, b, true);
        box_pass(&mut region, w, h, b, false);
    }
    // A fading glass: the sharp backdrop comes through by what is missing of the blur (`DrawQuad::blur_share`), below the tint
    // and the tone layers, which fade on their own.
    let share = q.blur_share.min(1.0);
    if share < 1.0 {
        for y in 0..h {
            let from = ((y0 + y) * width + x0) * 3;
            let sharp = &buf[from..from + w * 3];
            for (v, s) in region[y * w * 3..(y + 1) * w * 3].iter_mut().zip(sharp) {
                *v = *s * (1.0 - share) + *v * share;
            }
        }
    }
    // Saturated glass (`backdrop_blur_saturated`): the colour is scaled away from the Rec.709 luma and the tint of `color2` laid
    // over it before anything is clamped (twin of `fs_composite`).
    let sat = (q.uv[3] > 0.0).then(|| (blur_saturation(q), q.color2.to_array()));
    if let Some((sat, t)) = sat {
        for px in region.as_chunks_mut::<3>().0 {
            let luma = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            for (k, v) in px.iter_mut().enumerate() {
                let s = luma + (*v - luma) * sat;
                *v = (s + (t[k] - s) * t[3]).clamp(0.0, 1.0);
            }
        }
    }
    // The shared glass (`backdrop_glass`): its tone layers over the tinted blur.
    if q.gradient[0] > 0.0 {
        let cap = q.border_color.to_array();
        for px in region.as_chunks_mut::<3>().0 {
            for (k, v) in px.iter_mut().enumerate() {
                *v = glass_tone(*v, q.gradient, cap[k]);
            }
        }
    }
    let (ox, oy) = (r.x * s, r.y * s);
    let (hx, hy) = (r.w * s * 0.5, r.h * s * 0.5);
    for y in 0..h {
        for x in 0..w {
            let (rx, ry) = (
                (x0 + x) as f32 + 0.5 - ox - hx,
                (y0 + y) as f32 + 0.5 - oy - hy,
            );
            let corner = (radius_at(rx, ry, q.radii.to_array()) * s).min(hx.min(hy));
            // `backdrop_blur_fade`: the share of the quad's height from its top steers the mask (`uv[2]` marks it).
            let fade = if q.uv[2] > 0.0 {
                let t = (ry + hy) / (2.0 * hy);
                let (full, end) = (q.uv[0], q.uv[1]);
                if t <= full {
                    1.0
                } else if t >= end {
                    0.0
                } else {
                    (end - t) / (end - full)
                }
            } else {
                1.0
            };
            let cov = (0.5 - sd_round_box(rx, ry, hx, hy, corner)).clamp(0.0, 1.0)
                * fade
                * round_clip_mask(q, (x0 + x) as f32 + 0.5, (y0 + y) as f32 + 0.5, s);
            let i = ((y0 + y) * width + x0 + x) * 3;
            for k in 0..3 {
                buf[i + k] = buf[i + k] * (1.0 - cov) + region[(y * w + x) * 3 + k] * cov;
            }
        }
    }
}

fn draw_quad(q: &DrawQuad, buf: &mut [f32], width: usize, height: usize, s: f32, src: &Sources) {
    let mut pad = 1.0;
    if q.kind == QuadKind::Shadow {
        pad += 3.0 * q.blur * s;
    }
    let r = &q.turned_bounds();
    let lo = [
        (r.x * s - pad).max(q.clip[0] * s),
        (r.y * s - pad).max(q.clip[1] * s),
    ];
    let hi = [
        (r.max_x() * s + pad).min(q.clip[2] * s),
        (r.max_y() * s + pad).min(q.clip[3] * s),
    ];
    if hi[0] <= lo[0] || hi[1] <= lo[1] {
        return;
    }
    let x0 = lo[0].floor().max(0.0) as usize;
    let y0 = lo[1].floor().max(0.0) as usize;
    let x1 = (hi[0].ceil().min(width as f32)).max(0.0) as usize;
    let y1 = (hi[1].ceil().min(height as f32)).max(0.0) as usize;
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        if py < lo[1] || py >= hi[1] {
            continue;
        }
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            if px < lo[0] || px >= hi[0] {
                continue;
            }
            let Some(c) = shade(q, px, py, s, src) else {
                continue;
            };
            let a = c[3];
            if a <= 0.0 {
                continue;
            }
            let i = (y * width + x) * 3;
            for k in 0..3 {
                buf[i + k] = c[k] + buf[i + k] * (1.0 - a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::PixelPage;
    use crate::draw_list::{Border, ShadowStyle};
    use crate::geometry::{Corners, LinearGradient, Rect};

    fn render(l: &DrawList, clear: Color) -> RgbaImage {
        SoftwareRenderer::render(l, clear, &Sources::default())
    }

    /// Point of the smoothed corner of a box `hx` x `hy` (bottom right quadrant) at parameter `c` of |u/k|^3 + |v/k|^3 = 1.
    fn corner_point(hx: f32, hy: f32, k: f32, c: f32) -> (f32, f32) {
        let s = (1.0 - c * c * c).cbrt();
        (hx - k + c * k, hy - k + s * k)
    }

    #[test]
    fn the_shader_uses_the_same_corner_reach() {
        let line = format!("const SMOOTH_REACH: f32 = {SMOOTH_REACH:?};");
        assert!(
            include_str!("quad.wgsl").contains(&line),
            "quad.wgsl must declare `{line}`"
        );
    }

    #[test]
    fn smoothed_corner_boundary_lies_on_the_superellipse() {
        let (hx, hy, r) = (50.0, 40.0, 20.0);
        let k = r * SMOOTH_REACH;
        for i in 0..=40 {
            let (px, py) = corner_point(hx, hy, k, i as f32 / 40.0);
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let d = sd_round_box(sx * px, sy * py, hx, hy, r);
                assert!(d.abs() < 1e-3, "boundary point {i} is {d} px off");
            }
        }
        // Straight edges, outside and inside, are exact distances; the zone leaves the edge tangentially.
        assert!((sd_round_box(hx, 0.0, hx, hy, r)).abs() < 1e-4);
        assert!((sd_round_box(hx + 3.0, 5.0, hx, hy, r) - 3.0).abs() < 1e-4);
        assert!((sd_round_box(0.0, hy - 4.0, hx, hy, r) + 4.0).abs() < 1e-4);
        // Tangential join: 0.1 k into the zone the curve is still a hundredth of a pixel from the edge.
        let (_, ey) = corner_point(hx, hy, k, 0.1);
        assert!(hy - ey < 0.02, "the curve is {} px off the edge", hy - ey);
    }

    #[test]
    fn smoothed_corner_distance_is_a_good_estimate() {
        // Against the true distance to a dense polyline of the boundary (bottom right corner, scale 1).
        let (hx, hy, r) = (60.0, 45.0, 18.0);
        let k = r * SMOOTH_REACH;
        // By angle, so the points are evenly spread (by `c` they thin out towards the edge).
        let mut line: Vec<(f32, f32)> = (0..=6000)
            .map(|i| {
                let a = i as f32 / 6000.0 * std::f32::consts::FRAC_PI_2;
                let (c, s) = (a.cos().powf(2.0 / 3.0), a.sin().powf(2.0 / 3.0));
                (hx - k + c * k, hy - k + s * k)
            })
            .collect();
        line.extend((0..=200).map(|i| (hx, (hy - k) * i as f32 / 200.0)));
        line.extend((0..=200).map(|i| ((hx - k) * i as f32 / 200.0, hy)));
        let inside = |x: f32, y: f32| {
            let (u, v) = ((x - (hx - k)).max(0.0) / k, (y - (hy - k)).max(0.0) / k);
            x <= hx && y <= hy && u * u * u + v * v * v <= 1.0
        };
        let mut worst = 0.0_f32;
        let mut checked = 0;
        for iy in 0..120 {
            for ix in 0..120 {
                let (x, y) = (
                    hx - k - 2.0 + ix as f32 * 0.25,
                    hy - k - 2.0 + iy as f32 * 0.25,
                );
                let near = line
                    .iter()
                    .map(|&(a, b)| ((a - x).powi(2) + (b - y).powi(2)).sqrt())
                    .fold(f32::MAX, f32::min);
                if near > 1.5 {
                    continue;
                }
                let truth = if inside(x, y) { -near } else { near };
                worst = worst.max((sd_round_box(x, y, hx, hy, r) - truth).abs());
                checked += 1;
            }
        }
        assert!(checked > 500, "only {checked} sample points near the edge");
        assert!(worst < 0.1, "estimate is {worst} px off the true distance");
    }

    #[test]
    fn capsules_circles_and_tiny_radii_keep_the_circular_formula() {
        let old = |px: f32, py: f32, hx: f32, hy: f32, r: f32| {
            let (qx, qy) = (px.abs() - hx + r, py.abs() - hy + r);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
        };
        let boxes: [(f32, f32); 4] = [(60.0, 16.0), (16.0, 16.0), (30.0, 10.0), (10.0, 40.0)];
        for (hx, hy) in boxes {
            let m = hx.min(hy);
            for r in [m, m - 0.5, m - 0.25, m + 4.0, 0.0, 0.5, 0.99_f32] {
                for iy in -12..=12 {
                    for ix in -12..=12 {
                        let (x, y) = (ix as f32 * hx / 11.0, iy as f32 * hy / 11.0);
                        assert_eq!(
                            sd_round_box(x, y, hx, hy, r.min(m)),
                            old(x, y, hx, hy, r.min(m)),
                            "box {hx}x{hy} radius {r} at ({x}, {y})"
                        );
                    }
                }
            }
        }
        // A radius that leaves a straight part on the short side is smoothed.
        assert_ne!(
            sd_round_box(-26.0, -6.0, 30.0, 10.0, 9.0),
            old(-26.0, -6.0, 30.0, 10.0, 9.0)
        );
    }

    #[test]
    fn a_rendered_pill_is_pixel_for_pixel_the_circular_one() {
        let mut l = DrawList::new(40.0, 10.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 40.0, 10.0), Color::WHITE, 5.0);
        let img = render(&l, Color::BLACK);
        for y in 0..10 {
            for x in 0..40 {
                let d = sd_circle_box(x as f32 + 0.5 - 20.0, y as f32 + 0.5 - 5.0, 20.0, 5.0, 5.0);
                let want = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as i32;
                assert!(
                    (img.pixel(x, y)[0] as i32 - want).abs() <= 1,
                    "pill pixel ({x}, {y}) is not circular"
                );
            }
        }
    }

    #[test]
    fn a_rendered_corner_follows_the_smoothed_edge() {
        let mut l = DrawList::new(100.0, 100.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 100.0, 100.0), Color::WHITE, 20.0);
        let img = render(&l, Color::BLACK);
        let mut smoother_somewhere = false;
        for y in 0..30 {
            for x in 0..30 {
                let (rx, ry) = (x as f32 + 0.5 - 50.0, y as f32 + 0.5 - 50.0);
                let smooth = ((0.5 - sd_round_box(rx, ry, 50.0, 50.0, 20.0)).clamp(0.0, 1.0)
                    * 255.0)
                    .round() as i32;
                let circle = ((0.5 - sd_circle_box(rx, ry, 50.0, 50.0, 20.0)).clamp(0.0, 1.0)
                    * 255.0)
                    .round() as i32;
                assert!(
                    (img.pixel(x, y)[0] as i32 - smooth).abs() <= 1,
                    "pixel ({x}, {y}) differs from the formula"
                );
                smoother_somewhere |= (smooth - circle).abs() > 10;
            }
        }
        assert!(
            smoother_somewhere,
            "smoothing changed no pixel by 10 levels"
        );
    }

    #[test]
    fn the_shadow_keeps_circular_corners_because_the_shapes_stay_within_a_few_percent_of_the_radius()
     {
        // The analytic shadow assumes circular corners: the smoothed boundary must stay within 5 % of the radius from
        // the circle (a blurred shadow hides that).
        for r in [8.0_f32, 16.0, 24.0] {
            let (hx, hy) = (60.0, 60.0);
            let k = r * SMOOTH_REACH;
            let worst = (0..=400)
                .map(|i| {
                    let (x, y) = corner_point(hx, hy, k, i as f32 / 400.0);
                    sd_circle_box(x, y, hx, hy, r).abs()
                })
                .fold(0.0, f32::max);
            assert!(
                worst < 0.05 * r,
                "radius {r}: boundary is {worst} px from the circle"
            );
        }
    }

    #[test]
    fn a_turned_quad_is_drawn_about_its_pivot() {
        // A flat bar turned by a quarter about its own centre stands upright; about its left end it hangs down from there.
        let bar = |pivot: [f32; 2]| {
            let mut l = DrawList::new(60.0, 60.0, 1.0);
            let from = l.quads().len();
            l.fill(Rect::new(20.0, 28.0, 20.0, 4.0), Color::WHITE, 0.0);
            l.turn_from(from, std::f32::consts::FRAC_PI_2, pivot);
            render(&l, Color::BLACK)
        };
        let centre = bar([30.0, 30.0]);
        assert_eq!(centre.pixel(30, 21)[0], 255, "upright, above the centre");
        assert_eq!(centre.pixel(30, 38)[0], 255, "upright, below the centre");
        assert_eq!(centre.pixel(22, 30)[0], 0, "nothing where it lay");
        let hanging = bar([20.0, 30.0]);
        assert_eq!(hanging.pixel(20, 45)[0], 255, "hangs from its left end");
        assert_eq!(hanging.pixel(35, 30)[0], 0);
        // Clockwise: a small turn lowers the right end.
        let mut l = DrawList::new(60.0, 60.0, 1.0);
        l.fill(Rect::new(10.0, 28.0, 40.0, 4.0), Color::WHITE, 0.0);
        l.turn_from(0, 0.4, [30.0, 30.0]);
        let img = render(&l, Color::BLACK);
        assert!(img.pixel(46, 37)[0] > 200 && img.pixel(46, 23)[0] == 0);
    }

    #[test]
    fn round_clip_cuts_the_children_to_one_rounded_card() {
        // Two cells side by side, clipped together as one card with radius 10: the card's corners are cut, the seam
        // between the cells is not rounded, the middle is fully drawn.
        let mut l = DrawList::new(40.0, 40.0, 1.0);
        l.push_round_clip(Rect::new(0.0, 0.0, 40.0, 40.0), 10.0);
        l.fill(Rect::new(0.0, 0.0, 19.0, 40.0), Color::WHITE, 0.0);
        l.fill(Rect::new(21.0, 0.0, 19.0, 40.0), Color::WHITE, 0.0);
        l.pop_clip();
        l.fill(
            Rect::new(0.0, 0.0, 2.0, 2.0),
            Color::new(1.0, 0.0, 0.0, 1.0),
            0.0,
        );
        let img = render(&l, Color::BLACK);
        assert_eq!(
            img.pixel(0, 0)[0],
            255,
            "after the pop the red corner square is drawn"
        );
        assert_eq!(img.pixel(1, 20)[0], 255, "left edge, straight part");
        assert_eq!(img.pixel(20, 20)[0], 0, "the gap between the cells");
        assert_eq!(img.pixel(1, 38)[1], 0, "bottom-left corner is cut away");
        assert_eq!(img.pixel(38, 1)[1], 0, "top-right corner is cut away");
        let edge = img.pixel(2, 3)[1];
        assert!(edge > 0 && edge < 255, "the arc is anti-aliased: {edge}");
        assert_eq!(img.pixel(10, 10)[1], 255);
    }

    #[test]
    fn radial_gradient_fades_from_the_centre_and_has_no_seam_between_bands() {
        let mut l = DrawList::new(100.0, 50.0, 1.0);
        let w = |a: f32| Color::new(1.0, 1.0, 1.0, a);
        l.radial_stops(
            Rect::new(0.0, 0.0, 100.0, 50.0),
            [50.0, 0.0],
            [50.0, 40.0],
            &[(0.0, w(1.0)), (0.5, w(0.5)), (1.0, w(0.0))],
        );
        let img = render(&l, Color::BLACK);
        let v = |x, y| img.pixel(x, y)[0] as i32;
        assert!(v(50, 0) > 240, "the centre is full: {}", v(50, 0));
        let (a, b, c) = (v(50, 10), v(50, 20), v(50, 30));
        assert!(a > b && b > c, "it falls off monotonically {a} {b} {c}");
        assert!((b - 128).abs() < 8, "half way at the middle stop: {b}");
        assert!(
            v(50, 45) < 4 && v(2, 45) < 4,
            "beyond the last stop nothing"
        );
        // The ellipse is wider than tall: 30 px to the side is further in than 30 px down.
        assert!(v(80, 0) > v(50, 30), "elliptical, not round");
        for y in 10..30 {
            assert!(
                v(50, y) >= v(50, y + 1) - 2,
                "no step at the band seam, row {y}"
            );
        }
    }

    #[test]
    fn backdrop_blur_softens_an_edge() {
        let mut l = DrawList::new(40.0, 10.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 20.0, 10.0), Color::WHITE, 0.0);
        l.backdrop_blur(
            Rect::new(0.0, 0.0, 40.0, 10.0),
            8.0,
            Color::new(0.0, 0.0, 0.0, 0.0),
            0.0,
        );
        let img = render(&l, Color::BLACK);
        let (a, b, c) = (img.pixel(2, 5)[0], img.pixel(19, 5)[0], img.pixel(38, 5)[0]);
        assert!(a > 200 && c < 60, "far from the edge stays {a} / {c}");
        assert!(b > 60 && b < 200, "the edge is soft: {b}");
    }

    /// F-241: a glass that fades gives way to what is behind it evenly, at every scale: no step where a shrinking radius
    /// falls under a whole pixel.
    #[test]
    fn a_fading_backdrop_blur_gives_way_evenly() {
        for scale in [1.0, 1.5, 2.0] {
            let mut l = DrawList::new(400.0, 40.0, scale);
            for i in 0..100 {
                let bar = Rect::new(i as f32 * 4.0, 0.0, 2.0, 40.0);
                l.fill(bar, Color::WHITE, 0.0);
            }
            l.backdrop_blur(Rect::new(0.0, 0.0, 400.0, 40.0), 28.0, Color::CLEAR, 0.0);
            for step in 0..=50 {
                let k = 1.0 - step as f32 / 50.0;
                let mut faded = l.clone();
                // The glass alone: stripes that fade with it lose contrast of their own.
                let glass = faded.quads_mut().last_mut().expect("the glass");
                glass.fade(k);
                let img = render(&faded, Color::BLACK);
                let row = (img.width / 4..img.width * 3 / 4).map(|x| img.pixel(x, 5)[0]);
                let seen = f32::from(row.clone().max().unwrap_or(0) - row.min().unwrap_or(0));
                assert!(
                    (seen / 255.0 - (1.0 - k)).abs() < 0.05,
                    "scale {scale}: glass {k}, stripes {}",
                    seen / 255.0
                );
            }
        }
    }

    #[test]
    fn backdrop_blur_saturation_pushes_colour_away_from_grey() {
        let mut l = DrawList::new(40.0, 10.0, 1.0);
        l.fill(
            Rect::new(0.0, 0.0, 40.0, 10.0),
            Color::new(0.6, 0.4, 0.4, 1.0),
            0.0,
        );
        let clear = Color::new(0.0, 0.0, 0.0, 0.0);
        l.backdrop_blur_saturated(Rect::new(0.0, 0.0, 20.0, 10.0), 8.0, 1.6, clear, 0.0);
        l.backdrop_blur(Rect::new(20.0, 0.0, 20.0, 10.0), 8.0, clear, 0.0);
        let img = render(&l, Color::BLACK);
        let (hot, plain) = (img.pixel(5, 5), img.pixel(35, 5));
        assert!(
            hot[0] > plain[0] + 10 && hot[1] < plain[1] - 5,
            "{hot:?} vs {plain:?}"
        );
        assert_eq!(plain[0], 153, "saturation 1 is the plain blur");
    }

    #[test]
    fn backdrop_glass_leaves_dark_alone_lets_bright_through_and_stops_at_the_cap() {
        let tone = crate::GlassTone {
            multiply: 224.0 / 255.0,
            bright_scale: 133.0 / 255.0,
            bright_knee: 61.0 / 255.0,
            cap: [107.0 / 255.0; 3],
            lift: 0.075,
        };
        let tint = Color::new(18.0 / 255.0, 18.0 / 255.0, 20.0 / 255.0, 0.6);
        let glass = |level: f32| {
            let mut l = DrawList::new(20.0, 20.0, 1.0);
            let r = Rect::new(0.0, 0.0, 20.0, 20.0);
            l.fill(r, Color::new(level, level, level, 1.0), 0.0);
            l.backdrop_glass(r, 8.0, 1.0, tint, &tone, 0.0);
            render(&l, Color::BLACK).pixel(10, 10)[0]
        };
        // Below the knee the two bright layers cancel out: only tint, multiply and lift are left.
        let plain = |level: f32| {
            let v = (level * 0.4 + 0.6 * 18.0 / 255.0) * 224.0 / 255.0;
            ((v + (1.0 - v) * 0.075) * 255.0).round() as i32
        };
        for level in [0.04, 0.2, 0.4] {
            assert!(
                (i32::from(glass(level)) - plain(level)).abs() <= 1,
                "dark {level}"
            );
        }
        // Over a bright header (233) the glass gets light too (114 measured on Apple, where the blur also mixes in darker parts).
        let bright = glass(233.0 / 255.0);
        assert!((110..=119).contains(&bright), "bright header: {bright}");
        // Never brighter than cap plus lift, so white text keeps 4.5:1.
        assert!(glass(1.0) <= 119, "white: {}", glass(1.0));
    }

    #[test]
    fn backdrop_blur_fade_runs_out_downwards() {
        // A white bar on black, blurred under a mask that is full at the top and gone by 60 %: the bar's edge is soft at the
        // top and still sharp at the foot.
        let mut l = DrawList::new(40.0, 40.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 20.0, 40.0), Color::WHITE, 0.0);
        l.backdrop_blur_fade(Rect::new(0.0, 0.0, 40.0, 40.0), 8.0, 0.0, 0.6);
        let img = render(&l, Color::BLACK);
        let (top, foot) = (img.pixel(19, 1)[0], img.pixel(19, 38)[0]);
        assert!(top < 200, "soft at the top: {top}");
        assert!(foot > 250, "sharp at the foot: {foot}");
    }

    #[test]
    fn integer_rects_fill_exactly() {
        let mut l = DrawList::new(4.0, 4.0, 1.0);
        l.fill(
            Rect::new(1.0, 1.0, 2.0, 2.0),
            Color::rgb(1.0, 0.0, 0.0),
            0.0,
        );
        let img = render(&l, Color::BLACK);
        assert_eq!(img.pixel(1, 1), [255, 0, 0, 255]);
        assert_eq!(img.pixel(2, 2), [255, 0, 0, 255]);
        assert_eq!(img.pixel(0, 0), [0, 0, 0, 255]);
        assert_eq!(img.pixel(3, 1), [0, 0, 0, 255]);
    }

    #[test]
    fn scale_doubles_the_pixels() {
        let mut l = DrawList::new(2.0, 2.0, 2.0);
        l.fill(Rect::new(1.0, 0.0, 1.0, 2.0), Color::WHITE, 0.0);
        let img = render(&l, Color::BLACK);
        assert_eq!((img.width, img.height), (4, 4));
        assert_eq!(
            (img.pixel(1, 1)[0], img.pixel(2, 1)[0], img.pixel(3, 3)[0]),
            (0, 255, 255)
        );
    }

    #[test]
    fn per_corner_radii_and_borders() {
        let mut l = DrawList::new(20.0, 20.0, 1.0);
        let r = Rect::new(0.0, 0.0, 20.0, 20.0);
        l.rect(
            r,
            Color::WHITE,
            Some(Border {
                color: Color::rgb(1.0, 0.0, 0.0),
                width: 2.0,
            }),
            Corners::new(10.0, 0.0, 0.0, 0.0),
        );
        let img = render(&l, Color::BLACK);
        assert_eq!(img.pixel(0, 0)[0], 0, "rounded top left corner is cut");
        assert_eq!(
            img.pixel(19, 19),
            [255, 0, 0, 255],
            "square corner shows the border"
        );
        assert_eq!(
            img.pixel(10, 10),
            [255, 255, 255, 255],
            "fill inside the border"
        );
    }

    #[test]
    fn pill_clamps_the_radius() {
        let mut l = DrawList::new(40.0, 10.0, 1.0);
        l.fill(Rect::new(0.0, 0.0, 40.0, 10.0), Color::WHITE, 999.0);
        let img = render(&l, Color::BLACK);
        assert_eq!(img.pixel(0, 0)[0], 0);
        assert_eq!(img.pixel(20, 5)[0], 255);
        assert!(
            img.pixel(0, 5)[0] > 100,
            "the left end is round, the middle of the end still covered"
        );
    }

    #[test]
    fn clip_rect_limits_drawing() {
        let mut l = DrawList::new(8.0, 2.0, 1.0);
        l.push_clip(Rect::new(0.0, 0.0, 3.0, 2.0));
        l.fill(Rect::new(0.0, 0.0, 8.0, 2.0), Color::WHITE, 0.0);
        l.pop_clip();
        let img = render(&l, Color::BLACK);
        assert_eq!((img.pixel(2, 0)[0], img.pixel(3, 0)[0]), (255, 0));
    }

    #[test]
    fn gradient_runs_between_its_colours() {
        let mut l = DrawList::new(100.0, 4.0, 1.0);
        l.fill(
            Rect::new(0.0, 0.0, 100.0, 4.0),
            LinearGradient::horizontal(Color::BLACK, Color::WHITE),
            0.0,
        );
        let img = render(&l, Color::rgb(1.0, 0.0, 0.0));
        let (a, b, c) = (img.pixel(0, 1)[0], img.pixel(50, 1)[0], img.pixel(99, 1)[0]);
        assert!(
            a < 5 && (b as i32 - 128).abs() < 4 && c > 250,
            "{a} {b} {c}"
        );
    }

    #[test]
    fn shadow_is_soft_and_centred_under_the_card() {
        let mut l = DrawList::new(120.0, 120.0, 1.0);
        let card = Rect::new(30.0, 30.0, 60.0, 60.0);
        let s = ShadowStyle {
            color: Color::BLACK,
            dx: 0.0,
            dy: 0.0,
            blur: 20.0,
            spread: 0.0,
        };
        l.shadow(card, s, 8.0);
        let img = render(&l, Color::WHITE);
        let at = |x: usize, y: usize| img.pixel(x, y)[0];
        assert!(at(60, 60) < 20, "dark under the middle");
        assert!(
            at(30, 60) > 100 && at(30, 60) < 160,
            "half strength on the edge, got {}",
            at(30, 60)
        );
        assert!(at(5, 60) > 235, "light far outside");
        assert!(
            at(60, 5).abs_diff(at(5, 60)) <= 2,
            "symmetric within the integration error"
        );
    }

    #[test]
    fn a_wide_tile_at_the_end_of_a_rail_runs_out_inside_itself() {
        let mut list = DrawList::new(100.0, 4.0, 1.0);
        list.fill(Rect::new(0.0, 0.0, 100.0, 4.0), Color::WHITE, 0.0);
        list.run_out_right(0, 100.0, 20.0);
        let out = SoftwareRenderer::render(&list, Color::BLACK, &Sources::default());
        let at = |x| i32::from(out.pixel(x, 2)[0]);
        assert_eq!(at(79), 255, "whole up to the run-out");
        assert!((at(90) - 121).abs() <= 2, "half way: {}", at(90));
        assert!(at(99) < 10, "gone at the end: {}", at(99));
    }

    #[test]
    fn corner_fade_keeps_a_cropped_picture_seamless_at_half_opacity() {
        let mut images = PixelPage::new(2, 2, AtlasFormat::Rgba8);
        images.put(0, 0, 2, 2, &[255; 16]);
        let src = Sources {
            images: Some(&images),
            glyphs: None,
        };
        let frame = Rect::new(20.0, 0.0, 100.0, 60.0);
        for alpha in [0.25, 0.5, 0.75, 1.0] {
            let mut list = DrawList::new(120.0, 61.0, 1.0);
            list.push_opacity(alpha);
            list.push_clip(frame);
            list.fill(frame, Color::WHITE, 0.0);
            list.image(
                Rect::new(0.0, 0.0, 140.0, 60.0),
                [0.0, 0.0, 1.0, 1.0],
                Color::WHITE,
                0.0,
            );
            list.fade_top_right(0, frame);
            list.pop_clip();
            list.pop_opacity();
            let out = SoftwareRenderer::render(&list, Color::BLACK, &src);
            assert_eq!(out.pixel(19, 0), out.pixel(20, 0));
            assert_eq!(out.pixel(119, 60), out.pixel(119, 59));
            assert!(out.pixel(119, 0)[0] >= (255.0 * alpha) as u8);
        }
    }

    /// A picture that fades in over another one: the run-out is as strong at every moment as with one picture alone.
    #[test]
    fn the_corner_fade_counts_once_however_many_pictures_lie_in_it() {
        let mut images = PixelPage::new(2, 2, AtlasFormat::Rgba8);
        images.put(0, 0, 2, 2, &[255; 16]);
        let src = Sources {
            images: Some(&images),
            glyphs: None,
        };
        let frame = Rect::new(0.0, 0.0, 100.0, 60.0);
        let draw = |under: bool, over: Option<f32>, group: f32| {
            let mut list = DrawList::new(100.0, 60.0, 1.0);
            list.push_opacity(group);
            list.fill(frame, Color::WHITE, 0.0);
            for alpha in under.then_some(1.0).into_iter().chain(over) {
                let tint = Color::new(1.0, 1.0, 1.0, alpha);
                list.image(frame, [0.0, 0.0, 1.0, 1.0], tint, 0.0);
            }
            list.fade_top_right(0, frame);
            list.pop_opacity();
            SoftwareRenderer::render(&list, Color::BLACK, &src)
        };
        for group in [1.0, 0.5] {
            let one = draw(true, None, group);
            assert!((60..200).contains(&one.pixel(35, 10)[0]) || group < 1.0);
            for (under, over) in [
                (true, Some(0.0)),
                (true, Some(0.25)),
                (true, Some(0.5)),
                (true, Some(0.95)),
                (true, Some(1.0)),
                (false, Some(1.0)),
            ] {
                let now = draw(under, over, group);
                for (x, y) in [(5, 5), (20, 10), (35, 10), (50, 30), (70, 45), (95, 5)] {
                    let (a, b) = (one.pixel(x, y)[0], now.pixel(x, y)[0]);
                    assert!(
                        a.abs_diff(b) <= 2,
                        "at {x},{y} with {under} {over:?} in {group}: {b} instead of {a}"
                    );
                }
            }
        }
    }

    #[test]
    fn images_and_glyphs_sample_their_pages() {
        let mut images = PixelPage::new(2, 2, AtlasFormat::Rgba8);
        images.put(0, 0, 2, 2, &[255, 255, 0, 255].repeat(4));
        let mut glyphs = PixelPage::new(2, 2, AtlasFormat::R8);
        glyphs.put(0, 0, 2, 2, &[255, 0, 255, 0]);
        let mut l = DrawList::new(8.0, 4.0, 1.0);
        l.image(
            Rect::new(0.0, 0.0, 4.0, 4.0),
            [0.0, 0.0, 1.0, 1.0],
            Color::rgb(1.0, 0.5, 1.0),
            0.0,
        );
        l.glyph(
            Rect::new(4.0, 0.0, 2.0, 2.0),
            [0.0, 0.0, 1.0, 1.0],
            Color::WHITE,
        );
        let src = Sources {
            glyphs: Some(&glyphs),
            images: Some(&images),
        };
        let out = SoftwareRenderer::render(&l, Color::BLACK, &src);
        assert_eq!(out.pixel(1, 1), [255, 128, 0, 255]);
        assert_eq!(out.pixel(4, 0)[0], 255);
        assert_eq!(out.pixel(5, 0)[0], 0);
    }

    /// A glyph page that carries a colour page, as the text atlas does.
    struct WithColor {
        coverage: PixelPage,
        color: PixelPage,
    }

    impl Atlas for WithColor {
        fn size(&self) -> (u32, u32) {
            self.coverage.size()
        }
        fn format(&self) -> AtlasFormat {
            self.coverage.format()
        }
        fn pixels(&self) -> &[u8] {
            self.coverage.pixels()
        }
        fn take_dirty(&self) -> Option<crate::atlas::DirtyRect> {
            self.coverage.take_dirty()
        }
        fn color_page(&self) -> Option<&dyn Atlas> {
            Some(&self.color)
        }
    }

    #[test]
    fn color_glyphs_keep_their_colours_and_ignore_the_text_tint() {
        let mut color = PixelPage::new(2, 2, AtlasFormat::Rgba8);
        // Premultiplied: opaque red, half-transparent green (0, 128 * 0.5, 0, 128), and two empty texels.
        color.put(
            0,
            0,
            2,
            2,
            &[255, 0, 0, 255, 0, 64, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0],
        );
        let page = WithColor {
            coverage: PixelPage::new(2, 2, AtlasFormat::R8),
            color,
        };
        let mut l = DrawList::new(8.0, 4.0, 1.0);
        // A blue text colour must not tint the emoji; its alpha does apply.
        l.color_glyph(
            Rect::new(0.0, 0.0, 2.0, 2.0),
            [0.0, 0.0, 1.0, 1.0],
            Color::new(0.0, 0.0, 1.0, 1.0),
        );
        l.color_glyph(
            Rect::new(4.0, 0.0, 2.0, 2.0),
            [0.0, 0.0, 1.0, 1.0],
            Color::new(0.0, 0.0, 1.0, 0.5),
        );
        let src = Sources {
            glyphs: Some(&page),
            images: None,
        };
        let out = SoftwareRenderer::render(&l, Color::BLACK, &src);
        // Bilinear sampling at the 2x2 quad's pixel centres blends the four texels; the corner pixels are exact enough
        // to tell untinted red from blue.
        let p = out.pixel(0, 0);
        assert!(p[0] > 100 && p[2] == 0, "red stays red, got {p:?}");
        let faded = out.pixel(4, 0);
        assert!(
            faded[0] > 30 && faded[0] < p[0] && faded[2] == 0,
            "half alpha halves it, got {faded:?}"
        );
        // Without a colour page nothing is drawn.
        let bare = Sources {
            glyphs: Some(&PixelPage::new(2, 2, AtlasFormat::R8)),
            images: None,
        };
        let none = SoftwareRenderer::render(&l, Color::BLACK, &bare);
        assert_eq!(none.pixel(0, 0), [0, 0, 0, 255]);
    }

    #[test]
    fn group_opacity_fades_each_quad() {
        let mut l = DrawList::new(2.0, 1.0, 1.0);
        l.push_opacity(0.5);
        l.fill(Rect::new(0.0, 0.0, 1.0, 1.0), Color::WHITE, 0.0);
        l.pop_opacity();
        let img = render(&l, Color::BLACK);
        assert_eq!(img.pixel(0, 0)[0], 128);
    }
}

/// A video frame for [`SoftwareRenderer::render_over_video`]: `w x h` RGBA texels placed in the rectangle `rect`
/// (left, top, right, bottom in clip space, as the GPU video layer places it).
#[derive(Clone, Copy, Debug)]
pub struct VideoBase<'a> {
    pub w: u32,
    pub h: u32,
    pub rgba: &'a [u8],
    pub rect: [f32; 4],
}

/// Draws the frame bilinearly (like the GPU sampler: clamped edges, texel centres at half texels) into the opaque
/// `buf`; the frame covers `rect` only, the rest keeps the ground.
fn draw_video(v: &VideoBase<'_>, buf: &mut [f32], width: usize, height: usize) {
    let (fw, fh) = (v.w as usize, v.h as usize);
    if fw == 0 || fh == 0 || v.rgba.len() < fw * fh * 4 {
        return;
    }
    // Clip space to target pixels (y grows downwards on screen).
    let to_x = |c: f32| (c + 1.0) * 0.5 * width as f32;
    let to_y = |c: f32| (1.0 - c) * 0.5 * height as f32;
    let (x0, x1) = (to_x(v.rect[0]), to_x(v.rect[2]));
    let (y0, y1) = (to_y(v.rect[1]), to_y(v.rect[3]));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let texel = |x: isize, y: isize, k: usize| {
        let (x, y) = (
            x.clamp(0, fw as isize - 1) as usize,
            y.clamp(0, fh as isize - 1) as usize,
        );
        f32::from(v.rgba[(y * fw + x) * 4 + k]) / 255.0
    };
    let (px0, px1) = (
        x0.floor().max(0.0) as usize,
        (x1.ceil() as usize).min(width),
    );
    let (py0, py1) = (
        y0.floor().max(0.0) as usize,
        (y1.ceil() as usize).min(height),
    );
    for py in py0..py1 {
        let cy = py as f32 + 0.5;
        if cy < y0 || cy > y1 {
            continue;
        }
        let ty = (cy - y0) / (y1 - y0) * fh as f32 - 0.5;
        let (iy, fy) = (ty.floor(), ty - ty.floor());
        for px in px0..px1 {
            let cx = px as f32 + 0.5;
            if cx < x0 || cx > x1 {
                continue;
            }
            let tx = (cx - x0) / (x1 - x0) * fw as f32 - 0.5;
            let (ix, fx) = (tx.floor(), tx - tx.floor());
            for k in 0..3 {
                let (ax, ay) = (ix as isize, iy as isize);
                let top = texel(ax, ay, k) * (1.0 - fx) + texel(ax + 1, ay, k) * fx;
                let bottom = texel(ax, ay + 1, k) * (1.0 - fx) + texel(ax + 1, ay + 1, k) * fx;
                buf[(py * width + px) * 3 + k] = top * (1.0 - fy) + bottom * fy;
            }
        }
    }
}
