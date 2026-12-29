//! **"Support Swiftly" on the desktop**, the shared parts drawn once for Player and Music: the fan of look icons, the hint
//! on the home page, the row in a profile, the wheel to leaf through the looks, their light and the thank-you page. Twin of
//! `SwiftlyDesign/Parts/Support*.swift`. Model-free: pictures and words go in, taps come out under the keys the caller gives.

use swiftly_design::tokens_generated::color as tone;
use swiftly_layout::{Align, Alignment, EdgeInsets, FlexFrame};
use swiftly_motion::catalogue::Id;
use swiftly_render::{Color, ShadowStyle};
use swiftly_text::TextStyle;

use crate::a11y::{A11yNode, Role};
use crate::components::{color, focus_id};
use crate::icons::Icons;
use crate::{Animated, Cx, ImageId, Motion, Node, Paint, PressStyle, corner, feel};

fn ins(top: f32, leading: f32, bottom: f32, trailing: f32) -> EdgeInsets {
    EdgeInsets {
        top,
        leading,
        bottom,
        trailing,
    }
}

fn white(alpha: f32) -> Color {
    Color::new(1.0, 1.0, 1.0, alpha)
}

fn style(size: f32, weight: u16, tracking: f32) -> TextStyle {
    TextStyle::from(swiftly_design::TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    })
    .onest()
}

fn words(
    cx: &Cx,
    s: &str,
    st: &TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
) -> Node {
    Node::text(cx, s, st, color(c), lines, swiftly_text::Align::Start)
}

/// Takes the whole width there is.
fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

// ---- The icon --------------------------------------------------------------------------------------------------------

/// Corner to side of an app icon, as on the home screen.
pub const ICON_CORNER: f32 = 0.235;

/// **An app icon drawn as an icon** (`SwiftlyIconTile`): its corner, its hairline and its shadow, all in the ratio of its
/// size. `light` darkens it (1 as it is), `squeeze` is the share of its width a turned icon still shows.
fn icon_at(picture: &ImageId, size: f32, light: f32, squeeze: f32) -> Node {
    let radius = size * ICON_CORNER;
    let w = size * squeeze;
    Node::fixed(w, size)
        .paint(Paint::Shadow {
            style: ShadowStyle {
                color: Color::new(0.0, 0.0, 0.0, 0.6),
                dx: 0.0,
                dy: size * 0.06,
                blur: size * 0.1,
                spread: 0.0,
            },
            radius,
        })
        .paint(Paint::Image {
            image: *picture,
            tint: Color::new(light, light, light, 1.0),
            radius,
            dither: false,
        })
        .paint(Paint::Stroke {
            color: Color::new(light, light, light, 0.17),
            width: 0.5,
            radius,
        })
        .frame(Some(size), Some(size), Alignment::CENTER)
}

/// [`icon_at`] standing upright and fully lit.
pub fn icon_tile(picture: &ImageId, size: f32) -> Node {
    icon_at(picture, size, 1.0, 1.0)
}

// ---- The fan ---------------------------------------------------------------------------------------------------------

/// Where the fan lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanPlace {
    /// It rises out of the lower edge of the card that clips it. Only in the hint on the home page.
    Edge {
        /// The card is one line across a wide page.
        wide: bool,
        /// The pile has opened.
        dealt: bool,
        /// The pointer is on the card: a little further open.
        open: bool,
    },
    /// Every icon whole, the middle of the fan on the middle of the row. Every row "Support Swiftly".
    Centred,
}

/// How one icon of the fan stands: shares of the icon's size, degrees, scale.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f32,
    y: f32,
    turn: f32,
    scale: f32,
}

impl FanPlace {
    /// The icon's side.
    pub fn icon(self) -> f32 {
        match self {
            FanPlace::Edge { wide: true, .. } => 76.0,
            FanPlace::Edge { .. } => 64.0,
            FanPlace::Centred => 42.0,
        }
    }

    /// The room the fan takes in its card or row.
    pub fn room(self) -> (f32, f32) {
        match self {
            FanPlace::Edge { wide: true, .. } => (220.0, 96.0),
            FanPlace::Edge { .. } => (190.0, 78.0),
            FanPlace::Centred => (122.0, 52.0),
        }
    }

