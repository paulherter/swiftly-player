//! "Bild: Zoomen": the black bars burnt into a title and the zoom that cuts them away
//! (`Sources/Shared/LetterboxDetector.swift`; Android uses this one through `swiftly-uniffi`).
//!
//! A film mastered at 2.39:1 inside a 16:9 file carries black rows at the top and the bottom of every picture. They are
//! read from a few pictures of the title, never per frame. Amounts are shares of the picture height, 0..1.

/// The burnt-in bars of a title.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LetterboxBars {
    /// The bar at the top.
    pub top: f64,
    /// The bar at the bottom.
    pub bottom: f64,
}

/// Fewer than this share of the height on both sides is no bar worth cutting.
const SMALLEST: f64 = 0.02;
/// A bar never takes more than this share of one side (a dark scene must not zoom the film away).
const LARGEST: f64 = 0.35;
/// A row is black while its brightest pixel stays at or under this level (0..255).
const BLACK_LEVEL: u8 = 28;

impl LetterboxBars {
    /// No bars.
    pub const NONE: LetterboxBars = LetterboxBars {
        top: 0.0,
        bottom: 0.0,
    };

    /// Whether there is anything worth cutting.
    pub fn found(self) -> bool {
        self.top >= SMALLEST || self.bottom >= SMALLEST
    }

    /// The share of the height left once the bars are cut.
    pub fn content(self) -> f64 {
        (1.0 - self.top - self.bottom).max(0.3)
    }
}

/// How much larger the picture stands than fitted, and how far down it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureZoom {
    /// 1 = as fitted.
    pub scale: f64,
    /// A share of the height of the scaled picture; negative moves it up.
    pub shift: f64,
}

impl PictureZoom {
    /// The whole picture, fitted.
    pub const NONE: PictureZoom = PictureZoom {
        scale: 1.0,
        shift: 0.0,
    };
}

impl Default for PictureZoom {
    fn default() -> Self {
        Self::NONE
    }
}

/// The zoom that puts a `video` without its bars as large as the `frame` lets it: nothing is cut away from its sides,
/// nothing is distorted. The whole picture stands fitted and centred in the frame before.
pub fn zoom(video: (f64, f64), frame: (f64, f64), bars: LetterboxBars) -> PictureZoom {
    if !bars.found() || video.0 <= 1.0 || video.1 <= 1.0 || frame.0 <= 1.0 || frame.1 <= 1.0 {
        return PictureZoom::NONE;
    }
    let fit = (frame.0 / video.0).min(frame.1 / video.1);
    let (width, height) = (video.0 * fit, video.1 * fit);
    let scale = (frame.1 / (height * bars.content())).min(frame.0 / width);
    PictureZoom {
        // Less than a pixel's worth is rounding, no zoom.
        scale: if scale > 1.001 { scale } else { 1.0 },
        // The picture's centre lies below the file's centre by half the difference of the bars.
        shift: -(bars.top - bars.bottom) / 2.0,
    }
}

