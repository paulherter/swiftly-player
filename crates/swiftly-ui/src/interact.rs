//! Pointer-facing behaviour of a node: hover, the three Mac press styles, selected and disabled looks, the keyboard focus
//! ring, cursor shape, tooltip and the secondary click. All of it is declared on the node (`Node::hover_surface`,
//! `Node::press_style`, ...) and animated by the UI with the Mac's curves (`crate::feel`).

use crate::view::Action;
use swiftly_render::Color;

/// The mouse cursor a node asks for. The Mac app never sets one (arrow everywhere); text fields and resize handles do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// The arrow.
    #[default]
    Arrow,
    /// The pointing hand.
    Pointer,
    /// The text I-beam.
    Text,
    /// Horizontal resize (left and right arrows).
    ResizeH,
    /// Vertical resize (up and down arrows).
    ResizeV,
    /// An open hand (draggable).
    Grab,
    /// Not allowed.
    NotAllowed,
}

/// How a node looks while it is held down (`SwiftlyDesign/Parts/Button.swift`). In at once, out with `feel::press_release`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PressStyle {
    /// No feedback.
    None,
    /// `PressRow`: the surface of the pointer, stronger; no scale.
    Row,
    /// A row of a settings list (`SwiftlyRow`): two layers of the pointer's surface, and under the pointer it dips a
    /// little, 0.985.
    ListRow,
    /// A row of the sidebar: held, it shows the surface of the pointer and nothing more (`TabBar.swift`).
    Side,
    /// `PressButton`: scale 0.97, no dimming.
    #[default]
    Button,
    /// `PressText`: opacity 0.6.
    Text,
    /// The package's primary button (`SwiftlyButtonStyle.play`): scale 0.97, the white fill at 0.75.
    Primary,
    /// A field of the title action row (`.iconColumn`): scale 0.97, glyph and word at 0.55.
    Field,
    /// A big picture that is picked (`SwiftlySwitcherPress(.scale)`): scale 0.97, and it lets go of its growth under the
    /// pointer while it is held.
    Stage,
}

/// A rounded surface behind a node that fades in with hover, keyboard focus, a pressed row and the selected state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// Colour at full strength (the alpha is the strength: white 6 %).
    pub color: Color,
    /// Corner radius.
    pub radius: f32,
}

/// The colours a node's paint moves between, as the state of the nearest node around it changes: under the pointer (or
/// focused), chosen (`Node::chosen`), held. Each change runs with its own motion, so a colour never jumps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    /// At rest.
    pub rest: Color,
    /// Under the pointer or with keyboard focus.
    pub lit: Color,
    /// Chosen; the pointer changes nothing then.
    pub on: Color,
    /// Held: at rest and chosen.
    pub held: Option<(Color, Color)>,
}

impl Tones {
    /// One colour at rest and one while chosen.
    pub fn new(rest: Color, on: Color) -> Tones {
        Tones {
            rest,
            lit: rest,
            on,
            held: None,
        }
    }
    /// The colour under the pointer.
    #[must_use]
    pub fn lit(mut self, lit: Color) -> Tones {
        self.lit = lit;
        self
    }
    /// The colours while held: at rest and chosen.
    #[must_use]
    pub fn held(mut self, rest: Color, on: Color) -> Tones {
        self.held = Some((rest, on));
        self
    }
    /// A veil that is there only while the node around it is held.
    pub fn veil(color: Color) -> Tones {
        let none = Color::new(color.r, color.g, color.b, 0.0);
        Tones::new(none, none).held(color, color)
    }
    /// The colour for the amounts lit, chosen and held (0 to 1 each).
    pub fn at(self, lit: f32, on: f32, held: f32) -> Color {
        let c = blend(blend(self.rest, self.lit, lit), self.on, on);
        match self.held {
            Some((rest, chosen)) => blend(c, blend(rest, chosen, on), held),
            None => c,
        }
    }
}

fn blend(a: Color, b: Color, k: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    Color::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

/// A keyboard focus ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    /// Colour.
    pub color: Color,
    /// Line width.
    pub width: f32,
    /// Corner radius of the ring (the node's own radius).
    pub radius: f32,
    /// A surface that fades in with keyboard focus only (not with hover): the `Dim` style's focus mark.
    pub fill: Option<Color>,
}