    /// The outer icon on the right, the one inside it, the middle one; the left side mirrors them.
    fn poses(self) -> [Pose; 5] {
        let p = |x, y, turn, scale| Pose { x, y, turn, scale };
        let (outer, inner, middle) = match self {
            FanPlace::Centred => (
                p(0.78, 0.07, 14.0, 0.74),
                p(0.44, 0.02, 7.0, 0.87),
                p(0.0, 0.0, 0.0, 1.0),
            ),
            FanPlace::Edge { dealt: false, .. } => (
                p(0.0, 0.2, 0.0, 0.8),
                p(0.0, 0.2, 0.0, 0.8),
                p(0.0, 0.24, 0.0, 1.0),
            ),
            FanPlace::Edge { open: true, .. } => (
                p(0.76, 0.04, 24.0, 0.8),
                p(0.42, -0.01, 12.0, 0.91),
                p(0.0, -0.04, 0.0, 1.0),
            ),
            FanPlace::Edge { .. } => (
                p(0.68, 0.06, 20.0, 0.78),
                p(0.38, 0.01, 10.0, 0.89),
                p(0.0, 0.0, 0.0, 1.0),
            ),
        };
        let left = |q: Pose| Pose {
            x: -q.x,
            turn: -q.turn,
            ..q
        };
        [left(outer), left(inner), middle, inner, outer]
    }
}

/// How long the pile stands before it opens, in milliseconds: a card has to be seen first (`Support.dealWait`).
pub const DEAL_WAIT_MS: f64 = 240.0;

/// **Five look icons in a fan** (`SwiftlyIconFan`), from left to right; the third is the app's own icon and lies on top.
/// The caller turns `dealt` on [`DEAL_WAIT_MS`] after the card came; under Reduce Motion it is on from the start and `open`
/// stays off.
pub fn icon_fan(icons: &[ImageId], place: FanPlace) -> Node {
    let (size, (w, h)) = (place.icon(), place.room());
    let edge = place != FanPlace::Centred;
    // From the edge the icons turn around a point under the card, in a row around their own middle.
    let (ax, ay) = if edge { (0.5, 1.3) } else { (0.5, 0.5) };
    let motion = if edge {
        Motion::of(Id::SupportDeal)
    } else {
        Motion::Instant
    };
    let poses = place.poses();
    // The far ones first.
    let stack = [0usize, 4, 1, 3, 2]
        .into_iter()
        .filter_map(|i| {
            let (icon, p) = (icons.get(i)?, poses[i]);
            let lower = if edge { h * 0.12 } else { 0.0 };
            Some(
                icon_tile(icon, size)
                    .scaled(p.scale, motion)
                    .scale_about(ax, ay)
                    .turned(p.turn, ax, ay)
                    .offset(p.x * size, p.y * size + lower, motion)
                    .key(format!("fan.{i}").as_str()),
            )
        })
        .collect();
    Node::zstack(Alignment::CENTER, stack)
        .frame(Some(w), Some(h), Alignment::CENTER)
        .a11y_hidden()
}

// ---- The hint --------------------------------------------------------------------------------------------------------

/// The height of the hint across a wide page and stacked in a narrow one.
pub const HINT_WIDE: f32 = 96.0;
/// See [`HINT_WIDE`].
pub const HINT_NARROW: f32 = 146.0;

/// What the hint shows and the keys of its two presses.
pub struct Hint<'a> {
    /// "Swiftly is free".
    pub title: &'a str,
    /// Why this card is here.
    pub text: &'a str,
    /// The word of the button; the whole card is the button.
    pub button: &'a str,
    /// The five icons of the fan.
    pub icons: &'a [ImageId],
    /// The name of the X.
    pub close: &'a str,
    /// The page is wide enough for one line.
    pub wide: bool,
    /// The pile has opened.
    pub dealt: bool,
    /// The pointer is on the card, with motion allowed.
    pub open: bool,
    /// Opens the page.
    pub open_key: &'static str,
    /// Puts the card away.
    pub close_key: &'static str,
    /// Hears the pointer coming and going.
    pub hover_key: &'static str,
}

