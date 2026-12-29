//! Menus and popovers: the right-click context menu at the pointer, the More menu, the season picker and other dropdowns
//! anchored to their button. A small raised panel like the Mac's `leap` panels (not a bottom sheet), with keyboard
//! navigation (arrows, Home, End, Return, Esc, type-to-select) and the Mac's insert transition (scale 0.94 about the
//! corner that touches the button, plus opacity, `snappy(0.22)`).
//!
//! Screens own one [`MenuController`] in their state. `open` it from a `UiEvent::Secondary` (anchor: the pointer), a long
//! press or a tap on a button (anchor: the button's rect); route keys to `key` while `is_open`; put `overlay` on top of
//! the page; act on `UiEvent::Tap` with an item's action or on [`DISMISS`].

use crate::anim::Motion;
use crate::components::color;
use crate::cx::Cx;
use crate::env::Env;
use crate::feel;
use crate::view::{Action, Node, Paint};
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, EdgeInsets, Point, Rect, Size};
use swiftly_motion::catalogue::Id;
use swiftly_render::{Color, ShadowStyle};
use swiftly_text::TextStyle;

/// What a tap on the dimming catcher behind the panel (a click outside) reports.
pub const DISMISS: Action = Action(0x706f_705f_6469_736d);

/// One row of a menu.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    /// Reported as `UiEvent::Tap` when the row is chosen.
    pub action: Action,
    /// The text.
    pub label: String,
    /// The shortcut shown at the right edge ("Ctrl+D"), already formatted for the OS.
    pub shortcut: Option<String>,
    /// Greyed out and skipped by the keyboard.
    pub enabled: bool,
    /// Red text (remove, delete).
    pub destructive: bool,
    /// A check mark in front (the current choice in a dropdown).
    pub checked: bool,
    /// The symbol in front of the label (the Mac's `Label(_, systemImage:)`): an icon asset name. A menu in which any row
    /// has one keeps an icon column on every row, so the labels line up.
    pub icon: Option<&'static str>,
    /// The check mark is the app's `check` icon instead of the letter ([`MenuItem::marked`]).
    pub check_icon: bool,
    /// An arrow at the right edge: the row opens a further list.
    pub opens: bool,
    /// The turn and the colour of the ring that stands in for the symbol.
    pub busy: Option<(f32, Color)>,
}

impl MenuItem {
    /// A plain enabled row.
    pub fn new(action: impl Into<Action>, label: impl Into<String>) -> MenuItem {
        MenuItem {
            action: action.into(),
            label: label.into(),
            shortcut: None,
            enabled: true,
            destructive: false,
            checked: false,
            icon: None,
            check_icon: false,
            opens: false,
            busy: None,
        }
    }
    /// With the symbol `name` in front of the label.
    #[must_use]
    pub fn icon(mut self, name: &'static str) -> MenuItem {
        self.icon = Some(name);
        self
    }
    /// With a shortcut label.
    #[must_use]
    pub fn shortcut(mut self, s: impl Into<String>) -> MenuItem {
        self.shortcut = Some(s.into());
        self
    }
    /// Greyed out.
    #[must_use]
    pub fn disabled(mut self) -> MenuItem {
        self.enabled = false;
        self
    }
    /// Red.
    #[must_use]
    pub fn destructive(mut self) -> MenuItem {
        self.destructive = true;
        self
    }
    /// With a check mark.
    #[must_use]
    pub fn checked(mut self, on: bool) -> MenuItem {
        self.checked = on;
        self
    }
    /// With a check mark drawn as the app's `check` icon.
    #[must_use]
    pub fn marked(mut self, on: bool) -> MenuItem {
        self.checked = on;
        self.check_icon = true;
        self
    }
    /// With the arrow of a row that opens a further list.
    #[must_use]
    pub fn opens(mut self) -> MenuItem {
        self.opens = true;
        self
    }
    /// With a spinner instead of the symbol, turned by `turn` (0 to 1).
    #[must_use]
    pub fn busy(mut self, turn: f32, ink: Color) -> MenuItem {
        self.busy = Some((turn, ink));
        self
    }
}

/// A row or a divider.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    /// A row.
    Item(MenuItem),
    /// A hairline between groups.
    Separator,
}

/// A keyboard key a menu understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// Highlight the previous row (wraps).
    Up,
    /// Highlight the next row (wraps).
    Down,
    /// First row.
    Home,
    /// Last row.
    End,
    /// Choose the highlighted row.
    Enter,
    /// Close.
    Escape,
    /// A typed character: jumps to the next row starting with it.
    Char(char),
}

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuOutcome {
    /// Nothing changed.
    None,
    /// The highlight moved to this entry index.
    Highlight(usize),
    /// A row was chosen: report this action and close.
    Activate(Action),
    /// Close without a choice.
    Close,
}

/// Where a menu hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// At the pointer (right click): the top left corner sits on the pointer, flipping at the window edges.
    Pointer(Point),
    /// Under (or above) a button: leading edges aligned, flipping to the trailing edge or upwards when it does not fit.
    Button(Rect),
}

