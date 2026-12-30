//! The settings window of the desktop apps and what stands in it: a window over the dimmed app with its areas at the left,
//! the chosen area's page at the right, and rows that carry their control at the end (a small switch, a menu, a slider, a
//! button with a verb, a drag handle). The Rust side of the Mac's `RowWindow.swift`; every number is one of its
//! `SwiftlyWindowMetric`, in the points of the app's layout.
//!
//! Nothing here knows a setting: the words, the keys of the taps and the accent come from the caller.

use crate::anim::Motion;
use crate::components::{ON_GLASS, color, focus_id, glass_surface};
use crate::cx::Cx;
use crate::feel;
use crate::icons::Icons;
use crate::interact::{PressStyle, Tones};
use crate::view::{Action, FocusLook, Node, Paint};
use crate::{ScopeSpec, a11y};
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Proposal, Rect, Size};
use swiftly_render::Color;
use swiftly_text::TextStyle;

/// The numbers of the window (`SwiftlyWindowMetric`).
pub mod metric {
    /// The window, before the app's own scale; a small app window leaves less ([`super::window_rect`]).
    pub const SIZE: (f32, f32) = (860.0, 640.0);
    /// The least the window keeps free of the app's sides.
    pub const MARGIN: f32 = 24.0;
    /// The same over and under it: the strip of the title bar too (`Spacing.pageWide + Spacing.md`).
    pub const CLEARANCE: f32 = 40.0;
    /// The window's corner.
    pub const RADIUS: f32 = crate::corner::AREA;
    /// The column of the areas.
    pub const SIDEBAR: f32 = 212.0;
    /// The page's top line: way back, title, the page's own control, the X.
    pub const HEADER: f32 = 56.0;
    /// White over the ground under the areas.
    pub const SIDEBAR_LIFT: f32 = 0.025;
    /// Black over the app behind the window.
    pub const SCRIM: f32 = 0.46;
    /// The window grows the last bit into its place.
    pub const ENTER_SCALE: f32 = 0.975;
    /// Size, weight, tracking and line of the page's title.
    pub const TITLE: (f32, u16, f32, f32) = (17.0, 700, -0.17, 22.0);
    /// The title over the areas.
    pub const SIDEBAR_TITLE: (f32, u16, f32, f32) = (15.0, 700, 0.0, 20.0);
    /// Where a title without a way back starts.
    pub const HEADER_LEAD: f32 = 24.0;
    /// The X keeps this from the window's side.
    pub const HEADER_TRAIL: f32 = 14.0;
    /// The disc of the X and its glyph.
    pub const ROUND: (f32, f32) = (30.0, 15.0);
    /// The way back: a glass disc whose hit area starts this far before the title's start.
    pub const BACK: (f32, f32) = (40.0, 12.0);
    /// An area: height, corner, gap to the next one.
    pub const AREA: (f32, f32, f32) = (36.0, 10.0, 2.0);
    /// Its glyph, the gap after it, the air at its ends.
    pub const AREA_ICON: (f32, f32, f32) = (17.0, 11.0, 12.0);
    /// The air beside the areas.
    pub const SIDEBAR_INSET: f32 = 10.0;
    /// The page's margin at both sides.
    pub const PAGE: f32 = 24.0;
    /// From the header to the first heading.
    pub const PAGE_TOP: f32 = 6.0;
    /// Under the last group.
    pub const PAGE_BOTTOM: f32 = 28.0;
    /// The corner of a group's card.
    pub const GROUP_RADIUS: f32 = 14.0;
    /// The gap above a group.
    pub const GROUP_TOP: f32 = 22.0;
    /// The gap above a card that stands by itself between groups ("Erweitert", "Verwaltung").
    pub const CARD_TOP: f32 = 32.0;
    /// A group's heading.
    pub const GROUP_TITLE: (f32, u16, f32, f32) = (13.0, 600, 0.0, 17.0);
    /// Where the heading starts, from the card's edge, and the gap under it.
    pub const GROUP_TITLE_AT: (f32, f32) = (2.0, 8.0);
    /// White of the card.
    pub const GROUP: f32 = 0.045;
    /// White of the line between two rows (`color.separator`).
    pub const LINE: f32 = 0.06;
    /// The least height of a row.
    pub const ROW: f32 = 44.0;
    /// The air at a row's ends, and above and below its words.
    pub const ROW_PAD: (f32, f32) = (14.0, 8.0);
    /// Between a row's words and its control.
    pub const ROW_GAP: f32 = 12.0;
    /// Between two things at a row's end.
    pub const END_GAP: f32 = 8.0;
    /// A row's title.
    pub const ROW_TITLE: (f32, u16, f32, f32) = (14.0, 500, 0.0, 18.0);
    /// Its second line.
    pub const ROW_UNDER: (f32, u16, f32, f32) = (12.0, 400, 0.0, 16.0);
    /// The value at its end.
    pub const ROW_VALUE: (f32, u16, f32, f32) = (13.0, 400, 0.0, 17.0);
    /// The line under a group: on the line of the headings, quieter than a row's value.
    pub const FOOTER: (f32, u16, f32, f32) = (12.0, 400, 0.0, 16.0);
    /// A person's row and picture.
    pub const PERSON: (f32, f32) = (54.0, 32.0);
    /// The switch: width, height, knob.
    pub const SWITCH: (f32, f32, f32) = (34.0, 20.0, 16.0);
    /// The small button: height, air at its ends, corner.
    pub const BUTTON: (f32, f32, f32) = (28.0, 11.0, 9.0);
    /// Its glyph and the gap to the words.
    pub const BUTTON_GLYPH: (f32, f32) = (13.0, 6.0);
    /// Its words.
    pub const BUTTON_TEXT: (f32, u16, f32, f32) = (13.0, 500, 0.0, 17.0);
    /// Between two buttons beside or under each other.
    pub const BUTTONS_GAP: f32 = 8.0;
    /// White of a button, and under the pointer.
    pub const FILL: (f32, f32) = (0.10, 0.16);
    /// White of an area under the pointer.
    pub const AREA_HOVER: f32 = 0.05;
    /// The slider: width, track, knob.
    pub const SLIDER: (f32, f32, f32) = (190.0, 4.0, 16.0);
    /// White of the track, and the least width of the value beside it.
    pub const SLIDER_REST: (f32, f32) = (0.16, 46.0);
    /// The menu: least and greatest width, greatest height.
    pub const MENU: (f32, f32, f32) = (196.0, 320.0, 384.0);
    /// Its inner margin, corner and row.
    pub const MENU_BOX: (f32, f32, f32) = (5.0, 14.0, 34.0);
    /// From the button to the menu, and from the menu to the app's edge.
    pub const MENU_GAP: (f32, f32) = (8.0, 12.0);
    /// The column of the drag handle at a row's end.
    pub const HANDLE: f32 = 43.5;
    /// The widest words of a control at a row's end; longer ones end in an ellipsis and leave the title its room.
    pub const END_WORDS: f32 = 250.0;
}

