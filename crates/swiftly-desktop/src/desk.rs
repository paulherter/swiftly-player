//! Desktop-only chrome shared by the tab screens: shortcut hints, the tile context menu as an anchored popover (the Mac's
//! `TileMenuMac`), and the two history arrows of the 52 pt strip (`NavArrows`). Numbers live in `swiftly_ui::feel` and
//! `swiftly_design::tokens::desktop`; the sources are `mac-spec/A-home-library-search-navigation.md` sections 2, 5, 9.

use crate::home::{self, Form};
use crate::tile_menu::{self, Cx as TCx, Entry};
use std::rc::Rc;
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_layout::{Align, Alignment, EdgeInsets, Point};
use swiftly_motion::Os;
use swiftly_render::{Color, DrawList};
use swiftly_ui::components::color;
use swiftly_ui::popover::{
    self, Anchor, MenuController, MenuEntry, MenuItem, MenuKey, MenuOutcome,
};
use swiftly_ui::{Action, Cx, Env, Node, Ui, feel};
use swiftly_vm::Tile;

/// 0 = the running OS; 1 = Mac glyphs, 2 = Ctrl text (set by [`force_hint_os`]).
static HINT_OS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Makes every shortcut hint of this process read like `os`. Only the Mac-made frame goldens use it, so they hold on
/// Windows and Linux too, where the real hints say "Ctrl+1" instead of the Mac glyph (that text is correct there).
pub fn force_hint_os(os: Os) {
    HINT_OS.store(
        if os == Os::MacOs { 1 } else { 2 },
        std::sync::atomic::Ordering::Relaxed,
    );
}

fn hint_os() -> Os {
    match HINT_OS.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Os::MacOs,
        2 => Os::Linux,
        _ => Os::current(),
    }
}

/// The shortcut text of "Cmd+`key`": "Ctrl+1" on Windows and Linux, the Mac glyphs on the Mac.
pub fn hint(key: &str) -> String {
    hint_for(hint_os(), key, false)
}

/// Same for "Cmd+Shift+`key`".
pub fn hint_shift(key: &str) -> String {
    hint_for(hint_os(), key, true)
}

/// The text of a shortcut for `os`.
pub fn hint_for(os: Os, key: &str, shift: bool) -> String {
    if os == Os::MacOs {
        format!("{}\u{2318}{key}", if shift { "\u{21E7}" } else { "" })
    } else {
        format!("Ctrl+{}{key}", if shift { "Shift+" } else { "" })
    }
}

/// Prefix of the actions of the context menu rows.
const ROW: &str = "ctxm.";
const DEVICE_ROW: &str = "ctxd.";

/// The open tile context menu of one screen: the entries come from [`tile_menu::entries`], drawn as a small
/// anchored panel.
#[derive(Clone, Default, PartialEq)]
pub struct TileMenu {
    ctl: MenuController,
    id: Option<String>,
    entries: Vec<Entry>,
    /// Whether the title was on the watchlist when the menu opened (the row said "Gemerkt").
    favourite: bool,
    /// The devices of an open "Abspielen auf \u{2026}" list: id and name, in row order.
    devices: Vec<(String, String)>,
}

/// What a tap or key on the menu decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    /// The row `index` of the entries of title `id` was chosen.
    Row(String, usize),
    /// The device `.1` of the open device list of title `.0` was chosen.
    Device(String, String),
    /// The menu closed without a choice.
    Closed,
}

impl TileMenu {
    /// Whether the menu is showing.
    pub fn is_open(&self) -> bool {
        self.ctl.is_open()
    }

    /// Opens the menu of `tile` at window point `p` (a right click) or under a keyboard focus. False when the title has no
    /// menu.
    pub fn open(&mut self, tile: &Tile, host: &TCx, p: Point, keyboard: bool) -> bool {
        let entries = tile_menu::entries(Form::Desktop, host, Some(tile));
        if entries.is_empty() {
            return false;
        }
        let rows = tile_rows(&entries, tile, host, ROW);
        self.ctl.open(rows, Anchor::Pointer(p), 0.0, keyboard);
        self.id = Some(tile.id.clone());
        self.entries = entries;
        self.favourite = host.favourite;
        true
    }

    /// Whether the open menu was built for a title on the watchlist (what its "Merken" row said).
    pub fn favourite(&self) -> bool {
        self.favourite
    }

    /// Opens the device list of "Abspielen auf \u{2026}" for `title` at window point `p`.
    pub fn open_devices(
        &mut self,
        title: &str,
        devices: &[(String, String)],
        p: Point,
        keyboard: bool,
    ) {
        let rows = device_menu(devices, DEVICE_ROW);
        self.ctl.open(rows, Anchor::Pointer(p), 0.0, keyboard);
        self.id = Some(title.to_owned());
        self.entries = Vec::new();
        self.devices = devices.to_vec();
    }

    /// The device behind an activated row action of the device list.
    fn device_of(&self, a: &Action) -> Option<(String, String)> {
        let i = (0..self.devices.len())
            .find(|i| *a == Action::from(format!("{DEVICE_ROW}{i}").as_str()))?;
        Some((
            self.id.clone().unwrap_or_default(),
            self.devices[i].0.clone(),
        ))
    }

    /// The entry behind row `index` of the open menu.
    pub fn entry(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    /// The shortcut of an entry was pressed while the menu is open: chooses its row like a click would. `None` when the
    /// menu is closed, shows a device list, or has no such row (the key then does nothing).
    pub fn pick_entry(&mut self, entry: &Entry) -> Option<Pick> {
        if !self.ctl.is_open() || !self.devices.is_empty() {
            return None;
        }
        let i = self.entries.iter().position(|e| e == entry)?;
        let id = self.id.clone().unwrap_or_default();
        self.close();
        Some(Pick::Row(id, i))
    }

    /// The panel and its catcher for the top of the page, or `None` when closed.
    pub fn overlay(&self, cx: &Cx, env: &Env) -> Option<Node> {
        self.ctl.overlay(cx, env)
    }

    /// A tap that came from the UI: a row, or the catcher outside (closes).
    pub fn tap(&mut self, a: &Action) -> Option<Pick> {
        if !self.ctl.is_open() {
            return None;
        }
        if *a == popover::DISMISS {
            self.close();
            return Some(Pick::Closed);
        }
        if let Some((title, device)) = self.device_of(a) {
            self.close();
            return Some(Pick::Device(title, device));
        }
        let i =
            (0..self.entries.len()).find(|i| *a == Action::from(format!("{ROW}{i}").as_str()))?;
        let id = self.id.clone().unwrap_or_default();
        self.close();
        Some(Pick::Row(id, i))
    }

    /// A key for the open menu.
    pub fn key(&mut self, key: MenuKey, now: f64) -> Option<Pick> {
        let id = self.id.clone().unwrap_or_default();
        match self.ctl.key(key, now) {
            MenuOutcome::Activate(a) => {
                if let Some((title, device)) = self.device_of(&a) {
                    self.close();
                    return Some(Pick::Device(title, device));
                }
                let i = (0..self.entries.len())
                    .find(|i| a == Action::from(format!("{ROW}{i}").as_str()))?;
                self.close();
                Some(Pick::Row(id, i))
            }
            MenuOutcome::Close => {
                self.close();
                Some(Pick::Closed)
            }
            _ => None,
        }
    }

    /// Closes the menu.
    pub fn close(&mut self) {
        self.ctl.close();
        self.id = None;
        self.devices.clear();
    }
}

/// Whether the two history arrows are drawn. The Catalyst Mac app has none (a page has its own back button on its top row), so
/// they stay off; the key and mouse-button history still works.
pub const ARROWS_SHOWN: bool = false;

/// The two history arrows (`NavArrows`, Mac `MacComponents.swift:888`): two 30 x 28 buttons side by side (`HStack(spacing: 0)`,
/// `MacComponents.swift:197`) at the left edge (20), vertically centred in the 52 pt strip, chevrons 16/500, hover surface
/// radius 6, disabled ones at 35 %.
pub struct NavArrows {
    ui: Ui<(bool, bool, u32)>,
}

/// Where the arrows sit: `(x, y, w, h)` in window points (`MainView.swift:173-204`: the content column starts right after the
/// sidebar (no edge column), the pair sits `Spacing.page` = 20 pt in and is centred in the 52 pt row: 240, 12 with the open
/// 220 pt sidebar). The column moves with the sidebar when it is folded away ([`crate::sidebar_width`]); the Mac's extra 78 pt
/// for the traffic lights do not exist here (the window buttons stand at the right edge).
pub fn arrows_rect() -> [f32; 4] {
    [crate::sidebar_width::width() + 20.0, 12.0, 60.0, 28.0]
}

fn arrow(
    icons: &swiftly_ui::icons::Icons,
    name: &str,
    label: &str,
    key: &str,
    enabled: bool,
) -> Node {
    // `Theme.font` (`MacComponents.swift:219`): text.primary (245, 245, 247), not pure white; the disabled one is it at 35 %.
    let c = swiftly_ui::components::color(swiftly_design::tokens_generated::color::TEXT_PRIMARY);
    let hover = Color::new(1.0, 1.0, 1.0, feel::HOVER_SURFACE_ALPHA);
    let n = icons
        .node(name, 16.0, true, c)
        .frame(Some(30.0), Some(28.0), Alignment::CENTER);
    let n = n
        .hover_surface(hover, 6.0)
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            label,
        ));
    let n = n.key(key).tooltip(label);
    if enabled {
        n.on_tap(Action::from(key))
    } else {
        n.opacity(0.35, feel::hover()).disabled(false)
    }
}

