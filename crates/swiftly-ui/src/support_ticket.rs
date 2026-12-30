//! **The cinema ticket of the thank-you page**, for Player and Music, twin of `SwiftlyDesign/Parts/SupportTicket.swift`. It
//! flies in and turns, its stub is torn off, a hand-heart sticker lands on its corner. A click turns it into the next look's
//! colour, a pull tilts it. Its sides are drawn once as pictures without a colour; a frame only moves them in depth
//! ([`swiftly_render::DrawList::plane`]) and gives them the look's colour.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

use swiftly_design::tokens_generated::color as tone;
use swiftly_render::{Color, DrawList, Rect, SoftwareRenderer, Sources};
use swiftly_text::{Align, LineHeight, TextStyle};

use crate::a11y::Role;
use crate::icons::rasterize_box;
use crate::support_ticket_hands as noto;
use crate::support_ticket_outlines as outlines;
use crate::{Cx, ImageId, Node, Paint};

/// Whose ticket it is: the wordmark at its top, the sign in its middle and on its back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand {
    /// Swiftly Player.
    Player,
    /// Swiftly Music.
    Music,
}

/// What stands on the ticket.
#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    /// Whose it is.
    pub brand: Brand,
    /// The profile's name, or the word that stands there without one ("Danke").
    pub name: String,
    /// The kind bought; `None` for a tip or when it is not known: the stub then has the date alone.
    pub plan: Option<String>,
    /// The day, as the device writes it ([`date`]).
    pub date: String,
}

impl Ticket {
    /// What a screen reader says for the whole ticket.
    pub fn spoken(&self) -> String {
        let brand = match self.brand {
            Brand::Player => "Swiftly Player",
            Brand::Music => swiftly_l10n::tr("Swiftly Music"),
        };
        let mut all = vec![brand, &self.name];
        all.extend(self.plan.as_deref());
        all.push(&self.date);
        all.join(", ")
    }
}

/// A day in the short notation of the device (`Date.formatted(date: .numeric)`).
pub fn date((year, month, day): (i32, u32, u32)) -> String {
    let l = swiftly_l10n::current_locale();
    match (l.language(), l.region()) {
        ("en", None | Some("US")) => format!("{month}/{day}/{year}"),
        ("en", _) => format!("{day:02}/{month:02}/{year}"),
        ("de", _) => format!("{day}.{month}.{year}"),
        _ => format!("{day:02}.{month:02}.{year}"),
    }
}

// ---- Measures and moments --------------------------------------------------------------------------------------------

/// The design's numbers (`SwiftlyTicketMetric`).
const WIDTH: f32 = 280.0;
/// The part that stays, and the stub below the perforation.
const MAIN: f32 = 360.0;
const STUB: f32 = 84.0;
const HEIGHT: f32 = MAIN + STUB;
const CORNER: f32 = 28.0;
const NOTCH: f32 = 11.0;
const HOLES: usize = 17;
const HOLE: f32 = 3.1;
const DEPTH: f64 = 1100.0;
const STICKER: f32 = 108.0;
/// The width of the hands inside the sticker. They are wider than high, so more than the 74 of Apple's squarer ones.
const HANDS: f32 = 74.0;
/// The clear rim around every picture: its smooth edge when it is turned.
const RIM: f32 = 3.0;
/// The most pixels a point gets in the pictures: what the rows kept for them hold ([`crate::cx::TICKET_ROWS`]).
const SHARPEST: f32 = 3.0;

const NAME_SIZES: [f32; 6] = [36.0, 32.0, 28.0, 24.0, 20.0, 17.0];
const NAME_WIDTH: f32 = 232.0;
/// The title and the text beside the ticket.
pub const TITLE: (f32, u16, f32) = (36.0, 700, -1.0);
/// See [`TITLE`].
pub const TEXT: (f32, u16, f32) = (16.0, 400, 0.0);

/// The clock (`SwiftlyTicketTime`), in seconds from the page's opening.
const FLY: f64 = 1.15;
const TEAR: f64 = 1.45;
const PULL: f64 = 0.38;
const PART: f64 = 0.36;
const STICK: f64 = 2.25;
const WORDS: f64 = 2.35;
const BUTTONS: f64 = 2.55;
/// From here on a click turns the ticket.
const READY: f64 = 2.8;
const TURN: f64 = 0.85;
/// The share of a turn, eased, at which the ticket stands on its edge and takes the next colour.
const EDGE: f64 = 0.25;
/// Finished and at rest (Reduce Motion).
const REST: f64 = 9.0;

fn clamp(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}
fn out(v: f64) -> f64 {
    1.0 - (1.0 - clamp(v)).powi(4)
}
fn in_out(v: f64) -> f64 {
    let v = clamp(v);
    if v < 0.5 {
        4.0 * v * v * v
    } else {
        1.0 - (-2.0 * v + 2.0).powi(3) / 2.0
    }
}
/// 0 to 1 with a small overshoot, `q` seconds after the start.
fn settle(q: f64, f: f64, d: f64) -> f64 {
    if q < 0.0 {
        0.0
    } else {
        1.0 - (-q * d).exp() * ((q * f).cos() + d / f * (q * f).sin())
    }
}

/// How large the ticket stands in a room of this height.
fn fit(room: f32) -> f32 {
    ((room - 104.0) / MAIN).clamp(0.3, 1.12)
}

type Matrix = [[f64; 3]; 3];

fn times(a: Matrix, b: Matrix) -> Matrix {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

/// A scale, a turn (degrees, clockwise) about `(px, py)` and a move, in this order.
fn placed(sx: f64, sy: f64, degrees: f64, (px, py): (f64, f64), (dx, dy): (f64, f64)) -> Matrix {
    let (n, c) = degrees.to_radians().sin_cos();
    [
        [sx * c, -sy * n, px + dx - sx * c * px + sy * n * py],
        [sx * n, sy * c, py + dy - sx * n * px - sy * c * py],
        [0.0, 0.0, 1.0],
    ]
}

/// How ticket, stub and sticker stand at one moment (`SwiftlyTicketPose`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// Degrees; the third one lies in the ticket's plane.
    x: f64,
    y: f64,
    z: f64,
    lift: f64,
    scale: f64,
    stub: (f64, f64),
    stub_turn: f64,
    stub_gone: bool,
    sticker: f64,
    sticker_turn: f64,
    sticker_scale: f64,
    sheen: f64,
}