/// The tap on the window's own ground: it lies between the pages and the dimmed app and does nothing.
pub const GROUND: &str = "window.ground";

type Token = (f32, u16, f32, f32);

fn white(alpha: f32) -> Color {
    Color::new(1.0, 1.0, 1.0, alpha)
}

fn ins(top: f32, leading: f32, bottom: f32, trailing: f32) -> EdgeInsets {
    EdgeInsets {
        top,
        leading,
        bottom,
        trailing,
    }
}

fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

fn full(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        max_h: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

fn style(t: Token) -> TextStyle {
    let mut s = TextStyle::new(t.0, t.1);
    s.tracking = t.2;
    s.line_height = swiftly_text::LineHeight::Points(t.3);
    s
}

fn words(cx: &Cx, s: &str, t: Token, ink: Color, lines: Option<usize>) -> Node {
    Node::text(cx, s, &style(t), ink, lines, swiftly_text::Align::Start)
}

fn measured(cx: &Cx, s: &str, t: Token) -> f32 {
    cx.measure_text(s, &style(t), Some(1), Proposal::NIL)
        .w
        .ceil()
        + 1.0
}

/// One line at its own width, at most `most` wide.
fn line(cx: &Cx, s: &str, t: Token, ink: Color, most: f32) -> Node {
    words(cx, s, t, ink, Some(1)).frame(
        Some(measured(cx, s, t).min(most)),
        None,
        Alignment::LEADING,
    )
}

/// The soft light edge of what the keyboard stands on.
pub fn focus_edge(radius: f32) -> FocusLook {
    let mut look = FocusLook::tile(radius).scaled(1.0).with_glow(white(0.5));
    look.shadow = None;
    look
}

fn pressable(n: Node, key: &str, radius: f32) -> Node {
    n.key(key)
        .on_tap(Action::from(key))
        .focusable(focus_id(key), Some(focus_edge(radius)))
}

// ---- The window --------------------------------------------------------------------------------------------------------

/// Where the window stands in an app `size` large: in the middle, smaller where the app leaves less.
pub fn window_rect(size: Size) -> Rect {
    let w = metric::SIZE.0.min(size.w - 2.0 * metric::MARGIN).max(1.0);
    let h = metric::SIZE
        .1
        .min(size.h - 2.0 * metric::CLEARANCE)
        .max(1.0);
    Rect::new((size.w - w) / 2.0, (size.h - h) / 2.0, w, h)
}

/// The page's part of [`window_rect`], its header included.
pub fn page_rect(size: Size) -> Rect {
    let w = window_rect(size);
    Rect::new(
        w.x + metric::SIDEBAR,
        w.y,
        (w.w - metric::SIDEBAR).max(1.0),
        w.h,
    )
}

/// The window over an app `size` large: `side` at the left, `page` beside it, the X (`close`: its key and name) at the end of the
/// header. A click beside the window taps the X's key too; the dimming itself is the host's ([`metric::SCRIM`]).
pub fn window(icons: &Icons, size: Size, side: Node, page: Node, close: (&str, &str)) -> Node {
    let r = window_rect(size);
    let page_w = page_rect(size).w;
    let row = Node::hstack(
        Align::Start,
        Some(0.0),
        vec![
            full(side, Alignment::TOP_LEADING)
                .frame(Some(metric::SIDEBAR), Some(r.h), Alignment::TOP_LEADING)
                .background(
                    Node::rect(white(metric::SIDEBAR_LIFT), 0.0),
                    Alignment::CENTER,
                ),
            full(page, Alignment::TOP_LEADING)
                .frame(Some(page_w), Some(r.h), Alignment::TOP_LEADING)
                .clipped(),
        ],
    );
    let ground = Node::rect(self::ground(), 0.0)
        .on_tap_silent(Action::from(GROUND))
        .a11y_hidden();
    let window = row
        .background(ground, Alignment::CENTER)
        .overlay(close_disc(icons, close.0, close.1), Alignment::TOP_TRAILING)
        .frame(Some(r.w), Some(r.h), Alignment::TOP_LEADING)
        .clipped_rounded(metric::RADIUS)
        .key("window");
    let beside = full(Node::flexible(), Alignment::CENTER)
        .on_tap_silent(Action::from(close.0))
        .a11y_hidden();
    Node::zstack(
        Alignment::TOP_LEADING,
        vec![beside, window.padding(ins(r.y, r.x, 0.0, 0.0))],
    )
}

/// The X at the end of the header, with the room around it.
pub fn close_disc(icons: &Icons, key: &str, name: &str) -> Node {
    let (side, glyph) = metric::ROUND;
    let disc = icons
        .node("x", glyph, true, color(color::TEXT_SECONDARY))
        .frame(Some(side), Some(side), Alignment::CENTER)
        .background(button_ground(side / 2.0), Alignment::CENTER)
        .hoverable()
        .a11y_label(a11y::Role::Button, name);
    pressable(disc, key, side / 2.0).padding(ins(
        (metric::HEADER - side) / 2.0,
        0.0,
        0.0,
        metric::HEADER_TRAIL,
    ))
}

/// The page's top line, `width` wide: `back` (a node of the caller, for a page over an area's own), the title, `right` before the X.
/// It has the window's ground: a page's rows scroll away under it.
pub fn header(cx: &Cx, width: f32, title: &str, back: Option<Node>, right: Option<Node>) -> Node {
    let lead = metric::HEADER_LEAD - if back.is_some() { metric::BACK.1 } else { 0.0 };
    let mut cells = Vec::new();
    cells.extend(back);
    cells.push(wide(
        words(
            cx,
            title,
            metric::TITLE,
            color(color::TEXT_PRIMARY),
            Some(1),
        )
        .a11y_label(a11y::Role::Heading, title),
        Alignment::LEADING,
    ));
    cells.extend(right.map(|n| n.layout_priority(1.0)));
    Node::hstack(Align::Center, Some(4.0), cells)
        .padding(ins(
            0.0,
            lead,
            0.0,
            metric::HEADER_TRAIL + metric::ROUND.0 + 8.0,
        ))
        .frame(Some(width), Some(metric::HEADER), Alignment::LEADING)
        .background(
            Node::rect(color(color::SURFACE_MARK), 0.0),
            Alignment::CENTER,
        )
}

/// One area of the window.
pub struct Area<'a> {
    /// The key its tap reports.
    pub key: &'a str,
    /// Its name.
    pub title: &'a str,
    /// Its icon asset.
    pub icon: &'a str,
    /// Its page stands at the right.
    pub selected: bool,
}

