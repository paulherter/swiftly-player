//! [`crate::view::Paint::Lines`]: a drawing of six upright lines that moves by itself.

use std::cell::Cell;

use swiftly_render::Color;

/// The lines as they stand now, in shares of the node's square: `[x, middle, length between the round ends]`.
#[derive(Debug)]
pub struct Lines {
    /// Every line.
    pub at: Cell<[[f32; 3]; 6]>,
    /// Their thickness.
    pub width: f32,
    /// Their colour.
    pub color: Cell<Color>,
    /// The last picture had them in it: whoever moves them needs no frames otherwise.
    pub seen: Cell<bool>,
}