impl NavArrows {
    /// Arrows for `env`: back and forward enabled as `(can_back, can_forward)` says.
    pub fn new(env: Env, cx: Cx) -> NavArrows {
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let ui = Ui::new(
            move |p: &(bool, bool, u32), _env: &Env, _cx: &Cx| {
                let row = Node::hstack(
                    Align::Center,
                    Some(0.0),
                    vec![
                        arrow(
                            &icons,
                            "caret-left",
                            swiftly_l10n::tr("Zur\u{fc}ck"),
                            "nav.back",
                            p.0,
                        ),
                        arrow(
                            &icons,
                            "caret-right",
                            swiftly_l10n::tr("Vorw\u{e4}rts"),
                            "nav.forward",
                            p.1,
                        ),
                    ],
                );
                home::fill_frame(
                    row.padding(home::ins(12.0, f32::from_bits(p.2) + 20.0, 0.0, 0.0)),
                    Alignment::TOP_LEADING,
                )
            },
            (false, false, crate::sidebar_width::OPEN.to_bits()),
            env,
            cx,
        );
        NavArrows { ui }
    }

    /// What a screen reader gets for the two arrows.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether `(x, y)` is on an arrow.
    pub fn hits(x: f32, y: f32) -> bool {
        if !ARROWS_SHOWN {
            return false;
        }
        let r = arrows_rect();
        x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
    }

    /// The pointer moved (hover, tooltip).
    pub fn pointer(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer is away.
    pub fn leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// A click at `(x, y)`: `Some(true)` for back, `Some(false)` for forward.
    pub fn click(&mut self, x: f32, _y: f32, _now: f64) -> Option<bool> {
        // Two 30 pt buttons side by side: the geometry decides, the `Ui` only draws and tracks hover. It never sees the press,
        // so the tooltip is hidden here, as AppKit hides a help tag on mouse down.
        self.ui.dismiss_tooltip();
        Some(x < arrows_rect()[0] + 30.0)
    }

    /// The tooltip to draw at `now`, with the rectangle of the arrow it belongs to (tests).
    #[doc(hidden)]
    pub fn tooltip(&self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        self.ui.visible_tooltip(now)
    }

    /// The arrows over the page at `now`, with what the history allows.
    pub fn frame(&mut self, can: (bool, bool), now: f64) -> (DrawList, bool) {
        self.ui
            .set_parts((can.0, can.1, crate::sidebar_width::width().to_bits()));
        let list = self.ui.frame(now);
        (list, self.ui.needs_frame())
    }
}

/// What a click on the top row did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopTap {
    /// The way back of a pushed page.
    Back,
    /// The page's share button.
    Share,
    /// Focus here. Only the first committed text opens Search.
    Search,
    /// The profile picture: the profile and settings.
    Profile,
}

/// The top row of every page beside the sidebar (`SwiftlyTopSearch` with a `lead`, `TopSearch.swift`): the way back, the search
/// field across the row, a title page's share button and the profile picture, each 48 and 8 apart, 16 to the window's edges and to the
/// sidebar. The window draws it once over all pages, so it stands still while a page comes or goes; the way back of a root page
/// rests (quiet glyph, no button) and keeps its place.
pub struct TopRow {
    ui: Ui<TopRowParts>,
    pub(crate) field: swiftly_ui::field::FieldState,
    hub: crate::hub::HubSlot,
    width: f32,
    live: bool,
    page: RowPage,
}

/// What the top row draws (its `Ui` input).
#[derive(Clone, PartialEq)]
struct TopRowParts {
    field: swiftly_ui::field::FieldView,
    accessibility: swiftly_ui::a11y::A11yNode,
    card: Card,
    width: f32,
    /// Where the arrows start (they move with the sidebar, see [`arrows_rect`]).
    arrows_x: f32,
    pictures: u64,
    /// The Search page draws the live field itself (in its own picture, so typing and the caret stay there): the row
    /// keeps the place and draws the other controls only.
    live: bool,
    /// What the page in front adds to the row.
    page: RowPage,
}

/// What the page in front gives the top row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowPage {
    /// A page stands behind this one: the way back works.
    pub back: bool,
    /// A title page that can be shared.
    pub share: bool,
}

/// The field's height (`SwiftlyTokens.Size.searchField`).
pub(crate) const TOP_FIELD_H: f32 = 48.0;
/// The profile picture as it is drawn, in the middle of its 48 place (`SwiftlyTopRow.pictureMac`): a filled picture weighs more
/// than the glass beside it. The place, and with it the click area, stays [`TOP_FIELD_H`].
const TOP_AVATAR: f32 = 40.0;
/// Between two controls of the row (`SwiftlyTopRow.gap`).
const TOP_GAP: f32 = 8.0;
/// The margin of the wide layout (`SwiftlyTopRow.edge`): the row and the pages keep it to the window's edges and to the sidebar.
pub const EDGE: f32 = 16.0;
/// The glyph of a round control of the row (`iconGlyph`) and how far a chevron or the share arrow moves to look centred.
const TOP_GLYPH: f32 = 20.0;
const TOP_OPTICAL: f32 = 3.0;

/// `swiftlyGlass(.chip, in: Capsule())` (`Glass.swift`): the one shared glass at the chip recipe; the rim is [`glass_rim`].
pub(crate) fn glass_chip(radius: f32) -> Node {
    swiftly_ui::components::shared_glass(&swiftly_design::look_generated::glass::CHIP, radius)
}

/// The glass of a round control or a pill on a page (`swiftlyGlass(.knopf, in: Capsule())`) with its rim. Over a film the player
/// has its own (`components::video_glass`).
pub(crate) fn knob_glass(height: f32) -> Node {
    swiftly_ui::components::glass_surface(
        &swiftly_design::look_generated::glass::KNOPF,
        height,
        height / 2.0,
    )
}

/// [`knob_glass`] that lights up while held.
pub(crate) fn button_glass(height: f32) -> Node {
    swiftly_ui::components::glass_button(
        &swiftly_design::look_generated::glass::KNOPF,
        height,
        height / 2.0,
    )
}

/// The rim of small glass as a capsule ([`swiftly_ui::components::glass_rim`]).
pub(crate) fn glass_rim(height: f32) -> Node {
    glass_rim_radius(height, height / 2.0)
}

/// [`glass_rim`] around a rounded rectangle of corner `radius` instead of a capsule (the Looks modal's segmented control:
/// `swiftlyGlass(.chip, in: RoundedRectangle(cornerRadius: menuRow))`).
pub(crate) fn glass_rim_radius(height: f32, radius: f32) -> Node {
    swiftly_ui::components::glass_rim(&swiftly_design::look_generated::glass::CHIP, height, radius)
}