/// **The support hint on the home page** (`SwiftlySupportHint`): Swiftly is free, supporting it is a choice, and the icons
/// that come with it rise out of the card's lower edge. The whole card opens the page, the X puts it away.
pub fn hint(cx: &Cx, glyphs: &Icons, h: &Hint) -> Node {
    let place = FanPlace::Edge {
        wide: h.wide,
        dealt: h.dealt,
        open: h.open,
    };
    let two = wide(
        Node::vstack(
            Align::Start,
            Some(3.0),
            vec![
                words(
                    cx,
                    h.title,
                    &style(16.0, 600, 0.0),
                    tone::TEXT_PRIMARY,
                    None,
                ),
                words(
                    cx,
                    h.text,
                    &style(14.0, 400, 0.0),
                    tone::TEXT_SECONDARY,
                    None,
                ),
            ],
        ),
        Alignment::LEADING,
    );
    let label = |height: f32, side: f32, radius: f32| {
        words(
            cx,
            h.button,
            &style(14.0, 600, 0.0),
            tone::TEXT_PRIMARY,
            Some(1),
        )
        .fixed_size(true, false)
        .padding(ins(0.0, side, 0.0, side))
        .frame(None, Some(height), Alignment::CENTER)
        .background(Node::rect(white(0.11), radius), Alignment::CENTER)
        .background(
            Node::rect(Color::CLEAR, radius).paint(Paint::FocusFill {
                color: white(0.07),
                radius,
            }),
            Alignment::CENTER,
        )
    };
    let body = if h.wide {
        Node::hstack(
            Align::Center,
            Some(20.0),
            vec![icon_fan(h.icons, place), two, label(36.0, 16.0, 12.0)],
        )
        .padding(ins(0.0, 6.0, 0.0, 14.0 + 36.0 + 20.0))
        .flex_frame(FlexFrame {
            min_h: Some(HINT_WIDE),
            align: Some(Alignment::CENTER),
            ..FlexFrame::default()
        })
    } else {
        wide(
            Node::vstack(
                Align::Start,
                Some(0.0),
                vec![
                    two.padding(ins(0.0, 0.0, 0.0, 26.0)),
                    Node::spacer_min(12.0),
                    label(40.0, 18.0, 14.0),
                ],
            )
            .padding(ins(16.0, 18.0, 16.0, 18.0)),
            Alignment::TOP_LEADING,
        )
        .flex_frame(FlexFrame {
            min_h: Some(HINT_NARROW),
            align: Some(Alignment::TOP_LEADING),
            ..FlexFrame::default()
        })
        .background(icon_fan(h.icons, place), Alignment::BOTTOM_TRAILING)
    };
    let card = wide(body, Alignment::LEADING)
        .background(
            Node::rect(color(tone::SURFACE_GROUP), corner::AREA),
            Alignment::CENTER,
        )
        .clipped_rounded(corner::AREA)
        .overlay(
            Node::rect(Color::CLEAR, corner::AREA).paint(Paint::Stroke {
                color: color(tone::BORDER_HAIRLINE),
                width: 0.5,
                radius: corner::AREA,
            }),
            Alignment::CENTER,
        )
        .on_tap(h.open_key)
        .on_hover(h.hover_key)
        .press_style(PressStyle::Row)
        .focusable(focus_id(h.open_key), None)
        .focus_ring(white(0.9), corner::AREA)
        .a11y(
            A11yNode::new(h.open_key, Role::Button, format!("{}. {}", h.title, h.text))
                .with_hint(h.button),
        );
    let close = glyphs
        .node("xmark", 14.0, true, color(tone::TEXT_TERTIARY))
        .frame(Some(44.0), Some(44.0), Alignment::CENTER)
        .on_tap(h.close_key)
        .hover_surface(white(0.06), 22.0)
        .focusable(focus_id(h.close_key), None)
        .focus_ring(white(0.9), 22.0)
        .a11y_label(Role::Button, h.close)
        .padding(if h.wide {
            ins(26.0, 0.0, 0.0, 10.0)
        } else {
            ins(4.0, 0.0, 0.0, 4.0)
        });
    card.overlay(close, Alignment::TOP_TRAILING)
}