/// Everything declared about a node's pointer interaction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interact {
    /// Press look (default `Button`; used when the node takes taps).
    pub press: PressStyle,
    /// No press in this node or anywhere inside it changes a size ([`Node::without_press_scale`]).
    ///
    /// [`Node::without_press_scale`]: crate::Node::without_press_scale
    pub press_still: bool,
    /// Scale at full hover (1.0 = none).
    pub hover_scale: Option<f32>,
    /// Surface behind the node for hover, focus, pressed row and selected.
    pub surface: Option<Surface>,
    /// Keyboard focus ring.
    pub ring: Option<Ring>,
    /// Tracks the pointer even without a scale or surface (the paging arrows of a row appear while it is on the row).
    pub hoverable: bool,
    /// Drawn only while the pointer is on the nearest node above that tracks it, or only while it is not ([`Node::under_pointer`]).
    ///
    /// [`Node::under_pointer`]: crate::Node::under_pointer
    pub under_pointer: Option<bool>,
    /// Motion of the hover amount (`None` = `feel::hover()`); the row arrows use `feel::arrow()`.
    pub hover_motion: Option<crate::anim::Motion>,
    /// Reported when the pointer enters and leaves.
    pub hover_action: Option<Action>,
    /// Reported once when the pointer has rested on the node for `feel::HOVER_REST_MS`.
    pub rest_action: Option<Action>,
    /// Cursor while the pointer is over the node.
    pub cursor: Option<Cursor>,
    /// Tooltip text, shown after `feel::TOOLTIP_DELAY_MS` of hover.
    pub tooltip: Option<String>,
    /// The tooltip explains what a click does (the Mac's `.help`) instead of naming the button: it also shows on a node
    /// with visible text (see `Node::tooltip`).
    pub explains: bool,
    /// Reported on a secondary (right) click.
    pub secondary: Option<Action>,
    /// A text field: it never shrinks under a click and takes the keyboard when the mouse goes down ([`Node::text_box`]).
    ///
    /// [`Node::text_box`]: crate::Node::text_box
    pub text_box: bool,
    /// Greyed out: dimmed, takes no gestures and no focus.
    pub disabled: bool,
    /// The selected look: the surface stays on (animated with the toggle curve).
    pub selected: bool,
    /// Whether the node is the chosen one for the tones inside it, and the motion of a change (`Node::chosen`).
    pub chosen: Option<(bool, crate::anim::Motion)>,
    /// The change of `chosen` runs from the next frame on, not from the last one (`Node::chosen_from_next_frame`).
    pub chosen_late: bool,
}

impl Interact {
    /// Whether the pointer position matters for this node.
    pub fn tracks_hover(&self) -> bool {
        self.hoverable
            || self.hover_scale.is_some()
            || self.surface.is_some()
            || self.hover_action.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_follows_the_pointer_the_choice_and_the_press() {
        let grey = |v: f32| Color::new(v, v, v, 1.0);
        let t = Tones::new(grey(0.2), grey(1.0))
            .lit(grey(0.4))
            .held(grey(0.3), grey(0.8));
        let near = |c: Color, v: f32| (c.r - v).abs() < 1e-6;
        assert!(near(t.at(0.0, 0.0, 0.0), 0.2));
        assert!(near(t.at(0.5, 0.0, 0.0), 0.3));
        assert!(near(t.at(1.0, 1.0, 0.0), 1.0), "chosen wins over lit");
        assert!(near(t.at(0.0, 0.5, 0.0), 0.6), "half way");
        assert!(near(t.at(1.0, 0.0, 1.0), 0.3));
        assert!(near(t.at(0.0, 1.0, 1.0), 0.8));
        assert_eq!(Tones::veil(grey(1.0)).at(1.0, 1.0, 0.0).a, 0.0);
    }

    /// The colour of the first quad: at once what it is when the page opens, on the way after a change, there in the end.
    #[test]
    fn a_choice_moves_the_colour_instead_of_jumping() {
        use crate::{Cx, Env, Idiom, Node, Ui, feel};
        let env = Env::new(swiftly_layout::Size::new(40.0, 40.0), 1.0, Idiom::Desktop);
        let mut u = Ui::new(
            |on: &bool, _: &Env, _: &Cx| {
                let grey = |v: f32| Color::new(v, v, v, 1.0);
                Node::rect(grey(0.0), 0.0)
                    .toned(Tones::new(grey(0.0), grey(1.0)))
                    .chosen(*on, feel::toggle())
            },
            true,
            env,
            Cx::deterministic(),
        );
        let red = |u: &mut Ui<bool>, t: f64| u.frame(t).quads()[0].color.r;
        assert_eq!(red(&mut u, 0.0), 1.0);
        u.set_parts(false);
        let way = red(&mut u, 50.0);
        assert!(way > 0.05 && way < 0.95, "{way}");
        assert_eq!(red(&mut u, 1000.0), 0.0);
        assert!(!u.needs_frame());
    }

    /// What shows only under the pointer comes and goes with the picture; the tree is not built again.
    #[test]
    fn the_pointer_changes_the_picture_and_not_the_tree() {
        use crate::{Cx, Env, Idiom, Node, Ui};
        use swiftly_layout::Alignment;
        let env = Env::new(swiftly_layout::Size::new(40.0, 40.0), 1.0, Idiom::Desktop);
        let built = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = std::rc::Rc::clone(&built);
        let mut u = Ui::new(
            move |_: &(), _: &Env, _: &Cx| {
                count.set(count.get() + 1);
                let grey = |v: f32| Node::rect(Color::new(v, v, v, 1.0), 0.0);
                Node::zstack(
                    Alignment::CENTER,
                    vec![
                        grey(0.2).under_pointer(false),
                        grey(1.0).under_pointer(true),
                    ],
                )
                .hoverable()
            },
            (),
            env,
            Cx::deterministic(),
        );
        let reds = |u: &mut Ui<()>, t: f64| -> Vec<f32> {
            u.frame(t).quads().iter().map(|q| q.color.r).collect()
        };
        assert_eq!(reds(&mut u, 0.0), [0.2]);
        let before = built.get();
        u.pointer_move(20.0, 20.0, 10.0);
        assert_eq!(reds(&mut u, 100.0).len(), 2, "both on the way");
        assert_eq!(reds(&mut u, 2000.0), [1.0]);
        u.pointer_leave(2010.0);
        reds(&mut u, 2020.0);
        assert_eq!(reds(&mut u, 4000.0), [0.2]);
        assert_eq!(built.get(), before);
    }
}