/// A round glass control of the top row, 48 across.
fn round_control(
    icons: &swiftly_ui::icons::Icons,
    glyph: &str,
    optical: EdgeInsets,
    key: &str,
    label: &str,
) -> Node {
    let lit = Color::new(1.0, 1.0, 1.0, 0.14);
    let none = Color::new(1.0, 1.0, 1.0, 0.0);
    let disc = Node::rect(none, TOP_FIELD_H / 2.0)
        .toned(swiftly_ui::Tones::new(none, none).lit(lit))
        .frame(Some(TOP_FIELD_H), Some(TOP_FIELD_H), Alignment::CENTER)
        .background(knob_glass(TOP_FIELD_H), Alignment::CENTER);
    icons
        .node(
            glyph,
            TOP_GLYPH,
            true,
            color(swiftly_ui::components::ON_GLASS),
        )
        .padding(optical)
        .frame(Some(TOP_FIELD_H), Some(TOP_FIELD_H), Alignment::CENTER)
        .background(disc, Alignment::CENTER)
        .hoverable()
        .a11y_label(swiftly_ui::a11y::Role::Button, label)
        .tooltip(label)
        .key(key)
        .on_tap(Action::from(key))
}

/// The way back at the row's start; `works` is false on a root page: the same disc with a quiet glyph (`SwiftlyTopBackRest`).
fn way_back(icons: &swiftly_ui::icons::Icons, works: bool) -> Node {
    let optical = home::ins(0.0, 0.0, 0.0, TOP_OPTICAL);
    if works {
        return round_control(
            icons,
            "caret-left",
            optical,
            "top.back",
            swiftly_l10n::tr("Zur\u{fc}ck"),
        );
    }
    let ink = swiftly_ui::components::ON_GLASS;
    icons
        .node(
            "caret-left",
            TOP_GLYPH,
            true,
            home::rgba(ink, feel::DISABLED_OPACITY as f32),
        )
        .padding(optical)
        .frame(Some(TOP_FIELD_H), Some(TOP_FIELD_H), Alignment::CENTER)
        .background(knob_glass(TOP_FIELD_H), Alignment::CENTER)
        .a11y_hidden()
        .key("top.back.rest")
}

const TOP_HINT: &str = "Filme, Serien und Folgen";

fn empty_field() -> swiftly_ui::field::FieldState {
    swiftly_ui::field::FieldState::new(swiftly_text::TextEditor::single_line())
}

fn top_accessibility(field: &swiftly_ui::field::FieldState) -> swiftly_ui::a11y::A11yNode {
    field.a11y(
        "top.search",
        swiftly_l10n::tr("Suche"),
        swiftly_l10n::tr(TOP_HINT),
    )
}

impl TopRow {
    /// The text area of the field with the keyboard (`[x, y, w, h]`), for the pointer.
    pub(crate) fn field_area(&self) -> Option<[f32; 4]> {
        self.ui.frame_of(swiftly_ui::field::CONTENT_KEY)
    }

    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }

    pub(crate) fn focus_field(&mut self, x: f32, y: f32, now: f64) {
        if let Some([left, top, w, h]) = self.ui.frame_of("field.clear")
            && (left..left + w).contains(&x)
            && (top..top + h).contains(&y)
        {
            let _ = self.take_field();
        }
        self.field.set_focused(true, now);
    }

    pub(crate) fn take_field(&mut self) -> swiftly_ui::field::FieldState {
        std::mem::replace(&mut self.field, empty_field())
    }

    pub(crate) fn ime_state(&self, now: f64) -> crate::ime::ImeState {
        let view = self.field.view(swiftly_l10n::tr(TOP_HINT), false, now);
        let area = self
            .ui
            .frame_of(swiftly_ui::field::CONTENT_KEY)
            .map(|origin| {
                crate::ime::anchor(
                    origin,
                    swiftly_ui::field::candidate_rect(
                        self.ui.cx(),
                        &view,
                        &crate::browse::search_look_mac(),
                    ),
                )
            });
        crate::ime::ImeState {
            allowed: self.field.focused,
            password: false,
            area,
        }
    }

    /// A top row for `env`.
    pub fn new(env: Env, cx: Cx) -> TopRow {
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let hub = crate::hub::HubSlot::default();
        let hub2 = Rc::clone(&hub);
        let field = empty_field();
        let ui = Ui::new(
            move |p: &TopRowParts, _env: &Env, cx: &Cx| {
                crate::hub::HubSlotExt::begin_build(&hub2);
                let field = crate::browse::search_field_mac(cx, &icons, &p.field)
                    .flex_frame(swiftly_layout::FlexFrame {
                        max_w: Some(f32::INFINITY),
                        align: Some(Alignment::LEADING),
                        ..swiftly_layout::FlexFrame::default()
                    })
                    .on_tap(Action::from("field.focus"))
                    .text_box()
                    .a11y(p.accessibility.clone())
                    .key("top.search");
                let letter = || {
                    home::text(
                        cx,
                        &p.card.initial(),
                        swiftly_design::TextStyle {
                            size: dsk::TEXT_HEADING_CATEGORY.size,
                            weight: 600,
                            tracking: 0.0,
                            uppercase: false,
                        },
                        color::SURFACE_BASE,
                        Some(1),
                        swiftly_text::Align::Center,
                    )
                };
                let face = crate::hub::avatar_node(&hub2, p.card.picture(), TOP_AVATAR, letter)
                    .frame(Some(TOP_AVATAR), Some(TOP_AVATAR), Alignment::CENTER)
                    .background(
                        Node::rect(color(crate::look_glow::accent()), TOP_AVATAR / 2.0),
                        Alignment::CENTER,
                    )
                    // `SwiftlyAvatar`'s ring (`Switcher.swift:112`): `.overlay { Circle().strokeBorder(Theme.margin, 1) }`, drawn
                    // OVER the picture (a stroke painted on the picture's own box lay under it and showed nothing).
                    .overlay(
                        Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), TOP_AVATAR / 2.0)
                            .paint(swiftly_ui::Paint::Stroke {
                                color: color(color::BORDER_EDGE),
                                width: 1.0,
                                radius: TOP_AVATAR / 2.0,
                            })
                            .frame(Some(TOP_AVATAR), Some(TOP_AVATAR), Alignment::CENTER),
                        Alignment::CENTER,
                    )
                    .a11y(swiftly_ui::a11y::A11yNode::new(
                        "",
                        swiftly_ui::a11y::Role::Button,
                        swiftly_l10n::tr("Profil"),
                    ))
                    // The row's owner answers the click by its place (`hit`); the action here is what tells a screen reader
                    // that the picture can be pressed. No press look of its own.
                    .on_tap_silent(Action::from("top.profile"))
                    .hover_grow()
                    .frame(Some(TOP_FIELD_H), Some(TOP_FIELD_H), Alignment::CENTER)
                    .key("top.profile");
                // The Search page draws the live field itself; the row keeps the field's place and its 48 pt height.
                let field = if p.live { Node::spacer() } else { field };
                let mut parts = vec![way_back(&icons, p.page.back), field];
                if p.page.share {
                    parts.push(round_control(
                        &icons,
                        "share",
                        home::ins(0.0, 0.0, TOP_OPTICAL, 0.0),
                        "top.share",
                        swiftly_l10n::tr("Teilen"),
                    ));
                }
                parts.push(face);
                let row = Node::hstack(Align::Center, Some(TOP_GAP), parts).frame(
                    None,
                    Some(TOP_FIELD_H),
                    Alignment::CENTER,
                );
                let left = p.arrows_x - 20.0 + EDGE;
                let right = TopRow::right_edge_for(p.width);
                home::fill_frame(
                    row.padding(home::ins(
                        TOP_CENTER - TOP_FIELD_H / 2.0,
                        left,
                        0.0,
                        p.width - right,
                    )),
                    Alignment::TOP_LEADING,
                )
            },
            TopRowParts {
                field: field.view(swiftly_l10n::tr(TOP_HINT), false, 0.0),
                accessibility: top_accessibility(&field),
                card: Card::Hidden,
                width: env.size.w,
                arrows_x: crate::sidebar_width::OPEN + 20.0,
                pictures: 0,
                live: false,
                page: RowPage::default(),
            },
            env,
            cx,
        );
        TopRow {
            field,
            ui,
            hub,
            width: env.size.w,
            live: false,
            page: RowPage::default(),
        }
    }

    /// The trailing page inset in the client area, independent of the window manager.
    fn right_edge_for(width: f32) -> f32 {
        width - EDGE
    }

    /// The square place of the control `n` places from the row's end.
    fn end_place(width: f32, n: f32) -> [f32; 4] {
        [
            Self::right_edge_for(width) - TOP_FIELD_H - n * (TOP_FIELD_H + TOP_GAP),
            TOP_CENTER - TOP_FIELD_H / 2.0,
            TOP_FIELD_H,
            TOP_FIELD_H,
        ]
    }

    /// The picture hub the profile picture loads through.
    pub fn attach(&mut self, hub: Rc<crate::hub::ImageHub>) {
        crate::hub::HubSlotExt::attach(&self.hub, hub);
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.width = env.size.w;
        self.ui.set_env(env);
    }

    /// The Search page's live field takes the place of the row's field (`MainView.swift:194`).
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
    }

    /// What the page in front adds to the row.
    pub fn set_page(&mut self, page: RowPage) {
        self.page = page;
    }

    /// Where the field of a page without a share button stands in a window `width` wide, `(x, y, w, h)` in window points.
    pub(crate) fn field_rect_for(width: f32) -> [f32; 4] {
        Self::field_rect_with(width, false)
    }

    fn field_rect_with(width: f32, share: bool) -> [f32; 4] {
        let back = Self::back_rect();
        let x = back[0] + back[2] + TOP_GAP;
        let end = Self::end_place(width, if share { 1.0 } else { 0.0 })[0] - TOP_GAP;
        [
            x,
            TOP_CENTER - TOP_FIELD_H / 2.0,
            (end - x).max(0.0),
            TOP_FIELD_H,
        ]
    }

    /// The place of the profile picture with its room to press (the profile menu hangs under it).
    pub fn face_place(&self) -> [f32; 4] {
        Self::end_place(self.width, 0.0)
    }

    fn back_rect() -> [f32; 4] {
        [
            arrows_rect()[0] - 20.0 + EDGE,
            TOP_CENTER - TOP_FIELD_H / 2.0,
            TOP_FIELD_H,
            TOP_FIELD_H,
        ]
    }

    fn field_rect(&self) -> [f32; 4] {
        Self::field_rect_with(self.width, self.page.share)
    }

    /// Where the drawn picture stands, in the middle of its place.
    fn face_rect(&self) -> [f32; 4] {
        let [x, y, w, _] = Self::end_place(self.width, 0.0);
        let inset = (w - TOP_AVATAR) / 2.0;
        [x + inset, y + inset, TOP_AVATAR, TOP_AVATAR]
    }

    /// Where the way back and the share button stand (tests).
    #[doc(hidden)]
    pub fn control_rects(&self) -> ([f32; 4], Option<[f32; 4]>) {
        (
            Self::back_rect(),
            self.page.share.then(|| Self::end_place(self.width, 1.0)),
        )
    }

    /// The drawn frame of the row's control `key` (tests).
    #[doc(hidden)]
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// Where the field and the picture sit, `(x, y, w, h)` in window points (tests).
    #[doc(hidden)]
    pub fn rects(&self) -> ([f32; 4], [f32; 4]) {
        (self.field_rect(), self.face_rect())
    }

    /// What `(x, y)` is on.
    pub fn hit(&self, x: f32, y: f32) -> Option<TopTap> {
        let inside = |r: [f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        if inside(Self::end_place(self.width, 0.0)) {
            Some(TopTap::Profile)
        } else if self.page.back && inside(Self::back_rect()) {
            Some(TopTap::Back)
        } else if self.page.share && inside(Self::end_place(self.width, 1.0)) {
            Some(TopTap::Share)
        } else if inside(self.field_rect()) {
            Some(TopTap::Search)
        } else {
            None
        }
    }

    /// What a screen reader gets for the field and the picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// The pointer moved over the row (light under a control, its name).
    pub fn pointer(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer left the row.
    pub fn leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// A press on the row hides the name of the control under the pointer.
    pub fn pressed(&mut self) {
        self.ui.dismiss_tooltip();
    }

    /// The row over the page at `now`.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        use crate::hub::HubSlotExt;
        self.hub.open();
        self.hub.frame(now);
        self.ui.set_parts(TopRowParts {
            field: self.field.view(swiftly_l10n::tr(TOP_HINT), false, now),
            accessibility: top_accessibility(&self.field),
            card: card(),
            width: self.width,
            arrows_x: arrows_rect()[0],
            pictures: self.hub.stamp(),
            live: self.live,
            page: self.page,
        });
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        (list, self.ui.needs_frame() || self.hub.busy())
    }
}

