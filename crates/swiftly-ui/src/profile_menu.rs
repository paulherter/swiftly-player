//! The small menu under the profile picture of a desktop app's top row (Mac: `MacProfileMenu.swift`): the people signed in here,
//! then rows in groups with a hairline between them. It hangs under the picture, ends with it at the right and grows out of it.
//!
//! Nothing here knows an account: names, pictures, words and the keys of the taps come from the caller.

use swiftly_design::tokens_generated::color as tone;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Size};
use swiftly_render::Color;
use swiftly_text::TextStyle;

use crate::a11y::Role;
use crate::components::{ON_GLASS, color, glass_surface};
use crate::icons::Icons;
use crate::{Action, Cx, Node, PressStyle, corner, feel};

/// `SwiftlyMenuMetric`: the box and its rows.
pub const WIDTH: f32 = 300.0;
const ROW_H: f32 = 44.0;
const PAD: f32 = 12.0;
const GLYPH: f32 = 15.0;
const GLYPH_SLOT: f32 = 18.0;
/// Between the picture's place and the box.
const GAP: f32 = 6.0;
/// `MenuDivider`: the hairline with its room above and below.
const LINE_PAD: f32 = 6.0;
const LINE_H: f32 = 1.0 + 2.0 * LINE_PAD;
/// The share of the height below the picture's window a box may take, and its free edge.
const HEIGHT_SHARE: f32 = 0.72;
const MARGIN: f32 = 12.0;
/// A person's row (`SwiftlySwitcher(.list)`).
const PERSON_H: f32 = 52.0;
const PERSON_PAD: f32 = 16.0;
/// The person's picture.
pub const FACE: f32 = 28.0;

/// The words of the rows: size, weight, tracking.
const TITLE: (f32, u16, f32) = (15.0, 600, 0.14);
const VALUE: (f32, u16, f32) = (17.0, 400, 0.12);
const UNDER: (f32, u16, f32) = (13.0, 400, 0.09);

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

fn words(
    cx: &Cx,
    s: &str,
    (size, weight, tracking): (f32, u16, f32),
    ink: swiftly_design::Colour,
    align: swiftly_text::Align,
) -> Node {
    let style = TextStyle::from(swiftly_design::TextStyle {
        size,
        weight,
        tracking,
        uppercase: false,
    });
    Node::text(cx, s, &style, color(ink), Some(1), align)
}

fn hairline() -> Node {
    wide(
        Node::rect(color(tone::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .padding(ins(LINE_PAD, PAD, LINE_PAD, PAD))
}

fn pressable(row: Node, key: &str, lit: bool) -> Node {
    let row = wide(row, Alignment::LEADING)
        .key(key)
        .on_tap(Action::from(key))
        .hover_surface(color(tone::SURFACE_SELECTED), corner::MENU_ROW)
        .press_style(PressStyle::Row);
    if lit { row.selected(true) } else { row }
}

/// One person of the list.
#[derive(Clone, Copy, Debug)]
pub struct Who<'a> {
    /// The key of the row and of its tap.
    pub key: &'a str,
    /// The name.
    pub name: &'a str,
    /// The quiet line under it.
    pub under: &'a str,
    /// The one in use: it carries the check.
    pub active: bool,
    /// Said after the name of everyone else ("click to switch").
    pub switch: &'a str,
    /// The arrow keys stand on it.
    pub lit: bool,
}

/// One row under the people.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    /// The key of the row and of its tap.
    pub key: &'a str,
    /// Its symbol.
    pub symbol: &'a str,
    /// Its words.
    pub label: &'a str,
    /// The arrow keys stand on it.
    pub lit: bool,
}

/// The keys of the menu's own parts and taps.
#[derive(Clone, Copy, Debug)]
pub struct Keys<'a> {
    /// The whole layer.
    pub menu: &'a str,
    /// The box.
    pub card: &'a str,
    /// The list of people.
    pub people: &'a str,
    /// Tapped beside the box.
    pub close: &'a str,
    /// Tapped on the box between its rows: nothing happens.
    pub nothing: &'a str,
}

/// The first letter of `name`, for someone without a picture.
pub fn letter(cx: &Cx, name: &str) -> Node {
    let initial: String = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    words(
        cx,
        &initial,
        (FACE * 0.42, 600, 0.0),
        tone::TEXT_SECONDARY,
        swiftly_text::Align::Center,
    )
}

/// A person with `face` ([`FACE`] wide), the name and the line under it.
pub fn person_row(cx: &Cx, icons: &Icons, accent: Color, p: &Who<'_>, face: Node) -> Node {
    let face = face
        .frame(Some(FACE), Some(FACE), Alignment::CENTER)
        .background(
            Node::rect(color(tone::SURFACE_RAISED), FACE / 2.0),
            Alignment::CENTER,
        );
    let line = |s: &str, style, ink| words(cx, s, style, ink, swiftly_text::Align::Start);
    let name = if p.active { TITLE } else { VALUE };
    let text = Node::vstack(
        Align::Start,
        Some(2.0),
        vec![
            line(p.name, name, tone::TEXT_PRIMARY),
            line(p.under, UNDER, tone::TEXT_TERTIARY),
        ],
    )
    .layout_priority(1.0);
    let mut kids = vec![face, text, Node::spacer()];
    if p.active {
        kids.push(icons.node("check", 16.5, true, accent));
    }
    let row = Node::hstack(Align::Center, Some(12.0), kids)
        .padding(EdgeInsets::symmetric(PERSON_PAD, 8.0))
        .frame(None, Some(PERSON_H), Alignment::LEADING);
    let spoken = if p.active {
        p.name.to_owned()
    } else {
        format!("{}, {}", p.name, p.switch)
    };
    pressable(row, p.key, p.lit).a11y_label(Role::Button, spoken)
}