impl Pose {
    /// `turn`: 0 to 1 through a turn begun by a click, eased, `way` its direction. `pull`: how far the hand tilts it, up and
    /// down first, then across.
    fn at(t: f64, room: f32, turn: f64, way: f64, pull: (f64, f64), sways: bool) -> Pose {
        // 1: it flies up from below, turning from its back to its front.
        let away = 1.0 - out(t / FLY);
        // 2: somebody tears the stub, a pull from left to right, then it drops; the ticket settles larger.
        let p = in_out((t - TEAR) / PULL);
        let q = t - TEAR - PART;
        let fall = q.max(0.0);
        let settled = settle(q, 15.0, 8.0);
        // 3: the sticker is slapped on and the ticket gives way under it.
        let k = t - STICK;
        let on = clamp(k / 0.11);
        let hit = if k > 0.1 {
            (-(k - 0.1) * 7.0).exp() * ((k - 0.1) * 22.0).sin()
        } else {
            0.0
        };
        let sway = if sways { clamp((t - 3.0) / 1.5) } else { 0.0 };
        let y = -540.0 * away
            + way * 360.0 * turn
            + pull.1 * 30.0
            + sway * 4.5 * (t * 0.9).sin()
            + hit * 9.0;
        Pose {
            x: 16.0 * away - pull.0 * 24.0 + sway * 2.6 * (t * 0.7 + 1.0).sin() - hit * 11.0,
            y,
            z: -3.5 * settled - 14.0 * away - 1.2 * p * (1.0 - settled),
            lift: away * (f64::from(room) * 0.5 + 480.0) + 42.0 * settled + 12.0,
            scale: f64::from(fit(room))
                * (0.83 + 0.17 * settled)
                * (1.0 + 0.05 * (PI * clamp(turn)).sin()),
            stub: (fall * 40.0, p * 7.0 + fall * 60.0 + 1500.0 * fall * fall),
            stub_turn: -p * 9.0 - fall * 95.0,
            stub_gone: fall > 1.0,
            sticker: on,
            sticker_turn: 14.0 - 10.0 * (1.0 - on),
            sticker_scale: 1.9 - 0.9 * on + hit * 0.05,
            sheen: ((y % 360.0 + 540.0) % 360.0 - 180.0) * 3.2 + pull.0 * 60.0 - 30.0
                + away * 300.0,
        }
    }

    /// From the ticket's own points (0, 0 its upper left corner) to points of the room, whose middle is at `(cx, cy)`; `unit`:
    /// points of the screen for one of the design's.
    fn projection(&self, unit: f64, (cx, cy): (f64, f64)) -> Matrix {
        let (sa, ca) = self.x.to_radians().sin_cos();
        let (sb, cb) = self.y.to_radians().sin_cos();
        let (sc, cc) = self.z.to_radians().sin_cos();
        // Where one point to the right (u) and one down (v) go: turned in the plane, about the upright, about the level axis.
        let u = (cc * cb, sc * ca + cc * sb * sa, sc * sa - cc * sb * ca);
        let v = (-sc * cb, cc * ca - sc * sb * sa, cc * sa + sc * sb * ca);
        let size = unit * self.scale;
        let from_middle = [
            [1.0, 0.0, f64::from(-WIDTH / 2.0)],
            [0.0, 1.0, f64::from(-HEIGHT / 2.0)],
            [0.0, 0.0, 1.0],
        ];
        let turned = [
            [size * u.0, size * v.0, 0.0],
            [size * u.1, size * v.1, unit * self.lift],
            [-u.2 / DEPTH, -v.2 / DEPTH, 1.0],
        ];
        let there = [[1.0, 0.0, cx], [0.0, 1.0, cy], [0.0, 0.0, 1.0]];
        times(there, times(turned, from_middle))
    }
}

/// The front is towards the viewer (what `m` shows is not mirrored).
fn shows_front(m: &Matrix) -> bool {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
        > 0.0
}

// ---- Outlines --------------------------------------------------------------------------------------------------------

fn step() -> f32 {
    (WIDTH - 2.0 * NOTCH) / HOLES as f32
}

/// The part that stays: round at the top, half holes along its lower edge.
fn main_shape() -> String {
    let (w, h, c, n) = (WIDTH, MAIN, CORNER, NOTCH);
    let mut d = format!(
        "M{c} 0 L{} 0 A{c} {c} 0 0 1 {w} {c} L{w} {} A{n} {n} 0 0 0 {} {h}",
        w - c,
        h - n,
        w - n
    );
    for i in 0..HOLES {
        let x = w - n - step() * (i as f32 + 0.5);
        d += &format!(" L{} {h} A{HOLE} {HOLE} 0 0 0 {} {h}", x + HOLE, x - HOLE);
    }
    d + &format!(
        " L{n} {h} A{n} {n} 0 0 0 0 {} L0 {c} A{c} {c} 0 0 1 {c} 0 Z",
        h - n
    )
}

fn stub_shape() -> String {
    let (w, h, c, n) = (WIDTH, STUB, CORNER, NOTCH);
    let mut d = format!("M{n} 0");
    for i in 0..HOLES {
        let x = n + step() * (i as f32 + 0.5);
        d += &format!(" L{} 0 A{HOLE} {HOLE} 0 0 0 {} 0", x - HOLE, x + HOLE);
    }
    d + &format!(
        " L{} 0 A{n} {n} 0 0 0 {w} {n} L{w} {} A{c} {c} 0 0 1 {} {h} L{c} {h} A{c} {c} 0 0 1 0 {} L0 {n} A{n} {n} 0 0 0 {n} 0 Z",
        w - n,
        h - c,
        w - c,
        h - c
    )
}

/// An outline of absolute M, L, Q, C and Z, scaled by `k` and then moved to `(x, y)`.
fn moved(d: &str, k: f32, x: f32, y: f32) -> String {
    let mut out = String::with_capacity(d.len());
    let (mut number, mut across) = (String::new(), true);
    let mut put = |number: &mut String, out: &mut String| {
        if let Ok(v) = number.parse::<f32>() {
            out.push_str(&format!("{} ", v * k + if across { x } else { y }));
            across = !across;
        }
        number.clear();
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() || c == ' ' {
            put(&mut number, &mut out);
            if c != ' ' {
                out.push(c);
            }
        } else {
            number.push(c);
        }
    }
    put(&mut number, &mut out);
    out
}