/// The column of the areas under `title`.
pub fn sidebar(cx: &Cx, icons: &Icons, accent: Color, title: &str, areas: &[Area<'_>]) -> Node {
    let (height, radius, gap) = metric::AREA;
    let (glyph, glyph_gap, inset) = metric::AREA_ICON;
    let mut col = vec![
        wide(
            words(
                cx,
                title,
                metric::SIDEBAR_TITLE,
                color(color::TEXT_PRIMARY),
                Some(1),
            )
            .a11y_label(a11y::Role::Heading, title),
            Alignment::LEADING,
        )
        .padding(EdgeInsets::symmetric(inset, 0.0))
        .frame(None, Some(metric::HEADER), Alignment::LEADING),
    ];
    for a in areas {
        let ink = if a.selected {
            color(color::TEXT_PRIMARY)
        } else {
            color(color::TEXT_SECONDARY)
        };
        let row = Node::hstack(
            Align::Center,
            Some(glyph_gap),
            vec![
                icons
                    .node(a.icon, glyph, true, if a.selected { accent } else { ink })
                    .frame(Some(glyph), Some(glyph), Alignment::CENTER),
                wide(
                    words(cx, a.title, metric::ROW_TITLE, ink, Some(1)),
                    Alignment::LEADING,
                ),
            ],
        )
        .padding(EdgeInsets::symmetric(inset, 0.0))
        .frame(None, Some(height), Alignment::LEADING);
        let (rest, lit, held) = if a.selected {
            (metric::FILL.0, metric::FILL.0, metric::FILL.0)
        } else {
            (0.0, metric::AREA_HOVER, metric::FILL.0)
        };
        let ground = Node::rect(white(rest), radius).toned(
            Tones::new(white(rest), white(rest))
                .lit(white(lit))
                .held(white(held), white(held)),
        );
        let row = wide(row, Alignment::LEADING)
            .background(ground, Alignment::CENTER)
            .hoverable()
            .a11y(a11y::A11yNode::new("", a11y::Role::Tab, a.title).with_selected(a.selected));
        col.push(pressable(row, a.key, radius).press_style(PressStyle::None));
    }
    Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(gap), col)
            .padding(EdgeInsets::symmetric(metric::SIDEBAR_INSET, 0.0))
            .frame(Some(metric::SIDEBAR), None, Alignment::TOP_LEADING),
    )
    .key("window.areas")
}

// ---- Groups ------------------------------------------------------------------------------------------------------------