/// Where the panel goes and which corner it grows out of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The panel's frame in window points.
    pub rect: Rect,
    /// The corner touching the anchor, in the panel's unit square: the pivot of the insert transition.
    pub pivot: (f32, f32),
}

/// Places a panel of `size` for `anchor` inside `bounds`, keeping [`feel::MENU_EDGE_MARGIN`] to the window edge.
pub fn place(anchor: Anchor, size: Size, bounds: Rect) -> Placement {
    let m = feel::MENU_EDGE_MARGIN;
    let (min_x, max_x) = (bounds.x + m, bounds.x + bounds.w - m);
    let (min_y, max_y) = (bounds.y + m, bounds.y + bounds.h - m);
    let (mut x, mut y, mut px, mut py);
    match anchor {
        Anchor::Pointer(p) => {
            (x, y, px, py) = (p.x, p.y, 0.0, 0.0);
            if x + size.w > max_x {
                x = p.x - size.w;
                px = 1.0;
            }
            if y + size.h > max_y {
                y = p.y - size.h;
                py = 1.0;
            }
        }
        Anchor::Button(r) => {
            (x, y, px, py) = (r.x, r.y + r.h + feel::MENU_GAP, 0.0, 0.0);
            if x + size.w > max_x {
                x = r.x + r.w - size.w;
                px = 1.0;
            }
            if y + size.h > max_y && r.y - feel::MENU_GAP - size.h >= min_y {
                y = r.y - feel::MENU_GAP - size.h;
                py = 1.0;
            }
        }
    }
    x = x.clamp(min_x, (max_x - size.w).max(min_x));
    y = y.clamp(min_y, (max_y - size.h).max(min_y));
    Placement {
        rect: Rect::new(x, y, size.w, size.h),
        pivot: (px, py),
    }
}

/// The keyboard state of an open menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuState {
    /// The highlighted entry (index into the entries).
    pub highlighted: Option<usize>,
    typed: String,
    typed_at: f64,
}

/// Silence (ms) after which type-to-select starts a new prefix. Source: AppKit menus use about one second, estimated.
pub const TYPE_RESET_MS: f64 = 1000.0;

impl MenuState {
    /// The first enabled row highlighted (what keyboard-opening a menu does).
    pub fn first(entries: &[MenuEntry]) -> MenuState {
        MenuState {
            highlighted: step(entries, None, 1),
            ..MenuState::default()
        }
    }

    /// A key at `now` ms. Disabled rows and separators are skipped; Up and Down wrap.
    pub fn key(&mut self, entries: &[MenuEntry], key: MenuKey, now: f64) -> MenuOutcome {
        let moved = |s: &mut MenuState, to: Option<usize>| match to {
            Some(i) if Some(i) != s.highlighted => {
                s.highlighted = Some(i);
                MenuOutcome::Highlight(i)
            }
            _ => MenuOutcome::None,
        };
        match key {
            MenuKey::Down => {
                let to = step(entries, self.highlighted, 1);
                moved(self, to)
            }
            MenuKey::Up => {
                let to = step(entries, self.highlighted, -1);
                moved(self, to)
            }
            MenuKey::Home => {
                let to = step(entries, None, 1);
                moved(self, to)
            }
            MenuKey::End => {
                let to = step(entries, None, -1);
                moved(self, to)
            }
            MenuKey::Enter => match self.highlighted.and_then(|i| entries.get(i)) {
                Some(MenuEntry::Item(it)) if it.enabled => MenuOutcome::Activate(it.action),
                _ => MenuOutcome::None,
            },
            MenuKey::Escape => MenuOutcome::Close,
            MenuKey::Char(c) => {
                if now - self.typed_at > TYPE_RESET_MS {
                    self.typed.clear();
                }
                self.typed_at = now;
                self.typed.extend(c.to_lowercase());
                let start = self
                    .highlighted
                    .map_or(0, |i| i + usize::from(self.typed.chars().count() == 1));
                let n = entries.len();
                let hit = (0..n).map(|k| (start + k) % n.max(1)).find(|&i| {
                    matches!(&entries[i], MenuEntry::Item(it) if it.enabled
                        && it.label.to_lowercase().starts_with(&self.typed))
                });
                moved(self, hit)
            }
        }
    }
}

/// The next enabled row from `from` in `dir` (1 or -1), wrapping; from `None` it starts at the first (or last) row.
fn step(entries: &[MenuEntry], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = entries.len() as i32;
    if n == 0 {
        return None;
    }
    let mut i = match from {
        Some(i) => i as i32,
        None if dir > 0 => -1,
        None => n,
    };
    for _ in 0..n {
        i = (i + dir).rem_euclid(n);
        if matches!(&entries[i as usize], MenuEntry::Item(it) if it.enabled) {
            return Some(i as usize);
        }
    }
    None
}

fn row_style() -> TextStyle {
    TextStyle::new(13.0, 400)
}