/// The brand's sign, `k` of its icon's size, its middle at `(x, y)`.
fn sign(brand: Brand, k: f32, x: f32, y: f32) -> String {
    if brand == Brand::Player {
        return moved(outlines::PLAY, k, x - 538.5 * k, y - 507.0 * k);
    }
    // Three bars with round ends 128 wide: left edge, top, height.
    [
        (271.36_f32, 424.96_f32, 174.08_f32),
        (448.0, 266.24, 491.52),
        (624.64, 353.28, 317.44),
    ]
    .map(|(l, t, h)| {
        let (l, t) = (x + (l - 512.0) * k, y + (t - 512.0) * k);
        let (r, h) = (64.0 * k, h * k);
        format!(
            "M{l} {} A{r} {r} 0 0 1 {} {} L{} {} A{r} {r} 0 0 1 {l} {} Z",
            t + r,
            l + 2.0 * r,
            t + r,
            l + 2.0 * r,
            t + h - r,
            t + h - r
        )
    })
    .join(" ")
}

/// Everything printed on the front except the name.
fn front_print(brand: Brand) -> String {
    let mark = 112.0 / 298.44_f32;
    let (words, size, at, middle) = match brand {
        Brand::Player => (
            outlines::PLAYER,
            0.15193 * 1.14,
            (49.185_f32, 49.136_f32),
            147.0,
        ),
        Brand::Music => (outlines::MUSIC, 0.1709_f32, (50.0, 50.0), 140.0),
    };
    [
        sign(brand, size * mark, 22.0 + at.0 * mark, 22.0 + at.1 * mark),
        moved(words, mark, 22.0 + 116.0 * mark, 22.0),
        sign(brand, 0.335, middle, 176.0),
    ]
    .join(" ")
}

/// The small signs on the back, every second row moved by half a step.
fn back_print(brand: Brand) -> String {
    let mut all = Vec::new();
    for row in 0..9 {
        for column in 0..7 {
            let (x, y) = (
                (column * 44 + row % 2 * 22 + 4) as f32,
                (row * 44 + 4) as f32,
            );
            all.push(sign(brand, 0.045, x, y));
        }
    }
    all.join(" ")
}

// ---- The pictures ----------------------------------------------------------------------------------------------------

/// A picture and the part of the ticket's plane it covers, its clear rim included.
#[derive(Clone, Copy, Debug)]
struct Side {
    image: ImageId,
    /// Left, top, width, height in the design's points.
    at: [f64; 4],
}

/// The sides, white or in the ink's colour with the picture in their alpha: the look's colour comes when they are drawn.
#[derive(Clone, Copy, Debug)]
struct Sides {
    card: Side,
    front: Side,
    back: Side,
    stub: Side,
    stub_print: Side,
    sticker: Side,
}

/// Where the pictures stand in the rows kept for them: the three of the card side by side, the small ones in a column.
#[derive(Clone, Copy)]
enum Place {
    /// The card, its front and its back.
    Main(u32),
    /// The stub and its print.
    Stub(u32),
    Sticker,
}

impl Place {
    fn at(self, k: f32) -> (u32, u32) {
        let framed = |w: f32, h: f32| {
            let (w, h) = Canvas::new(w, h, k).px;
            (w as u32 + 2, h as u32 + 2)
        };
        let (wide, low) = (framed(WIDTH, MAIN).0, framed(WIDTH, STUB).1);
        match self {
            Place::Main(i) => (wide * i, 0),
            Place::Stub(i) => (wide * 3, low * i),
            Place::Sticker => (wide * 3, low * 2),
        }
    }
}

/// The pixels of a side of `w` x `h` points at `k` pixels a point, with the rim.
struct Canvas {
    k: f32,
    px: (usize, usize),
}

impl Canvas {
    fn new(w: f32, h: f32, k: f32) -> Canvas {
        let px = |v: f32| ((v + 2.0 * RIM) * k).ceil().max(1.0) as usize;
        Canvas {
            k,
            px: (px(w), px(h)),
        }
    }

    fn view(&self) -> [f32; 4] {
        [
            -RIM,
            -RIM,
            self.px.0 as f32 / self.k,
            self.px.1 as f32 / self.k,
        ]
    }

    /// How much of every pixel an outline covers.
    fn outline(&self, d: &str) -> Vec<f32> {
        let rgba = rasterize_box(d, self.px.0, self.px.1, self.view());
        rgba.as_chunks::<4>()
            .0
            .iter()
            .map(|p| f32::from(p[3]) / 255.0)
            .collect()
    }

    /// How much of every pixel what `draw` writes covers.
    fn text(
        &self,
        cx: &Cx,
        draw: impl FnOnce(&mut swiftly_text::GlyphAtlas, &mut DrawList),
    ) -> Vec<f32> {
        let mut list = DrawList::new(self.px.0 as f32 / self.k, self.px.1 as f32 / self.k, self.k);
        let mut text = cx.text.borrow_mut();
        draw(&mut text.atlas, &mut list);
        let src = Sources {
            glyphs: Some(&text.atlas),
            images: None,
        };
        let img = SoftwareRenderer::render(&list, Color::WHITE, &src);
        (0..self.px.0 * self.px.1)
            .map(|i| 1.0 - f32::from(img.pixel(i % self.px.0, i / self.px.0)[0]) / 255.0)
            .collect()
    }