/// **The row "Support Swiftly"** in a profile or a list (`SwiftlySupportRow`): the centred fan, two lines, the way on. The
/// caller gives the card around it and the press. In a narrow column the icons give way before a word breaks.
pub fn support_row(cx: &Cx, glyphs: &Icons, title: &str, text: &str, icons: &[ImageId]) -> Node {
    let two = |lines: usize| {
        Node::vstack(
            Align::Start,
            Some(2.0),
            vec![
                words(
                    cx,
                    title,
                    &style(17.0, 500, 0.0),
                    tone::TEXT_PRIMARY,
                    Some(lines),
                ),
                words(
                    cx,
                    text,
                    &style(13.0, 400, 0.0),
                    tone::TEXT_TERTIARY,
                    Some(lines),
                ),
            ],
        )
    };
    let lead = Node::view_that_fits(
        swiftly_layout::Axes::HORIZONTAL,
        vec![
            Node::hstack(
                Align::Center,
                Some(10.0),
                vec![icon_fan(icons, FanPlace::Centred), two(1)],
            ),
            two(1).padding(ins(0.0, 16.0, 0.0, 0.0)),
            two(3).padding(ins(0.0, 16.0, 0.0, 0.0)),
        ],
    );
    wide(
        Node::hstack(
            Align::Center,
            Some(10.0),
            vec![
                lead,
                Node::spacer_min(0.0),
                glyphs.node("caret-right", 14.0, true, color(tone::TEXT_PRIMARY)),
            ],
        )
        .padding(ins(12.0, 4.0, 12.0, 20.0)),
        Alignment::LEADING,
    )
    .flex_frame(FlexFrame {
        min_h: Some(76.0),
        align: Some(Alignment::CENTER),
        ..FlexFrame::default()
    })
}

// ---- The wheel -------------------------------------------------------------------------------------------------------

/// One look as the page shows it: its icon and the two tones of its light.
#[derive(Clone, Debug, PartialEq)]
pub struct WheelLook {
    /// Its icon.
    pub icon: ImageId,
    /// Its name.
    pub name: String,
    /// The light at the top.
    pub tone: Color,
    /// The second light, from the corner.
    pub tint: Color,
}

/// **Where the wheel stands**, between the icons too (`SwiftlyLookWheelState`): the icons and the light read this one place.
/// The owner calls [`advance`](Self::advance) every frame and hands [`place`](Self::place) and [`spread`](Self::spread) to
/// the view.
pub struct LookWheel {
    place: Animated,
    spread: Animated,
    count: usize,
    grabbed: Option<f64>,
    opens_at: Option<f64>,
    reduce: bool,
}

/// Points a hand travels from one icon to the next at an icon size of 150.
const WHEEL_STEP: f64 = 92.0;
/// How long the pile stands under the arriving window, in milliseconds (`Support.spreadWait`).
const SPREAD_WAIT_MS: f64 = 160.0;

impl LookWheel {
    /// `count` looks with `start` in the middle, on one pile until the page has come.
    pub fn new(count: usize, start: usize, now_ms: f64, reduce: bool) -> LookWheel {
        LookWheel {
            place: Animated::new(start as f64),
            spread: Animated::new(if reduce { 1.0 } else { 0.0 }),
            count: count.max(1),
            grabbed: None,
            opens_at: (!reduce).then_some(now_ms + SPREAD_WAIT_MS),
            reduce,
        }
    }

    fn last(&self) -> f64 {
        (self.count - 1) as f64
    }

    /// Between the icons too; beyond the ends under a hand.
    pub fn place(&self) -> f32 {
        self.place.value() as f32
    }

    /// 0: all icons on one pile. 1: spread.
    pub fn spread(&self) -> f32 {
        self.spread.value() as f32
    }

    /// The look in the middle.
    pub fn chosen(&self) -> usize {
        self.place.value().round().clamp(0.0, self.last()) as usize
    }

    /// Something moves or is about to.
    pub fn is_active(&self) -> bool {
        self.place.is_active() || self.spread.is_active() || self.opens_at.is_some()
    }

    /// Moves time forward.
    pub fn advance(&mut self, now_ms: f64) {
        if self.opens_at.is_some_and(|t| now_ms >= t) {
            self.opens_at = None;
            self.spread
                .set_target(1.0, now_ms, Motion::of(Id::SupportSpread));
        }
        self.place.advance(now_ms);
        self.spread.advance(now_ms);
    }

