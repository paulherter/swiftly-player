//! Values that move a node at draw time. A view that must follow a value changing every frame (a page sliding in, a
//! fade) does not take the value as an input: the node reads it from a [`DrawDrive`] when the frame is painted, so the
//! frame costs a repaint and the view is not built, reconciled and laid out again.

use std::cell::Cell;
use std::rc::Rc;

/// What a drive says about one node at this moment.
#[derive(Clone, Copy, Debug)]
pub struct Driven {
    /// Sideways shift in points.
    pub dx: f32,
    /// Opacity factor.
    pub opacity: f32,
    /// Off screen or invisible: not painted, not hit, not in focus or accessibility.
    pub skip: bool,
}

impl Driven {
    /// No change.
    pub const NONE: Driven = Driven {
        dx: 0.0,
        opacity: 1.0,
        skip: false,
    };
}

/// Something a node reads at draw time.
pub trait DrawDrive {
    /// The place of the node now.
    fn read(&self) -> Driven;
}

/// An opacity set by the screen's owner every frame: the arrival of a part of a page that comes late (the rails, the
/// page's mood colour). Clones share the value, and two fades are always equal, so a view that holds one is not built
/// again when the value moves.
#[derive(Clone, Debug)]
pub struct Fade(Rc<Cell<f32>>);

impl Fade {
    /// A fade standing at `value` (0 to 1).
    pub fn new(value: f32) -> Fade {
        Fade(Rc::new(Cell::new(value)))
    }
    /// Sets the opacity.
    pub fn set(&self, value: f32) {
        self.0.set(value);
    }
    /// The opacity.
    pub fn get(&self) -> f32 {
        self.0.get()
    }
}

impl Default for Fade {
    fn default() -> Fade {
        Fade::new(1.0)
    }
}

impl PartialEq for Fade {
    fn eq(&self, _: &Fade) -> bool {
        true
    }
}

impl DrawDrive for Fade {
    fn read(&self) -> Driven {
        let a = self.0.get().clamp(0.0, 1.0);
        Driven {
            opacity: a,
            skip: a <= 0.0,
            ..Driven::NONE
        }
    }
}