    /// Puts a picture in one colour on the page.
    fn side(
        &self,
        cx: &Cx,
        place: Place,
        color: [f32; 3],
        alpha: impl Fn(usize) -> f32,
    ) -> Option<Side> {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let rgb = color.map(byte);
        let mut rgba = Vec::with_capacity(self.px.0 * self.px.1 * 4);
        for i in 0..self.px.0 * self.px.1 {
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], byte(alpha(i))]);
        }
        self.put(cx, place, &rgba)
    }

    /// In the rows kept for the ticket, over the pictures of the size before; in a page without them (tests) like any other.
    fn put(&self, cx: &Cx, place: Place, rgba: &[u8]) -> Option<Side> {
        let size = (self.px.0 as u32, self.px.1 as u32);
        let mut images = cx.images.borrow_mut();
        let image = if images.has_ticket_room() {
            images.put_ticket(place.at(self.k), size, rgba)?
        } else {
            images.add(size.0, size.1, rgba)?
        };
        Some(Side {
            image,
            at: self.view().map(f64::from),
        })
    }

    /// The point in the middle of a pixel.
    fn point(&self, i: usize) -> (f32, f32) {
        let (x, y) = (i % self.px.0, i / self.px.0);
        (
            (x as f32 + 0.5) / self.k - RIM,
            (y as f32 + 0.5) / self.k - RIM,
        )
    }
}

fn onest(size: f32, weight: u16, tracking: f32) -> TextStyle {
    TextStyle::from(swiftly_design::TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    })
    .onest()
}

/// The name's size and lines: smaller until it fits, in one line or, small enough to stay clear of the sign, in the two most
/// even ones; at the end it is cut.
fn name_lines(name: &str, mut wide: impl FnMut(&str, f32) -> f32) -> (f32, Vec<String>) {
    let words: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
    let halves = (1..words.len())
        .map(|i| vec![words[..i].join(" "), words[i..].join(" ")])
        .min_by_key(|l| l.iter().map(|w| w.chars().count()).max());
    for (i, size) in NAME_SIZES.into_iter().enumerate() {
        if wide(name, size) <= NAME_WIDTH {
            return (size, vec![name.to_owned()]);
        }
        if let Some(two) = halves.as_ref().filter(|_| i >= 3)
            && two.iter().all(|l| wide(l, size) <= NAME_WIDTH)
        {
            return (size, two.clone());
        }
    }
    (NAME_SIZES[NAME_SIZES.len() - 1], vec![name.to_owned()])
}

const INK: Color = Color::new(0.0, 0.0, 0.0, 1.0);

fn sides(cx: &Cx, ticket: &Ticket, k: f32) -> Option<Sides> {
    let ink = [
        tone::SURFACE_BASE.r,
        tone::SURFACE_BASE.g,
        tone::SURFACE_BASE.b,
    ];
    let main = Canvas::new(WIDTH, MAIN, k);
    let shape = main.outline(&main_shape());
    let print = main.outline(&front_print(ticket.brand));
    let name_style = |size: f32| {
        let mut s = onest(size, 700, -1.2 * size / 36.0);
        s.line_height = LineHeight::Points(38.0 * size / 36.0);
        s
    };
    let layout = |text: &str, style: &TextStyle, width: Option<f32>| {
        cx.text
            .borrow_mut()
            .layout(text, style, width, Some(1), Align::Start)
    };
    let (size, lines) = name_lines(&ticket.name, |s, size| {
        layout(s, &name_style(size), None).width()
    });
    let high = 38.0 * size / 36.0;
    let written: Vec<_> = lines
        .iter()
        .map(|l| layout(l, &name_style(size), Some(NAME_WIDTH + 0.5)))
        .collect();
    let name = main.text(cx, |atlas, list| {
        let top = 336.0 - high * written.len() as f32;
        for (i, l) in written.iter().enumerate() {
            atlas.draw(l, list, RIM + 24.0, RIM + top + high * i as f32, INK);
        }
    });
    let card = main.side(cx, Place::Main(0), [1.0; 3], |i| shape[i])?;
    let front = main.side(cx, Place::Main(1), ink, |i| {
        // The card grows darker towards its lower edge.
        let (x, y) = main.point(i);
        let t = ((x * 0.35 * WIDTH + y * MAIN) / ((0.35 * WIDTH).powi(2) + MAIN * MAIN))
            .clamp(0.0, 1.0);
        let shade = shape[i] * 0.13 * t;
        1.0 - (1.0 - shade) * (1.0 - print[i]) * (1.0 - name[i])
    })?;
    let signs = main.outline(&back_print(ticket.brand));
    let back = main.side(cx, Place::Main(2), ink, |i| shape[i].min(signs[i]) * 0.16)?;

    let low = Canvas::new(WIDTH, STUB, k);
    let shape = low.outline(&stub_shape());
    // Both words at one size, smaller when they would touch.
    let room = WIDTH - 48.0;
    let style = |size: f32| onest(size, 600, 0.0);
    let needs = |size: f32| {
        let plan = ticket.plan.as_ref();
        layout(&ticket.date, &style(size), None).width()
            + plan.map_or(0.0, |p| layout(p, &style(size), None).width() + 8.0)
    };
    let size = 15.0 * (room / needs(15.0)).clamp(0.7, 1.0);
    let day = layout(&ticket.date, &style(size), None);
    let plan = ticket.plan.as_ref().map(|p| {
        let left = (room - day.width() - 8.0).max(1.0);
        layout(p, &style(size), Some(left))
    });
    let words = low.text(cx, |atlas, list| {
        let top = |h: f32| RIM + (STUB - h) / 2.0;
        if let Some(p) = &plan {
            atlas.draw(p, list, RIM + 24.0, top(p.height()), INK);
        }
        let x = RIM + WIDTH - 24.0 - day.width();
        atlas.draw(&day, list, x, top(day.height()), INK);
    });
    Some(Sides {
        card,
        front,
        back,
        stub: low.side(cx, Place::Stub(0), [1.0; 3], |i| shape[i])?,
        stub_print: low.side(cx, Place::Stub(1), ink, |i| {
            1.0 - (1.0 - 0.13 * shape[i]) * (1.0 - words[i])
        })?,
        sticker: sticker(cx, k)?,
    })
}