fn entry_row(cx: &Cx, icons: &Icons, e: &Entry<'_>) -> Node {
    let row = Node::hstack(
        Align::Center,
        Some(8.0),
        vec![
            icons.node(e.symbol, GLYPH, true, color(ON_GLASS)).frame(
                Some(GLYPH_SLOT),
                None,
                Alignment::CENTER,
            ),
            words(cx, e.label, TITLE, ON_GLASS, swiftly_text::Align::Start)
                .key(format!("{}.words", e.key).as_str())
                .layout_priority(1.0),
            Node::spacer(),
        ],
    )
    .padding(EdgeInsets::symmetric(PAD, 0.0))
    .frame(None, Some(ROW_H), Alignment::LEADING);
    pressable(row, e.key, e.lit).a11y_label(Role::Button, e.label)
}

/// The row an arrow key goes to from `lit` among `rows`: down from nothing is the first, up from nothing the last.
pub fn step(lit: Option<usize>, down: bool, rows: usize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    Some(match (lit, down) {
        (None, true) => 0,
        (None, false) => last,
        (Some(i), true) => (i + 1).min(last),
        (Some(i), false) => i.saturating_sub(1),
    })
}

/// The menu, `width` wide ([`WIDTH`]), in a window of `size` under the picture at `anchor`: `people` ([`person_row`]), then each of `groups` after a
/// hairline. Many people scroll, the groups stay in sight. A click beside it taps `keys.close`.
#[allow(clippy::too_many_arguments)]
pub fn menu(
    cx: &Cx,
    icons: &Icons,
    size: Size,
    width: f32,
    anchor: [f32; 4],
    people: Vec<Node>,
    groups: &[Vec<Entry<'_>>],
    keys: &Keys<'_>,
) -> Node {
    let top = anchor[1] + anchor[3] + GAP;
    let entries: usize = groups.iter().map(Vec::len).sum();
    let fixed = entries as f32 * ROW_H + groups.len() as f32 * LINE_H + 2.0 * corner::MENU_PAD;
    let room = ((size.h - top) * HEIGHT_SHARE).max(ROW_H + fixed);
    let list_h = (people.len() as f32 * PERSON_H).min(room - fixed);
    let inner = width - 2.0 * corner::MENU_PAD;
    let list = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(Align::Start, Some(0.0), people),
    )
    .key(keys.people)
    .frame(Some(inner), Some(list_h), Alignment::TOP_LEADING);
    let mut rows = vec![list];
    for group in groups {
        rows.push(hairline());
        rows.extend(group.iter().map(|e| entry_row(cx, icons, e)));
    }
    let h = list_h + fixed;
    let right = anchor[0] + anchor[2];
    let x = (right - width).clamp(MARGIN, (size.w - width - MARGIN).max(MARGIN));
    let middle = ((anchor[0] + anchor[2] / 2.0 - x) / width).clamp(0.0, 1.0);
    let card = Node::vstack(Align::Start, Some(0.0), rows)
        .padding(EdgeInsets::symmetric(corner::MENU_PAD, corner::MENU_PAD))
        .frame(Some(width), Some(h), Alignment::TOP_LEADING)
        .background(
            glass_surface(
                &swiftly_design::look_generated::glass::MENUE,
                h,
                corner::MENU,
            ),
            Alignment::CENTER,
        )
        .on_tap_silent(Action::from(keys.nothing))
        // A box that takes clicks would be read as one button with every row in its name.
        .a11y_label(Role::Group, "")
        .scaled(1.0, feel::menu())
        .appear_from(feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_to(feel::PANEL_EXPAND_SCALE, 0.0)
        .exit_with(feel::hover())
        .opacity(1.0, feel::menu())
        .scale_about(middle, 0.0)
        .key(keys.card)
        .padding(ins(top, x, 0.0, 0.0));
    let catcher = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0)
        .on_tap_silent(Action::from(keys.close))
        .a11y_hidden();
    Node::zstack(Alignment::TOP_LEADING, vec![catcher, card])
        .frame(Some(size.w), Some(size.h), Alignment::TOP_LEADING)
        .key(keys.menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_stay_in_the_list() {
        assert_eq!(step(None, true, 4), Some(0));
        assert_eq!(step(None, false, 4), Some(3));
        assert_eq!(step(Some(3), true, 4), Some(3));
        assert_eq!(step(Some(0), false, 4), Some(0));
        assert_eq!(step(None, true, 0), None);
    }

    /// The words get the room before the spacer behind them ("Konto hinzufügen" was cut although the row had room).
    #[test]
    fn a_row_gives_its_words_their_whole_width() {
        let cx = Cx::deterministic();
        let icons = Icons::new(&cx, 1.0);
        let label = "Konto hinzufügen";
        let entry = Entry {
            key: "add",
            symbol: "plus",
            label,
            lit: false,
        };
        let both = Node::vstack(
            Align::Start,
            Some(0.0),
            vec![
                words(&cx, label, TITLE, ON_GLASS, swiftly_text::Align::Start).key("free"),
                entry_row(&cx, &icons, &entry).frame(Some(220.0), None, Alignment::LEADING),
            ],
        );
        let env = crate::Env::new(Size::new(600.0, 200.0), 1.0, crate::Idiom::Desktop);
        let ui = crate::Ui::new(
            move |_: &(), _: &crate::Env, _: &Cx| both.clone(),
            (),
            env,
            cx,
        );
        let free = ui.frame_of("free").expect("the words alone")[2];
        let row = ui.frame_of("add.words").expect("the words of the row")[2];
        assert!(row >= free - 0.5, "{row} of {free}");
    }
}
