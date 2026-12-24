//! **One surface behind all lines of a caption** (variant B of the subtitle design), the Rust twin of `SubtitleBox` in
//! `Sources/Shared/SubtitleOverlay.swift`: the lines' rectangles, each a little wider than its text, stacked without a gap
//! and joined into one outline whose corners are all round (the outer ones and the inner step where a line is shorter than
//! its neighbour). Filled once, so the colour is even everywhere. The numbers are the Swift ones: padding sideways 0.3 em,
//! above and below 0.1 em, corner radius 0.3 em, spans closer than 0.15 em merge.

use std::f32::consts::PI;

/// One line's used rectangle, in points: x and width of the text, y and height of the line (top to bottom, touching).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineRect {
    /// Left edge of the text.
    pub x: f32,
    /// Top of the line.
    pub y: f32,
    /// Width of the text.
    pub w: f32,
    /// Height of the line.
    pub h: f32,
}

/// The padding of the box around the text, in ems (sideways, above and below).
pub const PAD_SIDEWAYS_EM: f32 = 0.3;
/// The padding above the first and below the last line, in ems.
pub const PAD_VERTICAL_EM: f32 = 0.1;
/// The corner radius, in ems.
pub const RADIUS_EM: f32 = 0.3;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The corners of the joined outline, clockwise, with the radius each can take (`size` is the text size in points).
fn corners(lines: &[LineRect], size: f32) -> Vec<(f32, f32)> {
    if lines.is_empty() {
        return Vec::new();
    }
    let sideways = size * PAD_SIDEWAYS_EM;
    let vertical = size * PAD_VERTICAL_EM;
    let mut spans: Vec<(f32, f32)> = lines
        .iter()
        .map(|l| (l.x - sideways, l.x + l.w + sideways))
        .collect();
    // Two nearly equal spans become one, so no sliver of a step is left.
    for i in 1..spans.len() {
        if (spans[i].0 - spans[i - 1].0).abs() < size * 0.15 {
            let v = spans[i].0.min(spans[i - 1].0);
            spans[i].0 = v;
            spans[i - 1].0 = v;
        }
        if (spans[i].1 - spans[i - 1].1).abs() < size * 0.15 {
            let v = spans[i].1.max(spans[i - 1].1);
            spans[i].1 = v;
            spans[i - 1].1 = v;
        }
    }
    let mut top: Vec<f32> = lines.iter().map(|l| l.y).collect();
    let mut bottom: Vec<f32> = lines.iter().map(|l| l.y + l.h).collect();
    top[0] -= vertical;
    let last = bottom.len() - 1;
    bottom[last] += vertical;
    // Clockwise: down the right side, up the left side.
    let mut points: Vec<(f32, f32)> = Vec::new();
    for i in 0..lines.len() {
        if i == 0 {
            points.push((spans[0].1, top[0]));
        }
        points.push((spans[i].1, bottom[i]));
        if i + 1 < lines.len() {
            points.push((spans[i + 1].1, bottom[i]));
        }
    }
    for i in (0..lines.len()).rev() {
        points.push((spans[i].0, bottom[i]));
        points.push((spans[i].0, top[i]));
        if i > 0 {
            points.push((spans[i - 1].0, top[i]));
        }
    }
    // Drop repeated points and the one that closes the ring on the first.
    let mut clean: Vec<(f32, f32)> = Vec::new();
    for p in points {
        if clean
            .last()
            .is_none_or(|q| !near(q.0, p.0) || !near(q.1, p.1))
        {
            clean.push(p);
        }
    }
    if clean.len() > 1 {
        let (a, b) = (clean[0], clean[clean.len() - 1]);
        if near(a.0, b.0) && near(a.1, b.1) {
            clean.pop();
        }
    }
    // Keep only real corners (not points in the middle of a straight run).
    let n = clean.len();
    (0..n)
        .filter(|&i| {
            let (b, p, a) = (clean[(i + n - 1) % n], clean[i], clean[(i + 1) % n]);
            let straight = (near(b.0, p.0) && near(a.0, p.0)) || (near(b.1, p.1) && near(a.1, p.1));
            !straight
        })
        .map(|i| clean[i])
        .collect()
}