/// The hand heart in the middle of a square of `side` pixels, premultiplied. It comes with the app and never from the system's
/// font: it is there everywhere and looks the same everywhere.
fn hands(side: usize, k: f32) -> Vec<[f32; 4]> {
    let [left, top, right, bottom] = noto::BOUNDS;
    let wide = side as f32 * (right - left) / (HANDS * k);
    let view = [
        (left + right - wide) / 2.0,
        (top + bottom - wide) / 2.0,
        wide,
        wide,
    ];
    let cover = |d: &str| rasterize_box(d, side, side, view);
    let shape = cover(noto::SHAPE);
    // The mirrored halves turn the other way round: each on its own, the denser one counts.
    let dense = |paths: &[&str]| -> Vec<f32> {
        let mut most = vec![0.0_f32; side * side];
        for d in paths {
            for (m, p) in most.iter_mut().zip(cover(d).as_chunks::<4>().0) {
                *m = m.max(f32::from(p[3]) / 255.0);
            }
        }
        most
    };
    let (shade, lines) = (dense(&noto::SHADE), dense(&noto::LINES));
    let rgb = |r: u8, g: u8, b: u8| [r, g, b].map(|v| f32::from(v) / 255.0);
    let (skin, dark, line) = (
        rgb(0xff, 0xca, 0x28),
        rgb(0xfa, 0xa7, 0x00),
        rgb(0xb5, 0x5e, 0x19),
    );
    (0..side * side)
        .map(|i| {
            let a = f32::from(shape[i * 4 + 3]) / 255.0;
            let of = |c: usize| {
                let v = skin[c] + (dark[c] - skin[c]) * shade[i];
                (v + (line[c] - v) * lines[i]) * a
            };
            [of(0), of(1), of(2), a]
        })
        .collect()
}

