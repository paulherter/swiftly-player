//! How a page of the desktop window comes and goes (Mac Catalyst, `ZoomTransition.swift` `SwiftlyMacZoom`, `SwiftlyMacPush`).
//! No page travels sideways. A title page shows its header at once, then its ground and its content arrive in sequence;
//! every other page stands whole from its first frame. Each closes the same way: the page fades out where it stands, even
//! in the middle of its opening.
use swiftly_motion::catalogue::Id;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Opacity {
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
    from: Opacity,
    reduced: bool,
}

impl TitleFade {
    /// A page that stands at once and only fades when it goes.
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

    pub fn retarget(&mut self, open: bool, now: f64, reduced: bool) -> bool {
        if self.open == open {
            return false;
        }
        self.from = self.sample(now);
        self.start = now;
        self.open = open;
        self.reduced = reduced;
        self.moving = !(open && self.whole);
        true
    }

    pub fn sample(&mut self, now: f64) -> Opacity {
        if !self.moving {
            let value = f32::from(self.open);
            return Opacity {
                ground: value,
                content: value,
                header: value,
            };
        }
        let elapsed = (now - self.start).max(0.0) / 1000.0;
        let progress = |id: Id| {
            let curve = if self.reduced { Id::Reduced } else { id }.curve();
            curve.progress(elapsed) as f32
        };
        let p = progress(if self.open {
            Id::TitleContent
        } else {
            Id::TitleClose
        });
        self.moving = p < 1.0;
        if self.open {
            let enter = |x: f32, t: f32| x + (1.0 - x) * t;
            Opacity {
                ground: enter(self.from.ground, progress(Id::TitleGround)),
                content: enter(self.from.content, p),
                header: 1.0,
            }
        } else {
            Opacity {
                ground: self.from.ground * (1.0 - p),
                content: self.from.content * (1.0 - p),
                header: self.from.header * (1.0 - p),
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

    #[test]
    fn header_then_ground_then_content() {
        let mut fade = TitleFade::default();
        assert!(fade.retarget(true, 0.0, false));
        let first = fade.sample(0.0);
        assert_eq!((first.header, first.content, first.ground), (1.0, 0.0, 0.0));
        let ground = end(Id::TitleGround);
        let mid = fade.sample(ground);
        assert_eq!((mid.header, mid.content), (1.0, 0.0));
        assert!((mid.ground - 1.0).abs() < 0.001);
        let content = end(Id::TitleContent);
        let late = fade.sample((ground + content) / 2.0);
        assert!(late.content > 0.5 && late.content < 1.0);
        assert_eq!(fade.sample(content + 1.0).content, 1.0);
        assert!(!fade.moving);
        assert!(fade.retarget(false, 1000.0, false));
        let close = end(Id::TitleClose);
        assert!((fade.sample(1000.0 + close / 2.0).header - 0.5).abs() < 0.01);
        assert_eq!(fade.sample(1001.0 + close).header, 0.0);
        assert!(!fade.moving);
    }

    #[test]
    fn back_during_entry_does_not_flash_the_new_content() {
        let mut fade = TitleFade::default();
        fade.retarget(true, 0.0, false);
        let before = fade.sample(100.0);
        fade.retarget(false, 100.0, false);
        assert_eq!(before.ground, fade.sample(100.0).ground);
        assert_eq!(fade.sample(200.0).content, 0.0);
        assert!(!fade.retarget(false, 200.0, false));
        assert_eq!(fade.sample(101.0 + end(Id::TitleClose)).ground, 0.0);
    }

    #[test]
    fn reduced_motion_uses_one_short_fade() {
        let mut fade = TitleFade::default();
        fade.retarget(true, 0.0, true);
        let reduced = end(Id::Reduced);
        let mid = fade.sample(reduced / 2.0);
        assert_eq!(mid.content, mid.ground);
        assert!(mid.content > 0.0 && mid.content < 1.0);
        assert_eq!(fade.sample(reduced + 1.0).content, 1.0);
        fade.retarget(false, 500.0, true);
        assert_eq!(fade.sample(501.0 + reduced).header, 0.0);
    }

    #[test]
    fn other_pages_stand_at_once_and_fade_out() {
        let mut fade = TitleFade::whole();
        assert!(fade.retarget(true, 0.0, false));
        assert!(!fade.moving);
        let first = fade.sample(0.0);
        assert_eq!((first.header, first.content, first.ground), (1.0, 1.0, 1.0));
        fade.retarget(false, 100.0, false);
        assert!(fade.moving);
        let mid = fade.sample(100.0 + end(Id::TitleClose) / 2.0);
        assert_eq!((mid.header, mid.ground), (mid.content, mid.content));
        assert!((mid.content - 0.5).abs() < 0.01);
        // Opened again on its way out: it stands at once.
        fade.retarget(true, 250.0, false);
        assert_eq!(fade.sample(250.0).content, 1.0);
        assert!(!fade.moving && TitleFade::standing().open);
    }
}