/// The size of the panel for `entries`: as wide as the longest row plus the shortcut column, at least
/// `min_width` (190 for dropdowns).
pub fn panel_size(cx: &Cx, entries: &[MenuEntry], min_width: f32) -> Size {
    let style = row_style();
    let mut text = cx.text.borrow_mut();
    let mut widest = 0.0_f32;
    let mut height = 0.0_f32;
    for e in entries {
        match e {
            MenuEntry::Separator => height += SEPARATOR_HEIGHT,
            MenuEntry::Item(it) => {
                height += feel::MENU_ROW_HEIGHT;
                let l = text.layout(&it.label, &style, None, Some(1), swiftly_text::Align::Start);
                let k = it.shortcut.as_ref().map_or(0.0, |s| {
                    text.layout(s, &style, None, Some(1), swiftly_text::Align::Start)
                        .width()
                });
                // The row always keeps the gap (a spacer) between label and shortcut column.
                let arrow = if it.opens {
                    ARROW_GAP + ARROW_SIZE
                } else {
                    0.0
                };
                widest = widest.max(l.width() + k + SHORTCUT_GAP + arrow);
            }
        }
    }
    let icons = if has_icons(entries) { ICON_COLUMN } else { 0.0 };
    let w = (widest + 2.0 * (ROW_PAD + PANEL_PAD) + CHECK_COLUMN + icons).max(min_width);
    Size::new(w, height + 2.0 * PANEL_PAD)
}

const PANEL_PAD: f32 = 6.0;
const ROW_PAD: f32 = 10.0;
const CHECK_COLUMN: f32 = 18.0;
/// The symbol (13 pt) plus its gap to the label.
const ICON_COLUMN: f32 = 24.0;
const ICON_SIZE: f32 = 13.0;
/// The ring of a row that is busy (`SwiftlyPartsTheme.spinner` less 2).
const RING_SIZE: f32 = 16.0;
/// The check mark as an icon, and the arrow at the end of a row with its gap (`MenuCheckRow`, `MenuValueRow`).
const CHECK_SIZE: f32 = 14.0;
const ARROW_SIZE: f32 = 12.0;
const ARROW_GAP: f32 = 8.0;

/// Whether any row carries a symbol (then every row keeps the column).
pub fn has_icons(entries: &[MenuEntry]) -> bool {
    entries
        .iter()
        .any(|e| matches!(e, MenuEntry::Item(i) if i.icon.is_some() || i.busy.is_some()))
}
const SHORTCUT_GAP: f32 = 24.0;
const SEPARATOR_HEIGHT: f32 = 9.0;

fn quiet() -> Color {
    color(color::TEXT_SECONDARY)
}

/// The panel: rows on a raised rounded rectangle with a hairline and the shared panel shadow.
pub fn panel_node(cx: &Cx, entries: &[MenuEntry], state: &MenuState, size: Size) -> Node {
    panel_node_tinted(cx, entries, state, size, None)
}

/// [`panel_node`] with the page's mood colour under the rows (the Mac's season list: the `reason` ground, the colour of
/// the page at that point, then the translucent white of the other surfaces) instead of the plain raised grey.
pub fn panel_node_tinted(
    cx: &Cx,
    entries: &[MenuEntry],
    state: &MenuState,
    size: Size,
    tint: Option<Color>,
) -> Node {
    let style = row_style();
    let icons = has_icons(entries);
    let rows: Vec<Node> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| match e {
            MenuEntry::Separator => Node::rect(color(color::SURFACE_FOCUS), 0.0)
                .frame(None, Some(1.0), Alignment::CENTER)
                .padding(EdgeInsets {
                    top: 4.0,
                    leading: ROW_PAD,
                    bottom: 4.0,
                    trailing: ROW_PAD,
                })
                .key(1000 + i),
            MenuEntry::Item(it) => {
                item_row(cx, &style, it, state.highlighted == Some(i), icons).key(i)
            }
        })
        .collect();
    let (a, blur, dy) = feel::PANEL_SHADOW;
    let back = Node::flexible()
        .paint(Paint::Shadow {
            style: ShadowStyle {
                color: Color::new(0.0, 0.0, 0.0, a),
                dx: 0.0,
                dy,
                blur,
                spread: 0.0,
            },
            radius: feel::MENU_RADIUS,
        })
        .paint(Paint::Fill {
            color: color(color::SURFACE_RAISED),
            radius: feel::MENU_RADIUS,
        });
    let back = match tint {
        Some(mood) => back
            .paint(Paint::Fill {
                color: color(color::SURFACE_BASE),
                radius: feel::MENU_RADIUS,
            })
            .paint(Paint::Fill {
                color: mood,
                radius: feel::MENU_RADIUS,
            })
            .paint(Paint::Fill {
                color: color(color::SURFACE_TRANSLUCENT),
                radius: feel::MENU_RADIUS,
            }),
        None => back,
    };
    let back = back.paint(Paint::Stroke {
        color: color(color::SURFACE_FOCUS),
        width: 1.0,
        radius: feel::MENU_RADIUS,
    });
    Node::vstack(Align::Start, Some(0.0), rows)
        .padding(EdgeInsets {
            top: PANEL_PAD,
            leading: PANEL_PAD,
            bottom: PANEL_PAD,
            trailing: PANEL_PAD,
        })
        .background(back, Alignment::CENTER)
        .frame(Some(size.w), Some(size.h), Alignment::TOP_LEADING)
}