/// The hand heart as a sticker: a white rim around the emoji, a small shadow under it.
fn sticker(cx: &Cx, k: f32) -> Option<Side> {
    let board = Canvas::new(STICKER, STICKER, k);
    let side = board.px.0;
    let emoji = hands(side, k);
    let at = |x: i32, y: i32| -> [f32; 4] {
        let inside = (0..side as i32).contains(&x) && (0..side as i32).contains(&y);
        if inside {
            emoji[y as usize * side + x as usize]
        } else {
            [0.0; 4]
        }
    };
    let rim = (2.6 * k).round().max(1.0) as i32;
    let n = side as i32;
    // A round brush along the outline: the rim is as wide everywhere and smooth around the thin wrists.
    let brush: Vec<(i32, i32)> = (-rim..=rim)
        .flat_map(|dy| (-rim..=rim).map(move |dx| (dx, dy)))
        .filter(|(dx, dy)| dx * dx + dy * dy <= rim * rim + rim)
        .collect();
    let mut cut = vec![0.0_f32; side * side];
    for (i, c) in cut.iter_mut().enumerate() {
        let (x, y) = (i as i32 % n, i as i32 / n);
        for (dx, dy) in &brush {
            *c = c.max(at(x + dx, y + dy)[3]);
            if *c >= 1.0 {
                break;
            }
        }
    }
    let shadow = blurred(&cut, side, 1.75 * k);
    let down = (5.0 * k).round() as i32;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for (i, &cut) in cut.iter().enumerate() {
        let (x, y) = (i as i32 % n, i as i32 / n);
        let [r, g, b, solid] = at(x, y);
        let dark = if y >= down {
            shadow[(y - down) as usize * side + x as usize] * 0.31
        } else {
            0.0
        };
        // Emoji over white over the shadow, all premultiplied; then the straight colour the page holds.
        let white = cut * (1.0 - solid);
        let a = solid + white + dark * (1.0 - cut.max(solid));
        for v in [r, g, b] {
            let v = if a > 0.0 { (v + white) / a } else { 0.0 };
            rgba.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        rgba.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    board.put(cx, Place::Sticker, &rgba)
}

/// A gaussian blur of a square of `side`, both ways one after the other.
fn blurred(of: &[f32], side: usize, sigma: f32) -> Vec<f32> {
    let reach = (sigma * 3.0).ceil() as i32;
    let bell: Vec<f32> = (-reach..=reach)
        .map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let whole: f32 = bell.iter().sum();
    let pass = |of: &[f32], along: usize| -> Vec<f32> {
        let n = side as i32;
        (0..side * side)
            .map(|i| {
                let place = if along == 1 { i % side } else { i / side } as i32;
                let sum: f32 = (-reach..=reach)
                    .zip(&bell)
                    .filter(|(d, _)| (0..n).contains(&(place + d)))
                    .map(|(d, b)| of[(i as i32 + d * along as i32) as usize] * b)
                    .sum();
                sum / whole
            })
            .collect()
    };
    pass(&pass(of, 1), side)
}

// ---- The ticket in its room ------------------------------------------------------------------------------------------

/// What the hand does to the ticket: it follows on a spring (stiffness 190, damping 17).
#[derive(Clone, Copy, Debug, Default)]
struct Pull {
    now: (f64, f64),
    goal: (f64, f64),
    speed: (f64, f64),
    /// When the hand took hold, while it does.
    since: Option<f64>,
}

impl Pull {
    fn step(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.033);
        self.speed.0 += ((self.goal.0 - self.now.0) * 190.0 - self.speed.0 * 17.0) * dt;
        self.speed.1 += ((self.goal.1 - self.now.1) * 190.0 - self.speed.1 * 17.0) * dt;
        self.now.0 += self.speed.0 * dt;
        self.now.1 += self.speed.1 * dt;
    }
}

/// **The ticket in its room**, with the clock of the whole page. The app moves the clock ([`Stage::advance`]) before every
/// frame; the drawing itself needs no new tree.
#[derive(Debug)]
pub struct Stage {
    ticket: Ticket,
    /// The accents of the looks a turn goes through.
    colors: Vec<Color>,
    look: Cell<usize>,
    reduce: bool,
    /// Seconds since the page came, and of the last turn: when, and to which side.
    now: Cell<f64>,
    began: Cell<Option<f64>>,
    turned: Cell<Option<(f64, f64)>>,
    pull: Cell<Pull>,
    /// The pictures and the size they were made for.
    sides: RefCell<Option<(f32, Option<Sides>)>>,
}

impl Stage {
    /// `chosen`: the look the ticket starts in.
    pub fn new(ticket: Ticket, colors: Vec<Color>, chosen: usize, reduce: bool) -> Stage {
        Stage {
            ticket,
            colors,
            look: Cell::new(chosen),
            reduce,
            now: Cell::new(0.0),
            began: Cell::new(None),
            turned: Cell::new(None),
            pull: Cell::default(),
            sides: RefCell::new(None),
        }
    }

    /// Moves the clock to `now` (milliseconds). It starts with the first frame that has the pictures, so making them takes
    /// nothing from the flight.
    pub fn advance(&self, now: f64) {
        if self.sides.borrow().is_none() {
            return;
        }
        let began = self.began.get().unwrap_or(now);
        self.began.set(Some(began));
        let t = (now - began) / 1000.0;
        let mut pull = self.pull.get();
        pull.step(t - self.now.get());
        self.pull.set(pull);
        self.now.set(t);
    }

    /// The moment the page shows.
    fn moment(&self) -> f64 {
        if self.reduce { REST } else { self.now.get() }
    }

    /// One look further, turning to the side of `way`; not before the ticket stands, and one turn after the other.
    pub fn turn(&self, way: f64) {
        let now = self.now.get();
        let ready = now >= if self.reduce { 0.6 } else { READY };
        let still = self.turned.get().is_none_or(|(at, _)| now - at > TURN);
        if ready && still && !self.colors.is_empty() {
            self.turned.set(Some((now, way)));
            self.look.set(self.look.get() + 1);
        }
    }

    /// The hand is `(dx, dy)` points from where it took hold.
    pub fn drag(&self, dx: f32, dy: f32) {
        let mut pull = self.pull.get();
        pull.since.get_or_insert(self.now.get());
        if !self.reduce {
            let tilt = |v: f32, most: f64| (f64::from(v) / 110.0).clamp(-most, most);
            pull.goal = (tilt(dy, 1.1), tilt(dx, 1.3));
        }
        self.pull.set(pull);
    }

    /// The hand lets go: a quick pull to the side turns the ticket, a long one only lets it swing back.
    pub fn release(&self, dx: f32) {
        let mut pull = self.pull.get();
        let quick = pull.since.is_some_and(|s| self.now.get() - s < 0.35);
        pull.since = None;
        pull.goal = (0.0, 0.0);
        self.pull.set(pull);
        if quick && dx.abs() > 50.0 {
            self.turn(if dx < 0.0 { -1.0 } else { 1.0 });
        }
    }

    fn color(&self, look: usize) -> Color {
        let n = self.colors.len().max(1);
        self.colors.get(look % n).copied().unwrap_or(Color::WHITE)
    }

    /// The page's light: it takes the ticket's next colour as the ticket stands on its edge.
    pub fn light(&self) -> Color {
        let to = self.color(self.look.get());
        let Some((at, _)) = self.turned.get() else {
            return to;
        };
        let delay = if self.reduce { 0.0 } else { 0.34 };
        let v = clamp((self.now.get() - at - delay) / 0.3) as f32;
        let k = v * v * (3.0 - 2.0 * v);
        let from = self.color(self.look.get() + self.colors.len().max(1) - 1);
        let mix = |a: f32, b: f32| a * (1.0 - k) + b * k;
        Color::new(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b), 1.0)
    }

    /// How far the words and the buttons have come, 0 to 1. The colour of the light, the words and the buttons are what a page
    /// rebuilds for; the ticket itself only needs frames.
    pub fn arrival(&self) -> (f32, f32) {
        let there = |after: f64| out((self.moment() - after) / 0.6) as f32;
        (there(WORDS), there(BUTTONS))
    }

    /// Whether it has something to move: always, it sways, except under Reduce Motion once a turn is over.
    pub fn is_active(&self) -> bool {
        let turning = |(at, _)| self.now.get() - at < TURN;
        !self.reduce || self.now.get() < 0.7 || self.turned.get().is_some_and(turning)
    }

    fn prepare(&self, cx: &Cx, k: f32) {
        // A quarter of a pixel in the size changes nothing to see; a dragged window makes no new pictures every frame.
        let k = ((k * 4.0).ceil() / 4.0).min(SHARPEST);
        let mut sides_of = self.sides.borrow_mut();
        if sides_of.as_ref().is_none_or(|(at, _)| *at != k) {
            *sides_of = Some((k, sides(cx, &self.ticket, k)));
        }
    }

    fn draw(&self, list: &mut DrawList, r: Rect, unit: f32) {
        let sides = self.sides.borrow();
        let Some((_, Some(s))) = &*sides else { return };
        let (t, room) = (self.moment(), r.h / unit);
        let turned = self.turned.get().filter(|_| !self.reduce);
        let share = turned.map_or(0.0, |(at, _)| in_out((self.now.get() - at) / TURN));
        let pose = Pose::at(
            t,
            room,
            if share < 1.0 { share } else { 0.0 },
            turned.map_or(1.0, |(_, way)| way),
            self.pull.get().now,
            !self.reduce,
        );
        let middle = (f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0));
        let m = pose.projection(f64::from(unit), middle);
        let front = shows_front(&m);
        // Before the ticket stands on its edge it still has the colour it had.
        let before = turned.is_some() && share <= EDGE;
        let looks = self.colors.len().max(1);
        let color = self.color(self.look.get() + if before { looks - 1 } else { 0 });
        let mut put = |side: &Side, place: Matrix, tint: Color, light: Option<[f32; 3]>| {
            let [x, y, w, h] = side.at;
            let unit_square = [[w, 0.0, x], [0.0, h, y], [0.0, 0.0, 1.0]];
            let to = times(m, times(place, unit_square));
            list.plane(side.image.uv, to.map(|r| r.map(|v| v as f32)), tint, light);
        };
        let still = placed(1.0, 1.0, 0.0, (0.0, 0.0), (0.0, 0.0));
        if !pose.stub_gone && !self.reduce {
            let (w, main) = (f64::from(WIDTH), f64::from(MAIN));
            // On the back it is printed the other way round, so its outline is mirrored there.
            let flip = placed(
                if front { 1.0 } else { -1.0 },
                1.0,
                0.0,
                (w / 2.0, 0.0),
                (0.0, 0.0),
            );
            let hang = placed(
                1.0,
                1.0,
                pose.stub_turn,
                (w, 0.0),
                (pose.stub.0, main + pose.stub.1),
            );
            put(&s.stub, times(hang, flip), color, None);
            if front {
                put(&s.stub_print, hang, Color::WHITE, None);
            }
        }
        if front {
            // The light that runs over it as it turns: a band 15 degrees off the upright.
            let (n, c) = 14.52_f64.to_radians().sin_cos();
            let half = 0.1 * 632.0_f64.hypot(169.8);
            let [x, y, w, h] = s.card.at;
            let from = (x - pose.sheen - 140.0) * c + (y - 180.0) * n;
            let light = Some([w * c / half, h * n / half, from / half].map(|v| v as f32));
            put(&s.card, still, color, light);
            put(&s.front, still, Color::WHITE, light);
            if pose.sticker > 0.0 {
                let half = f64::from(STICKER) / 2.0;
                let at = (f64::from(WIDTH - STICKER + 20.0), -22.0);
                let k = pose.sticker_scale;
                let place = placed(k, k, pose.sticker_turn, (half, half), at);
                let tint = Color::new(1.0, 1.0, 1.0, pose.sticker as f32);
                put(&s.sticker, place, tint, None);
            }
        } else {
            put(&s.card, still, color, None);
            put(&s.back, still, Color::WHITE, None);
        }
    }

    pub(crate) fn paint(&self, list: &mut DrawList, r: Rect, scale: f32) {
        self.draw(list, r, scale);
    }
}

