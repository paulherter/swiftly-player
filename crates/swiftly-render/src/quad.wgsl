// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// One instanced draw of all quads of a DrawList. The per-pixel math is mirrored 1:1 by software.rs (the oracle):
// change both together. Output is premultiplied; the pipeline blends "one, one minus source alpha" in sRGB code values.
// Instance layout: see DrawQuad::write_bytes (176 bytes, eleven vec4 attributes).

struct Globals {
    target_px: vec2<f32>,
    scale: f32,
    // Corner radius of the window's own outline in pixels (0 = a plain rectangle): the picture is cut to that rounded
    // rectangle, the corners stay transparent (a frameless window on a compositor that draws no corners itself).
    window_corner: f32,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var glyph_tex: texture_2d<f32>;
@group(0) @binding(2) var image_tex: texture_2d<f32>;
@group(0) @binding(3) var tex_sampler: sampler;
// Colour glyphs (emoji): premultiplied RGBA, see KIND_COLOR_GLYPH.
@group(0) @binding(4) var color_tex: texture_2d<f32>;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) clip: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) color2: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) radii: vec4<f32>,
    @location(6) uv: vec4<f32>,
    @location(7) params: vec4<f32>,
    @location(8) grad: vec4<f32>,
    @location(9) round_clip: vec4<f32>,
    @location(10) round_radius: vec4<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) rect: vec4<f32>,
    @location(1) @interpolate(flat) clip: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) color2: vec4<f32>,
    @location(4) @interpolate(flat) border_color: vec4<f32>,
    @location(5) @interpolate(flat) radii: vec4<f32>,
    @location(6) @interpolate(flat) uv: vec4<f32>,
    @location(7) @interpolate(flat) params: vec4<f32>,
    @location(8) @interpolate(flat) grad: vec4<f32>,
    @location(9) @interpolate(flat) round_clip: vec4<f32>,
    @location(10) @interpolate(flat) round_radius: vec4<f32>,
}

const KIND_SHAPE: u32 = 0u;
const KIND_GRADIENT: u32 = 1u;
const KIND_SHADOW: u32 = 2u;
const KIND_IMAGE: u32 = 3u;
const KIND_GLYPH: u32 = 4u;
const KIND_COLOR_GLYPH: u32 = 7u;
const KIND_BACKDROP: u32 = 5u;
const KIND_RADIAL: u32 = 6u;
// A picture in a plane turned in depth. color2, border_color and grad.x are the projective way from the rect's unit square
// back to the picture's, grad.yzw is the band of light over it.
const KIND_PLANE: u32 = 8u;
// How strong that light is at its middle.
const PLANE_LIGHT: f32 = 0.42;

const SHADOW_STEPS: i32 = 8;

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> Varyings {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let s = g.scale;
    let kind = u32(inst.params.w) & 15u;
    var pad = 1.0;
    if kind == KIND_SHADOW {
        pad = pad + 3.0 * inst.params.y * s;
    }
    // Pixel bounds: the rect grown by the AA / shadow margin, cut to the clip.
    // A turned quad (round_radius.w, radians clockwise about its centre) takes the bounds of its turned rectangle.
    var reach = inst.rect.zw * s * 0.5;
    let turn = inst.round_radius.w;
    if turn != 0.0 {
        let c = abs(cos(turn));
        let n = abs(sin(turn));
        reach = vec2<f32>(reach.x * c + reach.y * n, reach.x * n + reach.y * c);
    }
    let middle = (inst.rect.xy + inst.rect.zw * 0.5) * s;
    let lo = max(middle - reach - vec2<f32>(pad), inst.clip.xy * s);
    let hi = min(middle + reach + vec2<f32>(pad), inst.clip.zw * s);
    let px = mix(lo, max(lo, hi), corners[vertex]);
    var out: Varyings;
    out.position = vec4<f32>(px.x / g.target_px.x * 2.0 - 1.0, 1.0 - px.y / g.target_px.y * 2.0, 0.0, 1.0);
    out.rect = inst.rect;
    out.clip = inst.clip;
    out.color = inst.color;
    out.color2 = inst.color2;
    out.border_color = inst.border_color;
    out.radii = inst.radii;
    out.uv = inst.uv;
    out.params = inst.params;
    out.grad = inst.grad;
    out.round_clip = inst.round_clip;
    out.round_radius = inst.round_radius;
    return out;
}

