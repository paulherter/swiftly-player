// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Frosted glass on the GPU, the twin of `blur_backdrop` in software.rs (the oracle; change both together):
// `fs_box` is one box pass (half-width `b`, edges clamped) over the copied region, three horizontal and three vertical
// passes approximate the gaussian; `fs_composite` lays the blurred region back into the frame, weighted by the quad's
// rounded-corner coverage, the downward fade of `backdrop_blur_fade` and the rounded clip.

struct Params {
    // Box pass: direction (1, 0) or (0, 1), half-width in texels. Composite: w = how much of the blur is there (1 = whole).
    dir_b: vec4<f32>,
    // Region in frame pixels: x0, y0, w, h.
    region: vec4<f32>,
    // Quad in frame pixels: centre x, centre y, half width, half height.
    quad: vec4<f32>,
    // Corner radii in pixels: tl, tr, br, bl.
    radii: vec4<f32>,
    // Fade: full, end, on (> 0), window corner in pixels.
    fade: vec4<f32>,
    // Rounded clip in pixels: x0, y0, x1, y1.
    round_clip: vec4<f32>,
    // Rounded clip radius in pixels (0 = none), frame width, frame height, saturation of the blurred backdrop (1 = none).
    extra: vec4<f32>,
    // Tint laid over the saturated blur (straight colour, alpha = share; alpha 0 = none).
    tint: vec4<f32>,
    // Tone layers of the shared glass: multiply (0 = plain blur), bright scale, bright knee, lift.
    tone: vec4<f32>,
    // Its darken cap.
    cap: vec4<f32>,
}

// Twin of `glass_tone` in draw_list.rs, all three channels at once.
fn glass_tone(v: vec3<f32>) -> vec3<f32> {
    let m = v * p.tone.x;
    let d = min(m / max(1.0 - p.tone.y, 0.001), vec3<f32>(1.0));
    let o = select(1.0 - 2.0 * (1.0 - d) * (1.0 - p.tone.z), 2.0 * d * p.tone.z, d <= vec3<f32>(0.5));
    let c = min(o, p.cap.rgb);
    return c + (1.0 - c) * p.tone.w;
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
// The region as it was before the blur.
@group(0) @binding(3) var sharp: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle over the whole target.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_box(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src));
    let dir = p.dir_b.xy;
    let b = i32(p.dir_b.z);
    // Taps c-b ... c+b: pairs of neighbours read as one bilinear sample half-way between their centres (the average of
    // both; at the edge the clamp repeats the edge texel, as the software's clamped index does), then the last tap alone.
    var acc = vec4<f32>(0.0);
    for (var k = 0; k < b; k = k + 1) {
        let off = f32(2 * k - b) + 0.5;
        acc = acc + 2.0 * textureSampleLevel(src, samp, (pos.xy + dir * off) / dims, 0.0);
    }
    acc = acc + textureSampleLevel(src, samp, (pos.xy + dir * f32(b)) / dims, 0.0);
    return acc / f32(2 * b + 1);
}

fn radius_at(q: vec2<f32>, r: vec4<f32>) -> f32 {
    if q.x < 0.0 {
        if q.y < 0.0 { return r.x; }
        return r.w;
    }
    if q.y < 0.0 { return r.y; }
    return r.z;
}

// Mirrors `sd_circle_box` and `sd_round_box` of quad.wgsl.
fn sd_circle_box(q: vec2<f32>, hs: vec2<f32>, r: f32) -> f32 {
    let d = abs(q) - hs + vec2<f32>(r);
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

const SMOOTH_REACH: f32 = 1.4;

fn sd_round_box(q: vec2<f32>, hs: vec2<f32>, r: f32) -> f32 {
    let m = min(hs.x, hs.y);
    if r < 1.0 || r >= m - 0.5 {
        return sd_circle_box(q, hs, r);
    }
    let k = min(r * SMOOTH_REACH, m);
    let d = abs(q) - hs + vec2<f32>(k);
    let inside = min(max(d.x, d.y), 0.0);
    let u = max(d, vec2<f32>(0.0));
    let c = u * u * u;
    let total = c.x + c.y;
    if total <= 1e-9 {
        return inside - k;
    }
    let n = pow(total, 1.0 / 3.0);
    let grad = sqrt(u.x * c.x + u.y * c.y) / (n * n);
    return (n - k) / grad + inside;
}

struct CompositeOut {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn vs_region(@builtin(vertex_index) i: u32) -> CompositeOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let px = p.region.xy + p.region.zw * corners[i];
    let frame = p.extra.yz;
    var out: CompositeOut;
    out.position = vec4<f32>(px.x / frame.x * 2.0 - 1.0, 1.0 - px.y / frame.y * 2.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs_composite(in: CompositeOut) -> @location(0) vec4<f32> {
    let pos = in.position.xy;
    let texel = vec2<i32>(pos - p.region.xy);
    var blurred = textureLoad(src, texel, 0);
    // A fading glass: the sharp backdrop comes through by what is missing of the blur, below the tint and the tone layers.
    if p.dir_b.w < 1.0 {
        blurred = mix(textureLoad(sharp, texel, 0), blurred, p.dir_b.w);
    }
    // Saturation of the system material (colour scaled away from the Rec.709 luma, not clamped yet: the system keeps the
    // channels pushed below zero until the tint is on), then the tint over it. The twin of `blur_backdrop` in software.rs.
    let luma = dot(blurred.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sat = vec3<f32>(luma) + (blurred.rgb - vec3<f32>(luma)) * p.extra.w;
    blurred = vec4<f32>(clamp(mix(sat, p.tint.rgb, p.tint.a), vec3<f32>(0.0), vec3<f32>(1.0)), blurred.a);
    if p.tone.x > 0.0 {
        blurred = vec4<f32>(glass_tone(blurred.rgb), blurred.a);
    }
    let hs = p.quad.zw;
    let rel = pos - p.quad.xy;
    let corner = min(radius_at(rel, p.radii), min(hs.x, hs.y));
    var fade = 1.0;
    if p.fade.z > 0.0 {
        let t = (rel.y + hs.y) / (2.0 * hs.y);
        let full = p.fade.x;
        let end = p.fade.y;
        if t <= full {
            fade = 1.0;
        } else if t >= end {
            fade = 0.0;
        } else {
            fade = (end - t) / (end - full);
        }
    }
    var clip = 1.0;
    let rr = p.extra.x;
    if rr > 0.0 {
        let lo = p.round_clip.xy;
        let chs = (p.round_clip.zw - lo) * 0.5;
        clip = clamp(0.5 - sd_round_box(pos - lo - chs, chs, min(rr, min(chs.x, chs.y))), 0.0, 1.0);
    }
    var window = 1.0;
    if p.fade.w > 0.0 {
        let whs = p.extra.yz * 0.5;
        window = clamp(0.5 - sd_circle_box(pos - whs, whs, min(p.fade.w, min(whs.x, whs.y))), 0.0, 1.0);
    }
    let cov = clamp(0.5 - sd_round_box(rel, hs, corner), 0.0, 1.0) * fade * clip * window;
    // Premultiplied "over": the frame becomes blurred * cov + frame * (1 - cov).
    return vec4<f32>(blurred.rgb * cov, cov);
}
