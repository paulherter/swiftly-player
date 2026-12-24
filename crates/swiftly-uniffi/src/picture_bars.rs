//! "Bild: Zoomen" for the hosts: the black bars burnt into a title and the zoom that cuts them away. The rule itself is
//! `swiftly_playback::letterbox`.

use std::sync::{Arc, Mutex, PoisonError};

use swiftly_playback::letterbox::{self, BarFinder, LetterboxBars};

/// The burnt-in bars of a title, as shares of the picture height (0..1).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PictureBars {
    /// The bar at the top.
    pub top: f64,
    /// The bar at the bottom.
    pub bottom: f64,
}

/// How much larger the picture stands than fitted, and how far down it moves.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PictureZoom {
    /// 1 = as fitted.
    pub scale: f64,
    /// In the unit of the frame's height; negative moves it up.
    pub shift: f64,
}

/// Reads the bars of one title from a few small pictures of the running film; one reader per opened title.
#[derive(Debug, Default, uniffi::Object)]
pub struct BarReader(Mutex<BarFinder>);

impl BarReader {
    fn finder(&self) -> std::sync::MutexGuard<'_, BarFinder> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl BarReader {
    /// A reader that has seen nothing yet.
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Whether a picture is wanted at `position` (seconds). After a yes the host answers with [`BarReader::add`],
    /// also when it got none. `live`: a channel is read on, its next programme may have other bars.
    pub fn ask(&self, position: f64, live: bool) -> bool {
        self.finder().ask(position, live)
    }

    /// The picture asked for: grey, one byte per pixel, `width` pixels a row. `None`: there was none.
    pub fn add(&self, grey: Option<Vec<u8>>, width: u32) {
        let width = width as usize;
        let rows = grey.and_then(|p| letterbox::grey_rows(&p, width, p.len().checked_div(width)?));
        self.finder().add(rows.as_deref());
    }

    /// The bars all pictures have in common; `None` until enough were seen.
    pub fn bars(&self) -> Option<PictureBars> {
        let finder = self.finder();
        let LetterboxBars { top, bottom } = finder.bars();
        finder.knows().then_some(PictureBars { top, bottom })
    }
}

/// The zoom of a picture that stands fitted and centred in the frame. `aspect` is its width against its height as shown,
/// the bars included.
#[uniffi::export]
pub fn picture_zoom(
    aspect: f64,
    frame_width: f64,
    frame_height: f64,
    bars: PictureBars,
) -> PictureZoom {
    let whole = PictureZoom {
        scale: 1.0,
        shift: 0.0,
    };
    if !aspect.is_finite() || aspect <= 0.0 {
        return whole;
    }
    // Only the shape of the video counts: any height does.
    let video = (aspect * 1000.0, 1000.0);
    let bars = LetterboxBars {
        top: bars.top,
        bottom: bars.bottom,
    };
    let zoom = letterbox::zoom(video, (frame_width, frame_height), bars);
    if zoom == letterbox::PictureZoom::NONE {
        return whole;
    }
    let fitted = frame_height.min(frame_width / aspect);
    PictureZoom {
        scale: zoom.scale,
        shift: zoom.shift * fitted * zoom.scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 x 100 grey pixels: black rows at the top and the bottom, the rest lit.
    fn picture(top: usize, bottom: usize) -> Option<Vec<u8>> {
        let row = |y: usize| {
            if y < top || y >= 100 - bottom {
                16
            } else {
                180
            }
        };
        Some((0..100).flat_map(|y| [row(y); 64]).collect())
    }

    #[test]
    fn bars_are_known_after_enough_pictures() {
        let reader = BarReader::new();
        for (at, p) in [(0.0, picture(12, 13)), (2.0, None), (4.0, picture(30, 13))] {
            assert!(reader.ask(at, false));
            reader.add(p, 64);
            assert_eq!(reader.bars(), None);
        }
        assert!(!reader.ask(4.5, false), "too close to the one before");
        assert!(reader.ask(8.0, false));
        reader.add(picture(12, 40), 64);
        assert_eq!(
            reader.bars(),
            Some(PictureBars {
                top: 0.12,
                bottom: 0.13
            })
        );
    }

    #[test]
    fn a_picture_without_a_width_is_none() {
        let reader = BarReader::new();
        assert!(reader.ask(0.0, false));
        reader.add(picture(12, 12), 0);
        assert_eq!(reader.bars(), None);
        assert!(reader.ask(2.0, false), "the next one is still wanted");
    }

    #[test]
    fn the_shift_is_in_the_frames_unit() {
        let bars = PictureBars {
            top: 0.2,
            bottom: 0.0,
        };
        let z = picture_zoom(16.0 / 9.0, 2700.0, 1080.0, bars);
        assert!((z.scale - 1.25).abs() < 1e-9, "{z:?}");
        assert!((z.shift + 0.1 * 1080.0 * 1.25).abs() < 1e-6, "{z:?}");
        for aspect in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let z = picture_zoom(aspect, 2700.0, 1080.0, bars);
            assert_eq!((z.scale, z.shift), (1.0, 0.0));
        }
    }
}