/// The line between two rows, from the words to the card's edge.
pub fn row_line() -> Node {
    wide(
        Node::rect(white(metric::LINE), 0.0).pixel_snapped().frame(
            None,
            Some(1.0),
            Alignment::CENTER,
        ),
        Alignment::CENTER,
    )
    .padding(ins(0.0, metric::ROW_PAD.0, 0.0, 0.0))
    .a11y_hidden()
}

/// The ground of the window's page.
pub fn ground() -> Color {
    color(color::SURFACE_MARK)
}

/// The opaque colour of a card, for a row that is lifted out of it.
pub fn lifted_ground() -> Color {
    let g = color(color::SURFACE_MARK);
    let up = |c: f32| c + (1.0 - c) * metric::GROUP;
    Color::new(up(g.r), up(g.g), up(g.b), 1.0)
}

/// `row` with the line to the one above it.
pub fn lined(row: Node) -> Node {
    row.overlay(row_line(), Alignment::TOP_LEADING)
}

/// A card around rows that bring their own lines.
pub fn card_plain(rows: Vec<Node>) -> Node {
    wide(
        Node::vstack(Align::Start, Some(0.0), rows).clipped_rounded(metric::GROUP_RADIUS),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(white(metric::GROUP), metric::GROUP_RADIUS),
        Alignment::CENTER,
    )
}

/// A card around `rows`, a line between each two.
pub fn card(rows: Vec<Node>) -> Node {
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            if i == 0 {
                // A row is as high as its line and what is under it; the first one has no line.
                r.padding(ins(-1.0, 0.0, 0.0, 0.0))
            } else {
                lined(r)
            }
        })
        .collect();
    card_plain(rows)
}

/// A group: its heading (with `end`, a control of its own), the card, the line under it.
pub fn group(cx: &Cx, title: &str, end: Option<Node>, card: Node, footer: Option<&str>) -> Node {
    let (inset, gap) = metric::GROUP_TITLE_AT;
    let mut col = Vec::new();
    if !title.is_empty() {
        let name = wide(
            words(
                cx,
                title,
                metric::GROUP_TITLE,
                color(color::TEXT_SECONDARY),
                Some(1),
            )
            .a11y_label(a11y::Role::Heading, title),
            Alignment::LEADING,
        );
        let mut cells = vec![name];
        cells.extend(end.map(|n| n.layout_priority(1.0)));
        col.push(
            Node::hstack(Align::Center, Some(metric::ROW_GAP), cells)
                .padding(ins(0.0, inset, gap, inset)),
        );
    }
    col.push(card);
    if let Some(foot) = footer.filter(|x| !x.is_empty()) {
        col.push(
            wide(
                words(cx, foot, metric::FOOTER, color(color::TEXT_TERTIARY), None),
                Alignment::LEADING,
            )
            .padding(ins(gap, inset, 0.0, inset)),
        );
    }
    wide(
        Node::vstack(Align::Start, Some(0.0), col),
        Alignment::TOP_LEADING,
    )
}

// ---- Rows --------------------------------------------------------------------------------------------------------------

/// The words of a row.
#[derive(Clone, Copy, Default)]
pub struct RowWords<'a> {
    /// The title.
    pub title: &'a str,
    /// The second line.
    pub under: Option<&'a str>,
    /// The row does nothing now: its words are one quiet tone.
    pub locked: bool,
    /// The title in this colour (a warning).
    pub ink: Option<Color>,
    /// The second line in this colour (what went wrong).
    pub under_ink: Option<Color>,
}

/// A row: `lead` (a picture) and the words at the left, `end` at the right. It grows with words that wrap.
pub fn row(cx: &Cx, w: &RowWords<'_>, lead: Option<Node>, end: Vec<Node>) -> Node {
    let quiet = color(color::TEXT_TERTIARY);
    let ink = match w.ink {
        _ if w.locked => quiet,
        Some(c) => c,
        None => color(color::TEXT_PRIMARY),
    };
    let mut lines = vec![words(cx, w.title, metric::ROW_TITLE, ink, None)];
    if let Some(under) = w.under.filter(|u| !u.is_empty()) {
        lines.push(words(
            cx,
            under,
            metric::ROW_UNDER,
            w.under_ink.unwrap_or(quiet),
            None,
        ));
    }
    let (pad_h, pad_v) = metric::ROW_PAD;
    let mut cells = Vec::new();
    cells.extend(lead);
    cells.push(
        wide(
            Node::vstack(Align::Start, Some(2.0), lines),
            Alignment::LEADING,
        )
        .layout_priority(1.0),
    );
    if !end.is_empty() {
        cells.push(
            Node::hstack(Align::Center, Some(metric::END_GAP), end)
                .fixed_size(true, false)
                .layout_priority(2.0),
        );
    }
    wide(
        Node::hstack(Align::Center, Some(metric::ROW_GAP), cells)
            .padding(EdgeInsets::symmetric(pad_h, pad_v))
            .flex_frame(FlexFrame {
                min_h: Some(metric::ROW),
                align: Some(Alignment::LEADING),
                ..FlexFrame::default()
            }),
        Alignment::LEADING,
    )
}

/// A row that is pressed as a whole (a switch, a way to another page), `name` and `role` for the screen reader. Nothing lights up
/// under the pointer, as on the Mac: what is pressed answers at the row's end.
pub fn pressed_whole(row: Node, key: &str, a11y: a11y::A11yNode) -> Node {
    pressable(row.a11y(a11y), key, 0.0).press_style(PressStyle::Row)
}