/// Which strip a message belongs to. The Mac stacks them at the bottom centre of the content, 10 pt apart, in this order
/// from the top: what went wrong with the group (`SharedError`), then what a tile menu or a start failed to do
/// (`TileMessageStrip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strip {
    /// A failure of the shared session (the Mac's `SharedError`).
    Shared,
    /// What a menu action or a start failed to do (`TileMessageStrip`).
    Tile,
}

/// The short messages at the top of the content (`SwiftlyToast`), at most one per [`Strip`], one under the other. Its time
/// withdraws one; a click goes through to the page under it (`allowsHitTesting`). They show what failed where no screen of
/// its own can say it (a title whose plan the server refused).
pub struct HintBar {
    ui: Ui<Vec<(Strip, String)>>,
    /// The strips in view with the time each appeared (ms).
    strips: Vec<(Strip, String, f64)>,
}

fn strip_key(s: Strip) -> &'static str {
    match s {
        Strip::Shared => "hint.shared",
        Strip::Tile => "hint",
    }
}

impl HintBar {
    /// A strip for a content area of `env`.
    pub fn new(env: Env, cx: Cx) -> HintBar {
        let ui = Ui::new(
            |p: &Vec<(Strip, String)>, _: &Env, cx: &Cx| {
                use swiftly_ui::components::{toast, toast_layer};
                toast_layer(
                    p.iter()
                        .map(|(kind, m)| toast(cx, m, strip_key(*kind)))
                        .collect(),
                )
            },
            Vec::new(),
            env,
            cx,
        );
        HintBar {
            ui,
            strips: Vec::new(),
        }
    }

    /// A new content size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    fn publish(&mut self) {
        self.strips.sort_by_key(|s| s.0);
        self.ui.set_parts(
            self.strips
                .iter()
                .map(|(k, t, _)| (*k, t.clone()))
                .collect(),
        );
    }

    /// Shows `text` in the tile strip from `now` (a new text replaces the one in view and restarts its time).
    pub fn show(&mut self, text: &str, now: f64) {
        self.show_in(Strip::Tile, text, now);
    }

    /// Shows `text` in `strip` from `now`.
    pub fn show_in(&mut self, strip: Strip, text: &str, now: f64) {
        self.strips.retain(|s| s.0 != strip);
        self.strips.push((strip, text.to_owned(), now));
        self.publish();
    }

    /// Withdraws every strip.
    pub fn dismiss(&mut self) {
        self.strips.clear();
        self.publish();
    }

    /// The text in the tile strip.
    pub fn text(&self) -> Option<&str> {
        self.text_in(Strip::Tile)
    }

    /// The text in `strip`.
    pub fn text_in(&self, strip: Strip) -> Option<&str> {
        self.strips
            .iter()
            .find(|s| s.0 == strip)
            .map(|s| s.1.as_str())
    }

    /// The strips over the content at `now`, and whether they still want frames.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        let over = |s: &(Strip, String, f64)| now - s.2 >= swiftly_ui::components::toast_ms(&s.1);
        if self.strips.iter().any(over) {
            self.strips.retain(|s| !over(s));
            self.publish();
        }
        let list = self.ui.frame(now);
        (list, self.ui.needs_frame() || !self.strips.is_empty())
    }
}

/// What a tap on the Discord card meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardTap {
    /// "Discord beitreten": open the invitation and close the card.
    Join,
    /// "Abbrechen" or a click beside the card: close it.
    Close,
}

/// The hint about the Discord after a few finished titles (`DiscordHint.swift`): the app's menu box under the pointer with
/// the title, two lines of text, the row that joins and the way out. A click beside it closes it. It shows 1.5 s after the
/// player closed and never while a player is open.
pub struct DiscordCard {
    ui: Ui<DiscordShown>,
    parts: DiscordShown,
}

