//! The title of a film or series as its logo ("Titel als Logo", `Sources/Shared/TitleMark.swift`): cut to what is drawn in it, as
//! large as its weight asks for (`swiftly_rules::title_marks`), and a dark one lifted to a light one.

use swiftly_images::Decoded;
use swiftly_images::decode::downscale_to;
use swiftly_rules::title_marks::{self, LogoMeasurement};

/// The title line the size is counted in (`TitleMark.row` on phone, tablet and Mac).
pub(crate) const ROW: f32 = 28.0;
/// The part of the page's width a logo may take (`TitleMark.Space.page`).
pub(crate) const PAGE_SHARE: f32 = 0.7;
/// A logo is read at least this large (`TitleLogoCache.gauge`), so one with a wide clear border stays sharp.
pub(crate) const READ_PX: u32 = 800;
/// What `brightness(0.8)` adds to every channel of a dark logo.
const LIFT: u8 = 204;
/// The light around a dark logo: `shadow(color: .white.opacity(0.25), radius: 4)`, and the room it needs (points).
const HALO: f32 = 0.25;
const HALO_SIGMA: f32 = 2.0;
const HALO_ROOM: f32 = 6.0;

/// A logo without its clear border, and what was measured on it.
pub(crate) struct Logo {
    picture: Decoded,
    measured: LogoMeasurement,
}

impl Logo {
    /// `None` when nothing is drawn in the picture.
    pub(crate) fn read(img: &Decoded) -> Option<Logo> {
        let mut rgba = img.rgba.clone();
        for p in rgba.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * a + 127) / 255) as u8;
            }
        }
        let m = title_marks::measure(&rgba, i64::from(img.width), i64::from(img.height))?;
        let (x, y, w, h) = (
            m.x as usize,
            m.y as usize,
            m.width as usize,
            m.height as usize,
        );
        let line = img.width as usize * 4;
        let rgba = (y..y + h)
            .flat_map(|row| &img.rgba[row * line + x * 4..row * line + (x + w) * 4])
            .copied()
            .collect();
        let picture = Decoded {
            width: w as u32,
            height: h as u32,
            rgba,
        };
        Some(Logo {
            picture,
            measured: m,
        })
    }

    /// How large it stands on a page that gives it `max_w` points.
    pub(crate) fn size(&self, max_w: f32) -> (f32, f32) {
        let (w, h) = title_marks::size(
            self.measured.pages_ratio(),
            self.measured.density,
            f64::from(ROW),
            f64::from(max_w),
            None,
        );
        (w as f32, h as f32)
    }

    fn dark(&self) -> bool {
        title_marks::is_dark(self.measured.luminance)
    }

    /// How far the halo of a dark logo reaches over it on every side, in device pixels.
    pub(crate) fn bleed_px(&self, scale: f32) -> u32 {
        if self.dark() {
            (HALO_ROOM * scale).ceil() as u32
        } else {
            0
        }
    }

    /// The picture for `tw x th` device pixels (and the halo around them) at `scale` pixels a point. A smaller original keeps its
    /// size.
    pub(crate) fn drawn(&self, tw: u32, th: u32, scale: f32) -> Decoded {
        let p = &self.picture;
        let picture = if p.width >= tw && p.height >= th {
            downscale_to(p.clone(), tw, th)
        } else {
            p.clone()
        };
        if !self.dark() {
            return picture;
        }
        // The halo is measured on the page: in a picture that is stretched it is as much smaller.
        let k = picture.width as f32 / tw.max(1) as f32;
        let bleed = (self.bleed_px(scale) as f32 * k).round() as u32;
        lifted(&picture, bleed, HALO_SIGMA * scale * k)
    }
}

/// The logo made light, `bleed` pixels larger on every side, over its white halo.
fn lifted(p: &Decoded, bleed: u32, sigma: f32) -> Decoded {
    let (w, h, b) = (p.width as usize, p.height as usize, bleed as usize);
    let (ow, oh) = (w + 2 * b, h + 2 * b);
    let mut alpha = vec![0.0_f32; ow * oh];
    for (y, row) in p.rgba.chunks_exact(w * 4).enumerate() {
        for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
            alpha[(y + b) * ow + x + b] = f32::from(px[3]) / 255.0;
        }
    }
    let halo = blurred(&alpha, ow, oh, sigma.max(0.3));
    let mut rgba = Vec::with_capacity(ow * oh * 4);
    for (i, (a, glow)) in alpha.iter().zip(&halo).enumerate() {
        let (x, y) = (i % ow, i / ow);
        let inside = (b..b + w).contains(&x) && (b..b + h).contains(&y);
        let own = if inside {
            let at = ((y - b) * w + x - b) * 4;
            [p.rgba[at], p.rgba[at + 1], p.rgba[at + 2]].map(|c| f32::from(c.saturating_add(LIFT)))
        } else {
            [255.0; 3]
        };
        let under = (1.0 - a) * glow * HALO;
        let sum = a + under;
        for c in own {
            let v = if sum > 0.0 {
                (c * a + 255.0 * under) / sum
            } else {
                255.0
            };
            rgba.push(v.round() as u8);
        }
        rgba.push((sum * 255.0).round().min(255.0) as u8);
    }
    Decoded {
        width: ow as u32,
        height: oh as u32,
        rgba,
    }
}