/// A person's row: `picture`, the name, a second line, a check at the end of the one in use.
pub fn person_row(
    cx: &Cx,
    icons: &Icons,
    accent: Color,
    picture: Node,
    name: &str,
    under: &str,
    chosen: bool,
) -> Node {
    let mut end = Vec::new();
    if chosen {
        end.push(icons.node("check", 14.0, true, accent));
    }
    let words = RowWords {
        title: name,
        under: Some(under),
        ..RowWords::default()
    };
    row(cx, &words, Some(picture), end).flex_frame(FlexFrame {
        min_h: Some(metric::PERSON.0),
        align: Some(Alignment::LEADING),
        ..FlexFrame::default()
    })
}

/// The value at a row's end.
pub fn value(cx: &Cx, s: &str, locked: bool) -> Node {
    let ink = if locked {
        color(color::TEXT_TERTIARY)
    } else {
        color(color::TEXT_SECONDARY)
    };
    line(cx, s, metric::ROW_VALUE, ink, metric::END_WORDS)
}

/// Whether `s` has its room as a value at a row's end; a longer sentence belongs under the title.
pub fn fits_end(cx: &Cx, s: &str) -> bool {
    measured(cx, s, metric::ROW_VALUE) <= metric::END_WORDS
}

/// The arrow at a row's end: `caret-right`, `caret-down`, `arrow-up-right`.
pub fn arrow(icons: &Icons, name: &str, locked: bool) -> Node {
    let ink = if locked {
        color::TEXT_TERTIARY
    } else {
        color::TEXT_SECONDARY
    };
    icons.node(name, 13.0, true, color(ink))
}

/// The switch: the knob glides, the track goes to the accent with it.
pub fn switch(accent: Color, on: bool, enabled: bool) -> Node {
    let (width, height, knob) = metric::SWITCH;
    let inset = (height - knob) / 2.0;
    let ink = if enabled {
        Color::WHITE
    } else {
        color(color::TEXT_TERTIARY)
    };
    let off = white(0.16);
    let lit = if enabled {
        accent
    } else {
        color(color::SURFACE_CONTROL)
    };
    let track = Node::rect(off, height / 2.0)
        .toned(Tones::new(off, lit))
        .chosen(on, feel::select());
    Node::rect(ink, knob / 2.0)
        .frame(Some(knob), Some(knob), Alignment::CENTER)
        .padding(EdgeInsets::all(inset))
        .offset(if on { width - height } else { 0.0 }, 0.0, feel::select())
        .frame(Some(width), Some(height), Alignment::LEADING)
        .background(track, Alignment::CENTER)
}

fn button_ground(radius: f32) -> Node {
    let (rest, lit) = (white(metric::FILL.0), white(metric::FILL.1));
    Node::rect(rest, radius).toned(Tones::new(rest, rest).lit(lit).held(lit, lit))
}

/// How wide [`button`] draws these words.
pub fn button_width(cx: &Cx, label: &str, glyphs: usize) -> f32 {
    let (glyph, gap) = metric::BUTTON_GLYPH;
    measured(cx, label, metric::BUTTON_TEXT).min(metric::END_WORDS)
        + 2.0 * metric::BUTTON.1
        + glyphs as f32 * (glyph + gap)
}

/// A small button's look: `icon` before its words, `end` after them.
fn button_face(cx: &Cx, icons: &Icons, label: &str, icon: Option<&str>, end: Option<&str>) -> Node {
    let ink = color(color::TEXT_PRIMARY);
    let (height, pad, radius) = metric::BUTTON;
    let (glyph, gap) = metric::BUTTON_GLYPH;
    let mark = |name: &str| {
        icons
            .node(name, glyph, true, ink)
            .frame(Some(glyph), Some(glyph), Alignment::CENTER)
    };
    let mut cells = Vec::new();
    cells.extend(icon.map(mark));
    cells.push(line(cx, label, metric::BUTTON_TEXT, ink, metric::END_WORDS));
    cells.extend(end.map(mark));
    Node::hstack(Align::Center, Some(gap), cells)
        .padding(EdgeInsets::symmetric(pad, 0.0))
        .frame(None, Some(height), Alignment::CENTER)
        .background(button_ground(radius), Alignment::CENTER)
}

fn button_node(face: Node, key: &str, a11y: a11y::A11yNode, enabled: bool) -> Node {
    let face = face.a11y(a11y.disabled(!enabled));
    if enabled {
        pressable(face.hoverable(), key, metric::BUTTON.2)
    } else {
        face.key(key)
            .opacity(feel::DISABLED_OPACITY as f32, Motion::Instant)
    }
}

/// A small button with a verb. `hint`: the title of the row it stands in, for the screen reader.
pub fn button(
    cx: &Cx,
    icons: &Icons,
    key: &str,
    label: &str,
    icon: Option<&str>,
    hint: Option<&str>,
    enabled: bool,
) -> Node {
    let mut node = a11y::A11yNode::new("", a11y::Role::Button, label);
    if let Some(h) = hint {
        node = node.with_hint(h);
    }
    button_node(
        button_face(cx, icons, label, icon, None),
        key,
        node,
        enabled,
    )
}