/// Whether the card is in view, and the spot it hangs at (`None`: the middle of the window).
#[derive(Clone, Copy, Default, PartialEq)]
struct DiscordShown {
    open: bool,
    at: Option<(f32, f32)>,
}

/// Delay between the player closing and the card showing, in ms (`RootView.swift:87`).
pub const DISCORD_CARD_DELAY_MS: f64 = 1500.0;

impl DiscordCard {
    /// A card for a window of `env`.
    pub fn new(env: Env, cx: Cx) -> DiscordCard {
        let icons = swiftly_ui::icons::Icons::new(&cx, env.scale);
        let ui = Ui::new(
            move |p: &DiscordShown, env: &Env, cx: &Cx| {
                let sheet = p.open.then(|| {
                    let f = crate::forms::fm(env);
                    let mut sheet = crate::load_panel::ClickSheet::new(
                        cx,
                        swiftly_l10n::tr("Swiftly hat einen Discord"),
                    )
                    .closing("discord-x");
                    let body = swiftly_design::TextStyle {
                        size: dsk::TEXT_BODY_DEFAULT.size,
                        weight: 400,
                        tracking: 0.0,
                        uppercase: false,
                    };
                    sheet.text(
                        cx,
                        swiftly_l10n::tr(
                            "Da kannst du Fragen stellen und Fehler melden. Neue Builds stehen da auch zuerst.",
                        ),
                        body,
                        color::TEXT_SECONDARY,
                        (0.0, 8.0),
                    );
                    sheet.act(
                        cx,
                        &icons,
                        &f,
                        "discord-join",
                        "chats",
                        swiftly_l10n::tr("Discord beitreten"),
                        color::TEXT_PRIMARY,
                        crate::forms::mac::ROW_MIN_H,
                    );
                    sheet.line();
                    sheet.cancel(cx, &f, "discord-x", swiftly_l10n::tr("Abbrechen"));
                    sheet.node(env, p.at)
                });
                over(
                    Node::fixed(env.size.w, env.size.h),
                    sheet,
                    Alignment::TOP_LEADING,
                )
            },
            DiscordShown::default(),
            env,
            cx,
        );
        DiscordCard {
            ui,
            parts: DiscordShown::default(),
        }
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether the card is in view.
    pub fn is_open(&self) -> bool {
        self.parts.open
    }

    /// Shows the card under `at` (window points).
    pub fn open_at(&mut self, at: Option<(f32, f32)>) {
        self.parts = DiscordShown { open: true, at };
        self.ui.set_parts(self.parts);
    }

    /// Withdraws the card; it fades where it stands.
    pub fn close(&mut self) {
        self.parts.open = false;
        self.ui.set_parts(self.parts);
    }

    /// The pointer moved over the window: the rows light up under it.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
    }

    /// A click at `(x, y)` (window points): what it hit, if the card is open.
    pub fn click(&self, x: f32, y: f32) -> Option<CardTap> {
        if !self.parts.open {
            return None;
        }
        let on = |key: &str| {
            self.ui
                .frame_of(key)
                .is_some_and(|f| x >= f[0] && x <= f[0] + f[2] && y >= f[1] && y <= f[1] + f[3])
        };
        if on("discord-join") {
            Some(CardTap::Join)
        } else if on("discord-x") || !on("load-card") {
            Some(CardTap::Close)
        } else {
            None
        }
    }

    /// Where a part of the card stands in the window: `load-card`, `discord-x` or `discord-join`.
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// The card over the window at `now`, and whether it still wants frames.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        let list = self.ui.frame(now);
        (list, self.ui.needs_frame())
    }
}

/// `colour/reason`, for the callers that dim.
pub fn ground() -> Color {
    color(color::SURFACE_BASE)
}

/// Padding helper kept next to the arrows: insets of `top` and `leading` only.
pub fn pad(top: f32, leading: f32) -> EdgeInsets {
    home::ins(top, leading, 0.0, 0.0)
}

/// A page of the sidebar's "Meins" group that is not a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// The watchlist.
    Watchlist,
    /// The Live TV page.
    Live,
    /// The "Anfragen" row (only while Seerr is connected).
    Requests,
    /// The "Downloads" row (only while downloads are switched on).
    Downloads,
    /// A tab row of the sidebar was tapped (while a page is pushed the sidebar still belongs to the tabs).
    Tab(usize),
    /// The offer row ("Hier weiterschauen", "Gemeinsam schauen", "Läuft gerade") was tapped.
    Offer,
}

/// What the offer at the bottom of the sidebar stands for (`OfferingBadge`): something plays on another device, a group is
/// open to join, or both. Set by the app, read by every sidebar.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    /// The icon: the first device's kind, or the group's.
    pub symbol: String,
    /// "Hier weiterschauen", "Gemeinsam schauen" or, with more than one entry, "Läuft gerade".
    pub title: String,
    /// What is running: the titles and group names in a row.
    pub under: String,
    /// How many entries the picker would have; a counter shows from two.
    pub count: usize,
}

/// The host of a server address with its scheme.
pub(crate) fn host_of(address: &str) -> String {
    host_without_port(address.split_once("://").map_or(address, |a| a.1))
}

/// Only the host of a server address, the way `URL.host` gives it (`LoginModel.serverAddress`): no port, no path, no
/// user info; an IPv6 literal without its brackets.
fn host_without_port(address: &str) -> String {
    let rest = address.split('/').next().unwrap_or(address);
    let rest = rest.rsplit('@').next().unwrap_or(rest);
    if let Some(inner) = rest.strip_prefix('[') {
        return inner.split(']').next().unwrap_or(inner).to_owned();
    }
    rest.split(':').next().unwrap_or(rest).to_owned()
}

/// What the account card at the bottom left of the sidebar shows.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Card {
    /// The demo app (no account, no server): the sample account of the demo data.
    #[default]
    Demo,
    /// The signed-in account of the real app.
    Account {
        /// The user name.
        name: String,
        /// The server's host, without the scheme.
        server: String,
        /// The address of the user's picture (`userImageURL()`, 480 px, with the token); `None` without one.
        picture: Option<String>,
    },
    /// The real app without an account (signing in): the card says nothing.
    Hidden,
}

impl Card {
    /// The card for a stored account: the user's name and the server address without `http(s)://`.
    pub fn account(name: &str, server: &str) -> Card {
        let host = server
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/');
        Card::Account {
            name: name.trim().to_owned(),
            server: host.to_owned(),
            picture: None,
        }
    }

    /// What the page error texts call the server: the account's address, else "Der Server" (`serverAddress ?? "Der
    /// Server"`). The scripted demo names its sample host.
    pub fn server_name(&self) -> String {
        match self {
            Card::Demo => crate::home_data::SERVER.to_owned(),
            Card::Account { server, .. } if !server.is_empty() => host_without_port(server),
            _ => swiftly_l10n::tr("Der Server").to_owned(),
        }
    }

    /// The address of the account's server with its port and path, without the scheme; `None` without an account.
    pub fn server_address(&self) -> Option<&str> {
        match self {
            Card::Account { server, .. } if !server.is_empty() => Some(server),
            _ => None,
        }
    }

    /// [`Self::server_address`] for a page that names `shown`: `None` when that is another server than the account's (Seerr).
    pub fn address_of(&self, shown: &str) -> Option<&str> {
        self.server_address()
            .filter(|_| self.server_name() == shown)
    }

    /// The same card with the user's picture address.
    #[must_use]
    pub fn with_picture(self, address: Option<String>) -> Card {
        match self {
            Card::Account { name, server, .. } => Card::Account {
                name,
                server,
                picture: address,
            },
            other => other,
        }
    }

    /// The address of the user's picture, when the card has one.
    pub fn picture(&self) -> Option<&str> {
        match self {
            Card::Account { picture, .. } => picture.as_deref(),
            _ => None,
        }
    }

    /// The user's name ("Swiftly" when there is none).
    pub(crate) fn user_name(&self) -> &str {
        match self {
            Card::Account { name, .. } => name.as_str(),
            _ => "Swiftly",
        }
    }