fn erf_approx(x: f32) -> f32 {
    let s = sign(x);
    let a = abs(x);
    var y = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    y = y * y;
    return s - s / (y * y);
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (2.5066283 * sigma);
}

// Radius of the corner of the quadrant `p` (centre origin, y down) lies in; radii are tl, tr, br, bl.
fn radius_at(p: vec2<f32>, r: vec4<f32>) -> f32 {
    if p.x < 0.0 {
        if p.y < 0.0 { return r.x; }
        return r.w;
    }
    if p.y < 0.0 { return r.y; }
    return r.z;
}

// Signed distance to a box with circular corners of radius `r` (negative inside, in pixels).
fn sd_circle_box(p: vec2<f32>, hs: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - hs + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Corner smoothing of 60 % (Figma "iOS", Apple's continuous corner): the corner is a superellipse of exponent 3 whose zone
// reaches SMOOTH_REACH * radius along each edge (at most half the short side), joined tangentially to the straight edges.
// A capsule (radius within half a pixel of half the short side) and a radius under one pixel keep the circular formula,
// so pills and circles stay round. Mirrored by `sd_round_box` in software.rs.
const SMOOTH_REACH: f32 = 1.4;

// Signed distance to a box whose corners have radius `r` and are smoothed (first-order estimate: the superellipse norm
// divided by its gradient length, good for one pixel of anti-aliasing).
fn sd_round_box(p: vec2<f32>, hs: vec2<f32>, r: f32) -> f32 {
    let m = min(hs.x, hs.y);
    if r < 1.0 || r >= m - 0.5 {
        return sd_circle_box(p, hs, r);
    }
    let k = min(r * SMOOTH_REACH, m);
    let q = abs(p) - hs + vec2<f32>(k);
    let inside = min(max(q.x, q.y), 0.0);
    let u = max(q, vec2<f32>(0.0));
    let c = u * u * u;
    let total = c.x + c.y;
    if total <= 1e-9 {
        return inside - k;
    }
    let n = pow(total, 1.0 / 3.0);
    let grad = sqrt(u.x * c.x + u.y * c.y) / (n * n);
    return (n - k) / grad + inside;
}

// Gaussian-blurred rounded box along x for one scan line at offset y (closed form with erf).
fn blur_along_x(x: f32, y: f32, sigma: f32, corner: f32, hs: vec2<f32>) -> f32 {
    let delta = min(hs.y - corner - abs(y), 0.0);
    let curved = hs.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    let k = 0.70710678 / sigma;
    let lo = 0.5 + 0.5 * erf_approx((x - curved) * k);
    let hi = 0.5 + 0.5 * erf_approx((x + curved) * k);
    return hi - lo;
}

fn shadow_value(p: vec2<f32>, hs: vec2<f32>, corner_in: f32, sigma_in: f32) -> f32 {
    let sigma = max(sigma_in, 0.01);
    let corner = min(corner_in, min(hs.x, hs.y));
    let low = p.y - hs.y;
    let high = p.y + hs.y;
    let start = clamp(-3.0 * sigma, low, high);
    let stop = clamp(3.0 * sigma, low, high);
    let dstep = (stop - start) / f32(SHADOW_STEPS);
    var y = start + dstep * 0.5;
    var value = 0.0;
    for (var i = 0; i < SHADOW_STEPS; i = i + 1) {
        value = value + blur_along_x(p.x, p.y - y, sigma, corner, hs) * gaussian(y, sigma) * dstep;
        y = y + dstep;
    }
    return value;
}

fn premul(c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(c.rgb * c.a, c.a);
}

// The window outline stays circular: it continues the decoration's own corners (a fitted circle, see `window_corner_px`).
fn window_mask(p: vec2<f32>) -> f32 {
    if g.window_corner <= 0.0 {
        return 1.0;
    }
    let hs = g.target_px * 0.5;
    return clamp(0.5 - sd_circle_box(p - hs, hs, min(g.window_corner, min(hs.x, hs.y))), 0.0, 1.0);
}

// Interleaved gradient noise in [0, 1): one 8-bit level of dither for ramps (mirrored by `dither_noise` in software.rs).
fn dither_noise(p: vec2<f32>) -> f32 {
    return fract(52.98292 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// The image's region of the page in texels: the uv rectangle snapped to whole texels (a handed-out rectangle may carry
// a sub-texel offset up to 0.4 that only tells generations apart), then the texel-centre range inside it.
fn region_clamped(uv: vec4<f32>, t: vec2<f32>, dims: vec2<f32>) -> vec2<f32> {
    let lo = floor(uv.xy * dims + vec2<f32>(0.5));
    let hi = floor(uv.zw * dims + vec2<f32>(0.5));
    let at = lo + (hi - lo) * t;
    let first = lo + vec2<f32>(0.5);
    let last = max(first, hi - vec2<f32>(0.5));
    return clamp(at, first, last) / dims;
}

// Coverage of the rounded clip of the quad (round_clip = x0, y0, x1, y1 in points, round_radius.x = corner): 1 inside
// the rounded rectangle, anti-aliased on its edge. Radius 0 = no rounded clip. Mirrored by `round_clip_mask` in software.rs.
fn round_clip_mask(in: Varyings) -> f32 {
    let r = in.round_radius.x;
    if r <= 0.0 {
        return 1.0;
    }
    let s = g.scale;
    let lo = in.round_clip.xy * s;
    let hi = in.round_clip.zw * s;
    let hs = (hi - lo) * 0.5;
    return clamp(0.5 - sd_round_box(in.position.xy - lo - hs, hs, min(r * s, min(hs.x, hs.y))), 0.0, 1.0);
}

// What is left of a quad that runs out to the right: gone at round_radius.y (points), whole round_radius.z before it. Under a
// corner fade (flag 64) the two mean something else. Mirrored by `run_out_mask` in software.rs.
fn run_out_mask(in: Varyings) -> f32 {
    let depth = in.round_radius.z;
    if depth <= 0.0 || (u32(in.params.w) & 64u) != 0u {
        return 1.0;
    }
    return clamp((in.round_radius.y * g.scale - in.position.x) / (depth * g.scale), 0.0, 1.0);
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    return shape_main(in) * window_mask(in.position.xy) * round_clip_mask(in) * run_out_mask(in);
}

fn shape_main(in: Varyings) -> vec4<f32> {
    let s = g.scale;
    var p = in.position.xy;
    if p.x < in.clip.x * s || p.x >= in.clip.z * s || p.y < in.clip.y * s || p.y >= in.clip.w * s {
        discard;
    }
    let kind = u32(in.params.w) & 15u;
    let origin = in.rect.xy * s;
    let size = in.rect.zw * s;
    let hs = size * 0.5;
    var rel = p - origin - hs;
    let turn = in.round_radius.w;
    if turn != 0.0 {
        // Turned back into the quad's own frame: everything below draws it upright.
        let c = cos(turn);
        let n = sin(turn);
        rel = vec2<f32>(rel.x * c + rel.y * n, rel.y * c - rel.x * n);
        p = origin + hs + rel;
    }
    let opacity = in.params.z;
    let corner = min(radius_at(rel, in.radii) * s, min(hs.x, hs.y));

    if kind == KIND_SHADOW {
        let v = shadow_value(rel, hs, corner, in.params.y * s);
        let a = in.color.a * v * opacity;
        return vec4<f32>(in.color.rgb * a, a);
    }

    if kind == KIND_GLYPH {
        if p.x < origin.x || p.y < origin.y || p.x >= origin.x + size.x || p.y >= origin.y + size.y {
            discard;
        }
        let uv = mix(in.uv.xy, in.uv.zw, (p - origin) / size);
        let cov = textureSampleLevel(glyph_tex, tex_sampler, uv, 0.0).r;
        let a = in.color.a * cov * opacity;
        return vec4<f32>(in.color.rgb * a, a);
    }

    if kind == KIND_COLOR_GLYPH {
        if p.x < origin.x || p.y < origin.y || p.x >= origin.x + size.x || p.y >= origin.y + size.y {
            discard;
        }
        let uv = mix(in.uv.xy, in.uv.zw, (p - origin) / size);
        let t = textureSampleLevel(color_tex, tex_sampler, uv, 0.0);
        return t * (in.color.a * opacity);
    }

    if kind == KIND_PLANE {
        let n = vec3<f32>((p - origin) / size, 1.0);
        let depth = dot(n, vec3<f32>(in.border_color.zw, in.grad.x));
        if depth <= 0.0 {
            discard;
        }
        let at = vec2<f32>(dot(n, in.color2.xyz), dot(n, vec3<f32>(in.color2.w, in.border_color.xy))) / depth;
        if at.x < 0.0 || at.y < 0.0 || at.x > 1.0 || at.y > 1.0 {
            discard;
        }
        let uv = region_clamped(in.uv, at, vec2<f32>(textureDimensions(image_tex)));
        var t = textureSampleLevel(image_tex, tex_sampler, uv, 0.0) * in.color;
        if in.grad.y != 0.0 || in.grad.z != 0.0 {
            let shine = max(1.0 - abs(dot(in.grad.yz, at) + in.grad.w), 0.0) * PLANE_LIGHT;
            // White as soft light (W3C compositing).
            let dark = ((16.0 * t.rgb - 12.0) * t.rgb + 4.0) * t.rgb;
            let lit = select(sqrt(t.rgb), dark, t.rgb <= vec3<f32>(0.25));
            t = vec4<f32>(mix(t.rgb, lit, shine), t.a);
        }
        return premul(vec4<f32>(t.rgb, t.a * opacity));
    }

    // Fill colour (premultiplied) of the shape kinds.
    var fill = premul(in.color);
    if kind == KIND_GRADIENT {
        let d = in.grad.zw - in.grad.xy;
        let len2 = dot(d, d);
        var t = 0.0;
        if len2 > 0.0 {
            t = clamp(dot((p - origin) / size - in.grad.xy, d) / len2, 0.0, 1.0);
        }
        fill = mix(premul(in.color), premul(in.color2), t);
    } else if kind == KIND_RADIAL {
        // One band of an elliptical gradient: grad = centre and radii in the unit square, uv = (inner limit, band start,
        // band end, outer limit). Outside the band nothing is drawn; the outermost bands extend to infinity.
        let t = length(((p - origin) / size - in.grad.xy) / max(in.grad.zw, vec2<f32>(0.0001)));
        if t < in.uv.x || t >= in.uv.w {
            discard;
        }
        let span = max(in.uv.z - in.uv.y, 0.00001);
        fill = mix(premul(in.color), premul(in.color2), clamp((t - in.uv.y) / span, 0.0, 1.0));
    } else if kind == KIND_IMAGE {
        // Never sample past the picture's own texels: the page packs pictures edge to edge, and bilinear filtering at the
        // border would mix in the neighbour (a rim of another cover on the left, right and bottom).
        let dims = vec2<f32>(textureDimensions(image_tex));
        let uv = region_clamped(in.uv, (p - origin) / size, dims);
        fill = premul(textureSampleLevel(image_tex, tex_sampler, uv, 0.0) * in.color);
    }

    let cov_outer = clamp(0.5 - sd_round_box(rel, hs, corner), 0.0, 1.0);
    var result = fill * cov_outer;
    let bw = in.params.x * s;
    if bw > 0.0 {
        var cov_inner = 0.0;
        let inner = hs - vec2<f32>(bw);
        if inner.x > 0.0 && inner.y > 0.0 {
            cov_inner = clamp(0.5 - sd_round_box(rel, inner, max(corner - bw, 0.0)), 0.0, 1.0);
        }
        let ring = premul(in.border_color) * max(cov_outer - cov_inner, 0.0);
        result = ring + result * (1.0 - ring.a);
    }
    if (u32(in.params.w) & 64u) != 0u {
        // Mask the source itself. A separate opaque cover would fade with it and leak the image edge.
        let d = length(in.grad.xy + (p - origin) / size * in.grad.zw);
        let t = clamp((d - 0.4) / 0.6, 0.0, 1.0);
        let mask = 1.0 - t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        // What the layers over it hide (round_radius.z) does not shine through the mask: the stack is masked as one picture.
        let covered = in.round_radius.z;
        result = result * (mask * (1.0 - covered) / max(1.0 - mask * opacity * covered, 0.0001));
    }
    result = result * opacity;
    if kind == KIND_GRADIENT || kind == KIND_RADIAL || (u32(in.params.w) & 32u) != 0u {
        // Ramps are 8-bit in the target; noise of one level keeps the steps from showing as bands. Fades towards fully
        // clear and fully opaque so nothing grows out of nothing.
        let n = dither_noise(p) - 0.5;
        let w = clamp(min(result.a, 1.0 - result.a) * 255.0, 0.0, 1.0);
        result = vec4<f32>(result.rgb + vec3<f32>(n * result.a / 255.0), result.a + n * w / 255.0);
    }
    return result;
}