/// The button that opens a row's choices: it shows the chosen one. `title`: the row's.
pub fn menu_button(
    cx: &Cx,
    icons: &Icons,
    key: &str,
    title: &str,
    shown: &str,
    enabled: bool,
) -> Node {
    let node = a11y::A11yNode::new("", a11y::Role::Button, title).with_value(shown);
    button_node(
        button_face(cx, icons, shown, None, Some("caret-up-down")),
        key,
        node,
        enabled,
    )
}

/// Buttons beside each other in a row of a card `width` wide; they go on under each other where they do not fit.
pub fn buttons(width: f32, list: Vec<(Node, f32)>) -> Node {
    let gap = metric::BUTTONS_GAP;
    let room = (width - 2.0 * metric::ROW_PAD.0).max(1.0);
    let mut lines: Vec<Vec<Node>> = vec![Vec::new()];
    let mut used = 0.0;
    for (node, w) in list {
        let next = if used > 0.0 { used + gap + w } else { w };
        if used > 0.0 && next > room {
            lines.push(Vec::new());
            used = w;
        } else {
            used = next;
        }
        if let Some(l) = lines.last_mut() {
            l.push(node);
        }
    }
    let lines = lines
        .into_iter()
        .map(|l| Node::hstack(Align::Center, Some(gap), l))
        .collect();
    wide(
        Node::vstack(Align::Start, Some(gap), lines)
            .padding(EdgeInsets::symmetric(metric::ROW_PAD.0, metric::ROW_PAD.1))
            .flex_frame(FlexFrame {
                min_h: Some(metric::ROW),
                align: Some(Alignment::LEADING),
                ..FlexFrame::default()
            }),
        Alignment::LEADING,
    )
}

/// The handle of a row that is put in its place by dragging, the last thing in [`metric::HANDLE`] at the row's end.
pub fn handle() -> Node {
    let bar = || {
        Node::rect(white(0.30), 0.5)
            .pixel_snapped()
            .frame(Some(16.5), Some(1.0), Alignment::CENTER)
    };
    Node::vstack(Align::Center, Some(2.75), vec![bar(), bar(), bar()]).frame(
        Some(metric::HANDLE),
        Some(28.0),
        Alignment::CENTER,
    )
}

// ---- The slider --------------------------------------------------------------------------------------------------------

/// The steps of a slider: which one it stands on, how many there are, the words of that one and all words it may show.
pub struct Steps<'a> {
    /// The step it stands on.
    pub at: usize,
    /// How many steps there are.
    pub count: usize,
    /// The words of the step.
    pub shown: &'a str,
    /// The words of all steps: the value keeps the room of the widest, so the track never moves.
    pub all: &'a [&'a str],
    /// Off: dimmed, and neither the pointer nor the keyboard changes it.
    pub enabled: bool,
}

/// The step under the pointer at `x` in a track drawn at `left`.
pub fn slider_step(x: f32, left: f32, count: usize) -> usize {
    let (width, _, knob) = metric::SLIDER;
    let last = count.saturating_sub(1);
    let share = ((x - left - knob / 2.0) / (width - knob)).clamp(0.0, 1.0);
    ((share * last as f32).round() as usize).min(last)
}

/// A slider with its value at the right. The track is `key`: it reports taps and pans, the caller asks [`slider_step`] where the
/// pointer is, shows that step while it is held and stores it once, when it is let go.
pub fn slider(cx: &Cx, accent: Color, key: &str, title: &str, steps: &Steps<'_>) -> Node {
    let (width, track, knob) = metric::SLIDER;
    let height = metric::BUTTON.0;
    let last = steps.count.saturating_sub(1).max(1);
    let x = steps.at.min(last) as f32 / last as f32 * (width - knob);
    let bar = |w: f32, c: Color| {
        Node::rect(c, track / 2.0).frame(Some(w), Some(track), Alignment::CENTER)
    };
    let node = a11y::A11yNode::new("", a11y::Role::Slider, title)
        .with_value(steps.shown)
        .with_range(steps.at as f64, 0.0, last as f64)
        .disabled(!steps.enabled);
    let way = Node::zstack(
        Alignment::LEADING,
        vec![
            bar(width, white(metric::SLIDER_REST.0)),
            bar(x + knob / 2.0, accent),
            Node::rect(Color::WHITE, knob / 2.0)
                .frame(Some(knob), Some(knob), Alignment::CENTER)
                .padding(ins(0.0, x, 0.0, 0.0)),
        ],
    )
    .frame(Some(width), Some(height), Alignment::LEADING)
    .key(key)
    .a11y(node);
    let way = if steps.enabled {
        way.on_tap_silent(Action::from(key))
            .on_pan(None, Action::from(key))
            .focusable(focus_id(key), Some(focus_edge(metric::BUTTON.2)))
    } else {
        way
    };
    let mut tabular = style(metric::ROW_VALUE);
    tabular.tabular = true;
    let room = steps
        .all
        .iter()
        .chain(std::iter::once(&steps.shown))
        .map(|s| cx.measure_text(s, &tabular, Some(1), Proposal::NIL).w)
        .fold(metric::SLIDER_REST.1, f32::max)
        .ceil();
    let shown = Node::text(
        cx,
        steps.shown,
        &tabular,
        color(color::TEXT_SECONDARY),
        Some(1),
        swiftly_text::Align::End,
    )
    .frame(Some(room), None, Alignment::TRAILING)
    .a11y_hidden();
    // Dimmed once, track and value together.
    Node::hstack(Align::Center, Some(metric::ROW_GAP), vec![way, shown]).disabled(!steps.enabled)
}