/// The brightest value of every row of a picture with four bytes per pixel in the order blue, green, red, unused.
/// `None` when it cannot be read.
pub fn rows(pixels: &[u8], width: usize, height: usize, stride: usize) -> Option<Vec<u8>> {
    if width < 8
        || height < 8
        || stride < width.checked_mul(4)?
        || pixels.len() < stride.checked_mul(height)?
    {
        return None;
    }
    // The outer 2 % of every row are skipped: a rounded or soft frame edge is no picture. About 500 pixels are enough.
    let (edge, step) = (width / 50, (width / 512).max(1));
    Some(
        pixels
            .chunks_exact(stride)
            .take(height)
            .map(|row| {
                row[edge * 4..(width - edge) * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .step_by(step)
                    .map(|p| {
                        let sum =
                            29 * u32::from(p[0]) + 150 * u32::from(p[1]) + 77 * u32::from(p[2]);
                        (sum >> 8) as u8
                    })
                    .max()
                    .unwrap_or(0)
            })
            .collect(),
    )
}

/// The brightest value of every row of a grey picture, one byte per pixel (hosts whose picture has to cross a language
/// border send it this small). `None` when it cannot be read.
pub fn grey_rows(pixels: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    if width < 8 || height < 8 || pixels.len() < width.checked_mul(height)? {
        return None;
    }
    // The same outer 2 % as in `rows`.
    let edge = width / 50;
    Some(
        pixels
            .chunks_exact(width)
            .take(height)
            .map(|row| row[edge..width - edge].iter().copied().max().unwrap_or(0))
            .collect(),
    )
}

/// Collects the bars of one title from pictures of the running film. A row counts as bar only when it is black in every
/// picture, so more pictures can only make the bars smaller.
#[derive(Clone, Debug, Default)]
pub struct BarFinder {
    top: f64,
    bottom: f64,
    seen: usize,
    asked_at: Option<f64>,
    asked: usize,
    waiting: bool,
}

impl BarFinder {
    /// Pictures before anything is cut. One more than Apple's two: those lie eight seconds and more apart, a running
    /// film shows its first ones two seconds apart.
    const NEEDED: usize = 3;
    /// Seconds of film between a picture and the next one. A film needs no more pictures than these gaps.
    const GAPS: [f64; 5] = [2.0, 2.0, 4.0, 8.0, 16.0];
    /// Asked for this often without an end, a film is left alone.
    const LIMIT: usize = 40;

    /// Whether a picture is wanted at `position`; the caller then takes one and answers with [`BarFinder::add`]. A film
    /// is read a few times; a channel (`live`) goes on, because the next programme may have other bars.
    pub fn ask(&mut self, position: f64, live: bool) -> bool {
        let gap = match self.seen.checked_sub(1) {
            None => Self::GAPS[0],
            Some(i) if i < Self::GAPS.len() => Self::GAPS[i],
            Some(_) if live => Self::GAPS[Self::GAPS.len() - 1],
            Some(_) => return false,
        };
        if self.waiting
            || (!live && self.asked >= Self::LIMIT)
            || self.asked_at.is_some_and(|at| (position - at).abs() < gap)
        {
            return false;
        }
        self.waiting = true;
        self.asked += 1;
        self.asked_at = Some(position);
        true
    }

    /// The rows of the picture asked for (`None`: it could not be read). A picture that is black altogether says nothing.
    pub fn add(&mut self, rows: Option<&[u8]>) {
        self.waiting = false;
        let Some(rows) = rows else { return };
        let lit = |v: &u8| *v > BLACK_LEVEL;
        let (Some(first), Some(last)) = (rows.iter().position(lit), rows.iter().rposition(lit))
        else {
            return;
        };
        let n = rows.len() as f64;
        let (top, bottom) = (first as f64 / n, (rows.len() - 1 - last) as f64 / n);
        if self.seen == 0 {
            (self.top, self.bottom) = (top, bottom);
        } else {
            (self.top, self.bottom) = (self.top.min(top), self.bottom.min(bottom));
        }
        self.seen += 1;
    }

    /// Whether enough pictures were seen to tell the bars.
    pub fn knows(&self) -> bool {
        self.seen >= Self::NEEDED
    }

    /// The bars all pictures have in common; none until enough pictures were seen.
    pub fn bars(&self) -> LetterboxBars {
        if !self.knows() {
            return LetterboxBars::NONE;
        }
        let clean = |v: f64| if v >= SMALLEST { v.min(LARGEST) } else { 0.0 };
        LetterboxBars {
            top: clean(self.top),
            bottom: clean(self.bottom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 rows: black ones at the top and the bottom, the rest lit.
    fn picture(top: usize, bottom: usize) -> Vec<u8> {
        (0..100)
            .map(|y| {
                if y < top || y >= 100 - bottom {
                    16
                } else {
                    180
                }
            })
            .collect()
    }

    fn found(pictures: &[Vec<u8>]) -> LetterboxBars {
        let mut f = BarFinder::default();
        for p in pictures {
            f.add(Some(p));
        }
        f.bars()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn bars_are_what_every_picture_has_in_common() {
        let b = found(&[picture(12, 13), picture(30, 13), picture(12, 40)]);
        near(b.top, 0.12);
        near(b.bottom, 0.13);
        assert_eq!(
            found(&[picture(12, 12), picture(12, 12), picture(0, 0)]),
            LetterboxBars::NONE
        );
    }

    #[test]
    fn too_few_or_black_pictures_prove_nothing() {
        assert_eq!(
            found(&[picture(12, 12), picture(12, 12)]),
            LetterboxBars::NONE
        );
        assert_eq!(
            found(&[picture(12, 12), picture(12, 12), vec![16; 100]]),
            LetterboxBars::NONE
        );
    }

    #[test]
    fn a_hairline_is_no_bar_and_a_dark_scene_is_capped() {
        assert_eq!(found(&vec![picture(1, 1); 3]), LetterboxBars::NONE);
        let b = found(&vec![picture(45, 48); 3]);
        assert_eq!((b.top, b.bottom), (0.35, 0.35));
        near(b.content(), 0.3);
    }

    #[test]
    fn rows_read_the_brightest_pixel_without_the_outer_edge() {
        let (w, h, stride) = (100, 10, 416);
        let mut px = vec![0u8; stride * h];
        let mut white = |x: usize, y: usize| px[y * stride + x * 4..][..3].fill(255);
        white(50, 3);
        white(0, 5);
        white(99, 6);
        // Behind the row's end: padding, no picture.
        px[7 * stride + 402] = 255;
        let r = rows(&px, w, h, stride).unwrap_or_default();
        assert_eq!(r.len(), 10);
        assert_eq!((r[3], r[5], r[6], r[7]), (255, 0, 0, 0));
        assert_eq!(rows(&px, 4, h, stride), None);
        assert_eq!(rows(&px, w, 11, stride), None);
        assert_eq!(rows(&px, w, h, 100), None);
    }

    #[test]
    fn a_grey_picture_reads_like_a_coloured_one() {
        let mut grey = vec![0u8; 100 * 10];
        grey[3 * 100 + 50] = 255;
        grey[5 * 100] = 255;
        grey[6 * 100 + 99] = 255;
        let coloured: Vec<u8> = grey.iter().flat_map(|&v| [v, v, v, 0]).collect();
        let r = grey_rows(&grey, 100, 10);
        assert_eq!(
            r.as_ref().map(|r| (r.len(), r[3], r[5], r[6])),
            Some((10, 255, 0, 0))
        );
        assert_eq!(r, rows(&coloured, 100, 10, 400));
        assert_eq!(grey_rows(&grey, 4, 10), None);
        assert_eq!(grey_rows(&grey, 100, 11), None);
    }

    #[test]
    fn the_picture_grows_until_a_side_or_the_height_touches() {
        let bars = LetterboxBars {
            top: 0.128,
            bottom: 0.128,
        };
        let hd = (1920.0, 1080.0);
        near(zoom(hd, (2400.0, 1080.0), bars).scale, 1.25);
        near(zoom(hd, (2700.0, 1080.0), bars).scale, 1.0 / 0.744);
        assert_eq!(zoom(hd, (1920.0, 1080.0), bars), PictureZoom::NONE);
        assert_eq!(zoom(hd, (1000.0, 1400.0), bars), PictureZoom::NONE);
        assert_eq!(
            zoom(hd, (2400.0, 1080.0), LetterboxBars::NONE),
            PictureZoom::NONE
        );
    }

    #[test]
    fn uneven_bars_move_the_picture_to_the_middle() {
        let bars = LetterboxBars {
            top: 0.2,
            bottom: 0.0,
        };
        let z = zoom((1920.0, 1080.0), (2700.0, 1080.0), bars);
        near(z.scale, 1.25);
        near(z.shift, -0.1);
    }

    #[test]
    fn pictures_are_taken_while_the_film_moves_and_a_film_is_done_after_a_few() {
        let count = |live: bool| {
            let mut f = BarFinder::default();
            let mut taken = Vec::new();
            for tenth in 0..2000 {
                let at = f64::from(tenth) / 10.0;
                if f.ask(at, live) {
                    assert!(!f.ask(at + 100.0, live), "one at a time");
                    taken.push(at);
                    f.add(Some(&picture(12, 12)));
                }
            }
            taken
        };
        assert_eq!(count(false), [0.0, 2.0, 4.0, 8.0, 16.0, 32.0]);
        assert!(count(true).len() > 12, "a channel goes on");
        // Paused: the same picture is not read twice.
        let mut f = BarFinder::default();
        assert!(f.ask(50.0, false));
        f.add(None);
        assert!(!f.ask(50.0, false));
        assert!(f.ask(10.0, false), "a jump back is a new picture");
    }

    #[test]
    fn a_film_nobody_can_read_is_left_alone() {
        let mut f = BarFinder::default();
        let asked = (0..500)
            .filter(|i| {
                let yes = f.ask(f64::from(*i) * 5.0, false);
                f.add(None);
                yes
            })
            .count();
        assert_eq!(asked, BarFinder::LIMIT);
    }
}