/// The Mac's season list (`SeasonSelection`, `SeriesView.swift:585-666`): rows 32 high (`Theme.rowHeight`), 12 at the sides,
/// 4 above and below the rows, the name in 15 regular (quiet; the chosen one in primary), a 14 wide check mark at the
/// right, a corner of `radius.area`, the raised surface with the page tone under it and a hairline, no shadow.
pub fn flow_list_node(
    cx: &Cx,
    entries: &[MenuEntry],
    state: &MenuState,
    width: f32,
    tint: Option<Color>,
) -> Node {
    use swiftly_design::tokens_generated::desktop::{SPACE_MD, SPACE_SM, SPACE_XS};
    let style = TextStyle::new(15.0, 400);
    let rows: Vec<Node> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let MenuEntry::Item(it) = e else { return None };
            let ink = if it.checked {
                color(color::TEXT_PRIMARY)
            } else {
                color(color::TEXT_SECONDARY)
            };
            let mut cells = vec![
                Node::text(
                    cx,
                    &it.label,
                    &style,
                    ink,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .frame(None, None, Alignment::LEADING),
                Node::spacer_min(0.0).layout_priority(-1.0),
            ];
            if it.checked {
                cells.push(
                    crate::icons::Icons::new(cx, cx.scale.get())
                        .node("check", 14.0, true, color(color::TEXT_PRIMARY))
                        .frame(Some(14.0), Some(14.0), Alignment::CENTER),
                );
            }
            let row = Node::hstack(Align::Center, Some(SPACE_SM), cells)
                .padding(EdgeInsets {
                    top: 0.0,
                    leading: SPACE_MD,
                    bottom: 0.0,
                    trailing: SPACE_MD,
                })
                .frame(None, Some(32.0), Alignment::LEADING)
                .hover_surface(Color::new(1.0, 1.0, 1.0, feel::HOVER_SURFACE_ALPHA), 0.0)
                .selected(state.highlighted == Some(i))
                .on_tap(it.action)
                .press_style(crate::interact::PressStyle::Row);
            Some(row.key(i))
        })
        .collect();
    let radius = crate::corner::AREA;
    let mut back = Node::flexible().paint(Paint::Fill {
        color: color(color::SURFACE_RAISED),
        radius,
    });
    if let Some(mood) = tint {
        for c in [
            color(color::SURFACE_BASE),
            mood,
            color(color::SURFACE_TRANSLUCENT),
        ] {
            back = back.paint(Paint::Fill { color: c, radius });
        }
    }
    let back = back.paint(Paint::Stroke {
        color: color(color::BORDER_EDGE),
        width: 1.0,
        radius,
    });
    Node::vstack(Align::Start, Some(0.0), rows)
        .padding(EdgeInsets {
            top: SPACE_XS,
            leading: 0.0,
            bottom: SPACE_XS,
            trailing: 0.0,
        })
        .frame(Some(width), None, Alignment::TOP_LEADING)
        .background(back, Alignment::CENTER)
        .key("flow-list")
}

fn item_row(cx: &Cx, style: &TextStyle, it: &MenuItem, highlighted: bool, icons: bool) -> Node {
    let ink = if !it.enabled {
        color(color::TEXT_TERTIARY)
    } else if it.destructive {
        color(color::STATE_ERROR)
    } else {
        color(color::TEXT_PRIMARY)
    };
    let drawn = || crate::icons::Icons::new(cx, cx.scale.get());
    let check = if it.checked && it.check_icon {
        drawn().node("check", CHECK_SIZE, true, ink)
    } else if it.checked {
        Node::text(
            cx,
            "\u{2713}",
            style,
            ink,
            Some(1),
            swiftly_text::Align::Start,
        )
    } else {
        Node::spacer()
    }
    .frame(Some(CHECK_COLUMN), None, Alignment::LEADING);
    let mut cells = vec![check];
    if icons {
        let glyph = match (it.busy, it.icon) {
            (Some((turn, ink)), _) => crate::components::turning_ring(turn, RING_SIZE, ink),
            (None, Some(name)) => drawn().node(name, ICON_SIZE, true, ink).frame(
                Some(ICON_SIZE),
                Some(ICON_SIZE),
                Alignment::CENTER,
            ),
            (None, None) => Node::spacer().frame(Some(ICON_SIZE), None, Alignment::CENTER),
        };
        cells.push(glyph.frame(Some(ICON_COLUMN), None, Alignment::LEADING));
    }
    cells.extend([
        // The panel is measured to fit the label: it never shrinks to an ellipsis because the spacer shares the row.
        Node::text(
            cx,
            &it.label,
            style,
            ink,
            Some(1),
            swiftly_text::Align::Start,
        )
        .fixed_size(true, false),
        Node::spacer_min(SHORTCUT_GAP),
    ]);
    if let Some(s) = &it.shortcut {
        cells.push(
            Node::text(cx, s, style, quiet(), Some(1), swiftly_text::Align::End)
                .fixed_size(true, false),
        );
    }
    if it.opens {
        let arrow = drawn().node("caret-right", ARROW_SIZE, true, color(color::TEXT_TERTIARY));
        cells.push(arrow.padding(EdgeInsets {
            top: 0.0,
            leading: ARROW_GAP,
            bottom: 0.0,
            trailing: 0.0,
        }));
    }
    let row = Node::hstack(Align::Center, Some(0.0), cells)
        .padding(EdgeInsets {
            top: 0.0,
            leading: ROW_PAD - 4.0,
            bottom: 0.0,
            trailing: ROW_PAD,
        })
        .frame(None, Some(feel::MENU_ROW_HEIGHT), Alignment::LEADING);
    let mut row = row.hover_surface(
        Color::new(1.0, 1.0, 1.0, feel::HOVER_SURFACE_ALPHA),
        feel::MENU_ITEM_RADIUS,
    );
    row = row.selected(highlighted && it.enabled);
    if it.enabled {
        row = row
            .on_tap(it.action)
            .press_style(crate::interact::PressStyle::Row);
    } else {
        row = row.disabled(false);
    }
    row
}