/// The outline as a closed polygon in the lines' own coordinates (points), the round corners cut into short straight
/// pieces (`steps` per quarter turn). Empty when there is no line.
pub fn outline(lines: &[LineRect], size: f32, steps: usize) -> Vec<(f32, f32)> {
    let c = corners(lines, size);
    let n = c.len();
    if n < 3 {
        return Vec::new();
    }
    let radius = size * RADIUS_EM;
    let len = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let mut out = Vec::new();
    for i in 0..n {
        let (before, corner, next) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
        let r = radius
            .min(len(before, corner) / 2.0)
            .min(len(corner, next) / 2.0);
        let unit = |to: (f32, f32)| {
            let l = len(corner, to).max(1e-6);
            ((to.0 - corner.0) / l, (to.1 - corner.1) / l)
        };
        let (u1, u2) = (unit(before), unit(next));
        // Axis-aligned corners: the arc's centre is `r` along both edges.
        let centre = (corner.0 + (u1.0 + u2.0) * r, corner.1 + (u1.1 + u2.1) * r);
        let start = (
            corner.0 + u1.0 * r - centre.0,
            corner.1 + u1.1 * r - centre.1,
        );
        let end = (
            corner.0 + u2.0 * r - centre.0,
            corner.1 + u2.1 * r - centre.1,
        );
        let (s, e) = (start.1.atan2(start.0), end.1.atan2(end.0));
        let mut d = e - s;
        while d > PI {
            d -= 2.0 * PI;
        }
        while d < -PI {
            d += 2.0 * PI;
        }
        let k = steps.max(1);
        for j in 0..=k {
            let a = s + d * j as f32 / k as f32;
            out.push((centre.0 + r * a.cos(), centre.1 + r * a.sin()));
        }
    }
    out
}

/// The polygon filled into a `w x h` pixel mask (0..=1 coverage per pixel, row by row): the polygon's points are in
/// pixels already. Even-odd, four sub-rows per pixel with exact horizontal overlap.
pub fn coverage(polygon: &[(f32, f32)], w: usize, h: usize) -> Vec<f32> {
    let mut mask = vec![0.0_f32; w * h];
    let n = polygon.len();
    if n < 3 || w == 0 || h == 0 {
        return mask;
    }
    const SUB: usize = 4;
    for row in 0..h {
        for s in 0..SUB {
            let y = row as f32 + (s as f32 + 0.5) / SUB as f32;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..n {
                let (a, b) = (polygon[i], polygon[(i + 1) % n]);
                if (a.1 <= y) != (b.1 <= y) {
                    xs.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                let (x0, x1) = (pair[0].max(0.0), pair[1].min(w as f32));
                if x1 <= x0 {
                    continue;
                }
                let (c0, c1) = (x0.floor() as usize, ((x1.ceil() as usize).min(w)).max(1));
                for c in c0..c1 {
                    let overlap = (x1.min(c as f32 + 1.0) - x0.max(c as f32)).max(0.0);
                    mask[row * w + c] += overlap / SUB as f32;
                }
            }
        }
    }
    for v in &mut mask {
        *v = v.min(1.0);
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: f32, y: f32, w: f32, h: f32) -> LineRect {
        LineRect { x, y, w, h }
    }

    #[test]
    fn one_line_is_a_rounded_rectangle_with_four_corners() {
        let c = corners(&[line(0.0, 0.0, 100.0, 20.0)], 20.0);
        assert_eq!(c.len(), 4);
        assert_eq!(c[0], (106.0, -2.0));
    }

    #[test]
    fn two_lines_of_different_width_make_an_outline_with_the_inner_step() {
        let c = corners(
            &[line(10.0, 0.0, 80.0, 20.0), line(0.0, 20.0, 100.0, 20.0)],
            20.0,
        );
        assert_eq!(
            c.len(),
            8,
            "four outer corners and two steps of two corners each: {c:?}"
        );
    }

    #[test]
    fn two_nearly_equal_lines_join_into_one_rectangle() {
        let c = corners(
            &[line(1.0, 0.0, 98.0, 20.0), line(0.0, 20.0, 100.0, 20.0)],
            20.0,
        );
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn the_polygon_is_filled_once_and_the_corner_is_round() {
        let lines = [line(10.0, 0.0, 80.0, 20.0), line(0.0, 20.0, 100.0, 20.0)];
        let size = 20.0;
        let poly: Vec<(f32, f32)> = outline(&lines, size, 8)
            .into_iter()
            .map(|(x, y)| (x + 20.0, y + 10.0))
            .collect();
        let (w, h) = (150, 70);
        let m = coverage(&poly, w, h);
        // Inside the middle of the seam between the two lines: full, no gap.
        assert_eq!(m[(10 + 20) * w + 70], 1.0);
        // The very corner pixel of the outer rectangle (top left of the box) is empty, the edge middle is full.
        assert_eq!(m[(10 - 2 + 1) * w + (20 + 4)], 0.0, "round outer corner");
        assert_eq!(m[(10 + 1) * w + 70], 1.0);
    }
}