// ---- The menu of a choice ----------------------------------------------------------------------------------------------

/// One entry of a menu.
pub struct Entry<'a> {
    /// The key its tap reports.
    pub key: String,
    /// Its words.
    pub label: &'a str,
    /// The one in use: it carries the check.
    pub selected: bool,
}

/// Where a menu of `rows` entries stands for the button at `button` in an app `size` large, and whether it stands over it: its right
/// edge on the button's, under it, over it where there is no room below.
pub fn menu_place(button: [f32; 4], rows: usize, width: f32, size: Size) -> (Rect, bool) {
    let (_, _, tallest) = metric::MENU;
    let (pad, _, row) = metric::MENU_BOX;
    let (gap, margin) = metric::MENU_GAP;
    let [bx, by, bw, bh] = button;
    let tall = rows as f32 * row + 2.0 * pad;
    let below = size.h - (by + bh) - gap - margin;
    let over = by - gap - margin;
    let above = tall.min(tallest) > below && over > below;
    let height = tall
        .min(tallest)
        .min(if above { over } else { below })
        .max(row + 2.0 * pad);
    let left = (bx + bw - width).min(size.w - margin - width).max(margin);
    let top = if above {
        by - gap - height
    } else {
        by + bh + gap
    };
    (Rect::new(left, top, width, height), above)
}