    /// The avatar letter: the first letter of the name, upper case ("S" when there is none).
    pub fn initial(&self) -> String {
        let name = match self {
            Card::Account { name, .. } => name.as_str(),
            _ => "Swiftly",
        };
        name.chars()
            .find(|c| c.is_alphanumeric())
            .map_or_else(|| "S".to_owned(), |c| c.to_uppercase().collect())
    }
}

/// The chosen interface size in percent (`oberflaecheGroesse`); 100 = as the OS scale factor says.
static UI_PERCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// The factor the chosen interface size multiplies onto the OS scale factor (an unknown value counts as 100 %).
pub fn ui_factor() -> f32 {
    swiftly_settings::options::ui_scale_factor(i64::from(
        UI_PERCENT.load(std::sync::atomic::Ordering::Relaxed),
    ))
}

/// The size the Catalyst Mac app draws its whole page at (`MacScale.factor`, `RootView.swift:408`): the iPad layout laid out in a
/// window 1 / 0.88 larger and drawn 0.88 smaller. The desktop draws the same, so a 1280 x 800 pt window shows the layout of
/// 1454 x 909 pt, as the Catalyst reference pictures do.
pub const BASE_FACTOR: f32 = swiftly_design::look_generated::scale::MAC as f32;

/// The room the Mac window's title bar holds above the pages (32 pt of safe area, `MacTopRoom`), in layout points: the sidebar's
/// first row starts here. The page inset is independent of the OS frame.
pub const TITLE_ROOM: f32 = 32.0 / BASE_FACTOR;
/// The room under the window strip (Windows, Linux): the strip is the title bar and holds the window's buttons, so the first row
/// starts on the line of the top row, 16 under the strip like everything else at the window's edge.
pub const STRIP_TITLE_ROOM: f32 = EDGE;

