//! The account switch (`AccountSwitchStageUIKit.swift`, `AccountTransition.swift`): the page that was left slides out to the
//! right as a still picture; with Reduce Motion it only fades. No picture flies in the wide window: only the phone's header
//! says where the profile picture stands (`HeaderTargets`, `targetReport`), so the Mac's switch runs without a `curve`.
//! The rows of the new account follow on their own (`home::stagger_row`).
use swiftly_motion::catalogue::Id;
use swiftly_render::DrawList;

/// The page that is left, as it stood at the click: it slides out to the right over the emptied stack.
pub(crate) struct Still {
    list: DrawList,
    reduce_motion: bool,
}

impl Still {
    /// When the account changes (seconds after the click).
    pub fn change_at(reduce_motion: bool) -> f64 {
        if reduce_motion { 0.15 } else { 0.45 }
    }

    /// `list` is the window at the click.
    pub fn new(list: DrawList, reduce_motion: bool) -> Still {
        Still {
            list,
            reduce_motion,
        }
    }

    fn id(&self) -> Id {
        if self.reduce_motion {
            Id::AccountStillFade
        } else {
            Id::AccountStill
        }
    }

    /// Whether it is out of the window.
    pub fn finished(&self, t: f64) -> bool {
        t >= self.id().curve().settle_seconds()
    }

    /// The picture `t` seconds after the click.
    pub fn frame(&self, t: f64) -> DrawList {
        let mut out = self.list.clone();
        let p = self.id().curve().progress(t) as f32;
        if self.reduce_motion {
            out.fade(1.0 - p);
        } else {
            out.shift_all(p * out.width());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_render::{Color, Rect};

    #[test]
    fn the_page_that_is_left_slides_out_to_the_right() {
        let mut list = DrawList::new(1000.0, 600.0, 1.0);
        list.fill(Rect::new(0.0, 0.0, 1000.0, 600.0), Color::WHITE, 0.0);
        let still = Still::new(list.clone(), false);
        assert_eq!(still.frame(0.05).quads()[0].rect.x, 0.0, "it waits 0.08 s");
        let mid = still.frame(0.2).quads()[0].rect.x;
        assert!(mid > 100.0 && mid < 900.0, "{mid}");
        assert!(!still.finished(0.2) && still.finished(2.0));
        let calm = Still::new(list, true);
        let q = calm.frame(0.1).quads()[0];
        assert!(q.rect.x == 0.0 && q.opacity < 1.0 && q.opacity > 0.0);
        assert!(calm.finished(0.2));
        assert!(Still::change_at(true) < Still::change_at(false));
    }
}