/// The open menu over everything: it takes every press, one beside it reports `dismiss`. `title`: the row it belongs to.
pub fn menu(
    cx: &Cx,
    icons: &Icons,
    size: Size,
    button: [f32; 4],
    title: &str,
    entries: &[Entry<'_>],
    dismiss: &str,
) -> Node {
    let ink = color(ON_GLASS);
    let (pad, radius, height) = metric::MENU_BOX;
    let (inset, row_radius) = (metric::BUTTON.1, metric::BUTTON.2);
    let check = metric::BUTTON_GLYPH.0;
    let words_w = entries
        .iter()
        .map(|e| measured(cx, e.label, metric::BUTTON_TEXT))
        .fold(0.0, f32::max);
    let width = (words_w + metric::ROW_GAP + check + 2.0 * (inset + pad))
        .clamp(metric::MENU.0, metric::MENU.1)
        .min(size.w - 2.0 * metric::MENU_GAP.1);
    let (r, above) = menu_place(button, entries.len(), width, size);
    let rows = entries
        .iter()
        .map(|e| {
            let mut cells = vec![wide(
                words(cx, e.label, metric::BUTTON_TEXT, ink, Some(1)),
                Alignment::LEADING,
            )];
            if e.selected {
                cells.push(icons.node("check", check, true, ink));
            }
            let row = Node::hstack(Align::Center, Some(metric::ROW_GAP), cells)
                .padding(EdgeInsets::symmetric(inset, 0.0))
                .frame(Some(width - 2.0 * pad), Some(height), Alignment::LEADING)
                .hover_surface(white(metric::FILL.0), row_radius)
                .a11y(
                    a11y::A11yNode::new("", a11y::Role::Button, e.label).with_selected(e.selected),
                );
            pressable(row, &e.key, row_radius).press_style(PressStyle::Row)
        })
        .collect();
    let list = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(0.0), rows),
    )
    .key("window.menu.list")
    .frame(
        Some(width - 2.0 * pad),
        Some(r.h - 2.0 * pad),
        Alignment::TOP_LEADING,
    )
    .padding(EdgeInsets::all(pad));
    let glass = glass_surface(&swiftly_design::look_generated::glass::MENUE, r.h, radius);
    let panel = list
        .background(glass, Alignment::CENTER)
        .on_tap_silent(Action::from(GROUND))
        .a11y_label(a11y::Role::List, title)
        .scaled(1.0, feel::menu())
        .scale_about(1.0 - 24.0 / width.max(24.0), if above { 1.0 } else { 0.0 })
        .appear_from(feel::BOX_EXPAND_SCALE, 0.0)
        .exit_to(feel::BOX_EXPAND_SCALE, 0.0)
        .focus_scope(ScopeSpec::trap(focus_id("window.menu")))
        .key("window.menu");
    let catcher = full(
        Node::flexible().paint(Paint::Fill {
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            radius: 0.0,
        }),
        Alignment::CENTER,
    )
    .on_tap_silent(Action::from(dismiss))
    .a11y_hidden();
    Node::zstack(
        Alignment::TOP_LEADING,
        vec![catcher, panel.padding(ins(r.y, r.x, 0.0, 0.0))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Env, Ui, UiEvent};

    #[test]
    fn the_window_is_the_macs_and_gives_way_to_a_small_app() {
        let r = window_rect(Size::new(1636.0, 1023.0));
        assert_eq!((r.w, r.h), (860.0, 640.0));
        assert!((r.x - 388.0).abs() < 0.01 && (r.y - 191.5).abs() < 0.01);
        let r = window_rect(Size::new(800.0, 500.0));
        assert_eq!((r.x, r.y, r.w, r.h), (24.0, 40.0, 752.0, 420.0));
        let p = page_rect(Size::new(800.0, 500.0));
        assert_eq!((p.x, p.y, p.w, p.h), (236.0, 40.0, 540.0, 420.0));
    }

    #[test]
    fn a_menu_hangs_at_its_buttons_end_and_turns_up_at_the_foot() {
        let app = Size::new(1200.0, 800.0);
        let (r, above) = menu_place([900.0, 300.0, 100.0, 28.0], 4, 196.0, app);
        assert_eq!((r.x + r.w, r.y, r.h, above), (1000.0, 336.0, 146.0, false));
        let (r, above) = menu_place([900.0, 700.0, 100.0, 28.0], 4, 196.0, app);
        assert_eq!((r.y + r.h, above), (692.0, true));
        // A long list scrolls; no menu leaves the app.
        let (r, _) = menu_place([10.0, 100.0, 60.0, 28.0], 40, 196.0, app);
        assert_eq!((r.x, r.h), (12.0, 384.0));
    }

    #[test]
    fn the_slider_stands_on_the_step_nearest_to_the_pointer() {
        assert_eq!(slider_step(100.0, 100.0, 5), 0);
        assert_eq!(slider_step(290.0, 100.0, 5), 4);
        assert_eq!(slider_step(195.0, 100.0, 5), 2);
        assert_eq!(slider_step(-50.0, 100.0, 5), 0);
        assert_eq!(slider_step(900.0, 100.0, 1), 0);
    }

    const APP: Size = Size { w: 400.0, h: 100.0 };

    fn shown(view: impl Fn(&Cx) -> Node + 'static) -> Ui<()> {
        let env = Env::new(APP, 1.0, crate::Idiom::Desktop);
        let mut u = Ui::new(
            move |_: &(), _: &Env, cx: &Cx| view(cx),
            (),
            env,
            Cx::deterministic(),
        );
        let _ = u.frame(0.0);
        u
    }

    /// The middle of what `key` covers.
    fn middle(u: &Ui<()>, key: &str) -> (f32, f32) {
        let [x, y, w, h] = u.frame_of(key).expect("it is drawn");
        (x + w / 2.0, y + h / 2.0)
    }

    /// How wide the whole picture is drawn.
    fn extent(u: &mut Ui<()>, at: f64) -> f32 {
        let l = u.frame(at);
        let q = l.quads().iter();
        let (a, b) = q.fold((f32::MAX, f32::MIN), |(a, b), q| {
            (a.min(q.rect.x), b.max(q.rect.max_x()))
        });
        b - a
    }

    #[test]
    fn without_press_scale_a_press_changes_no_size_and_is_still_reported() {
        for key in ["x", "go"] {
            for (still, lazy) in [(false, false), (true, false), (true, true)] {
                let part = move |cx: &Cx| {
                    let icons = Icons::new(cx, 1.0);
                    if key == "x" {
                        close_disc(&icons, "x", "Close")
                    } else {
                        button(cx, &icons, "go", "Go", None, None, true)
                    }
                };
                let mut u = shown(move |cx| {
                    let inner = if lazy {
                        let cx = cx.clone();
                        let item = Size::new(200.0, 60.0);
                        Node::lazy_stack(Axis::Vertical, 0.0, 1, item, 0.0, 0.0, move |_| part(&cx))
                    } else {
                        part(cx)
                    };
                    let page = Node::zstack(Alignment::CENTER, vec![inner]);
                    if still {
                        page.without_press_scale()
                    } else {
                        page
                    }
                });
                let rest = extent(&mut u, 100.0);
                let (x, y) = middle(&u, key);
                u.touch_down(x, y, 200.0);
                let _ = u.frame(400.0);
                let held = extent(&mut u, 900.0);
                if still {
                    assert!(
                        (held - rest).abs() < 0.01,
                        "{key}, lazy {lazy}: {rest} {held}"
                    );
                } else {
                    assert!(held < rest - 0.5, "{key}: {rest} {held}");
                }
                u.touch_up(x, y, 1000.0);
                assert!(
                    u.take_events()
                        .iter()
                        .any(|e| matches!(e, UiEvent::Tap(a) if *a == Action::from(key))),
                    "{key}, still {still}: the tap is reported"
                );
            }
        }
    }

    #[test]
    fn a_slider_that_is_off_is_dimmed_once_and_takes_nothing() {
        let off = |enabled: bool| {
            shown(move |cx| {
                let steps = Steps {
                    at: 1,
                    count: 3,
                    shown: "b",
                    all: &["a", "b", "c"],
                    enabled,
                };
                slider(cx, Color::WHITE, "s", "Size", &steps)
            })
        };
        for enabled in [true, false] {
            let mut u = off(enabled);
            let (x, y) = middle(&u, "s");
            u.touch_down(x, y, 100.0);
            u.touch_move(x + 40.0, y, 150.0);
            u.touch_up(x + 40.0, y, 200.0);
            u.touch_down(x, y, 1000.0);
            u.touch_up(x, y, 1050.0);
            assert_eq!(!u.take_events().is_empty(), enabled, "pan and tap");
            assert_eq!(u.focus_map().get(focus_id("s")).is_some(), enabled, "Tab");
            let nodes = u.a11y_nodes();
            let node = nodes.iter().find(|n| n.role == a11y::Role::Slider);
            let node = node.expect("announced");
            assert_eq!(
                (node.disabled, node.range),
                (!enabled, Some((1.0, 0.0, 2.0)))
            );
            let list = u.frame(3000.0);
            let most = list.quads().iter().map(|q| q.opacity).fold(0.0, f32::max);
            let want = if enabled {
                1.0
            } else {
                feel::DISABLED_OPACITY as f32
            };
            assert!((most - want).abs() < 0.01, "{enabled}: {most}");
        }
    }
}