    /// The hand has moved `dx` points since it took hold, on icons of `size`: they follow one to one.
    pub fn drag(&mut self, dx: f32, size: f32, now_ms: f64) {
        self.place.advance(now_ms);
        let from = *self.grabbed.get_or_insert(self.place.value());
        let to = rubber(from - f64::from(dx) / step(size), self.last());
        self.place.set_target(to, now_ms, Motion::Instant);
    }

    /// Lets go with `vx` points per second: a throw lands on an icon.
    pub fn release(&mut self, vx: f32, size: f32, now_ms: f64) {
        if self.grabbed.take().is_none() {
            return;
        }
        let to = landing(self.place.value(), -f64::from(vx) / step(size), self.last());
        self.settle(to, now_ms);
    }

    /// Brings a look to the middle: a click runs there, a key is there at once.
    pub fn go(&mut self, index: usize, animated: bool, now_ms: f64) {
        self.grabbed = None;
        let to = (index as f64).min(self.last());
        if animated {
            self.settle(to, now_ms);
        } else {
            self.place.set_target(to, now_ms, Motion::Instant);
        }
    }

    /// One look further (`by` 1) or back (-1), as the arrow keys do.
    pub fn step_by(&mut self, by: i32, now_ms: f64) {
        let to = (self.chosen() as i64 + i64::from(by)).clamp(0, self.last() as i64);
        self.go(to as usize, false, now_ms);
    }

    fn settle(&mut self, to: f64, now_ms: f64) {
        let motion = if self.reduce {
            Motion::Instant
        } else {
            Motion::of(Id::SupportWheel)
        };
        self.place.set_target(to, now_ms, motion);
    }
}

fn step(size: f32) -> f64 {
    WHEEL_STEP * f64::from(size) / 150.0
}

/// Beyond the ends the hand pulls against a band.
fn rubber(place: f64, last: f64) -> f64 {
    if place < 0.0 {
        place * 0.35
    } else if place > last {
        last + (place - last) * 0.35
    } else {
        place
    }
}

/// The icon a throw of `velocity` icons per second ends on: at most two further than the hand left it.
fn landing(place: f64, velocity: f64, last: f64) -> f64 {
    (place + (velocity * 0.16).clamp(-2.0, 2.0))
        .round()
        .clamp(0.0, last)
}

/// How one icon stands at the distance `d` from the middle: x, turn about the upright axis in degrees, scale, opacity, light.
fn wheel_pose(d: f32, spread: f32) -> (f32, f32, f32, f32, f32) {
    let a = d.abs();
    let x = d.signum() * (a.min(1.0) * 96.0 + (a - 1.0).max(0.0) * 50.0) * 1.12 * spread;
    let turn = -d.clamp(-1.0, 1.0) * 34.0 * spread;
    let scale = (1.0 - 0.2 * a.min(1.0) - 0.08 * (a - 1.0).max(0.0)).max(0.1);
    let seen = (3.4 - a).clamp(0.0, 1.0);
    let opacity = seen
        * if a < 0.5 {
            1.0
        } else {
            (spread * 2.0).min(1.0)
        };
    (x, turn, scale, opacity, 1.0 - 0.16 * a.min(2.0))
}

/// The height of the wheel around icons of `size`.
pub fn wheel_height(size: f32) -> f32 {
    size * 1.64
}