/// The open state of one menu a screen owns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuController {
    open: Option<Open>,
}

#[derive(Clone, Debug, PartialEq)]
struct Open {
    entries: Vec<MenuEntry>,
    state: MenuState,
    anchor: Anchor,
    min_width: f32,
    tint: Option<Color>,
    /// A list that sits in the page's flow (the series page's season list) instead of floating over it: the page draws it
    /// with [`MenuController::flow_panel`] and [`MenuController::overlay`] stays empty.
    flow: bool,
    /// The title of a choice the page draws as its box at the click ([`MenuController::boxed`]); [`MenuController::overlay`]
    /// stays empty.
    title: Option<String>,
}

/// A choice shown as the page's box at the click instead of a panel at a button.
#[derive(Clone, Copy, Debug)]
pub struct BoxedMenu<'a> {
    /// The heading of the box.
    pub title: &'a str,
    /// The click it was opened with.
    pub at: Point,
    /// The rows.
    pub entries: &'a [MenuEntry],
    /// The row the keyboard is on.
    pub highlighted: Option<usize>,
}

impl MenuController {
    /// A closed menu.
    pub fn new() -> MenuController {
        MenuController::default()
    }
    /// Whether a menu is showing (keys go to [`key`](Self::key), the rest of the page is blocked by the catcher).
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    /// Opens a menu. `keyboard` highlights the first row at once (opened from the keyboard); a pointer-opened menu starts
    /// without a highlight until the first arrow key or hover.
    pub fn open(
        &mut self,
        entries: Vec<MenuEntry>,
        anchor: Anchor,
        min_width: f32,
        keyboard: bool,
    ) {
        let state = if keyboard {
            MenuState::first(&entries)
        } else {
            MenuState::default()
        };
        self.open = Some(Open {
            entries,
            state,
            anchor,
            min_width,
            tint: None,
            flow: false,
            title: None,
        });
    }
    /// Opens `entries` as a choice with a title that the page draws itself, as a box at the click `at`. Keys and `close` work
    /// as for a floating menu.
    pub fn open_boxed(&mut self, entries: Vec<MenuEntry>, title: impl Into<String>, at: Point) {
        self.open(entries, Anchor::Pointer(at), 0.0, false);
        if let Some(o) = self.open.as_mut() {
            o.title = Some(title.into());
        }
    }
    /// The open choice the page draws as a box.
    pub fn boxed(&self) -> Option<BoxedMenu<'_>> {
        let o = self.open.as_ref()?;
        let Anchor::Pointer(at) = o.anchor else {
            return None;
        };
        Some(BoxedMenu {
            title: o.title.as_deref()?,
            at,
            entries: &o.entries,
            highlighted: o.state.highlighted,
        })
    }
    /// Opens `entries` as a list in the page's flow (`SeasonSelection` on the Mac: it pushes what follows down). Keys,
    /// `close` and `set_tint` work as for a floating menu; the page places [`flow_panel`](Self::flow_panel) itself.
    pub fn open_flow(&mut self, entries: Vec<MenuEntry>, width: f32, keyboard: bool) {
        self.open(
            entries,
            Anchor::Pointer(Point::new(0.0, 0.0)),
            width,
            keyboard,
        );
        if let Some(o) = self.open.as_mut() {
            o.flow = true;
        }
    }
    /// The open menu is a list in the page's flow.
    pub fn is_flow(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.flow)
    }
    /// The in-flow list of an open flow menu (see [`flow_list_node`]).
    pub fn flow_panel(&self, cx: &Cx) -> Option<Node> {
        let o = self.open.as_ref().filter(|o| o.flow)?;
        // The same growth out of the top left corner as the floating panels.
        let menu = feel::menu();
        Some(
            flow_list_node(cx, &o.entries, &o.state, o.min_width, o.tint)
                .scaled(1.0, menu)
                .appear_from(feel::PANEL_EXPAND_SCALE, 0.0)
                .exit_to(feel::PANEL_EXPAND_SCALE, 0.0)
                .exit_with(feel::hover())
                .opacity(1.0, menu)
                .scale_about(0.0, 0.0),
        )
    }
    /// Puts the page's mood colour under the rows of the open menu (see [`panel_node_tinted`]); `None` keeps the plain
    /// raised grey. Call it after [`open`](Self::open).
    pub fn set_tint(&mut self, tint: Option<Color>) {
        if let Some(o) = self.open.as_mut() {
            o.tint = tint;
        }
    }
    /// Puts other rows into the open menu, which stays where it hangs; the highlight stays on its row. A closed menu stays
    /// closed.
    pub fn replace(&mut self, entries: Vec<MenuEntry>) {
        let Some(o) = self.open.as_mut() else {
            return;
        };
        let action = |e: &MenuEntry| match e {
            MenuEntry::Item(it) if it.enabled => Some(it.action),
            _ => None,
        };
        let lit = o
            .state
            .highlighted
            .and_then(|i| o.entries.get(i))
            .and_then(action);
        o.state.highlighted =
            lit.and_then(|lit| entries.iter().position(|e| action(e) == Some(lit)));
        o.entries = entries;
    }
    /// Closes the menu.
    pub fn close(&mut self) {
        self.open = None;
    }
    /// A key for the open menu; closes it on a choice or Esc. The outcome says what the screen must do.
    pub fn key(&mut self, key: MenuKey, now: f64) -> MenuOutcome {
        let Some(o) = self.open.as_mut() else {
            return MenuOutcome::None;
        };
        let out = o.state.key(&o.entries, key, now);
        if matches!(out, MenuOutcome::Activate(_) | MenuOutcome::Close) {
            self.open = None;
        }
        out
    }
    /// Moves the highlight of the open menu to its first enabled checked row (the current choice), so a menu opened by
    /// the keyboard starts on it and Enter keeps it. No checked row, or a closed menu: nothing changes.
    pub fn highlight_checked(&mut self) {
        if let Some(o) = self.open.as_mut()
            && let Some(i) = o
                .entries
                .iter()
                .position(|e| matches!(e, MenuEntry::Item(it) if it.checked && it.enabled))
        {
            o.state.highlighted = Some(i);
        }
    }
    /// The highlighted entry index.
    pub fn highlighted(&self) -> Option<usize> {
        self.open.as_ref().and_then(|o| o.state.highlighted)
    }
    /// The overlay for the window, or `None` when closed: a catcher over the whole window (a tap reports [`DISMISS`])
    /// and the panel at its [`Placement`], growing out of its corner.
    pub fn overlay(&self, cx: &Cx, env: &Env) -> Option<Node> {
        let o = self
            .open
            .as_ref()
            .filter(|o| !o.flow && o.title.is_none())?;
        let size = panel_size(cx, &o.entries, o.min_width);
        let bounds = Rect::new(0.0, 0.0, env.size.w, env.size.h);
        let at = place(o.anchor, size, bounds);
        // A menu opened at the pointer is the system's (`.contextMenu`): it appears at once and fades out after a choice
        // (`NativeFade`). One anchored to a button is the app's own panel: it grows out of the button's corner
        // with `menu` and shrinks back with `quick`.
        let native = matches!(o.anchor, Anchor::Pointer(_));
        let panel = panel_node_tinted(cx, &o.entries, &o.state, size, o.tint);
        let panel = if native {
            let fade = Motion::of(Id::NativeFade);
            panel.scaled(1.0, fade).exit_to(1.0, 0.0).opacity(1.0, fade)
        } else {
            let menu = feel::menu();
            panel
                .scaled(1.0, menu)
                .appear_from(feel::PANEL_EXPAND_SCALE, 0.0)
                .exit_to(feel::PANEL_EXPAND_SCALE, 0.0)
                .exit_with(feel::hover())
                .opacity(1.0, menu)
        };
        let panel = panel
            .scale_about(at.pivot.0, at.pivot.1)
            .key("menu-panel")
            .padding(EdgeInsets {
                top: at.rect.y,
                leading: at.rect.x,
                bottom: 0.0,
                trailing: 0.0,
            });
        let catcher = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0)
            .on_tap_silent(DISMISS)
            .on_secondary(DISMISS)
            .key("menu-catcher");
        Some(
            Node::zstack(Alignment::TOP_LEADING, vec![catcher, panel])
                .frame(Some(env.size.w), Some(env.size.h), Alignment::TOP_LEADING)
                .key("menu-overlay"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<MenuEntry> {
        vec![
            MenuEntry::Item(MenuItem::new("play", "Abspielen")),
            MenuEntry::Item(MenuItem::new("info", "Info").shortcut("Ctrl+I")),
            MenuEntry::Separator,
            MenuEntry::Item(MenuItem::new("gone", "Entfernen").disabled()),
            MenuEntry::Item(MenuItem::new("del", "Aus der Liste entfernen").destructive()),
        ]
    }

    #[test]
    fn keys_skip_separators_and_disabled_rows_and_wrap() {
        let e = entries();
        let mut s = MenuState::default();
        assert_eq!(s.key(&e, MenuKey::Down, 0.0), MenuOutcome::Highlight(0));
        assert_eq!(s.key(&e, MenuKey::Down, 0.0), MenuOutcome::Highlight(1));
        assert_eq!(
            s.key(&e, MenuKey::Down, 0.0),
            MenuOutcome::Highlight(4),
            "skips the divider and the disabled row"
        );
        assert_eq!(
            s.key(&e, MenuKey::Down, 0.0),
            MenuOutcome::Highlight(0),
            "wraps"
        );
        assert_eq!(s.key(&e, MenuKey::Up, 0.0), MenuOutcome::Highlight(4));
        assert_eq!(s.key(&e, MenuKey::Home, 0.0), MenuOutcome::Highlight(0));
        assert_eq!(s.key(&e, MenuKey::End, 0.0), MenuOutcome::Highlight(4));
        assert_eq!(
            s.key(&e, MenuKey::Enter, 0.0),
            MenuOutcome::Activate(Action::from("del"))
        );
        assert_eq!(s.key(&e, MenuKey::Escape, 0.0), MenuOutcome::Close);
    }

    #[test]
    fn a_label_of_the_list_is_whole_in_a_box_just_wide_enough() {
        use swiftly_design::tokens_generated::desktop::{SPACE_MD, SPACE_SM};
        let label = "Zuletzt hinzugefügt";
        let text = Cx::deterministic()
            .measure_text(
                label,
                &TextStyle::new(15.0, 400),
                Some(1),
                swiftly_layout::Proposal::NIL,
            )
            .w;
        // Label, gap, check mark, and the row's own margins, against a box with room to spare.
        let tight = (text + 2.0 * SPACE_MD + 2.0 * SPACE_SM + 14.0).ceil() + 1.0;
        let glyphs = |w: f32| -> Vec<(i32, i32)> {
            let mut u = crate::Ui::new(
                move |_: &(), _: &Env, cx: &Cx| {
                    let rows = [MenuEntry::Item(MenuItem::new("a", label).checked(true))];
                    flow_list_node(cx, &rows, &MenuState::default(), w, None)
                },
                (),
                Env::new(Size::new(w, 60.0), 1.0, crate::Idiom::Desktop),
                Cx::deterministic(),
            );
            u.frame(0.0)
                .quads()
                .iter()
                .filter(|q| q.kind == swiftly_render::QuadKind::Glyph)
                .filter(|q| q.rect.x < SPACE_MD + text)
                .map(|q| (q.rect.x.round() as i32, q.rect.w.round() as i32))
                .collect()
        };
        assert_eq!(glyphs(tight), glyphs(600.0));
    }

    #[test]
    fn a_keyboard_opened_menu_can_start_on_its_checked_row() {
        let rows = vec![
            MenuEntry::Item(MenuItem::new("a", "A")),
            MenuEntry::Item(MenuItem::new("b", "B").checked(true)),
            MenuEntry::Item(MenuItem::new("c", "C")),
        ];
        let mut menu = MenuController::new();
        menu.highlight_checked();
        assert_eq!(menu.highlighted(), None, "a closed menu stays untouched");
        menu.open(
            rows.clone(),
            Anchor::Pointer(swiftly_layout::Point::new(0.0, 0.0)),
            100.0,
            true,
        );
        assert_eq!(
            menu.highlighted(),
            Some(0),
            "the plain keyboard start is the first row"
        );
        menu.highlight_checked();
        assert_eq!(menu.highlighted(), Some(1));
        assert_eq!(
            menu.key(MenuKey::Enter, 0.0),
            MenuOutcome::Activate(Action::from("b"))
        );
        // No checked row: the highlight stays where it was.
        let plain = vec![
            MenuEntry::Item(MenuItem::new("a", "A")),
            MenuEntry::Item(MenuItem::new("b", "B")),
        ];
        menu.open(
            plain,
            Anchor::Pointer(swiftly_layout::Point::new(0.0, 0.0)),
            100.0,
            true,
        );
        menu.highlight_checked();
        assert_eq!(menu.highlighted(), Some(0));
    }

    #[test]
    fn other_rows_keep_the_highlight_on_its_row() {
        let row = |key: &str| MenuEntry::Item(MenuItem::new(key, key));
        let mut menu = MenuController::new();
        menu.replace(vec![row("a")]);
        assert!(!menu.is_open(), "a closed menu stays closed");
        let at = Anchor::Pointer(swiftly_layout::Point::new(0.0, 0.0));
        menu.open(vec![row("a"), row("b")], at, 100.0, true);
        menu.replace(vec![row("new"), row("a")]);
        assert_eq!(menu.highlighted(), Some(1));
        menu.replace(vec![row("new")]);
        assert_eq!(menu.highlighted(), None);
    }

    #[test]
    fn typing_jumps_to_the_row_with_that_prefix_and_restarts_after_silence() {
        let e = entries();
        let mut s = MenuState::default();
        assert_eq!(
            s.key(&e, MenuKey::Char('i'), 0.0),
            MenuOutcome::Highlight(1)
        );
        assert_eq!(
            s.key(&e, MenuKey::Char('n'), 100.0),
            MenuOutcome::None,
            "\"in\" is still Info"
        );
        assert_eq!(
            s.key(&e, MenuKey::Char('a'), 2000.0),
            MenuOutcome::Highlight(4),
            "a new prefix: Aus der Liste"
        );
        assert_eq!(
            s.key(&e, MenuKey::Char('e'), 5000.0),
            MenuOutcome::None,
            "the disabled Entfernen never matches"
        );
    }

    #[test]
    fn a_pointer_menu_flips_at_the_window_edges() {
        let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
        let size = Size::new(200.0, 150.0);
        let a = place(Anchor::Pointer(Point::new(100.0, 100.0)), size, bounds);
        assert_eq!((a.rect.x, a.rect.y, a.pivot), (100.0, 100.0, (0.0, 0.0)));
        let b = place(Anchor::Pointer(Point::new(700.0, 550.0)), size, bounds);
        assert_eq!((b.rect.x, b.rect.y, b.pivot), (500.0, 400.0, (1.0, 1.0)));
        assert!(b.rect.x + b.rect.w <= 792.0 && b.rect.y + b.rect.h <= 592.0);
    }

    #[test]
    fn a_button_menu_hangs_below_flips_to_the_trailing_edge_and_goes_up_when_needed() {
        let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
        let size = Size::new(190.0, 200.0);
        let below = place(
            Anchor::Button(Rect::new(100.0, 50.0, 120.0, 34.0)),
            size,
            bounds,
        );
        assert_eq!(
            (below.rect.x, below.rect.y, below.pivot),
            (100.0, 88.0, (0.0, 0.0))
        );
        let right = place(
            Anchor::Button(Rect::new(700.0, 50.0, 90.0, 34.0)),
            size,
            bounds,
        );
        assert_eq!(
            (right.rect.x, right.pivot.0),
            (600.0, 1.0),
            "aligned to the button's trailing edge"
        );
        let up = place(
            Anchor::Button(Rect::new(100.0, 500.0, 120.0, 34.0)),
            size,
            bounds,
        );
        assert_eq!((up.rect.y, up.pivot.1), (296.0, 1.0));
    }

    fn paints(n: &Node, f: &dyn Fn(&Paint) -> bool) -> usize {
        n.paint.iter().filter(|p| f(p)).count()
            + n.children.iter().map(|c| paints(c, f)).sum::<usize>()
    }

    #[test]
    fn a_menu_with_symbols_keeps_an_icon_column_on_every_row_and_draws_one_per_symbol() {
        let cx = Cx::deterministic();
        let plain = vec![
            MenuEntry::Item(MenuItem::new("a", "Abspielen")),
            MenuEntry::Item(MenuItem::new("b", "Info")),
        ];
        let iconic = vec![
            MenuEntry::Item(MenuItem::new("a", "Abspielen").icon("play.fill")),
            MenuEntry::Item(MenuItem::new("b", "Info")),
        ];
        let (w0, w1) = (
            panel_size(&cx, &plain, 0.0).w,
            panel_size(&cx, &iconic, 0.0).w,
        );
        assert!(
            w1 - w0 >= ICON_COLUMN - 0.5,
            "the column widens the panel: {w0} -> {w1}"
        );
        let state = MenuState::default();
        let image = |p: &Paint| matches!(p, Paint::Image { .. });
        let none = panel_node(&cx, &plain, &state, panel_size(&cx, &plain, 0.0));
        let some = panel_node(&cx, &iconic, &state, panel_size(&cx, &iconic, 0.0));
        assert_eq!(paints(&none, &image), 0);
        assert_eq!(
            paints(&some, &image),
            1,
            "one symbol, the plain row only reserves room"
        );
    }

    #[test]
    fn a_drawn_check_an_arrow_and_a_spinner_are_pictures_and_the_plain_check_stays_text() {
        let cx = Cx::deterministic();
        let state = MenuState::default();
        let images = |item: MenuItem| {
            let e = [MenuEntry::Item(item)];
            let panel = panel_node(&cx, &e, &state, panel_size(&cx, &e, 0.0));
            paints(&panel, &|p| matches!(p, Paint::Image { .. }))
        };
        let row = || MenuItem::new("a", "Equalizer");
        assert_eq!(images(row().checked(true)), 0);
        assert_eq!(images(row().marked(true)), 1);
        assert_eq!(images(row().marked(false)), 0);
        assert_eq!(images(row().shortcut("Rock").opens()), 1);
        let e = [MenuEntry::Item(row().busy(0.5, Color::CLEAR))];
        let panel = panel_node(&cx, &e, &state, panel_size(&cx, &e, 0.0));
        assert!(paints(&panel, &|p| matches!(p, Paint::Arc { .. })) > 0);
    }

    #[test]
    fn a_tinted_panel_lays_the_page_colour_and_the_surface_white_over_the_raised_grey() {
        let cx = Cx::deterministic();
        let e = entries();
        let size = panel_size(&cx, &e, 0.0);
        let state = MenuState::default();
        let fill = |p: &Paint| matches!(p, Paint::Fill { .. });
        let plain = panel_node(&cx, &e, &state, size);
        let tinted = panel_node_tinted(&cx, &e, &state, size, Some(Color::new(0.1, 0.2, 0.4, 1.0)));
        assert_eq!(paints(&tinted, &fill), paints(&plain, &fill) + 3);
    }
}
