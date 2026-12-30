//! How a page of the desktop window comes and goes (Mac Catalyst, `ZoomTransition.swift` `SwiftlyMacZoom`, `SwiftlyMacPush`).
//! No page travels sideways and two pages are never seen together: the old one is gone at once, only the new one's opacity
//! moves. A title page shows its header over the plain ground at once, then its content fades in; every other page stands
//! whole from its first frame. Closing is the same way back: the page is gone at once and the one behind it fades in.
use swiftly_motion::catalogue::Id;

/// What the page in front shows of itself.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Opacity {
    /// The plain ground. Of a page that closes it is all that is left: it gives way over the page behind, which so comes out
    /// of the ground as a whole.
    pub ground: f32,
    pub content: f32,
    pub header: f32,
}

#[derive(Default)]
pub(crate) struct TitleFade {
    pub open: bool,
    pub moving: bool,
    /// The page stands at once as a whole (`swiftlyZoomDestination` is only on the title pages).
    whole: bool,
    start: f64,
}

impl TitleFade {
    /// A page that stands at once.
    pub fn whole() -> TitleFade {
        TitleFade {
            whole: true,
            ..TitleFade::default()
        }
    }

    /// A page of [`Self::whole`] that is already in front.
    pub fn standing() -> TitleFade {
        TitleFade {
            open: true,
            ..TitleFade::whole()
        }
    }

    /// Opacity alone, and that short, is also what Reduce Motion asks for: there is no second way.
    pub fn retarget(&mut self, open: bool, now: f64) -> bool {
        if self.open == open {
            return false;
        }
        self.start = now;
        self.open = open;
        self.moving = !(open && self.whole);
        true
    }

    pub fn sample(&mut self, now: f64) -> Opacity {
        let elapsed = (now - self.start).max(0.0) / 1000.0;
        let id = if self.open {
            Id::TitleContent
        } else {
            Id::TitleClose
        };
        let p = if self.moving {
            id.curve().progress(elapsed) as f32
        } else {
            1.0
        };
        self.moving = p < 1.0;
        if self.open {
            Opacity {
                ground: 1.0,
                content: p,
                header: 1.0,
            }
        } else {
            Opacity {
                ground: 1.0 - p,
                content: 0.0,
                header: 0.0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The end of a curve in ms.
    fn end(id: Id) -> f64 {
        id.curve().settle_seconds() * 1000.0
    }

    fn values(o: Opacity) -> (f32, f32, f32) {
        (o.header, o.ground, o.content)
    }

    #[test]
    fn the_old_page_is_gone_at_once_and_only_the_new_content_fades() {
        let mut fade = TitleFade::default();
        assert!(fade.retarget(true, 0.0));
        assert_eq!(values(fade.sample(0.0)), (1.0, 1.0, 0.0));
        let content = end(Id::TitleContent);
        assert!((content - 120.0).abs() < 0.001);
        let mid = fade.sample(content / 4.0);
        assert_eq!((mid.header, mid.ground), (1.0, 1.0));
        assert!(mid.content > 0.0 && mid.content < 1.0);
        assert!(fade.moving);
        assert_eq!(values(fade.sample(content + 1.0)), (1.0, 1.0, 1.0));
        assert!(!fade.moving);
    }

    #[test]
    fn a_page_that_closes_is_gone_at_once_and_the_one_behind_comes_out_of_the_ground() {
        for mut fade in [TitleFade::default(), TitleFade::whole()] {
            fade.retarget(true, 0.0);
            let _ = fade.sample(500.0);
            assert!(fade.retarget(false, 1000.0));
            assert_eq!(values(fade.sample(1000.0)), (0.0, 1.0, 0.0));
            let close = end(Id::TitleClose);
            assert!((close - 120.0).abs() < 0.001);
            let mid = fade.sample(1000.0 + close / 2.0);
            assert_eq!((mid.header, mid.content), (0.0, 0.0));
            assert!(mid.ground > 0.0 && mid.ground < 0.5);
            assert!(fade.moving);
            assert_eq!(values(fade.sample(1001.0 + close)), (0.0, 0.0, 0.0));
            assert!(!fade.moving);
        }
    }

    #[test]
    fn back_during_entry_does_not_flash_the_new_content() {
        let mut fade = TitleFade::default();
        fade.retarget(true, 0.0);
        assert!(fade.sample(40.0).content > 0.0);
        fade.retarget(false, 40.0);
        assert_eq!(values(fade.sample(40.0)), (0.0, 1.0, 0.0));
        assert!(!fade.retarget(false, 60.0));
        assert_eq!(fade.sample(41.0 + end(Id::TitleClose)).ground, 0.0);
    }

    #[test]
    fn other_pages_stand_at_once() {
        let mut fade = TitleFade::whole();
        assert!(fade.retarget(true, 0.0));
        assert!(!fade.moving);
        assert_eq!(values(fade.sample(0.0)), (1.0, 1.0, 1.0));
        // Opened again on its way out: it stands at once.
        fade.retarget(false, 100.0);
        assert!(fade.moving);
        fade.retarget(true, 150.0);
        assert_eq!(fade.sample(150.0).content, 1.0);
        assert!(!fade.moving && TitleFade::standing().open);
    }
}