/// **The looks to leaf through** (`SwiftlyLookWheel`), `width` wide. A press on a side icon reports `<pick><index>`, a drag
/// `pan_key`; `key` is the wheel's own focus. The turned icon stands as its upright picture squeezed by the angle.
pub fn look_wheel(
    looks: &[WheelLook],
    (place, spread): (f32, f32),
    size: f32,
    width: f32,
    label: &str,
    (key, pan_key, pick): (&'static str, &'static str, &str),
) -> Node {
    let ratio = size / 150.0;
    let mut order: Vec<usize> = (0..looks.len()).collect();
    // The far ones first.
    order.sort_by(|a, b| {
        let d = |i: &usize| (*i as f32 - place).abs();
        d(b).total_cmp(&d(a))
    });
    let icons = order
        .into_iter()
        .filter_map(|i| {
            let (x, turn, scale, opacity, light) = wheel_pose(i as f32 - place, spread);
            if opacity <= 0.0 {
                return None;
            }
            let side = size * scale;
            Some(
                icon_at(&looks[i].icon, side, light, turn.to_radians().cos())
                    .opacity(opacity, Motion::Instant)
                    .on_tap_silent(format!("{pick}{i}").as_str())
                    .offset(x * ratio, 0.0, Motion::Instant)
                    .key(format!("wheel.{i}").as_str()),
            )
        })
        .collect();
    let chosen = place
        .round()
        .clamp(0.0, looks.len().saturating_sub(1) as f32) as usize;
    let name = looks.get(chosen).map_or("", |l| l.name.as_str());
    Node::zstack(Alignment::CENTER, icons)
        .frame(Some(width), Some(wheel_height(size)), Alignment::CENTER)
        .on_pan(Some(swiftly_layout::Axis::Horizontal), pan_key)
        .focusable(focus_id(key), None)
        .a11y(A11yNode::new(key, Role::Slider, label).with_value(name))
}

/// **The page's light** (`SwiftlySupportGlow`): each look's own two tones at the top, faded into each other by the wheel's
/// place, gone towards the lower edge. `span`: the share of the width the lights are placed in, from the leading edge; they run
/// out softly beyond it. `ground` is the colour it lies on.
pub fn look_light(
    looks: &[WheelLook],
    place: f32,
    span: f32,
    (w, h): (f32, f32),
    ground: Color,
) -> Node {
    let mut n = Node::fixed(w, h);
    for (i, l) in looks.iter().enumerate() {
        let k = (1.0 - (i as f32 - place).abs()).max(0.0);
        if k <= 0.0 {
            continue;
        }
        for (c, alpha, half, x) in [
            (l.tone, 0.34, [0.62, 1.0], 0.5),
            (l.tint, 0.2, [0.6, 0.9], 1.0),
        ] {
            n = n.paint(Paint::Radial {
                center: [x * span, 0.0],
                radii: [half[0] * span, half[1]],
                stops: LIGHT_STOPS
                    .iter()
                    .map(|(at, share)| (*at, Color::new(c.r, c.g, c.b, alpha * share * k)))
                    .collect(),
            });
        }
    }
    let over = |a: f32| Color::new(ground.r, ground.g, ground.b, a);
    n.paint(Paint::Stops {
        stops: vec![(0.0, over(0.0)), (0.4, over(0.0)), (1.0, over(1.0))],
        vertical: true,
        radius: 0.0,
    })
    .a11y_hidden()
}

/// A light falling off from its middle.
const LIGHT_STOPS: [(f32, f32); 2] = [(0.0, 1.0), (1.0, 0.0)];

// ---- Thank you -------------------------------------------------------------------------------------------------------

/// The others in the order they are drawn, the far ones first, with their angle from the middle: 14 degrees a step. With an
/// odd number of them (Winter) the fuller side stands closer, so both sides reach equally far.
fn arc(count: usize, chosen: usize) -> Vec<(usize, f32)> {
    let others: Vec<usize> = (0..count).filter(|i| *i != chosen).collect();
    let left = others.len() / 2;
    let right = others.len() - left;
    let reach = left.max(1) as f32 * 14.0;
    let mut out: Vec<(usize, f32)> = others
        .into_iter()
        .enumerate()
        .map(|(n, look)| {
            let angle = if n < left {
                -((left - n) as f32) * 14.0
            } else {
                (n - left + 1) as f32 * reach / right as f32
            };
            (look, angle)
        })
        .collect();
    out.sort_by(|(_, a), (_, b)| b.abs().total_cmp(&a.abs()).then(a.total_cmp(b)));
    out
}

/// The height of the icons on the thank-you page of the window.
pub const THANKS_ARC: f32 = 262.0;