/// `of` under a Gaussian, lines first, then columns.
fn blurred(of: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let reach = (3.0 * sigma).ceil() as isize;
    let mut kernel: Vec<f32> = (-reach..=reach)
        .map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= sum);
    let pass = |src: &[f32], along_x: bool| -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                kernel
                    .iter()
                    .enumerate()
                    .map(|(j, k)| {
                        let d = j as isize - reach;
                        let (x, y) = if along_x { (x + d, y) } else { (x, y + d) };
                        let there = x >= 0 && y >= 0 && x < w as isize && y < h as isize;
                        if there {
                            k * src[y as usize * w + x as usize]
                        } else {
                            0.0
                        }
                    })
                    .sum()
            })
            .collect()
    };
    pass(&pass(of, true), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `w x h` with a line of 6 along its edge and a bar through its middle, inside a clear border.
    fn frame(w: u32, h: u32, border: u32, ink: [u8; 3]) -> Decoded {
        let (pw, ph) = (w + 2 * border, h + 2 * border);
        let mut rgba = Vec::new();
        for y in 0..ph {
            for x in 0..pw {
                let inside = x >= border && y >= border && x < border + w && y < border + h;
                let (x, y) = (x.wrapping_sub(border), y.wrapping_sub(border));
                let on = inside && (x < 6 || y < 6 || x + 6 >= w || y + 6 >= h || y / 10 == h / 20);
                rgba.extend([ink[0], ink[1], ink[2], if on { 255 } else { 0 }]);
            }
        }
        Decoded {
            width: pw,
            height: ph,
            rgba,
        }
    }

    #[test]
    fn every_shape_stands_whole_and_as_heavy_as_on_the_mac() {
        for (w, h) in [(800, 100), (600, 300), (400, 400), (200, 600)] {
            let logo = Logo::read(&frame(w, h, 0, [255; 3])).expect("a logo");
            let (dw, dh) = logo.size(900.0);
            assert!(
                (dw / dh - w as f32 / h as f32).abs() < 0.01,
                "{w}x{h}: {dw}x{dh}"
            );
            assert!((ROW..=2.2 * ROW + 0.01).contains(&dh), "{w}x{h}: {dh} high");
            // A clear border changes nothing.
            let bordered = Logo::read(&frame(w, h, 90, [255; 3])).expect("a logo");
            assert_eq!(bordered.size(900.0), (dw, dh));
            // Its line runs along all four edges: nothing is cut off.
            let (tw, th) = ((dw * 1.5).round() as u32, (dh * 1.5).round() as u32);
            let p = bordered.drawn(tw, th, 1.5);
            assert_eq!((p.width, p.height), (tw, th));
            let a = |x: u32, y: u32| p.rgba[((y * tw + x) * 4 + 3) as usize];
            for at in [(tw / 2, 0), (tw / 2, th - 1), (0, th / 3), (tw - 1, th / 3)] {
                assert!(a(at.0, at.1) > 200, "{w}x{h}: the line at {at:?}");
            }
        }
        assert!(Logo::read(&frame(20, 20, 0, [255; 3])).is_some());
        let empty = Decoded {
            width: 4,
            height: 4,
            rgba: vec![0; 64],
        };
        assert!(Logo::read(&empty).is_none());
    }

    #[test]
    fn a_dark_logo_is_lifted_and_a_light_one_stays() {
        let light = Logo::read(&frame(400, 200, 0, [250, 200, 60])).expect("a logo");
        let d = light.drawn(100, 50, 1.0);
        assert_eq!((light.bleed_px(1.0), d.width), (0, 100));
        assert_eq!(d.rgba[..3], [250, 200, 60]);
        let dark = Logo::read(&frame(400, 200, 0, [10, 20, 90])).expect("a logo");
        let d = dark.drawn(100, 50, 1.0);
        assert_eq!((dark.bleed_px(1.0), d.width, d.height), (6, 112, 62));
        let px = |x: u32, y: u32| &d.rgba[((y * 112 + x) * 4) as usize..][..4];
        assert_eq!(px(6, 20), [214, 224, 255, 255], "lifted, not a white shape");
        assert!((1..80).contains(&px(4, 20)[3]), "the halo beside it");
        assert!(px(0, 0)[3] < 6);
    }
}