thread_local! {
    /// Whether the window strip is up (the shell sets it once per frame; per thread, the one that
    /// builds the frames, so parallel suites in one process do not see each other's strip).
    static STRIP_UP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sets whether the window strip is up.
pub fn set_strip_up(up: bool) {
    STRIP_UP.with(|c| c.set(up));
}

/// The room above the sidebar's first row: the Mac's title bar room, or a little under the window strip.
pub fn title_room() -> f32 {
    if STRIP_UP.with(std::cell::Cell::get) {
        STRIP_TITLE_ROOM
    } else {
        TITLE_ROOM
    }
}
/// The centre line of the top row: [`EDGE`] under the window's edge.
pub const TOP_CENTER: f32 = EDGE + TOP_FIELD_H / 2.0;
/// Where a root page's first row starts (the title of the first rail), measured on the Mac's picture of the new top row (0b2198491a):
/// "Weiterschauen" stands 70 window points under the search field's words, the first picture 145 layout points from the edge.
pub const ROOT_TOP: f32 = 108.0;
/// Where the title line of a library page (Filme, Serien, Merkliste) starts.
/// Mac: "Filme" 53.5 window points under the search field's words, the posters 160.
pub const LIB_TOP: f32 = 84.0;
/// Where the Search page's content starts. Measured on the iPad's picture of the results (the same page frame at scale 1, its top row
/// 16 lower): the posters stand 92 under the search field.
pub const SEARCH_TOP: f32 = 100.0;

/// What the interface draws at on top of the OS scale factor: [`BASE_FACTOR`] times the chosen size ([`ui_factor`]).
pub fn render_factor() -> f32 {
    BASE_FACTOR * ui_factor()
}

/// Text is fitted to whole pixels in height below this scale: a monitor under 125 %, where the pages draw at 0.88 pixels per
/// point. A little less than 125 % itself, so that one is drawn as every larger scale is.
pub const CRISP_TEXT_BELOW: f32 = 1.25 * BASE_FACTOR - 0.01;

/// Sets [`ui_factor`] (the settings choice, and the stored value when the settings open).
pub fn set_ui_percent(percent: i64) {
    UI_PERCENT.store(
        u32::try_from(percent).unwrap_or(100),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// Whether the Downloads feature is switched on (`downloadsAn`). Without it the profile has no "Downloads" row and no
/// download button shows (`AppModel.swift:228`). The demo app shows them.
pub fn downloads_on() -> bool {
    DOWNLOADS_ON.with(std::cell::Cell::get)
}

/// Sets [`downloads_on`] (the settings switch, and the stored value when the app signs in).
pub fn set_downloads_on(on: bool) {
    DOWNLOADS_ON.with(|d| d.set(on));
}

thread_local! {
    static DOWNLOADS_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static CARD: std::cell::RefCell<Card> = const { std::cell::RefCell::new(Card::Demo) };
    static OFFER: std::cell::RefCell<Option<Offer>> = const { std::cell::RefCell::new(None) };
    static GO: std::cell::Cell<Option<Go>> = const { std::cell::Cell::new(None) };
    static DOWNLOADS_FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SETTINGS_FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MINE: std::cell::Cell<(bool, bool, u8)> = const { std::cell::Cell::new((true, true, 0)) };
    static BOOKMARK: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static SIDE: std::cell::RefCell<Side> = const { std::cell::RefCell::new(Side { requests: false, bookmarks: Vec::new(), loaded: false, requests_front: false, fold: 0.0, mark: None }) };
    static LIST_CHANGES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static HINTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static LOADS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static REPORTS: std::cell::RefCell<Vec<(String, Option<f64>)>> = const { std::cell::RefCell::new(Vec::new()) };
    static SWITCH_SERVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TOGETHERS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    static TOGETHER_OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static REPORT_OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DELETES: std::cell::RefCell<Vec<(String, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    static PLAYS: std::cell::RefCell<Vec<(String, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
    static DELETE_OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A tile menu's "Abspielen" was picked for title `id`: the suite starts it from the saved position, a series with the
/// episode that is next.
pub fn request_play(id: &str) {
    PLAYS.with(|p| p.borrow_mut().push((id.to_owned(), -1.0)));
}

/// "Von vorn" of a tile menu was picked for title `id`: the suite starts it at its beginning.
pub fn request_play_from_start(id: &str) {
    PLAYS.with(|p| p.borrow_mut().push((id.to_owned(), 0.0)));
}

/// The titles whose "Abspielen" or "Von vorn" was picked since the last call, oldest first, each with the second it starts
/// at (negative: the saved position).
pub fn take_play_requests() -> Vec<(String, f64)> {
    PLAYS.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// A tile menu's "Laden" was picked for title `id` (a screen cannot read the title itself): the suite reads the live
/// title and opens the add sheet on the Downloads page, as the film page's "Laden" does.
pub fn request_download(id: &str) {
    LOADS.with(|l| l.borrow_mut().push(id.to_owned()));
}

/// The titles whose "Laden" was picked since the last call, oldest first.
pub fn take_download_requests() -> Vec<String> {
    LOADS.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// "Problem melden" was picked for library item `item_id` (the player's menu with its position in seconds, a title page's
/// More menu without): the suite reads the title's place and opens the report sheet over whatever is in front.
pub fn request_report(item_id: &str, seconds: Option<f64>) {
    REPORTS.with(|r| r.borrow_mut().push((item_id.to_owned(), seconds)));
}

/// "Server wechseln" of an offline page was pressed (Catalyst `AppModel.switchServerAsked`): the suite opens the account list,
/// where another profile or server is picked or an account is signed out.
pub fn request_switch_server() {
    SWITCH_SERVER.with(|s| s.set(true));
}

/// Whether "Server wechseln" was pressed since the last call, once.
pub fn take_switch_server() -> bool {
    SWITCH_SERVER.with(|s| s.replace(false))
}

/// "Gemeinsam schauen" was picked in the player's menu for library item `item_id`, whose create panel names it `line`
/// (the Mac's `SharedModel.createFor = title`): the suite opens the create panel over the player.
pub fn request_together(item_id: &str, line: &str) {
    TOGETHERS.with(|r| r.borrow_mut().push((item_id.to_owned(), line.to_owned())));
}

/// The start-together requests since the last call, oldest first.
pub fn take_together_requests() -> Vec<(String, String)> {
    TOGETHERS.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// The suite tells the player whether this account may start watching together (the hub's `may_create`): only then
/// does the player's menu list "Gemeinsam schauen" outside a group.
pub fn set_together_offered(on: bool) {
    TOGETHER_OFFERED.with(|o| o.set(on));
}

/// Whether "Gemeinsam schauen" may be started from the player (see [`set_together_offered`]).
pub fn together_offered() -> bool {
    TOGETHER_OFFERED.with(std::cell::Cell::get)
}

/// The report requests since the last call, oldest first.
pub fn take_report_requests() -> Vec<(String, Option<f64>)> {
    REPORTS.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// "Vom Server löschen" was picked for library item `item_id` (a title page's More menu with `back` = the page goes back
/// once the title is gone, a tile menu without): the suite reads the title and opens the confirm sheet over whatever is
/// in front.
pub fn request_delete(item_id: &str, back: bool) {
    DELETES.with(|r| r.borrow_mut().push((item_id.to_owned(), back)));
}

/// The delete requests since the last call, oldest first.
pub fn take_delete_requests() -> Vec<(String, bool)> {
    DELETES.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// The suite tells the screens whether "Vom Server löschen" is offered (the core's `title_menu`: an account that manages
/// requests and no delete lock on this device).
pub fn set_delete_offered(on: bool) {
    DELETE_OFFERED.with(|o| o.set(on));
}

/// Whether "Vom Server löschen" is offered (see [`set_delete_offered`]).
pub fn delete_offered() -> bool {
    DELETE_OFFERED.with(std::cell::Cell::get)
}

/// The suite tells the screens whether the Seerr account may report a problem (the core's `title_menu`): only then do
/// the player's menu and the title pages' More menu list "Problem melden".
pub fn set_report_offered(on: bool) {
    REPORT_OFFERED.with(|o| o.set(on));
}

/// Whether "Problem melden" is offered (see [`set_report_offered`]).
pub fn report_offered() -> bool {
    REPORT_OFFERED.with(std::cell::Cell::get)
}

/// A screen has something to say that no screen of its own can: the suite shows it in the strip at the bottom of the
/// content (the Mac's `TileMessage.shared.text`), once, on its next frame.
pub fn post_hint(text: String) {
    HINTS.with(|h| h.borrow_mut().push(text));
}

/// The hints posted since the last call, oldest first.
pub fn take_hints() -> Vec<String> {
    HINTS.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

/// A page changed what Start shows (Merkliste added or removed, watched state, a finished playback): the suite
/// refetches Start the next time it is in front (the Mac's `watchlistChanged` and the Start reload on return).
pub fn note_list_change() {
    LIST_CHANGES.with(|c| c.set(c.get() + 1));
}

/// How many list changes have been noted so far.
pub fn list_changes() -> u64 {
    LIST_CHANGES.with(std::cell::Cell::get)
}

/// The app tells the sidebars that the Downloads page is in front: its row is the active one, the tab behind it is not.
pub fn set_downloads_front(on: bool) {
    DOWNLOADS_FRONT.with(|d| d.set(on));
}

/// The app tells the sidebars that a panel (profile, settings) is open: the profile row at the bottom left is the
/// selected one and no page row is.
pub fn set_settings_front(on: bool) {
    SETTINGS_FRONT.with(|d| d.set(on));
}

/// The app tells the sidebars whether the Merkliste is shown and whether Downloads have a row: switched on, and the account
/// may load. The list also opens from the profile, there by its setting alone
/// (`Region.mineGroup(downloads:watchlist:)`).
pub fn set_mine(watchlist: bool, downloads: bool) {
    MINE.with(|m| m.set((watchlist, downloads, m.get().2)));
}

/// The app tells the sidebars whether the Live TV row exists (the server offers it) and whether its page is in front:
/// 0 no row, 1 a row, 2 a row and the page in front.
pub fn set_live_row(state: u8) {
    MINE.with(|m| {
        let (w, d, _) = m.get();
        m.set((w, d, state));
    });
}

/// The app tells the sidebars what the offer row shows (`None`: no row).
pub fn set_offer(offer: Option<Offer>) {
    OFFER.with(|o| {
        if *o.borrow() != offer {
            *o.borrow_mut() = offer;
        }
    });
}

/// The offer row of the sidebars now.
pub fn offer() -> Option<Offer> {
    OFFER.with(|o| o.borrow().clone())
}

/// The "Meins" rows that exist now: (Merkliste, Downloads).
pub fn mine() -> (bool, bool, u8) {
    MINE.with(std::cell::Cell::get)
}

/// One bookmark under the sidebar rows (`SidebarBookmarks`): the cover, the name and "Film \u{b7} 2015".
#[derive(Clone, PartialEq, Debug)]
pub struct Bookmark {
    /// The server id (a click opens the title).
    pub id: String,
    /// The title.
    pub title: String,
    /// The quiet line: the kind and the year.
    pub line: String,
    /// The server's `Type`: a series without a cover shows the television, everything else the film strip.
    pub kind: Option<String>,
    /// The cover.
    pub image: Option<swiftly_vm::ImageRef>,
}

/// What the sidebar shows besides the tab rows: the "Anfragen" row (Seerr connected) and the newest bookmarks. Set by the
/// app, read by every sidebar.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Side {
    /// Seerr is connected: the sidebar has the "Anfragen" row.
    pub requests: bool,
    /// The newest bookmarks, at most 12 are drawn.
    pub bookmarks: Vec<Bookmark>,
    /// The Merkliste has been read (an empty list then says "Noch nichts gemerkt", not while it still loads).
    pub loaded: bool,
    /// The "Anfragen" page is in front: its sidebar row is the selected one and no tab row is.
    pub requests_front: bool,
    /// How far the sidebar is folded away, in points (0: open, `sidebar_width::OPEN`: gone): the shared width of
    /// `crate::sidebar_width`, in the sidebars' input so they are built again while it moves.
    pub fold: f32,
    /// The bookmark whose title page is open (`SidebarMark.shared.itemID`): its row stands marked, no tab row does.
    pub mark: Option<String>,
}

/// The app tells the sidebars which bookmark's page is open (`SidebarMark.shared.itemID`).
pub fn set_mark(id: Option<String>) {
    SIDE.with(|s| {
        if s.borrow().mark != id {
            s.borrow_mut().mark = id;
        }
    });
}

/// The title id of the bookmark whose page is open: that page hides its back button (`swiftlyBackHidden` of `SidebarTitle`).
pub fn marked_title() -> Option<String> {
    SIDE.with(|s| s.borrow().mark.clone())
}

/// The app tells the sidebars whether the "Anfragen" row exists.
pub fn set_requests_row(on: bool) {
    SIDE.with(|s| {
        if s.borrow().requests != on {
            s.borrow_mut().requests = on;
        }
    });
}

/// The app tells the sidebars whether the "Anfragen" page is the one in front (the Mac's `section == .requests`).
pub fn set_requests_front(on: bool) {
    SIDE.with(|s| {
        if s.borrow().requests_front != on {
            s.borrow_mut().requests_front = on;
        }
    });
}

/// The app tells the sidebars the bookmarks and whether the list has been read.
pub fn set_bookmarks(items: Vec<Bookmark>, loaded: bool) {
    SIDE.with(|s| {
        let mut s = s.borrow_mut();
        if s.bookmarks != items || s.loaded != loaded {
            s.bookmarks = items;
            s.loaded = loaded;
        }
    });
}

/// The sidebar's extras now.
pub fn side() -> Side {
    let mut side = SIDE.with(|s| s.borrow().clone());
    side.fold = crate::sidebar_width::OPEN - crate::sidebar_width::width();
    side
}

/// The app tells the sidebars what the account card shows.
pub fn set_card(card: Card) {
    CARD.with(|c| {
        if *c.borrow() != card {
            *c.borrow_mut() = card;
        }
    });
}

/// What the account card shows now.
pub fn card() -> Card {
    CARD.with(|c| c.borrow().clone())
}

/// Whether a panel is open (the sidebar highlights the profile row).
pub fn settings_front() -> bool {
    SETTINGS_FRONT.with(|d| d.get())
}

/// Whether the Downloads page is in front (the sidebar highlights its row).
pub fn downloads_front() -> bool {
    DOWNLOADS_FRONT.with(|d| d.get())
}

/// Called for every tap of a tab screen: the sidebar rows of "Meins" raise a request the app reads.
pub fn note_tap(a: &Action) {
    if *a == Action::from("go:watchlist") {
        GO.with(|g| g.set(Some(Go::Watchlist)));
    } else if *a == Action::from("go:live") {
        GO.with(|g| g.set(Some(Go::Live)));
    } else if *a == Action::from("go:requests") {
        GO.with(|g| g.set(Some(Go::Requests)));
    } else if *a == Action::from("go:downloads") {
        GO.with(|g| g.set(Some(Go::Downloads)));
    } else if let Some(i) =
        (0..BOOKMARKS_SHOWN).find(|i| *a == Action::from(format!("go:bm:{i}").as_str()))
    {
        BOOKMARK.with(|b| b.set(Some(i)));
    } else if *a == Action::from("go:offer") {
        GO.with(|g| g.set(Some(Go::Offer)));
    } else if let Some(i) = (0..4).find(|i| *a == Action::from(format!("tab:{i}").as_str())) {
        GO.with(|g| g.set(Some(Go::Tab(i))));
    }
}

/// How many bookmarks the sidebar draws (`bookmarks.items.prefix(12)`).
pub const BOOKMARKS_SHOWN: usize = 12;

/// The bookmark title (server id) the sidebar asked to open since the last call.
pub fn take_bookmark() -> Option<String> {
    let i = BOOKMARK.with(std::cell::Cell::take)?;
    SIDE.with(|s| s.borrow().bookmarks.get(i).map(|b| b.id.clone()))
}

/// The page the sidebar asked for since the last call.
pub fn take_go() -> Option<Go> {
    GO.with(|g| g.take())
}

/// `page` with a menu or sheet over it, or with nothing. The tree keeps its shape either way: a node is known by its path,
/// so an overlay that came and went with the menu gave every node of the page a new identity, and the page played its
/// entrance again (it went dark for a moment on a right click).
#[must_use]
pub fn over(page: Node, top: Option<Node>, align: Alignment) -> Node {
    page.overlay(
        top.map_or_else(|| Node::fixed(0.0, 0.0), Node::over_window),
        align,
    )
}

/// [`over`] for a part of the page itself (a page over a page, a pill): the window's top row stays above it.
#[must_use]
pub(crate) fn lay(page: Node, top: Option<Node>, align: Alignment) -> Node {
    page.overlay(top.unwrap_or_else(|| Node::fixed(0.0, 0.0)), align)
}

/// The rows of the "Abspielen auf \u{2026}" list: one device with the TV symbol each; row `i` reports `"{prefix}{i}"`.
pub fn device_menu(devices: &[(String, String)], prefix: &str) -> Vec<MenuEntry> {
    devices
        .iter()
        .enumerate()
        .map(|(i, (_, name))| {
            MenuEntry::Item(
                MenuItem::new(Action::from(format!("{prefix}{i}").as_str()), name.clone())
                    .icon(tile_menu::icon(&Entry::PlayOn, &TCx::default())),
            )
        })
        .collect()
}

/// The rows of a tile menu; row `i` reports the action `"{prefix}{i}"`. No shortcuts, as in `Shared/TileMenu.swift`; only
/// "Download entfernen" is red.
pub fn tile_rows(entries: &[Entry], tile: &Tile, host: &TCx, prefix: &str) -> Vec<MenuEntry> {
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let row = MenuItem::new(
                Action::from(format!("{prefix}{i}").as_str()),
                tile_menu::label(e, host, Some(tile)),
            )
            .icon(tile_menu::icon(e, host));
            MenuEntry::Item(if *e == Entry::Unload {
                row.destructive()
            } else {
                row
            })
        })
        .collect()
}

/// What an open menu draws over the page: the box at the click for a choice with a title, else the anchored panel.
pub(crate) fn menu_over(ctl: &MenuController, cx: &Cx, env: &Env) -> Option<Node> {
    match ctl.boxed() {
        Some(menu) => Some(crate::load_panel::menu_sheet(cx, env, &menu)),
        None => ctl.overlay(cx, env),
    }
}

/// What a key did to an open [`Pop`].
#[derive(Debug, PartialEq)]
pub enum PopKey {
    /// Nothing for the screen to do.
    None,
    /// Closed without a choice.
    Closed,
    /// A row was chosen: feed this action to the tap handler.
    Pick(Action),
}

/// An anchored popover a screen owns (filter, sort and title menus, right click on a tile). The rows report plain actions,
/// so the screen's tap handler is the same one the bottom sheet uses.
#[derive(Clone, Default, PartialEq)]
pub struct Pop {
    ctl: MenuController,
}

impl Pop {
    /// Whether the popover shows.
    pub fn is_open(&self) -> bool {
        self.ctl.is_open()
    }

    /// Opens `rows` at `anchor`.
    pub fn open(&mut self, rows: Vec<MenuEntry>, anchor: Anchor, min_width: f32) {
        self.ctl.open(rows, anchor, min_width, false);
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.ctl.close();
    }

    /// Opens `rows` as a choice with a title in the box at the click (`SwiftlySheet` carried by `MenuAtPointer`).
    pub fn open_boxed(&mut self, rows: Vec<MenuEntry>, title: &str, at: (f32, f32)) {
        self.ctl
            .open_boxed(rows, title, swiftly_layout::Point::new(at.0, at.1));
    }

    /// The panel and its catcher for the top of the page.
    pub fn overlay(&self, cx: &Cx, env: &Env) -> Option<Node> {
        menu_over(&self.ctl, cx, env)
    }

    /// A tap on the catcher outside the panel: closes. True when it was that.
    pub fn dismissed(&mut self, a: &Action) -> bool {
        if self.ctl.is_open() && *a == popover::DISMISS {
            self.ctl.close();
            true
        } else {
            false
        }
    }

    /// A navigation key for the open popover.
    pub fn key(&mut self, key: swiftly_ui::NavKey, down: bool, now: f64) -> PopKey {
        use swiftly_ui::{Dir, NavKey};
        if !down || !self.ctl.is_open() {
            return PopKey::None;
        }
        let k = match key {
            NavKey::Arrow(Dir::Up) => MenuKey::Up,
            NavKey::Arrow(Dir::Down) => MenuKey::Down,
            NavKey::Enter => MenuKey::Enter,
            NavKey::Escape => MenuKey::Escape,
            _ => return PopKey::None,
        };
        match self.ctl.key(k, now) {
            MenuOutcome::Activate(a) => PopKey::Pick(a),
            MenuOutcome::Close => PopKey::Closed,
            _ => PopKey::None,
        }
    }
}

/// Window actions originating in the client area. The caption belongs to the OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinAction {
    /// Drag of the bare player background or of the window strip.
    MoveWindow,
    /// The strip's minimise button.
    Minimize,
    /// The strip's maximise/restore button or a double click on the strip.
    ToggleMaximize,
    /// The strip's close button.
    Close,
}

#[cfg(test)]
mod card_tests {
    use super::Card;

    #[test]
    fn the_card_names_the_account_and_drops_the_scheme() {
        assert_eq!(
            Card::account(" demo ", "http://192.168.122.1:18097/"),
            Card::Account {
                name: "demo".into(),
                server: "192.168.122.1:18097".into(),
                picture: None,
            }
        );
        assert_eq!(
            Card::account("Paul", "https://jf.local.example"),
            Card::Account {
                name: "Paul".into(),
                server: "jf.local.example".into(),
                picture: None,
            }
        );
    }

    #[test]
    fn a_page_finds_the_whole_address_of_its_own_server_only() {
        let card = Card::account("demo", "http://nas.test:8097/base/");
        assert_eq!(card.address_of("nas.test"), Some("nas.test:8097/base"));
        assert_eq!(card.address_of("seerr.test"), None);
        assert_eq!(Card::Demo.address_of(&Card::Demo.server_name()), None);
        assert_eq!(Card::Hidden.address_of(&Card::Hidden.server_name()), None);
    }

    #[test]
    fn the_avatar_letter_is_the_first_letter_of_the_name() {
        assert_eq!(Card::account("demo", "x").initial(), "D");
        assert_eq!(Card::account("émile", "x").initial(), "É");
        assert_eq!(Card::account("", "x").initial(), "S");
        assert_eq!(Card::account("  _-7", "x").initial(), "7");
        assert_eq!(Card::Demo.initial(), "S");
        assert_eq!(Card::Hidden.initial(), "S");
    }
}