/// **All icons opening behind the chosen one** on the thank-you page, `width` wide. `out` once the page has come.
pub fn thanks_arc(looks: &[WheelLook], chosen: usize, out: bool, width: f32) -> Node {
    let motion = Motion::of(Id::SupportThanks);
    let mut stack: Vec<Node> = arc(looks.len(), chosen)
        .into_iter()
        .map(|(look, angle)| {
            icon_tile(&looks[look].icon, 84.0)
                .scaled(if out { 0.86 } else { 0.8 }, motion)
                .scale_about(0.5, 2.4)
                .turned(if out { angle } else { 0.0 }, 0.5, 2.4)
                .key(format!("arc.{look}").as_str())
        })
        .collect();
    if let Some(l) = looks.get(chosen) {
        stack.push(
            icon_tile(&l.icon, 124.0)
                .scaled(if out { 1.0 } else { 0.92 }, motion)
                .offset(0.0, THANKS_ARC * 0.03, motion)
                .key("arc.middle"),
        );
    }
    Node::zstack(Alignment::CENTER, stack)
        .frame(Some(width), Some(THANKS_ARC), Alignment::CENTER)
        .a11y_hidden()
}

/// The offer making room for the thank-you page (`Support.turn`), short under Reduce Motion by the tree itself.
pub fn turn() -> Motion {
    feel::of(Id::SupportTurn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fan_is_a_mirror_around_the_middle_icon() {
        for place in [
            FanPlace::Centred,
            FanPlace::Edge {
                wide: true,
                dealt: true,
                open: false,
            },
            FanPlace::Edge {
                wide: false,
                dealt: true,
                open: true,
            },
        ] {
            let p = place.poses();
            assert_eq!((p[2].x, p[2].turn), (0.0, 0.0));
            for (l, r) in [(0, 4), (1, 3)] {
                assert_eq!((p[l].x, p[l].turn), (-p[r].x, -p[r].turn));
                assert_eq!((p[l].y, p[l].scale), (p[r].y, p[r].scale));
            }
        }
    }

    #[test]
    fn the_wheel_follows_the_hand_catches_a_throw_and_stays_inside() {
        let mut w = LookWheel::new(9, 4, 0.0, true);
        w.drag(-46.0, 150.0, 0.0);
        assert!((w.place() - 4.5).abs() < 1e-6, "one to one: {}", w.place());
        // A throw of five icons a second lands less than one further.
        w.release(-460.0, 150.0, 10.0);
        w.advance(10.0);
        assert_eq!(w.chosen(), 5);
        // Past the end it pulls against a band and comes back.
        w.go(8, false, 20.0);
        w.drag(-92.0, 150.0, 20.0);
        assert!((w.place() - 8.35).abs() < 1e-5);
        w.release(0.0, 150.0, 30.0);
        assert_eq!(w.place(), 8.0);
        w.step_by(1, 40.0);
        assert_eq!(w.chosen(), 8, "no look after the last");
        assert_eq!(landing(4.0, 1000.0, 8.0), 6.0, "at most two further");
    }

    #[test]
    fn the_pile_opens_once_the_window_has_come() {
        let mut w = LookWheel::new(9, 4, 1000.0, false);
        w.advance(1100.0);
        assert_eq!(w.spread(), 0.0);
        assert!(w.is_active(), "it waits to open");
        w.advance(1170.0);
        w.advance(1400.0);
        assert!(w.spread() > 0.3);
        for t in 15..40 {
            w.advance(f64::from(t) * 100.0);
        }
        assert!((w.spread() - 1.0).abs() < 1e-3 && !w.is_active());
    }

    #[test]
    fn the_thanks_open_evenly_to_both_sides() {
        for (count, chosen) in [(9, 0), (9, 4), (9, 8), (10, 0), (10, 4), (10, 8)] {
            let a = arc(count, chosen);
            assert_eq!(a.len(), count - 1);
            assert!(
                a.iter()
                    .all(|(look, angle)| *look != chosen && *angle != 0.0)
            );
            assert!(
                a.windows(2).all(|w| w[0].1.abs() >= w[1].1.abs() - 1e-3),
                "the far ones are drawn first"
            );
            // Both sides reach equally far, also with one more on the right (Winter).
            let least = a.iter().map(|(_, s)| *s).fold(0.0, f32::min);
            let most = a.iter().map(|(_, s)| *s).fold(0.0, f32::max);
            assert!((least + 56.0).abs() < 1e-3 && (most - 56.0).abs() < 1e-3);
        }
    }
}
