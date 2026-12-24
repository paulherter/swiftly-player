//! The drag on the desktop scrubber (`SwiftlyTimeSlider`, mode `.touch`): nothing happens until the pointer has moved, then
//! the handle travels with it from where it stood; a press that barely moved jumps. Close enough to a section mark or a
//! chapter cut the handle stands exactly on it.

use swiftly_rules::chapter::{Chapter, ChapterBar};
use swiftly_rules::notches_snap;

/// `SwiftlyProgressTheme.dragDecision`: points until a press is a drag, sideways or not.
const DECISION: f32 = 8.0;
/// `SwiftlyPlayerTheme.minPiece`: a chapter piece narrower than this joins the one before it.
const MIN_PIECE: f64 = 8.0;

/// What a press on the scrubber has become.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Not decided yet.
    Open,
    /// A drag; the handle stood at this x of the bar.
    Along(f32),
    /// Mostly up or down: it is not the scrubber's.
    Aside,
}

/// The film's bar: its width in points, its length in seconds and what the handle snaps to.
pub struct Bar {
    width: f32,
    length: f64,
    marks: Vec<f64>,
}

impl Bar {
    /// `marks` are the section boundaries; the chapter cuts with room beside them join them.
    pub fn new(width: f32, length: f64, mut marks: Vec<f64>, chapters: &[Chapter]) -> Bar {
        let w = f64::from(width);
        let limits = ChapterBar::limits(chapters, length);
        let pieces = ChapterBar::pieces(&limits, length, w, MIN_PIECE);
        marks.extend(ChapterBar::snap_cuts(&pieces, length, w));
        Bar {
            width,
            length,
            marks,
        }
    }

    /// The second under `x` of the bar.
    fn at(&self, x: f32) -> f64 {
        if self.width <= 0.0 {
            return 0.0;
        }
        let width = f64::from(self.width);
        let raw = (f64::from(x) / width).clamp(0.0, 1.0) * self.length;
        notches_snap::notch(raw, self.length, &self.marks, width).unwrap_or(raw)
    }
}

/// What the player does after a move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing.
    None,
    /// The drag begins at this second.
    Begin(f64),
    /// It goes on at this second.
    Move(f64),
}

/// One press on the scrubber.
#[derive(Clone, Copy, Debug)]
pub struct Scrub {
    start: (f32, f32),
    way: Way,
}

impl Scrub {
    /// The button went down.
    pub fn down(x: f32, y: f32) -> Scrub {
        Scrub {
            start: (x, y),
            way: Way::Open,
        }
    }

    /// The press is a drag along the bar.
    pub fn along(&self) -> bool {
        matches!(self.way, Way::Along(_))
    }

    /// The pointer moved; `position` is the second the handle stands at.
    pub fn moved(&mut self, x: f32, y: f32, position: f64, bar: &Bar) -> Step {
        let (dx, dy) = (x - self.start.0, y - self.start.1);
        match self.way {
            Way::Aside => Step::None,
            Way::Along(grip) => Step::Move(bar.at(grip + dx)),
            Way::Open if dx.abs().max(dy.abs()) < DECISION => Step::None,
            Way::Open if dx.abs() <= dy.abs() => {
                self.way = Way::Aside;
                Step::None
            }
            Way::Open => {
                let share = (position / bar.length.max(1.0)).clamp(0.0, 1.0) as f32;
                let grip = share * bar.width;
                self.way = Way::Along(grip);
                Step::Begin(bar.at(grip + dx))
            }
        }
    }

    /// The button went up at `x`; `left` is the bar's left end. The second to seek to, `None` when the press was not for
    /// the scrubber.
    pub fn up(&self, x: f32, left: f32, bar: &Bar) -> Option<f64> {
        match self.way {
            Way::Aside => None,
            Way::Along(grip) => Some(bar.at(grip + x - self.start.0)),
            Way::Open => Some(bar.at(x - left)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1000 points for 1000 seconds, one section mark at 300.
    fn bar() -> Bar {
        Bar::new(1000.0, 1000.0, vec![300.0], &[])
    }

    /// The step with its second rounded.
    fn whole(s: Step) -> Step {
        match s {
            Step::None => Step::None,
            Step::Begin(t) => Step::Begin(t.round()),
            Step::Move(t) => Step::Move(t.round()),
        }
    }

    #[test]
    fn a_drag_starts_after_eight_points_and_moves_from_the_handle() {
        let mut s = Scrub::down(500.0, 10.0);
        assert_eq!(s.moved(505.0, 10.0, 100.0, &bar()), Step::None);
        assert_eq!(
            whole(s.moved(510.0, 10.0, 100.0, &bar())),
            Step::Begin(110.0)
        );
        assert_eq!(
            whole(s.moved(560.0, 90.0, 110.0, &bar())),
            Step::Move(160.0)
        );
        assert_eq!(s.up(560.0, 0.0, &bar()).map(f64::round), Some(160.0));
    }

    #[test]
    fn a_press_jumps_and_a_press_up_or_down_does_nothing() {
        let s = Scrub::down(520.0, 10.0);
        assert_eq!(s.up(521.0, 20.0, &bar()).map(f64::round), Some(501.0));
        let mut s = Scrub::down(520.0, 10.0);
        assert_eq!(s.moved(522.0, 30.0, 100.0, &bar()), Step::None);
        assert_eq!(s.moved(700.0, 30.0, 100.0, &bar()), Step::None);
        assert_eq!(s.up(700.0, 20.0, &bar()), None);
    }

    #[test]
    fn the_handle_stands_on_a_mark_it_comes_near() {
        let s = Scrub::down(294.0, 10.0);
        assert_eq!(s.up(294.0, 0.0, &bar()).map(f64::round), Some(300.0));
        let s = Scrub::down(280.0, 10.0);
        assert_eq!(s.up(280.0, 0.0, &bar()).map(f64::round), Some(280.0));
    }

    #[test]
    fn chapter_cuts_with_room_beside_them_are_marks_too() {
        let chapters = [Chapter::new("A", 0.0), Chapter::new("B", 500.0)];
        let b = Bar::new(1000.0, 1000.0, Vec::new(), &chapters);
        assert_eq!(
            Scrub::down(504.0, 0.0).up(504.0, 0.0, &b).map(f64::round),
            Some(500.0)
        );
    }
}