/// The node of the ticket, `w` x `h`: a click reports `tap`, a pull `pan`; both go back into the [`Stage`]. The ticket is one
/// element for a screen reader.
pub fn stage(
    cx: &Cx,
    stage: &Rc<Stage>,
    (w, h): (f32, f32),
    tap: &'static str,
    pan: &'static str,
) -> Node {
    stage.prepare(cx, fit(h) * cx.scale.get());
    Node::fixed(w, h)
        .paint(Paint::Ticket(Rc::clone(stage)))
        .on_tap_silent(tap)
        .on_pan(None, pan)
        .a11y_label(Role::Image, stage.ticket.spoken())
}

/// The light of the page from its upper edge, `w` wide on a page `h` high.
pub fn light(color: Color, (w, h): (f32, f32)) -> Node {
    let at = |a: f32| Color::new(color.r, color.g, color.b, a);
    Node::fixed(w, h * 0.62)
        .paint(Paint::Radial {
            center: [0.5, 0.0],
            radii: [0.9, 1.0],
            stops: vec![(0.0, at(0.26)), (0.75, at(0.0))],
        })
        .clipped()
        .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket() -> Ticket {
        Ticket {
            brand: Brand::Player,
            name: "Mara".into(),
            plan: Some("Jährlich".into()),
            date: "28.12.2026".into(),
        }
    }

    const RED: Color = Color::new(1.0, 0.2, 0.2, 1.0);
    const BLUE: Color = Color::new(0.2, 0.2, 1.0, 1.0);

    fn shown(brand: Brand) -> (Rc<Stage>, Cx) {
        let cx = Cx::deterministic().with_image_page(4096);
        let s = Rc::new(Stage::new(
            Ticket { brand, ..ticket() },
            vec![RED, BLUE],
            0,
            false,
        ));
        s.prepare(&cx, 1.0);
        s.advance(0.0);
        (s, cx)
    }

    fn planes(s: &Stage) -> Vec<swiftly_render::DrawQuad> {
        let mut list = DrawList::new(430.0, 530.0, 1.0);
        s.draw(&mut list, Rect::new(0.0, 0.0, 430.0, 530.0), 1.0);
        list.quads().to_vec()
    }

    #[test]
    fn it_flies_in_loses_its_stub_and_stands_with_its_front_to_the_reader() {
        let pose = |t| Pose::at(t, 530.0, 0.0, 1.0, (0.0, 0.0), true);
        let start = pose(0.0);
        assert_eq!((start.y, start.sticker), (-540.0, 0.0));
        assert!(start.lift > 700.0, "below the page");
        assert!(!shows_front(&start.projection(1.0, (0.0, 0.0))));
        assert!(!pose(1.4).stub_gone && pose(3.0).stub_gone);
        let rest = Pose::at(REST, 530.0, 0.0, 1.0, (0.0, 0.0), false);
        assert!(shows_front(&rest.projection(1.0, (0.0, 0.0))));
        assert!(rest.x.abs() < 0.01 && rest.y.abs() < 0.01 && (rest.z + 3.5).abs() < 0.01);
        assert!((rest.lift - 54.0).abs() < 0.01 && (rest.scale - 1.12).abs() < 0.001);
        assert_eq!((rest.sticker, rest.sticker_turn), (1.0, 14.0));
    }

    #[test]
    fn a_click_turns_it_into_the_next_colour_once_it_stands() {
        let (s, _cx) = shown(Brand::Player);
        s.advance(1000.0);
        s.turn(1.0);
        assert_eq!(s.light(), RED, "still flying");
        for ms in (1000..=3000).step_by(20) {
            s.advance(f64::from(ms));
        }
        s.turn(1.0);
        s.advance(3050.0);
        assert_eq!(
            planes(&s)[0].color,
            RED,
            "the old colour until it stands on its edge"
        );
        s.turn(1.0);
        s.advance(3500.0);
        assert_eq!(planes(&s)[0].color, BLUE);
        s.advance(4000.0);
        assert_eq!(s.light(), BLUE, "one turn after the other");
        assert_eq!(s.arrival(), (1.0, 1.0));
    }

    #[test]
    fn a_quick_pull_turns_it_and_a_long_one_only_tilts_it() {
        let (s, _cx) = shown(Brand::Music);
        s.advance(3000.0);
        s.drag(80.0, 0.0);
        s.advance(3500.0);
        assert!(s.pull.get().now.1 > 0.0);
        s.release(80.0);
        assert_eq!(s.look.get(), 0);
        s.drag(-80.0, 0.0);
        s.advance(3600.0);
        s.release(-80.0);
        assert_eq!((s.look.get(), s.turned.get().map(|t| t.1)), (1, Some(-1.0)));
        for i in 0..300 {
            s.advance(3600.0 + f64::from(i) * 16.0);
        }
        let p = s.pull.get().now;
        assert!(p.0.abs() < 0.001 && p.1.abs() < 0.001, "it swings back");
    }

    #[test]
    fn long_names_get_smaller_and_then_two_even_lines() {
        // Every letter half as wide as the letters are high.
        let wide = |s: &str, size: f32| s.chars().count() as f32 * size * 0.5;
        assert_eq!(name_lines("Mara", wide), (36.0, vec!["Mara".into()]));
        assert_eq!(
            name_lines("Mara Beispiel", wide),
            (32.0, vec!["Mara Beispiel".into()])
        );
        let two = name_lines("Maximiliane von Beispielhausen", wide);
        assert_eq!(
            two,
            (
                24.0,
                vec!["Maximiliane von".into(), "Beispielhausen".into()]
            )
        );
        assert_eq!(name_lines(&"x".repeat(60), wide).0, 17.0);
    }

    #[test]
    fn under_reduce_motion_it_stands_there_whole_at_once() {
        let cx = Cx::deterministic().with_image_page(4096);
        let s = Stage::new(ticket(), vec![RED, BLUE], 0, true);
        s.prepare(&cx, 1.0);
        s.advance(0.0);
        assert_eq!(s.arrival(), (1.0, 1.0));
        assert_eq!(planes(&s).len(), 3, "card, print and sticker, no stub");
        s.advance(1000.0);
        assert!(!s.is_active());
        s.turn(1.0);
        assert_eq!(
            planes(&s)[0].color,
            BLUE,
            "the colour changes without a turn"
        );
    }

    #[test]
    fn the_outlines_are_moved_point_by_point() {
        assert_eq!(moved("M1 2L3 4Z", 2.0, 10.0, 20.0), "M12 24 L16 28 Z");
        assert!(ticket().spoken().contains("Mara, Jährlich, 28.12.2026"));
    }

    /// No system font is asked: skin, shaded part and line are the file's colours, the heart between the hands is open.
    #[test]
    fn the_sticker_brings_its_own_hands() {
        // Large enough that the thin lines have pixels of their own.
        let k = 6.0;
        let side = Canvas::new(STICKER, STICKER, k).px.0;
        let picture = hands(side, k);
        let [left, top, right, bottom] = noto::BOUNDS;
        // A point of the file, as straight 8-bit colour.
        let at = |x: f32, y: f32| {
            let one = HANDS * k / (right - left);
            let px = |v: f32, mid: f32| ((v - mid) * one + side as f32 / 2.0) as usize;
            let i = px(y, (top + bottom) / 2.0) * side + px(x, (left + right) / 2.0);
            picture[i].map(|v| (v * 255.0).round() as u8)
        };
        assert_eq!(at(28.0, 60.0), [0xff, 0xca, 0x28, 255]);
        assert_eq!(at(100.0, 60.0), [0xff, 0xca, 0x28, 255]);
        assert_eq!(at(8.0, 93.0), [0xfa, 0xa7, 0x00, 255]);
        assert_eq!(at(120.0, 93.0), [0xfa, 0xa7, 0x00, 255]);
        assert_eq!(at(64.0, 45.0), [0xb5, 0x5e, 0x19, 255]);
        assert_eq!(at(64.0, 62.0), [0; 4]);
        // The whole of it has room, with the white rim and the shadow around it.
        let edge = (4.0 * k) as usize;
        let clear = |i: usize| {
            let (x, y) = (i % side, i / side);
            x.min(y) >= edge && x.max(y) < side - edge || picture[i][3] == 0.0
        };
        assert!((0..side * side).all(clear));
    }

    /// The page of the app has 512 rows left for icons, and the ticket is higher: it has rows of its own, and every new size
    /// takes the place of the one before.
    #[test]
    fn on_a_full_page_it_has_its_own_rows_at_every_size() {
        let mut cx = Cx::deterministic().with_image_page_size(4096, crate::cx::TICKET_ROWS + 300);
        cx.images.borrow_mut().keep_ticket();
        while cx.add_image(4000, 40, &[0; 4000 * 40 * 4]).is_some() {}
        let full = cx.images.borrow().cursor();
        let top = 300.0 / (crate::cx::TICKET_ROWS + 300) as f32;
        for scale in [0.5, 1.0, 1.32, 1.76, 2.0, 2.64, 4.0] {
            cx.scale = Rc::new(Cell::new(scale));
            let s = Stage::new(ticket(), vec![RED], 0, true);
            s.prepare(&cx, 1.12 * scale);
            let made = s.sides.borrow();
            let (_, made) = made.as_ref().expect("prepared");
            let made = made.unwrap_or_else(|| panic!("no pictures at {scale}"));
            let all = [
                made.card,
                made.front,
                made.back,
                made.stub,
                made.stub_print,
                made.sticker,
            ]
            .map(|s| s.image.uv);
            for (i, a) in all.iter().enumerate() {
                assert!(a[1] >= top && a[2] <= 1.0 && a[3] <= 1.0, "{scale}: {a:?}");
                for b in &all[i + 1..] {
                    let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
                    assert!(apart, "{scale}: two pictures in one place");
                }
            }
            assert_eq!(
                cx.images.borrow().cursor(),
                full,
                "nothing of the icons' rows"
            );
        }
    }

    /// Ticket and page light over the ground, as the software renderer draws them. Kept when `SWIFTLY_PROOF_DIR` names a folder.
    #[test]
    fn proof_pictures_of_the_moments() {
        let cx = Cx::new().with_image_page(4096);
        for (brand, word) in [(Brand::Player, "player"), (Brand::Music, "music")] {
            let s = Rc::new(Stage::new(
                Ticket { brand, ..ticket() },
                vec![RED, BLUE],
                0,
                false,
            ));
            s.prepare(&cx, 1.5);
            for (at, name) in [
                (0.45, "anfang"),
                (1.7, "abriss"),
                (2.0, "faellt"),
                (3.2, "ende"),
            ] {
                s.advance(0.0);
                s.now.set(at);
                let mut list = DrawList::new(430.0, 530.0, 1.5);
                s.draw(&mut list, Rect::new(0.0, 0.0, 430.0, 530.0), 1.0);
                assert!(!list.quads().is_empty(), "{name}");
                let Some(dir) = std::env::var_os("SWIFTLY_PROOF_DIR") else {
                    continue;
                };
                let images = cx.images.borrow();
                let src = Sources {
                    glyphs: None,
                    images: Some(&images.page),
                };
                let ground = Color::new(0.04, 0.04, 0.043, 1.0);
                SoftwareRenderer::render(&list, ground, &src)
                    .write_png(&std::path::Path::new(&dir).join(format!("karte-{word}-{name}.png")))
                    .unwrap();
            }
        }
    }
}
