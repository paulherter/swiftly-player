//! The change from one title to the next in the desktop player (`PlayerScreen.changeMotion`, `headShow`): with the
//! switch the old picture shrinks and dims, over the new title's first picture it comes back, and the header names the
//! new title for a moment even while the controls are away.

use crate::player_card::tween;
use swiftly_motion::catalogue::Id;

/// `playerChangeScale`: the picture's scale while the next title is on its way.
const SCALE: f32 = 0.94;
/// `playerChangeDim`: how far the picture is dimmed then.
const DIM: f32 = 0.5;
/// `playerChangeHead`: seconds the header names the new title.
const HEAD_SECONDS: f64 = 3.0;

/// What the player says about its titles in one frame.
#[derive(Clone, Copy, Debug)]
pub struct Now<'a> {
    /// The title on screen.
    pub item: &'a str,
    /// Another one is on its way, and the next-episode card does not cover the change with its own motion.
    pub switching: bool,
    /// The title's first picture is up.
    pub picture: bool,
    /// A channel has none of this.
    pub live: bool,
}

/// Whether the header shows without the controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Head {
    /// It follows the controls.
    #[default]
    Off,
    /// It names the new title.
    On,
    /// Its time has just run out.
    Leaving,
}

/// The change of titles: start times only, every look is a function of the clock.
#[derive(Debug, Default)]
pub struct Change {
    away: bool,
    since: f64,
    level: f64,
    from: String,
    item: Option<String>,
    head_since: Option<f64>,
}

impl Change {
    /// Follows the player at `now` (seconds).
    pub fn update(&mut self, p: Now<'_>, now: f64, reduce: bool) {
        if self.item.as_deref() != Some(p.item) {
            // The first title is no change; it comes with its controls.
            if self.item.is_some() && !p.live {
                self.head_since = Some(now);
            }
            self.item = Some(p.item.to_owned());
        }
        if self.away {
            // A failed switch keeps the old picture, a new title waits for its first one.
            if !p.switching && (p.item == self.from || p.picture) {
                self.turn(false, now);
            }
        } else if p.switching && !p.live && !reduce {
            p.item.clone_into(&mut self.from);
            self.turn(true, now);
        }
    }

    fn turn(&mut self, away: bool, now: f64) {
        self.level = self.at(now);
        self.away = away;
        self.since = now;
    }

    fn at(&self, now: f64) -> f64 {
        let to = if self.away { 1.0 } else { 0.0 };
        self.level + (to - self.level) * tween(Id::TitleChange, now - self.since, false)
    }

    /// Scale of the picture and opacity of the black over it.
    pub fn look(&self, now: f64) -> (f32, f32) {
        let k = self.at(now) as f32;
        (1.0 - (1.0 - SCALE) * k, DIM * k)
    }

    /// Whether the header names the new title.
    pub fn head(&self, now: f64) -> Head {
        match self.head_since.map(|at| now - at) {
            Some(t) if t < HEAD_SECONDS => Head::On,
            Some(t) if t < HEAD_SECONDS + Id::SlotOut.curve().settle_seconds() => Head::Leaving,
            _ => Head::Off,
        }
    }

    /// Whether a frame is wanted for it.
    pub fn moving(&self, now: f64) -> bool {
        let to = if self.away { 1.0 } else { 0.0 };
        (self.at(now) - to).abs() > 1e-3 || self.head(now) != Head::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(item: &str, switching: bool, picture: bool) -> Now<'_> {
        Now {
            item,
            switching,
            picture,
            live: false,
        }
    }

    #[test]
    fn the_picture_steps_back_and_returns_with_the_first_new_picture() {
        let mut c = Change::default();
        c.update(now("a", false, true), 0.0, false);
        assert_eq!(c.look(0.0), (1.0, 0.0));
        assert_eq!(c.head(0.0), Head::Off, "the first title is no change");
        c.update(now("a", true, true), 1.0, false);
        let (scale, dim) = c.look(2.0);
        assert!((scale - 0.94).abs() < 1e-3 && (dim - 0.5).abs() < 1e-3);
        // The new title is loaded, its picture is not there yet.
        c.update(now("b", false, false), 2.0, false);
        assert_eq!(c.head(2.0), Head::On);
        assert!(c.look(3.0).0 < 0.95);
        c.update(now("b", false, true), 3.0, false);
        assert!(c.look(4.0).0 > 0.999);
        assert_eq!(c.head(5.1), Head::Leaving);
        assert_eq!(c.head(6.0), Head::Off);
        assert!(!c.moving(6.0));
    }

    #[test]
    fn a_failed_switch_turns_round_where_it_is() {
        let mut c = Change::default();
        c.update(now("a", true, true), 1.0, false);
        let before = c.look(1.1).0;
        c.update(now("a", false, true), 1.1, false);
        assert!((c.look(1.1).0 - before).abs() < 1e-6);
        assert!(c.look(2.0).0 > 0.999);
        assert_eq!(c.head(2.0), Head::Off);
    }

    #[test]
    fn nothing_moves_under_reduce_motion_or_on_a_channel() {
        let mut c = Change::default();
        c.update(now("a", true, true), 1.0, true);
        assert_eq!(c.look(2.0), (1.0, 0.0));
        c.update(
            Now {
                live: true,
                ..now("b", true, true)
            },
            2.0,
            false,
        );
        assert_eq!(c.look(3.0), (1.0, 0.0));
        assert_eq!(c.head(2.0), Head::Off);
    }
}
