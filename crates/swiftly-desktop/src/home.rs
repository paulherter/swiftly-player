//! The real Home screen of the shared Rust UI, drawn from `HomeVm` parts (status, rails, tiles) for the three form
//! factors: `touch` (header + tab bar), `desktop` (sidebar) and `tv` (top bar, focus). Layout numbers come from the
//! Swift `HomeView` / `Theme` and the `.isd` tokens.

use crate::art;
use crate::home_data::{self, Scenario};
use crate::home_notice::{self, NoticeFlow};
use crate::hub::{HubSlot, HubSlotExt, ImageHub, remote_node};
use crate::net::AppTransport;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::{touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_images::Priority;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Size};
use swiftly_render::{CORNER_REACH, Color, DrawList, LinearGradient, RgbaImage};
use swiftly_text::TextStyle;
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::{Icons, SPOKES};
use swiftly_ui::{Action, Cx, Env, FocusLook, Idiom, ImageId, Node, Paint, Ui, UiEvent, tuning};
use swiftly_vm::{
    HomeIntent, HomeVm, ImageKind, Rail, RailKind, RailsPart, Status, StatusPart, Tile,
};

/// What the Mac's Start page reads from the design package's phone-scale tokens (`SwiftlyTokens.*`, `Tokens.generated.swift`)
/// and not from the desktop scale of `swiftly-design`: the tiles, the rail titles and the chips are package parts. The
/// desktop scale has other values for the same names, so the Mac's numbers stand here once (`werttabelle-start.md`).
pub(crate) mod mac {
    use swiftly_design::TextStyle;
    /// Landscape tile of the Catalyst Mac app, which lays out the iPad's way: `SwiftlyTileMetrics.width(.landscape, .pad)` =
    /// 300 * 132 / 116 by the 9:16 ratio (measured on the Catalyst picture: 340 x 191 pt). The native Mac had 300 x 168.75.
    pub const LANDSCAPE_W: f32 = 341.38;
    pub const LANDSCAPE_H: f32 = 192.03;
    /// A poster in a rail: `Theme.railsWidth(wide:)` = 172 by the 1.5 ratio.
    pub const POSTER_W: f32 = 172.0;
    pub const POSTER_H: f32 = 258.0;
    /// The page margin of the wide layout (`Theme.edgePageWide`).
    pub const EDGE: f32 = crate::desk::EDGE;
    /// Tile corners, continuous: poster `Radius.tile`, landscape `Radius.tileWide` (`Tile.swift:100-111`).
    pub const RADIUS_POSTER: f32 = 16.0;
    pub const RADIUS_LANDSCAPE: f32 = swiftly_ui::corner::TILE_WIDE;
    /// `headingRail`: a rail's title, line 24.
    pub const RAIL_TITLE: TextStyle = TextStyle {
        size: 20.0,
        weight: 600,
        tracking: -0.06,
        uppercase: false,
    };
    /// The rail header's height without and with the "Alle" link (`RailHeader.swift:44-46`).
    pub const RAIL_HEADER: f32 = 24.0;
    pub const RAIL_HEADER_LINK: f32 = 28.0;
    /// `labelLink`: "Alle ›".
    pub const RAIL_LINK: TextStyle = TextStyle {
        size: 15.0,
        weight: 400,
        tracking: 0.13,
        uppercase: false,
    };
    /// `labelTile`: a tile's title (the chips use it too).
    pub const TILE_TITLE: TextStyle = TextStyle {
        size: 13.0,
        weight: 400,
        tracking: 0.11,
        uppercase: false,
    };
    /// `labelGroup`: the initials of a channel tile (`MacLiveTv.swift:686`, Onest).
    pub const LABEL_GROUP: TextStyle = TextStyle {
        size: 13.0,
        weight: 600,
        tracking: 0.12,
        uppercase: false,
    };
    /// `captionSmall`: a tile's second line, tabular digits.
    pub const TILE_LINE: TextStyle = TextStyle {
        size: 13.0,
        weight: 400,
        tracking: 0.09,
        uppercase: false,
    };
    /// A genre chip (`SwiftlyChipStyle` on the wide layout): `Size.chipHeight` high, `Spacing.md` either side, `Spacing.sm`
    /// apart. The word has no font of its own, so it takes the app's (`SwiftlyApp.swift`: `labelField`, no tracking).
    pub const CHIP_HEIGHT: f32 = 32.0;
    pub const CHIP_PAD: f32 = 12.0;
    pub const CHIP_GAP: f32 = 8.0;
    pub const CHIP_WORD: TextStyle = TextStyle {
        size: 17.0,
        weight: 400,
        tracking: 0.0,
        uppercase: false,
    };
    /// The progress track on a tile (`progressTrack`) and the dark shade under it (44 pt, 0.38 to 0).
    pub const PROGRESS_TRACK: f32 = 0.28;
    pub const PROGRESS_SHADE: f32 = 44.0;
    pub const PROGRESS_SHADE_ALPHA: f32 = 0.38;
    /// The paging arrows' distance from a rail's side (`MacComponents.swift:566`).
    pub const ARROW_INSET: f32 = 8.0;
    /// The skeleton rows (`RailsPlaceholder`, `Style.swift`): title bar 148 x 18 (corner 4), four tiles, breath 1.4 s.
    pub const SKELETON_TITLE: (f32, f32, f32) = (148.0, 18.0, 4.0);
    pub const SKELETON_TILES: usize = 4;
}

/// The tv page edge (`TVSpec.edgePage`); the `.isd` has no token for it.
const TV_EDGE: f32 = 80.0;
/// The tv tile corner (`components::tile_card`, scaled from the touch radius).
const TV_CORNER: f32 = 18.0;
/// Height of the progress bar at the bottom edge of a tile (`ProgressBar`).
const BAR_HEIGHT: f32 = 4.0;
/// Pull distance that starts a refresh on touch (the `refreshable` threshold).
pub const PULL_TO_REFRESH: f32 = 80.0;
/// The tabs of the bar (`Region.name`: Start, Filme, Serien, Suche).
pub const TABS: [&str; 4] = ["Start", "Filme", "Serien", "Suche"];

/// The three layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Phone and tablet.
    Touch,
    /// Windows, Linux, Mac window.
    Desktop,
    /// Television.
    Tv,
}

impl Form {
    /// The layout for an idiom.
    pub fn of(idiom: Idiom) -> Form {
        match idiom {
            Idiom::Phone | Idiom::Pad => Form::Touch,
            Idiom::Desktop => Form::Desktop,
            Idiom::Tv => Form::Tv,
        }
    }
}

/// Sizes of one form factor.
struct Metrics {
    edge: f32,
    rails_spacing: f32,
    tile_spacing: f32,
    poster: Size,
    landscape: Size,
    corner: f32,
    /// The corner of a landscape tile (the Mac rounds those more than posters).
    corner_wide: f32,
    rail: swiftly_design::TextStyle,
    tile: swiftly_design::TextStyle,
    small: swiftly_design::TextStyle,
    /// Gap between a tile image and its text.
    text_gap: f32,
    /// Gap between a rail header and its row.
    header_gap: f32,
}

fn metrics(form: Form, pad: bool) -> Metrics {
    match form {
        Form::Touch => Metrics {
            // `Theme.margin(wide:)`, `railsWidth(wide:)` (132, height x 1.5), `railsLandscapeWidth(wide:)` (280 x 158).
            edge: if pad {
                touch::EDGE_PAGE_WIDE
            } else {
                touch::EDGE_SPACING
            },
            rails_spacing: touch::RAILS_SPACING,
            tile_spacing: touch::TILE_SPACING,
            poster: if pad {
                Size::new(132.0, 198.0)
            } else {
                Size::new(touch::TILE_WIDTH, touch::TILE_HEIGHT)
            },
            landscape: Size::new(touch::HERO_ROW_WIDTH, touch::HERO_ROW_HEIGHT),
            corner: touch::CORNER_TILE,
            corner_wide: touch::CORNER_TILE,
            rail: touch::text::RAIL,
            tile: touch::text::TILE,
            small: touch::text::SMALL,
            text_gap: tuning::TILE_TITLE_GAP,
            header_gap: tuning::RAIL_HEADER_GAP,
        },
        Form::Desktop => Metrics {
            edge: mac::EDGE,
            // `Theme.railsSpacing` = `SwiftlyTokens.Spacing.railGap` (36 on the iPad layout, measured: title to title 310 pt).
            rails_spacing: 36.0,
            tile_spacing: touch::TILE_SPACING,
            poster: Size::new(mac::POSTER_W, mac::POSTER_H),
            // The Mac tile is 300 x 168.75 (measured on the Mac picture), the corners 16 and 20, the type the package's.
            landscape: Size::new(mac::LANDSCAPE_W, mac::LANDSCAPE_H),
            corner: mac::RADIUS_POSTER,
            corner_wide: mac::RADIUS_LANDSCAPE,
            rail: mac::RAIL_TITLE,
            tile: mac::TILE_TITLE,
            small: mac::TILE_LINE,
            text_gap: tuning::TILE_TITLE_GAP,
            // Title line 24 + 9.2 + 4 pt hover room = the 36 pt (measured) from the title line to the tile (`Rail.body`).
            header_gap: 9.2,
        },
        Form::Tv => Metrics {
            edge: TV_EDGE,
            rails_spacing: tv::RAILS_SPACING,
            tile_spacing: tv::TILE_SPACING,
            poster: Size::new(tv::POSTER_WIDTH, tv::POSTER_HEIGHT),
            landscape: Size::new(tv::LANDSCAPE_WIDTH, tv::LANDSCAPE_HEIGHT),
            corner: TV_CORNER,
            corner_wide: TV_CORNER,
            rail: tv::text::RAIL,
            tile: tv::text::TILE,
            small: swiftly_design::TextStyle {
                uppercase: false,
                tracking: 0.0,
                ..tv::text::GROUP
            },
            text_gap: tuning::TILE_TITLE_GAP,
            header_gap: tv::RAILS_HEADER_PADDING - tuning::FOCUS_HEADROOM_PT,
        },
    }
}

pub(crate) fn ins(top: f32, leading: f32, bottom: f32, trailing: f32) -> EdgeInsets {
    EdgeInsets {
        top,
        leading,
        bottom,
        trailing,
    }
}

pub(crate) fn fill_frame(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        max_h: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

pub(crate) fn text(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    Node::text(cx, s, &TextStyle::from(st), color(c), lines, align)
}

/// [`text`] in Onest: the Mac sets these lines with `.font(.swiftly(token))` (Onest metrics), not with the Inter `Font.app`.
pub(crate) fn text_onest(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    Node::text(cx, s, &TextStyle::from(st).onest(), color(c), lines, align)
}

/// [`text_onest`] for a one-line button label: the width is the measured text, so no flexible parent can squeeze the label to
/// "Erneut\u{2026}" (a limited text wraps anywhere, so its minimum width is tiny).
pub(crate) fn text_onest_fit(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    align: swiftly_text::Align,
) -> Node {
    let style = TextStyle::from(st).onest();
    let w = cx
        .measure_text(s, &style, Some(1), swiftly_layout::Proposal::NIL)
        .w;
    Node::text(cx, s, &style, color(c), Some(1), align).frame(
        Some(w.ceil() + 1.0),
        None,
        Alignment::CENTER,
    )
}

/// `text` with tabular figures (SwiftUI `.monospacedDigit()`): for time, progress and counters that change while they are
/// on screen, so the digits do not jitter.
pub(crate) fn tabular_text(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle::from(st).with_tabular(),
        color(c),
        lines,
        align,
    )
}

pub(crate) fn rgba(c: swiftly_design::Colour, alpha: f32) -> Color {
    Color::new(c.r, c.g, c.b, alpha)
}

/// The pictures the demo stands in for server images.
struct Art {
    posters: Vec<ImageId>,
    landscapes: Vec<ImageId>,
}

impl Art {
    fn pick(&self, landscape: bool, id: &str) -> Option<ImageId> {
        let set = if landscape {
            &self.landscapes
        } else {
            &self.posters
        };
        let h = id.bytes().fold(7_usize, |a, b| {
            a.wrapping_mul(31).wrapping_add(usize::from(b))
        });
        set.get(h % set.len().max(1)).copied()
    }
}

/// What the view reads. Replaced whenever the vm publishes a new part or one of the small UI values moves.
#[derive(Clone, PartialEq)]
struct Parts {
    /// The Downloads page is in front (the sidebar has no row for it and marks none).
    downloads: bool,
    /// A panel (profile, settings) is open: the account card is the selected entry, no page row is.
    settings: bool,
    card: crate::desk::Card,
    /// The offer row of the sidebar.
    offer: Option<crate::desk::Offer>,
    /// The "Meins" rows that exist (Merkliste, Downloads).
    mine: (bool, bool, u8),
    /// The "Anfragen" row and the bookmarks under the rows.
    side: crate::desk::Side,
    glow: (crate::look_glow::Glow, u16),
    status: Arc<StatusPart>,
    /// The page is still `Loading` but says so as trouble (see [`waiting_trouble`]): the error page with a busy button.
    waiting: Option<swiftly_vm::LoadFailure>,
    /// Why the page is `Offline`.
    failure: swiftly_vm::LoadFailure,
    /// The server notice above stored rows: absent, open or closing (see [`home_notice`]).
    notice: NoticeFlow,
    rails: Arc<RailsPart>,
    /// The tab in front (0 = Start).
    tab: usize,
    /// How far the page has scrolled, as the header strength in eighths (`BlurHeader.border`).
    header: u8,
    /// Spinner spokes shown while the finger pulls (0 to 12).
    pulled: u8,
    /// Spinner phase while a reload runs (0 to 11); `None` when no reload runs.
    spin: Option<u8>,
    /// The focused tile key on tv (the hero follows it).
    focus: Option<u64>,
    /// The open tile menu, devices list or download sheet.
    sheet: Sheet,
    /// The values the download sheet shows.
    load: crate::load_panel::LoadSpec,
    /// Changes when a real picture arrives or fades (see `ImageHub::stamp`).
    pictures: u64,
    /// The right-click menu of a tile (desktop).
    menu: crate::desk::TileMenu,
    /// The rail the pointer is over (desktop: its paging arrows show) and whether it can page left and right.
    rail_hover: Option<(String, bool, bool)>,
    /// The genre chips row above the rails (desktop; empty: none).
    chips: Vec<String>,
    /// The "Läuft gerade" shelf under the chips (desktop, Live TV configured; empty: none).
    live: Arc<Vec<crate::live_tv::ShelfCard>>,
    /// Count of account switches whose rails stagger in (0: none yet); a new count gives every row a new identity so
    /// it appears again (`AccountTransition.swift:311-315`).
    stagger: u32,
    /// The old account's rows are leaving (the tap on an account, until the account changed).
    rails_out: bool,
    /// The rows come in on the launch picker's times (see [`HomeScreen::hold_rows`]).
    launch: bool,
    /// The core's Seerr block above the rails: "<Titel> ist da", "Wartet auf dich", "Angefragt" (`None`: nothing to draw;
    /// `Pending`: the reserve of the last start's room, invisible).
    seerr: Option<swiftly_vm::SeerrHomeInfo>,
    /// Where the Seerr sections stand among the rails (the user's Home order, from the core).
    seerr_places: Vec<(swiftly_library::SeerrSection, usize)>,
    /// The rare support hint under "Weiterschauen", and how its icons stand.
    ask: Option<Ask>,
}

/// The support hint: its pile has opened, the pointer is on the card.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ask {
    dealt: bool,
    open: bool,
}

/// The least width of the page for the hint in one line; a narrower one stacks it.
#[cfg(feature = "share")]
const ASK_WIDE: f32 = 640.0;

/// What a tap on the Seerr block above the rails means, decided from the core's block of the moment.
#[derive(Debug, Clone, PartialEq)]
enum SeerrTap {
    /// The click or select on a closed stack: the core opens it.
    Expand,
    /// "Weniger anzeigen": the core closes it.
    Collapse,
    /// The X on a card: hide this request's arrival for good.
    Dismiss(i64),
    /// "Abspielen" on a film that arrived: play this library item.
    Play(String),
    /// "Abspielen" on a series that arrived, or a click on a card: that library item's page.
    Open(String),
    /// "Wartet auf dich".
    Attention,
    /// A tile of the "Angefragt" rail: that title's Seerr page.
    Title(swiftly_seerr::models::SeerrHit),
}

impl SeerrTap {
    /// `is(key)` tells whether the tapped control has that key.
    fn of(info: &swiftly_vm::SeerrHomeInfo, is: &dyn Fn(&str) -> bool) -> Option<SeerrTap> {
        // The reserve of a block that has not answered is blank and untouchable.
        if info.state != swiftly_vm::SeerrHomeState::Shown {
            return None;
        }
        if info.arrivals.len() > 1 {
            if is("arrival-expand") && !info.arrivals_expanded {
                return Some(SeerrTap::Expand);
            }
            if is("arrival-collapse") && info.arrivals_expanded {
                return Some(SeerrTap::Collapse);
            }
        }
        for a in &info.arrivals {
            let id = a.request_id;
            if is(&format!("arrival-dismiss:{id}")) {
                return Some(SeerrTap::Dismiss(id));
            }
            if is(&format!("arrival-play:{id}")) {
                return Some(if a.art == "tv" {
                    SeerrTap::Open(a.library_id.clone())
                } else {
                    SeerrTap::Play(a.library_id.clone())
                });
            }
            if is(&format!("arrival-open:{id}")) {
                return Some(SeerrTap::Open(a.library_id.clone()));
            }
        }
        if info.attention.is_some() && is("attention") {
            return Some(SeerrTap::Attention);
        }
        info.rail
            .iter()
            .enumerate()
            .find(|(i, _)| is(&format!("home-seerr:{i}")))
            .map(|(_, t)| SeerrTap::Title(crate::pages_screen::seerr_views::hit_of(t)))
    }
}

/// The tile menu sheet. The entries are computed once, when the sheet opens: the rows on show and the entry a tap
/// carries out are this one list, so they cannot differ (also not for a tile beyond the row's prepared window).
#[derive(Clone, Debug, PartialEq)]
struct MenuSheet {
    id: String,
    tile: Option<Tile>,
    cx: crate::tile_menu::Cx,
    entries: Vec<crate::tile_menu::Entry>,
}

/// The sheet over the Home page.
#[derive(Clone, Debug, PartialEq, Default)]
enum Sheet {
    #[default]
    None,
    Menu(Box<MenuSheet>),
    Devices(String),
    Load(String),
}

/// What the chrome (header, tab bar, sidebar, top bar) needs: the tab in front and the header strength in eighths.
/// Shared with the Library and Search screens.
#[derive(Clone, PartialEq, Debug)]
pub struct Bar {
    /// The tab in front (0 = Start).
    pub tab: usize,
    /// How far the page has scrolled, as the header strength in eighths.
    pub header: u8,
    /// The Downloads page is in front: the sidebar has no row for it, so none is marked.
    pub downloads: bool,
    /// A panel (profile, settings) is open: the account card at the bottom left is selected, no page row is. It is part
    /// of the view's input so the retained page behind the panel is rebuilt when the panel opens or closes.
    pub settings: bool,
    /// What the account card shows (part of the view's input, so a new account rebuilds the sidebar).
    pub card: crate::desk::Card,
    /// What plays on another device or what a group offers (`OfferingBadge`).
    pub offer: Option<crate::desk::Offer>,
    /// Which "Meins" rows exist: (Merkliste, Downloads), from the settings (`Region.mineGroup`). Both gone: no heading.
    pub mine: (bool, bool, u8),
    /// The "Anfragen" row and the bookmarks under the rows.
    pub side: crate::desk::Side,
    /// The look's glow behind the page and how far the page has scrolled (see [`crate::look_glow`]).
    pub glow: (crate::look_glow::Glow, u16),
}

impl Parts {
    fn bar(&self) -> Bar {
        Bar {
            side: self.side.clone(),
            tab: self.tab,
            header: self.header,
            downloads: self.downloads,
            settings: self.settings,
            card: self.card.clone(),
            offer: self.offer.clone(),
            mine: self.mine,
            glow: self.glow,
        }
    }
}

/// What the view needs besides the parts.
struct Ctx {
    hub: HubSlot,
    art: Rc<Art>,
    /// The pictures of the Seerr block (TMDB posters through the same hub).
    seerr_art: crate::detail_screen::Art,
    icons: Icons,
    vm: HomeVm<AppTransport>,
}

// ---- tiles ---------------------------------------------------------------------------------------------------------

/// The Mac's fixed rail geometry (`HomeView.swift:542`): title 16 + 2 + line 15 plus 1 = 34.
const DESKTOP_TEXT_BLOCK: f32 = 34.0;
/// Room above and below a desktop rail row so the hover scale is not clipped (`LazyHStack` vertical 4).
const DESKTOP_RAIL_PAD: f32 = 4.0;

/// The fixed height of a row with pictures of height `picture` (`Theme.railBlockHeight`): the title line with a link, the
/// gap, the picture, its gap and the caption.
const fn rail_block(picture: f32) -> f32 {
    mac::RAIL_HEADER_LINK + 12.0 + picture + tuning::TILE_TITLE_GAP + DESKTOP_TEXT_BLOCK
}

fn text_block_height(cx: &Cx, m: &Metrics) -> f32 {
    let line = |st: swiftly_design::TextStyle| {
        cx.measure_text(
            "Ag",
            &TextStyle::from(st),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .h
    };
    line(m.tile) + 2.0 + line(m.small)
}

/// The Mac tile's progress line (`Tile.swift:584-601`): the track at 0.28 and, under it, a 44 pt shade of black from 0.38
/// to 0 that lifts the line off bright pictures, both cut to the picture's rounded corners.
pub(crate) fn tile_progress(width: f32, corner: f32, share: f32) -> Node {
    if !crate::live::progress_on_tiles() {
        return Node::spacer().frame(Some(0.0), Some(0.0), Alignment::BOTTOM_LEADING);
    }
    let shade = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), corner)
        .paint(Paint::Stops {
            stops: vec![
                (0.0, Color::new(0.0, 0.0, 0.0, 0.0)),
                (1.0, Color::new(0.0, 0.0, 0.0, mac::PROGRESS_SHADE_ALPHA)),
            ],
            vertical: true,
            radius: corner,
        })
        .frame(
            Some(width),
            Some(mac::PROGRESS_SHADE),
            Alignment::BOTTOM_LEADING,
        );
    Node::zstack(
        Alignment::BOTTOM_LEADING,
        vec![shade, progress_bar(width, corner, share)],
    )
}

/// The Mac progress bar of a poster: 4 pt flush at the bottom inside the picture's rounded mask, so the lower corners
/// follow the rounding (`MacComponents.swift:373`). `share` 0...1. The track is `progressTrack`, white 28 %.
pub(crate) fn progress_bar(width: f32, corner: f32, share: f32) -> Node {
    // Settings > "Fortschritt auf Kacheln" off: no bar anywhere (the one place every tile draws it, like `TileProgress`).
    if !crate::live::progress_on_tiles() {
        return Node::spacer().frame(Some(0.0), Some(0.0), Alignment::BOTTOM_LEADING);
    }
    let share = share.clamp(0.0, 1.0);
    let strip = |w: f32, color: Color| {
        // A rounded rectangle tall enough for the smoothed corner (two corner zones, a shorter one would count as a
        // capsule and stay circular; whole points, so the corner lands on the same pixels), bottom aligned, cut to the bottom 4 pt: exactly the tile's lower edge.
        let full = Node::rect(color, corner).frame(
            Some(width),
            Some((2.0 * CORNER_REACH * corner).ceil()),
            Alignment::BOTTOM_LEADING,
        );
        Node::zstack(Alignment::BOTTOM_LEADING, vec![full])
            .frame(Some(w), Some(BAR_HEIGHT), Alignment::BOTTOM_LEADING)
            .clipped()
    };
    Node::zstack(
        Alignment::BOTTOM_LEADING,
        vec![
            strip(width, Color::new(1.0, 1.0, 1.0, mac::PROGRESS_TRACK)),
            strip(width * share, color(crate::look_glow::accent())),
        ],
    )
}

/// One tile as `Tile` in `HomeView`: image with corner and edge, the progress bar flush at the bottom, name and the quiet
/// line under it. The Swift home tile draws no badges; the line is `continueWatchingRow` on the continue rail.
#[allow(clippy::too_many_arguments)]
fn tile_node(
    cx: &Cx,
    m: &Metrics,
    form: Form,
    art: &Art,
    hub: &HubSlot,
    icons: &Icons,
    tile: &Tile,
    landscape: bool,
    continue_rail: bool,
    plays: bool,
    leaving: bool,
    key: &str,
) -> Node {
    let size = if landscape { m.landscape } else { m.poster };
    // Landscape tiles are rounded more than posters on the Mac (20 and 16).
    let m = &Metrics {
        corner: if landscape { m.corner_wide } else { m.corner },
        ..*m
    };
    let hub = hub.borrow().clone();
    // Only the rows Continue Watching and "Geladen" play on a tap (`resume:`); every other tile opens its page (`tile:`),
    // also when the same title is in the Continue Watching row too: the action says which row was tapped, the title's id
    // cannot.
    let tap =
        Action::from(format!("{}:{}", if plays { "resume" } else { "tile" }, tile.id).as_str());
    // With the image hub (the real app) a title without a picture is the tile ground and the symbol of its kind, never
    // generated art (`NetworkImage` with `symbolText`); `art` is the demo's stand-in when there is no hub.
    let symbol = crate::detail_screen::tile_character_icon(
        tile.facts.kind.as_deref(),
        tile.facts.series_id.as_deref(),
    );
    let image = match (hub, tile.image.as_ref()) {
        (Some(hub), _) => {
            // The rows of the account that is being left show what is in memory and ask for nothing.
            let (slot, back) = if leaving {
                (
                    hub.slot_quiet(tile.image.as_ref(), size.w, size.h, Priority::Visible),
                    crate::hub::still_ground(size.w, size.h, m.corner),
                )
            } else {
                let slot = hub.slot(tile.image.as_ref(), size.w, size.h, Priority::Visible);
                (slot, hub.ground(slot, size.w, size.h, m.corner))
            };
            back.overlay(
                remote_node(
                    slot,
                    size.w,
                    size.h,
                    m.corner,
                    // Catalyst build 61: `Picture(symbolText:)` draws the tile's mark at `characterSize` 44 (ink 36 pt, was 18).
                    || icons.node(symbol, 44.0, true, color(color::TEXT_PRIMARY)),
                ),
                Alignment::CENTER,
            )
            .pixel_snapped()
        }
        (None, _) => match art.pick(landscape, &tile.id) {
            Some(id) => Node::image(id, size.w, size.h, m.corner),
            None => Node::rect(color(color::SURFACE_CONTROL), m.corner).frame(
                Some(size.w),
                Some(size.h),
                Alignment::CENTER,
            ),
        },
    };
    // The Mac tile has no edge stroke (`Tile.swift:518-541`); the other form factors keep theirs.
    let mut image = if form == Form::Desktop {
        image
    } else {
        image.paint(Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: m.corner,
        })
    };
    // The progress bar lives inside the tile's mask (`Tile.swift:557-578`): a strip of the rounded picture, so the lower
    // corners follow the tile's rounding, over a dark shade. Every row that passes progress shows it (`HomeView.swift:150`).
    if form == Form::Desktop
        && let Some(share) = tile.progress.filter(|p| *p > 0.0)
    {
        image = image.overlay(
            tile_progress(size.w, m.corner, share),
            Alignment::BOTTOM_LEADING,
        );
    }
    if form != Form::Desktop
        && let Some(share) = tile.progress.filter(|p| *p > 0.0)
    {
        // The same bar as the desktop: a strip of the rounded picture, never a square-cornered rectangle.
        image = image.overlay(
            progress_bar(size.w, m.corner, share),
            Alignment::BOTTOM_LEADING,
        );
    }
    // The menu action says which row was clicked: the Continue Watching row has the entry that removes a title from it,
    // the same title in another row has not.
    let menu = if continue_rail { "cmenu" } else { "menu" };
    let line = if continue_rail {
        tile.remaining.as_ref().or(tile.subtitle.as_ref())
    } else {
        tile.subtitle.as_ref()
    };
    let mut lines = vec![
        text(
            cx,
            &tile.title,
            m.tile,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .frame(
            Some(size.w),
            None,
            swiftly_ui::components::natural_edge(&tile.title),
        ),
    ];
    if let Some(sub) = line {
        // The Mac's second line has monospaced digits (`monospacedSubtitle`, `Tile.swift:943-947`).
        let line_text = if form == Form::Desktop {
            tabular_text
        } else {
            text
        };
        lines.push(
            line_text(
                cx,
                sub,
                m.small,
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .frame(
                Some(size.w),
                None,
                swiftly_ui::components::natural_edge(sub),
            ),
        );
    }
    let caption = Node::vstack(Align::Start, Some(2.0), lines);
    let mut n = if form == Form::Desktop {
        crate::browse::tile_body(image, caption, m.text_gap, m.corner, key, tap)
    } else {
        Node::vstack(Align::Start, Some(m.text_gap), vec![image, caption])
            .key(key)
            .on_tap(tap)
    }
    .on_long_press(Action::from(format!("{menu}:{}", tile.id).as_str()));
    if form == Form::Tv {
        n = n.focusable(focus_id(key), Some(FocusLook::tile(m.corner)));
    }
    if form == Form::Desktop {
        // Right click opens the menu (the touch long press stays); the focus ring sits on the picture above.
        n = n
            .on_secondary(Action::from(format!("{menu}:{}", tile.id).as_str()))
            .on_hover_rest(Action::from(format!("rest:{}", tile.row_key).as_str()));
    }
    n
}

fn tile_key(rail: &str, i: usize) -> String {
    format!("{rail}:{i}")
}

/// One paging arrow of a rail (`PagingRail`): 34 x 34, area-coloured, radius 8, `at` pt from the top of the row, 6 pt
/// from its side; it fades in and out with the hover.
fn paging_arrow(
    icons: &Icons,
    asset: &str,
    label: &str,
    key: &str,
    trailing: bool,
    at: f32,
) -> Node {
    paging_arrow_inset(icons, asset, label, key, trailing, at, mac::ARROW_INSET)
}

/// [`paging_arrow`] with its own distance `inset` from the side (the player's episode strip keeps 12 pt).
pub(crate) fn paging_arrow_inset(
    icons: &Icons,
    asset: &str,
    label: &str,
    key: &str,
    trailing: bool,
    at: f32,
    inset: f32,
) -> Node {
    let icon = icons
        .node(asset, 15.0, false, color(color::TEXT_PRIMARY))
        .frame(Some(34.0), Some(34.0), Alignment::CENTER);
    let b = icon
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 8.0),
            Alignment::CENTER,
        )
        .hover_surface(
            Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            8.0,
        )
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            label,
        ))
        .key(key)
        .on_tap(Action::from(key))
        .appear_from(1.0, 0.0)
        .exit_to(1.0, 0.0)
        .opacity(1.0, swiftly_ui::feel::arrow());
    let pad = if trailing {
        ins(at, 0.0, 0.0, inset)
    } else {
        ins(at, inset, 0.0, 0.0)
    };
    fill_frame(
        b.padding(pad),
        if trailing {
            Alignment::TOP_TRAILING
        } else {
            Alignment::TOP_LEADING
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn rail_node(
    cx: &Cx,
    m: &Metrics,
    form: Form,
    pad: bool,
    ctx: &Ctx,
    rails: &Arc<RailsPart>,
    index: usize,
    hover: &Option<(String, bool, bool)>,
    leaving: bool,
) -> Node {
    let rail: &Rail = &rails.rails[index];
    let landscape = rail
        .tiles
        .first()
        .and_then(|t| t.image.as_ref())
        .is_some_and(|i| i.kind == ImageKind::Backdrop);
    let continue_rail = rail.kind == RailKind::ContinueWatching;
    let size = if landscape { m.landscape } else { m.poster };
    let block = if form == Form::Desktop {
        DESKTOP_TEXT_BLOCK
    } else {
        text_block_height(cx, m)
    };
    let slot = Size::new(size.w, size.h + m.text_gap + block);
    let headroom = match form {
        Form::Tv => tuning::FOCUS_HEADROOM_PT,
        Form::Desktop => DESKTOP_RAIL_PAD,
        Form::Touch => 0.0,
    };
    let (hub2, icons2) = (Rc::clone(&ctx.hub), ctx.icons.clone());
    let (cx2, art2, rails2, vm2) = (
        cx.clone(),
        Rc::clone(&ctx.art),
        Arc::clone(rails),
        ctx.vm.clone(),
    );
    let mm = metrics(form, pad);
    // The titles on this device wear the covers saved beside them: the row shows while the server is away.
    let saved = (rail.id == swiftly_vm::DOWNLOADED_RAIL)
        .then(crate::live::current)
        .flatten()
        .map(|w| (crate::live_downloads::downloads_dir(), w.account.key()));
    let item = move |i: usize| {
        let rail = &rails2.rails[index];
        let tile = rail
            .tiles
            .get(i)
            .cloned()
            .or_else(|| vm2.tiles(&rail.id, i, 1).into_iter().next())
            .map(|mut t| {
                if let Some((dir, account)) = &saved
                    && let Some(cover) = crate::home_data::saved_cover(dir, account, &t)
                {
                    t.image = Some(cover);
                }
                t
            });
        match tile {
            // The place in the row names the tile's gestures; the title itself is what comes, goes and closes a gap.
            Some(t) => tile_node(
                &cx2,
                &mm,
                form,
                &art2,
                &hub2,
                &icons2,
                &t,
                landscape,
                continue_rail,
                crate::title_target::tap_in(rail, &t)
                    == swiftly_rules::tile_target::TileTarget::Play,
                leaving,
                &tile_key(&rail.id, i),
            )
            .frame(Some(slot.w), Some(slot.h), Alignment::TOP_LEADING)
            .listed(format!("tile:{}", t.row_key).as_str()),
            None => Node::fixed(slot.w, slot.h),
        }
    };
    let strip = Node::lazy_stack(
        Axis::Horizontal,
        m.tile_spacing,
        rail.count as usize,
        slot,
        m.edge,
        m.edge,
        item,
    )
    .padding(ins(headroom, 0.0, headroom, 0.0));
    let step = size.w + m.tile_spacing;
    let row = Node::scroll(
        Axis::Horizontal,
        (form == Form::Touch && tuning::RAIL_SNAPS).then_some(step),
        strip,
    )
    .key(format!("rail-row:{}", rail.id).as_str())
    .frame(None, Some(slot.h + 2.0 * headroom), Alignment::TOP_LEADING);
    let header = text(
        cx,
        &rail.title,
        m.rail,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .a11y(
        swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Heading, rail.title.as_str())
            .with_level(2),
    )
    .padding(ins(0.0, m.edge, 0.0, m.edge));
    let (header, row) = if form == Form::Desktop {
        // Mac `RailTitle`: 28 high, "Alle \u{203a}" 15/500 at the right on the rails that link to a library; paging
        // arrows 34 x 34 over the image rows while the pointer is over the rail.
        let link = matches!(
            rail.kind,
            RailKind::NewMovies | RailKind::NewSeries | RailKind::NewAnime
        ) || rail.is_library();
        let title = text(
            cx,
            &rail.title,
            m.rail,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .a11y(
            swiftly_ui::a11y::A11yNode::new(
                "",
                swiftly_ui::a11y::Role::Heading,
                rail.title.as_str(),
            )
            .with_level(2),
        );
        let mut parts = vec![title, Node::rest()];
        if link {
            parts.push(
                text(
                    cx,
                    swiftly_l10n::tr("Alle \u{203a}"),
                    mac::RAIL_LINK,
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::End,
                )
                .frame(None, Some(mac::RAIL_HEADER_LINK), Alignment::CENTER),
            );
        }
        // One button: the whole title row is the click area (`Button(action: header) { RailTitle(... all: true) }`). The
        // row is 24 high, 28 with the link (`RailHeader.swift:44-46`); the gap to the link is `Spacing.md`.
        let mut head = Node::hstack(Align::Center, Some(12.0), parts)
            .padding(ins(0.0, m.edge, 0.0, m.edge))
            .frame(
                None,
                Some(if link {
                    mac::RAIL_HEADER_LINK
                } else {
                    mac::RAIL_HEADER
                }),
                Alignment::LEADING,
            );
        if link {
            head = head
                .a11y(swiftly_ui::a11y::A11yNode::new(
                    "",
                    swiftly_ui::a11y::Role::Button,
                    swiftly_l10n::t_args("Alle anzeigen: %@", &[rail.title.to_owned().into()])
                        .as_str(),
                ))
                .key(format!("all:{}", rail.id).as_str())
                .on_tap(Action::from(format!("all:{}", rail.id).as_str()))
                .hover_grow();
        }
        let mut row = row;
        // Both overlay slots always exist so the scroll view keeps its identity (and offset) when the arrows come and go.
        let (show, left, right) = match hover {
            Some((hovered, l, r)) if *hovered == rail.id => (true, *l, *r),
            _ => (false, false, false),
        };
        {
            let arrow = |asset: &str, label: &str, key: String, trailing: bool| {
                paging_arrow(
                    &ctx.icons,
                    asset,
                    label,
                    &key,
                    trailing,
                    headroom + size.h / 2.0 - 17.0,
                )
            };
            let none = || Node::fixed(0.0, 0.0);
            row = row.overlay(
                if show && left {
                    arrow(
                        "caret-left",
                        swiftly_l10n::tr("Zur\u{fc}ckbl\u{e4}ttern"),
                        format!("page.l:{}", rail.id),
                        false,
                    )
                } else {
                    none()
                },
                Alignment::TOP_LEADING,
            );
            row = row.overlay(
                if show && right {
                    arrow(
                        "caret-right",
                        swiftly_l10n::tr("Weiterbl\u{e4}ttern"),
                        format!("page.r:{}", rail.id),
                        true,
                    )
                } else {
                    none()
                },
                Alignment::TOP_TRAILING,
            );
        }
        (head, row)
    } else {
        (header, row)
    };
    let n = Node::vstack(Align::Start, Some(m.header_gap), vec![header, row])
        .key(format!("rail:{}", rail.id).as_str());
    let n = if form == Form::Desktop {
        // `Rail.railsHeightValue` = `Theme.railBlockHeight` (`Style.swift:524`): the rail's frame is fixed, 28 + 12 + image + 8 + 34
        // with the real tile height (landscape 192, poster 258), top-aligned (measured on the Catalyst picture: title to title 310).
        let image = if landscape { m.landscape.h } else { m.poster.h };
        n.frame(None, Some(rail_block(image)), Alignment::TOP_LEADING)
            .on_hover(Action::from(format!("rail:{}", rail.id).as_str()))
    } else {
        n
    };
    if form == Form::Tv {
        n.focus_scope(swiftly_ui::ScopeSpec::section(focus_id(
            format!("rail:{}", rail.id).as_str(),
        )))
    } else {
        n
    }
}

// ---- states --------------------------------------------------------------------------------------------------------

pub(crate) fn load_field(w: f32, h: f32, radius: f32) -> Node {
    // `LoadField`: opacity 0.5 to 1 with `easeInOut(0.9)` forever, none under Reduce Motion (`MacComponents.swift:506-523`).
    Node::rect(color(color::SURFACE_CONTROL), radius)
        .frame(Some(w), Some(h), Alignment::CENTER)
        .appear_from(1.0, swiftly_ui::feel::PULSE_LOW)
        .opacity(1.0, swiftly_ui::feel::pulse())
}

/// Rows of paging rails with no rail of their own use this id for the hover and the arrows.
const CHIPS_RAIL: &str = "chips";
/// One page of the chips: three pieces of 120 (`PagingRail(widthJePiece: 120)`, `stepRange` 3).
const CHIPS_STEP: f32 = 3.0 * 120.0;

/// The genre chips (`HomeView.genreChips`): resting glass capsules (`SwiftlyChipStyle`) 32 high with a white word, 8 apart,
/// scrolling sideways with arrows while the pointer is over them. A tap reports `genre:<name>`.
fn chips_row(
    cx: &Cx,
    m: &Metrics,
    icons: &Icons,
    chips: &[String],
    hover: &Option<(String, bool, bool)>,
) -> Node {
    let items: Vec<Node> = chips
        .iter()
        .map(|g| {
            let label = text_onest(
                cx,
                g,
                mac::CHIP_WORD,
                swiftly_ui::components::ON_GLASS,
                Some(1),
                swiftly_text::Align::Center,
            );
            label
                .padding(EdgeInsets::symmetric(mac::CHIP_PAD, 0.0))
                .frame(None, Some(mac::CHIP_HEIGHT), Alignment::CENTER)
                .background(
                    crate::desk::glass_chip(mac::CHIP_HEIGHT / 2.0),
                    Alignment::CENTER,
                )
                .overlay(crate::desk::glass_rim(mac::CHIP_HEIGHT), Alignment::CENTER)
                .a11y(swiftly_ui::a11y::A11yNode::new(
                    "",
                    swiftly_ui::a11y::Role::Button,
                    g.as_str(),
                ))
                .key(format!("genre:{g}").as_str())
                .on_tap(Action::from(format!("genre:{g}").as_str()))
        })
        .collect();
    let strip = Node::hstack(Align::Center, Some(mac::CHIP_GAP), items)
        .padding(ins(0.0, m.edge, 0.0, m.edge));
    let mut row = Node::scroll(Axis::Horizontal, None, strip)
        .key(format!("rail-row:{CHIPS_RAIL}").as_str())
        .frame(None, Some(mac::CHIP_HEIGHT), Alignment::TOP_LEADING);
    let (show, left, right) = match hover {
        Some((h, l, r)) if h == CHIPS_RAIL => (true, *l, *r),
        _ => (false, false, false),
    };
    let none = || Node::fixed(0.0, 0.0);
    row = row.overlay(
        if show && left {
            paging_arrow(
                icons,
                "caret-left",
                swiftly_l10n::tr("Zur\u{fc}ckbl\u{e4}ttern"),
                &format!("page.l:{CHIPS_RAIL}"),
                false,
                0.0,
            )
        } else {
            none()
        },
        Alignment::TOP_LEADING,
    );
    row = row.overlay(
        if show && right {
            paging_arrow(
                icons,
                "caret-right",
                swiftly_l10n::tr("Weiterbl\u{e4}ttern"),
                &format!("page.r:{CHIPS_RAIL}"),
                true,
                0.0,
            )
        } else {
            none()
        },
        Alignment::TOP_TRAILING,
    );
    row.key(format!("rail:{CHIPS_RAIL}").as_str())
        .on_hover(Action::from(format!("rail:{CHIPS_RAIL}").as_str()))
}

/// The id of the "Läuft gerade" rail for the hover and the paging arrows.
const LIVE_RAIL: &str = "live";

/// SwiftUI `Color(hue:saturation:brightness:)` with `hue` 0 to 1.
pub(crate) fn hsb(hue: f32, sat: f32, val: f32) -> Color {
    let h = hue.rem_euclid(1.0) * 6.0;
    let (i, f) = (h.floor(), h - h.floor());
    let (p, q, t) = (
        val * (1.0 - sat),
        val * (1.0 - sat * f),
        val * (1.0 - sat * (1.0 - f)),
    );
    let (r, g, b) = match i as u32 {
        0 => (val, t, p),
        1 => (q, val, p),
        2 => (p, val, t),
        3 => (p, q, val),
        4 => (t, p, val),
        _ => (val, p, q),
    };
    Color::new(r, g, b, 1.0)
}

/// One card of the "Läuft gerade" shelf (Catalyst `LiveNowShelf.tile`): the channel's tile (the rail's landscape size on
/// the area ground, the logo at half the tile or the initials, corner `Theme.cornerTile`, how far the programme is along the
/// foot), then the first line (13 medium, 16 high) and the quiet second (12, 15 high) right under it, one line each. A click
/// tunes the channel (`livetune:<id>`).
fn live_card(
    cx: &Cx,
    hub: &HubSlot,
    c: &crate::live_tv::ShelfCard,
    size: Size,
    m_corner: f32,
    key: &str,
) -> Node {
    // Catalyst `LiveNowShelf.tile`: `Picture(corner: Theme.cornerTile)` on `Theme.area` with the channel logo at half the tile.
    let corner = m_corner;
    let back = Node::rect(color(color::SURFACE_CONTROL), corner).frame(
        Some(size.w),
        Some(size.h),
        Alignment::CENTER,
    );
    let initials = || {
        text_onest(
            cx,
            &c.initials,
            mac::LABEL_GROUP,
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Center,
        )
    };
    // `LiveLogoImage(width: width * 0.5, height: height * 0.5)`: the logo whole within half the tile, never cut.
    let face = match (hub.borrow().clone(), c.logo.as_ref()) {
        (Some(h), Some(l)) => {
            let (slot, lw, lh) = h.slot_fit(Some(l), size.w * 0.5, size.h * 0.5, Priority::Visible);
            back.overlay(remote_node(slot, lw, lh, 0.0, initials), Alignment::CENTER)
        }
        _ => back.overlay(initials(), Alignment::CENTER),
    };
    let face = match c.progress.filter(|p| *p > 0.0) {
        Some(share) => face.overlay(
            progress_bar(size.w, corner, share),
            Alignment::BOTTOM_LEADING,
        ),
        None => face,
    };
    let line = |n: Node, s: &str, high: f32| {
        n.frame(
            Some(size.w),
            Some(high),
            swiftly_ui::components::natural_edge(s),
        )
    };
    let start = swiftly_text::Align::Start;
    let title = text_onest(
        cx,
        &c.title,
        touch::text::TILE,
        color::TEXT_PRIMARY,
        Some(1),
        start,
    );
    let sub = tabular_text(
        cx,
        &c.sub,
        touch::text::SMALL,
        color::TEXT_TERTIARY,
        Some(1),
        start,
    );
    let caption = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![line(title, &c.title, 16.0), line(sub, &c.sub, 15.0)],
    );
    crate::browse::tile_body(
        face,
        caption,
        8.0,
        corner,
        key,
        Action::from(format!("livetune:{}", c.id).as_str()),
    )
    .a11y(swiftly_ui::a11y::A11yNode::new(
        "",
        swiftly_ui::a11y::Role::Button,
        format!("{}, {}", c.title, c.sub).as_str(),
    ))
}

/// The "Läuft gerade" shelf (`LiveNowShelf`): the title row with its link to Live TV, a paging row of the cards a tile
/// spacing apart at the page edge, paging arrows while the pointer is over it, in the fixed frame of a landscape row.
fn live_rail(
    cx: &Cx,
    m: &Metrics,
    icons: &Icons,
    hub: &HubSlot,
    cards: &[crate::live_tv::ShelfCard],
    hover: &Option<(String, bool, bool)>,
) -> Node {
    // Catalyst `LiveNowShelf`: the rail's own landscape tile (`Theme.railsLandscapeWidth`), the same as "Weiterschauen".
    let size = m.landscape;
    let items: Vec<Node> = cards
        .iter()
        .enumerate()
        .map(|(i, c)| live_card(cx, hub, c, size, m.corner, &tile_key(LIVE_RAIL, i)))
        .collect();
    let slot_h = size.h + tuning::TILE_TITLE_GAP + 16.0 + 15.0;
    let strip = Node::hstack(Align::Start, Some(12.0), items).padding(ins(
        DESKTOP_RAIL_PAD,
        m.edge,
        DESKTOP_RAIL_PAD,
        m.edge,
    ));
    let mut row = Node::scroll(Axis::Horizontal, None, strip)
        .key(format!("rail-row:{LIVE_RAIL}").as_str())
        .frame(
            None,
            Some(slot_h + 2.0 * DESKTOP_RAIL_PAD),
            Alignment::TOP_LEADING,
        );
    let (show, left, right) = match hover {
        Some((h, l, r)) if h == LIVE_RAIL => (true, *l, *r),
        _ => (false, false, false),
    };
    let none = || Node::fixed(0.0, 0.0);
    let at = DESKTOP_RAIL_PAD + size.h / 2.0 - 17.0;
    row = row.overlay(
        if show && left {
            paging_arrow(
                icons,
                "caret-left",
                swiftly_l10n::tr("Zur\u{fc}ckbl\u{e4}ttern"),
                &format!("page.l:{LIVE_RAIL}"),
                false,
                at,
            )
        } else {
            none()
        },
        Alignment::TOP_LEADING,
    );
    row = row.overlay(
        if show && right {
            paging_arrow(
                icons,
                "caret-right",
                swiftly_l10n::tr("Weiterbl\u{e4}ttern"),
                &format!("page.r:{LIVE_RAIL}"),
                true,
                at,
            )
        } else {
            none()
        },
        Alignment::TOP_TRAILING,
    );
    let title = swiftly_l10n::tr("Läuft gerade");
    let head = text(
        cx,
        title,
        m.rail,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .a11y(
        swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Heading, title).with_level(2),
    );
    // Catalyst `LiveNowShelf`: `RailTitle(all: true)` in a button that opens the Live TV tab, so the row is the 28 high
    // one with the link ("Alle ›", `labelLink`), the same as on the library rails.
    let link = text(
        cx,
        swiftly_l10n::tr("Alle \u{203a}"),
        mac::RAIL_LINK,
        color::TEXT_TERTIARY,
        Some(1),
        swiftly_text::Align::End,
    )
    .frame(None, Some(mac::RAIL_HEADER_LINK), Alignment::CENTER);
    let head = Node::hstack(Align::Center, Some(12.0), vec![head, Node::rest(), link])
        .padding(ins(0.0, m.edge, 0.0, m.edge))
        .frame(None, Some(mac::RAIL_HEADER_LINK), Alignment::LEADING)
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::t_args("Alle anzeigen: %@", &[title.to_owned().into()]).as_str(),
        ))
        .key(format!("all:{LIVE_RAIL}").as_str())
        .on_tap(Action::from("go:live"))
        .hover_grow();
    Node::vstack(Align::Start, Some(m.header_gap), vec![head, row])
        .key(format!("rail:{LIVE_RAIL}").as_str())
        .frame(None, Some(rail_block(size.h)), Alignment::TOP_LEADING)
        .on_hover(Action::from(format!("rail:{LIVE_RAIL}").as_str()))
}

/// `RailsPlaceholder`: a title bar and tiles in their final shape, in a block as high as the row it stands for. The Mac's
/// (`Style.swift`): a 148 x 18 bar (corner 4), four tiles of the poster corner, breathing 0.5 to 1 over 1.4 s.
fn rails_placeholder(m: &Metrics, form: Form, landscape: bool) -> Node {
    let size = if landscape { m.landscape } else { m.poster };
    let mac_look = form == Form::Desktop;
    let field = |w: f32, h: f32, r: f32| {
        if mac_look {
            Node::rect(color(color::SURFACE_CONTROL), r)
                .frame(Some(w), Some(h), Alignment::CENTER)
                .appear_from(1.0, swiftly_ui::feel::PULSE_LOW)
                // The Mac's skeleton breathes 0.5 to 1 on a 1.4 s period (`Motion.skeleton`).
                .opacity(1.0, swiftly_ui::feel::skeleton())
        } else {
            load_field(w, h, r)
        }
    };
    let tiles = (0..if mac_look { mac::SKELETON_TILES } else { 4 })
        .map(|_| field(size.w, size.h, m.corner))
        .collect();
    let row = Node::hstack(Align::Start, Some(m.tile_spacing), tiles)
        .padding(ins(0.0, m.edge, 0.0, 0.0))
        .frame(None, Some(size.h), Alignment::TOP_LEADING)
        .clipped();
    let block = Node::vstack(
        Align::Start,
        // A real row keeps its hover room above the tiles; the shapes stand where those tiles will.
        Some(if mac_look {
            m.header_gap + DESKTOP_RAIL_PAD
        } else {
            m.header_gap
        }),
        vec![
            if mac_look {
                // The bar stands in the middle of the line the title will take.
                field(
                    mac::SKELETON_TITLE.0,
                    mac::SKELETON_TITLE.1,
                    mac::SKELETON_TITLE.2,
                )
                .frame(None, Some(mac::RAIL_HEADER), Alignment::CENTER)
            } else {
                field(148.0, 18.0, 4.0)
            }
            .padding(ins(0.0, m.edge, 0.0, 0.0)),
            fill_frame(row, Alignment::TOP_LEADING).frame(
                None,
                Some(size.h),
                Alignment::TOP_LEADING,
            ),
        ],
    );
    if mac_look {
        block.frame(None, Some(rail_block(size.h)), Alignment::TOP_LEADING)
    } else {
        block
    }
}

/// `EmptyState`: disc 120 with the symbol (52 pt), heading, text, quiet button; spacings 24 / 8 / 24.
pub(crate) fn empty_state(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    heading: &str,
    body: &str,
    button: &str,
) -> Node {
    empty_state_with(cx, icons, asset, heading, body, button, false)
}

/// [`empty_state`] with a busy button: the label is quiet and takes no tap (the page is trying again).
fn empty_column(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    heading: &str,
    body: &str,
    button: &str,
    busy: bool,
) -> Node {
    let disc = icons
        .node(asset, touch::EMPTY_SYMBOL, true, color(color::TEXT_PRIMARY))
        .frame(
            Some(touch::EMPTY_DISC),
            Some(touch::EMPTY_DISC),
            Alignment::CENTER,
        )
        .background(
            Node::rect(color(color::SURFACE_CONTROL), touch::EMPTY_DISC / 2.0),
            Alignment::CENTER,
        );
    Node::vstack(
        Align::Center,
        Some(0.0),
        vec![
            disc.padding(ins(0.0, 0.0, 24.0, 0.0)),
            text(
                cx,
                heading,
                touch::text::SUBPAGE,
                color::TEXT_PRIMARY,
                Some(2),
                swiftly_text::Align::Center,
            )
            .padding(ins(0.0, 0.0, 8.0, 0.0)),
            text(
                cx,
                body,
                touch::text::BODY,
                color::TEXT_SECONDARY,
                None,
                swiftly_text::Align::Center,
            )
            .frame(Some(touch::EMPTY_TEXT_WIDTH), None, Alignment::CENTER)
            .padding(ins(0.0, 0.0, 24.0, 0.0)),
            if button.is_empty() {
                Node::fixed(0.0, 0.0)
            } else if busy {
                text(
                    cx,
                    button,
                    touch::text::CATEGORY,
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Center,
                )
                .padding(EdgeInsets::symmetric(16.0, 0.0))
                .frame(None, Some(44.0), Alignment::CENTER)
                .key("retry-busy")
            } else {
                text(
                    cx,
                    button,
                    touch::text::CATEGORY,
                    crate::look_glow::accent(),
                    Some(1),
                    swiftly_text::Align::Center,
                )
                .padding(EdgeInsets::symmetric(16.0, 0.0))
                .frame(None, Some(44.0), Alignment::CENTER)
                .key("retry")
                .on_tap(RETRY)
            },
        ],
    )
}

/// The Mac's `SwiftlyStatusPage` for the pointer (`StatusPage.swift:117-125, 175`, `HomeView.swift:240-247`): a 64 disc of
/// `surface.control` with a 28 symbol (the offline page's quieter), the title 20/600, the text 15 secondary within 360, a
/// filled compact button; 20 under the disc, 8 between the words, 24 above the button. `inline` is the block within a page
/// (`DisturbHint`): the symbol bare at 30, the title 17/600, 12 and 8 between.
#[allow(clippy::too_many_arguments)]
fn status_column(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    button: &str,
    busy: bool,
    inline: bool,
    quiet_symbol: bool,
) -> Node {
    status_column_as(
        cx,
        icons,
        asset,
        title,
        body,
        button,
        busy,
        inline,
        quiet_symbol,
        RETRY,
        false,
        // `SwiftlyStatusPage.serverDived` on Catalyst: "Server wechseln" stands under "Erneut versuchen" on every full offline page.
        (!busy && !inline && button == swiftly_l10n::tr("Erneut versuchen"))
            .then(|| (swiftly_l10n::tr("Server wechseln"), SWITCH)),
    )
}

/// The block within a page whose header already stands (`DisturbHint`): the server did not answer, `action` tries again.
pub(crate) fn status_inline(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    action: &str,
) -> Node {
    status_column_as(
        cx,
        icons,
        asset,
        title,
        body,
        swiftly_l10n::tr("Erneut versuchen"),
        false,
        true,
        true,
        action,
        false,
        None,
    )
}

/// A page's part that has nothing to show, in one quiet sentence (`SwiftlyStatusPage(placement: .inline, text:)`): 40 under
/// what stands over it, centred on `width` points.
pub(crate) fn status_line(cx: &Cx, s: &str, width: f32) -> Node {
    let style = swiftly_design::TextStyle {
        size: dsk::TEXT_BODY_DEFAULT.size,
        weight: 400,
        tracking: 0.12,
        uppercase: false,
    };
    text_onest(
        cx,
        s,
        style,
        color::TEXT_TERTIARY,
        None,
        swiftly_text::Align::Center,
    )
    .frame(Some(width), None, Alignment::TOP)
    .padding(ins(40.0, 0.0, 0.0, 0.0))
}

/// The action of the quiet "Server wechseln" link of an offline page; the page's screen asks the suite for the account list
/// (`desk::request_switch_server`).
pub(crate) const SWITCH: &str = "server.switch";

/// [`status_page_mac`] for the offline page of a library page (`SwiftlyStatusPage.serverDived`, Catalyst build 61: no glyph before
/// the label, the quiet "Server wechseln" under the main button).
#[allow(clippy::too_many_arguments)]
pub(crate) fn status_page_mac_switch(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    button: &str,
    quiet_symbol: bool,
    action: &str,
) -> Node {
    status_column_as(
        cx,
        icons,
        asset,
        title,
        body,
        button,
        false,
        false,
        quiet_symbol,
        action,
        false,
        Some((swiftly_l10n::tr("Server wechseln"), SWITCH)),
    )
}

/// The Mac's status page for a page of the library family (`StatusPage.swift:120-125`): `action` is what the button
/// reports; `quiet` draws it as the quiet action (the accent word, 15 semibold, 44 high, no fill: "Aktualisieren",
/// "Filter zurücksetzen") instead of the filled primary one (the offline page's "Erneut versuchen").
#[allow(clippy::too_many_arguments)]
pub(crate) fn status_page_mac(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    button: &str,
    quiet_action: bool,
    quiet_symbol: bool,
    action: &str,
) -> Node {
    status_column_as(
        cx,
        icons,
        asset,
        title,
        body,
        button,
        false,
        false,
        quiet_symbol,
        action,
        quiet_action,
        None,
    )
}

/// The status page with a main button and a quiet one under it (`SwiftlyStatusPage(primary:quiet:)`, the player's start
/// failure "Erneut versuchen" / "Schließen"): 16 between the two (`quietGap`), the quiet one without a field.
#[allow(clippy::too_many_arguments)]
pub(crate) fn status_page_with_quiet(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    primary: (&str, &str),
    quiet: (&str, &str),
    quiet_symbol: bool,
) -> Node {
    status_column_as(
        cx,
        icons,
        asset,
        title,
        body,
        primary.0,
        false,
        false,
        quiet_symbol,
        primary.1,
        false,
        Some(quiet),
    )
}

/// The status page whose one plain action is a grey button (`SwiftlyStatusPage(secondary:)`, `SwiftlyButtonStyle(.secondary,
/// .regular)`: 44 high, 24 either side, corner 12, `labelButton` 15 semibold), 24 under the words.
pub(crate) fn status_page_secondary(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    button: &str,
    action: &str,
) -> Node {
    let words = status_page_mac(cx, icons, asset, title, body, "", false, false, action);
    let style = swiftly_design::TextStyle {
        size: dsk::TEXT_LABEL_ROW_TITLE.size,
        weight: 600,
        tracking: 0.14,
        uppercase: false,
    };
    let b = text_onest_fit(
        cx,
        button,
        style,
        color::TEXT_PRIMARY,
        swiftly_text::Align::Center,
    )
    .padding(EdgeInsets::symmetric(24.0, 0.0))
    .frame(None, Some(44.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_CONTROL), swiftly_ui::corner::CONTROL),
        Alignment::CENTER,
    )
    .hover_surface(
        Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
        swiftly_ui::corner::CONTROL,
    )
    .a11y(swiftly_ui::a11y::A11yNode::new(
        "",
        swiftly_ui::a11y::Role::Button,
        button,
    ))
    .key(action)
    .on_tap(action);
    Node::vstack(
        Align::Center,
        Some(0.0),
        vec![words, b.padding(ins(24.0, 0.0, 0.0, 0.0))],
    )
}

/// `SwiftlySkeleton`: a breathing field in the shape of what is coming.
pub(crate) fn bone(w: f32, h: f32, radius: f32) -> Node {
    Node::rect(color(color::SURFACE_CONTROL), radius)
        .frame(Some(w), Some(h), Alignment::CENTER)
        .appear_from(1.0, swiftly_ui::feel::PULSE_LOW)
        .opacity(1.0, swiftly_ui::feel::skeleton())
}

/// The line box that makes a status page's two body lines stand 18 apart (`TypeScale.bodyDefault.lineHeight` 18; measured on the
/// render: a box of 18 gave 15.9 between the lines, 19.1 gave 16.8, so the box is asked for 18 / 0.88).
const BODY_LINE: f32 = 20.5;
/// How faint the mark of a page that tries again gets (`SwiftlyPartsTheme.statusBusy`).
const BUSY_LOW: f32 = 0.45;

#[allow(clippy::too_many_arguments)]
fn status_column_as(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    title: &str,
    body: &str,
    button: &str,
    busy: bool,
    inline: bool,
    quiet_symbol: bool,
    action: &str,
    quiet_action: bool,
    extra_quiet: Option<(&str, &str)>,
) -> Node {
    let symbol_colour = if quiet_symbol {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_PRIMARY
    };
    // `swiftlyBreathing(busy, low: statusBusy)`: the mark alone breathes, not the disc under it.
    let breathes = |n: Node| {
        if busy {
            n.appear_from(1.0, BUSY_LOW)
                .opacity(1.0, swiftly_ui::feel::skeleton())
        } else {
            n
        }
    };
    let mark = if inline {
        breathes(icons.node(asset, 30.0, true, color(color::TEXT_SECONDARY)))
            .frame(Some(30.0), Some(30.0), Alignment::CENTER)
            // 11 under the mark (was 12): the 18 pt body lines made the block 2 pt taller and everything under it 1.5 pt low.
            .padding(ins(0.0, 0.0, 11.0, 0.0))
    } else {
        breathes(icons.node(asset, 28.0, true, color(symbol_colour)))
            .frame(Some(64.0), Some(64.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), 32.0),
                Alignment::CENTER,
            )
            .padding(ins(0.0, 0.0, 20.0, 0.0))
    };
    let (title_style, button_gap) = if inline {
        (
            swiftly_design::TextStyle {
                size: dsk::TEXT_HEADING_CATEGORY.size,
                weight: 600,
                tracking: 0.06,
                uppercase: false,
            },
            8.0,
        )
    } else {
        (
            swiftly_design::TextStyle {
                size: dsk::TEXT_HEADING_RAIL.size,
                weight: 600,
                tracking: -0.05,
                uppercase: false,
            },
            24.0,
        )
    };
    let mut lines = vec![
        // `SwiftlyStatusPage` sets its words with `partText` in the app's typeface: Onest on Catalyst (body 15 / tracking .12 read
        // 300 pt wide on the reference, 305 in Inter).
        text_onest(
            cx,
            title,
            title_style,
            color::TEXT_PRIMARY,
            Some(2),
            swiftly_text::Align::Center,
        ),
    ];
    // `SwiftlyStatusPage.text` is optional: without it neither its line nor the gap above it takes room.
    if !body.is_empty() {
        // The body's lines are 18 apart (`TypeScale.bodyDefault.lineHeight`; reference is now Catalyst build 61: the offline
        // pages' two body lines read 18, the desktop's own line box gave 17).
        lines.push(Node::text(
            cx,
            body,
            &TextStyle::from(swiftly_design::TextStyle {
                size: dsk::TEXT_BODY_DEFAULT.size,
                weight: 400,
                tracking: 0.12,
                uppercase: false,
            })
            .onest()
            .with_line_height(swiftly_text::LineHeight::Points(BODY_LINE)),
            color(color::TEXT_SECONDARY),
            None,
            swiftly_text::Align::Center,
        ));
    }
    let words = Node::vstack(Align::Center, Some(8.0), lines)
        // The Catalyst app draws the iPad's status page (`SwiftlyStatusSize.tablet`): the text column is 360 wide, not the phone's 300.
        .frame(Some(360.0), None, Alignment::CENTER);
    let mut kids = vec![mark, words];
    if !button.is_empty() && quiet_action {
        // The quiet action (`SwiftlyButtonStyle(.quiet, .regular)`, the iPad's status page the Catalyst app draws): the accent
        // word without a field, `labelLink` 15 regular (.13), 44 high, 16 either side (reference is now Catalyst build 61:
        // `catalyst-filme-offline.png`, "Server wechseln").
        let b = text_onest_fit(
            cx,
            button,
            swiftly_design::TextStyle {
                size: dsk::TEXT_BODY_DEFAULT.size,
                weight: 400,
                tracking: 0.13,
                uppercase: false,
            },
            crate::look_glow::accent(),
            swiftly_text::Align::Center,
        )
        .padding(EdgeInsets::symmetric(16.0, 0.0))
        .frame(None, Some(44.0), Alignment::CENTER)
        .hover_surface(
            Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            16.0,
        )
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            button,
        ))
        .key(action)
        .on_tap(action);
        kids.push(b.padding(ins(button_gap, 0.0, 0.0, 0.0)));
    } else if !button.is_empty() {
        // The compact primary button: 44 high, 28 either side, radius 16, white with the dark label; waiting it rests on
        // the locked fill (`SwiftlyButtonStyle`, `Button.swift:146-189`).
        let label = if busy {
            color::TEXT_TERTIARY
        } else {
            // `SwiftlyPartsTheme.buttonFill`: the primary button is pure white, not `text.primary` F5F5F7 (reference is now
            // Catalyst build 61: the offline pages' "Erneut versuchen" reads 255,255,255).
            crate::look_glow::on_accent()
        };
        // `SwiftlyButtonStyle(.primary, .regular)` (`SwiftlyStatusMetrics.tablet`): `labelPrimary` 17 semibold (.15), 52 high.
        let word = text_onest_fit(
            cx,
            button,
            swiftly_design::TextStyle {
                size: dsk::TEXT_HEADING_CATEGORY.size,
                weight: 600,
                tracking: 0.15,
                uppercase: false,
            },
            label,
            swiftly_text::Align::Center,
        );
        let mut b = word
            .padding(EdgeInsets::symmetric(28.0, 0.0))
            .frame(None, Some(52.0), Alignment::CENTER)
            .background(
                if busy {
                    Node::rect(color(color::SURFACE_CONTROL), 16.0)
                } else {
                    crate::forms::white_ground(16.0)
                },
                Alignment::CENTER,
            );
        b = if busy {
            b.key("retry-busy")
        } else {
            b.hoverable()
                .a11y(swiftly_ui::a11y::A11yNode::new(
                    "",
                    swiftly_ui::a11y::Role::Button,
                    button,
                ))
                .key("retry")
                .on_tap(action)
        };
        kids.push(b.padding(ins(button_gap, 0.0, 0.0, 0.0)));
    }
    if let Some((label_text, action)) = extra_quiet {
        let b = text_onest_fit(
            cx,
            label_text,
            swiftly_design::TextStyle {
                size: dsk::TEXT_BODY_DEFAULT.size,
                weight: 400,
                tracking: 0.13,
                uppercase: false,
            },
            crate::look_glow::accent(),
            swiftly_text::Align::Center,
        )
        .padding(EdgeInsets::symmetric(16.0, 0.0))
        .frame(None, Some(44.0), Alignment::CENTER)
        .hover_surface(
            Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            16.0,
        )
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            label_text,
        ))
        .key("fail-quiet")
        .on_tap(action);
        // `VStack(spacing: quietGap)` between the buttons: 16.
        kids.push(b.padding(ins(16.0, 0.0, 0.0, 0.0)));
    }
    Node::vstack(Align::Center, Some(0.0), kids)
}

fn empty_state_with(
    cx: &Cx,
    icons: &Icons,
    asset: &str,
    heading: &str,
    body: &str,
    button: &str,
    busy: bool,
) -> Node {
    fill_frame(
        empty_column(cx, icons, asset, heading, body, button, busy),
        Alignment::CENTER,
    )
}

/// The server notice over stored rows (the same block as the full-page one, `Trouble.copy`, in the rows' flow): the page
/// shows what it stored and the server does not answer. Only for the two "does not answer" failures; a refused sign-in or
/// an unreadable answer have their own page. `busy`: a retry is running, the button waits.
fn server_notice(
    cx: &Cx,
    icons: &Icons,
    server: &str,
    failure: swiftly_vm::LoadFailure,
    busy: bool,
    mac: bool,
) -> Option<Node> {
    use swiftly_vm::{FailKind, LoadFailure};
    if !matches!(
        failure,
        LoadFailure::Offline | LoadFailure::Failed(FailKind::Server)
    ) {
        return None;
    }
    let (title, body) = crate::net::failure_copy(failure, server);
    // The Mac's button keeps its word and waits (`DisturbHint.loads`).
    let button = if busy && !mac {
        swiftly_l10n::tr("Moment\u{2026}")
    } else {
        swiftly_l10n::tr("Erneut versuchen")
    };
    // The Mac's inline block (`DisturbHint`, `spacingTop: 0`, 36 either side): the words and the compact button.
    let (column, top) = if mac {
        (
            status_column(
                cx,
                icons,
                "hard-drive-x",
                title,
                &body,
                button,
                busy,
                true,
                true,
            ),
            0.0,
        )
    } else {
        (
            empty_column(cx, icons, "hard-drive-x", title, &body, button, busy),
            8.0,
        )
    };
    Some(
        column
            .flex_frame(FlexFrame {
                max_w: Some(f32::INFINITY),
                align: Some(Alignment::CENTER),
                ..FlexFrame::default()
            })
            .padding(ins(top, 0.0, 0.0, 0.0))
            .key("server-notice"),
    )
}

/// The slot of the server notice in the column above the rows.
const NOTICE_SLOT: &str = "home.notice";

/// How long the notice's closing move takes (the standard change curve), so the block is dropped when it has got there.
fn notice_settle_ms() -> f64 {
    swiftly_ui::feel::change()
        .curve()
        .map_or(0.0, |c| c.settle_seconds() * 1000.0)
}

/// The server notice over stored rows as a block that makes room: a frame whose height follows the notice's own height
/// (plus `gap`, what the rows' spacing gave it) with the standard change curve, and whose content fades with it, so
/// the rows below move in one eased move instead of a notice's height in one frame. Closing, it keeps the words it
/// showed. Under Reduce Motion nothing moves. Not in the tree (`Gone`) it is an empty node of the same slot.
#[allow(clippy::too_many_arguments)]
fn notice_slot(
    cx: &Cx,
    icons: &Icons,
    server: &str,
    flow: NoticeFlow,
    width: f32,
    gap: f32,
    reduce: bool,
    mac: bool,
) -> Node {
    let empty = || Node::fixed(0.0, 0.0).key(NOTICE_SLOT);
    let (words, open) = match flow {
        NoticeFlow::Gone => return empty(),
        NoticeFlow::Open(words) => (words, true),
        NoticeFlow::Closing { words, .. } => (words, false),
    };
    let Some(block) = server_notice(cx, icons, server, words.failure, words.busy, mac) else {
        return empty();
    };
    let block = block.padding(ins(0.0, 0.0, gap, 0.0));
    let height = block.fitted_height(width);
    let motion = if reduce {
        swiftly_ui::Motion::Instant
    } else {
        swiftly_ui::feel::change()
    };
    block
        // The content keeps its own height; the frame around it grows and shrinks and cuts it.
        .fixed_size(false, true)
        .animated_frame(
            None,
            Some(if open { height } else { 0.0 }),
            Alignment::TOP_LEADING,
            motion,
        )
        .appear_frame(None, Some(0.0))
        .appear_after_first_build()
        .clipped()
        .opacity(if open { 1.0 } else { 0.0 }, motion)
        .appear_from(1.0, 0.0)
        .key(NOTICE_SLOT)
}

const RETRY: &str = "home.retry";

/// How long a Start page that shows nothing waits before it says the server is not answering (the answer may still
/// come and fill the page). A refused connection says so at once; a server that drops packets or never replies says
/// nothing, and grey skeletons for the transport's whole timeout look like a hang.
pub const SILENT_AFTER_MS: f64 = 5000.0;

/// Whether a `Loading` Start page without rails draws the error page with a busy button instead of skeletons: at once
/// after "Erneut versuchen" (with the words of the failure it was pressed on), and on a cold start once
/// [`SILENT_AFTER_MS`] have passed. `loading_from` is the page's own stopwatch; it restarts whenever the page is not
/// waiting. `holding` (the Seerr rows are awaited on a healthy server) never counts as silence.
fn waiting_trouble(
    status: Status,
    has_rails: bool,
    holding: bool,
    retrying: Option<swiftly_vm::LoadFailure>,
    loading_from: &mut Option<f64>,
    now: f64,
) -> Option<swiftly_vm::LoadFailure> {
    if status != Status::Loading || has_rails {
        *loading_from = None;
        return None;
    }
    let from = *loading_from.get_or_insert(now);
    if let Some(failure) = retrying {
        return Some(failure);
    }
    (!holding && now - from >= SILENT_AFTER_MS).then_some(swiftly_vm::LoadFailure::Offline)
}

// ---- chrome --------------------------------------------------------------------------------------------------------

fn wordmark(cx: &Cx, label: &str, size: swiftly_design::TextStyle) -> Node {
    text(
        cx,
        label,
        size,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Start,
    )
}

/// Steps of a desktop bar's strength (finer than the touch eighths so a short fade-in does not stair-step).
const BAR_STEPS: u8 = 64;

/// The share 0...`BAR_STEPS` of something that starts at `since` and is whole `over` points further down.
fn bar_steps(offset: f32, since: f32, over: f32) -> u8 {
    (((offset - since) / over).clamp(0.0, 1.0) * f32::from(BAR_STEPS)).round() as u8
}

/// The bar of a subpage (`SubpageHeader` under `PageTopVeil`) as one number for a scroll `offset`: 0 while nothing is under
/// the bar, from 1 on the veil is up, and what is above 1 is the share of the small title ([`HeadBar::subpage`]).
pub(crate) fn bar_strength(offset: f32, since: f32, over: f32) -> u8 {
    if offset < VEIL_TRIGGER {
        0
    } else {
        1 + bar_steps(offset, since, over)
    }
}

/// The scroll offset where a subpage's small title starts (`backdrop.header.compact-from`), and how long it takes
/// (`backdrop.header.compact-span`).
pub(crate) const BAR_SINCE: f32 = 32.0;
pub(crate) const BAR_SPAN: f32 = 24.0;
/// Where the small title of a film, series or person starts: the head picture's height less `detailTitleHandover`.
const DETAIL_TITLE_FROM: f32 = 350.0 - 150.0;
/// The scroll it takes to be whole (`detailTitleRamp`).
const DETAIL_TITLE_RAMP: f32 = 40.0;
/// The scroll after which the veil of a genre, collection or playlist is whole (`backdrop.header.full-scroll`).
const HEADER_FULL_SCROLL: f32 = 30.0;

/// How the veil behind a bar comes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Veil {
    /// It follows the scroll, 0...`BAR_STEPS`.
    Share(u8),
    /// It is there or not, and fades by time.
    Timed(bool),
}

/// How the bar of an opened page stands: the veil behind it and its small title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeadBar {
    veil: Veil,
    /// The small title's strength, 0...`BAR_STEPS` (eighths on touch).
    pub title: u8,
}

impl Default for HeadBar {
    fn default() -> HeadBar {
        HeadBar::touch(0)
    }
}

impl HeadBar {
    /// `DetailHeader`: veil and small title follow the scroll together, once the head picture has gone.
    pub(crate) fn detail(offset: f32) -> HeadBar {
        let title = bar_steps(offset, DETAIL_TITLE_FROM, DETAIL_TITLE_RAMP);
        HeadBar {
            veil: Veil::Share(title),
            title,
        }
    }
    /// `SubpageHeader`: the veil comes by time, the small title with the scroll (a [`bar_strength`]).
    pub(crate) fn subpage(strength: u8) -> HeadBar {
        HeadBar {
            veil: Veil::Timed(strength > 0),
            title: strength.saturating_sub(1),
        }
    }
    /// `BlurHeader` (genre, collection, playlist): the veil follows the scroll from the top.
    pub(crate) fn grid(offset: f32) -> HeadBar {
        HeadBar {
            veil: Veil::Share(bar_steps(offset, 0.0, HEADER_FULL_SCROLL)),
            title: bar_steps(offset, BAR_SINCE, BAR_SPAN),
        }
    }
    /// The touch bar in eighths.
    pub(crate) fn touch(eighths: u8) -> HeadBar {
        HeadBar {
            veil: Veil::Share(eighths),
            title: eighths,
        }
    }
    /// The small title's opacity on the desktop.
    pub(crate) fn title_alpha(self) -> f32 {
        f32::from(self.title) / f32::from(BAR_STEPS)
    }
    /// The veil behind the bar on the desktop.
    pub(crate) fn backdrop(self) -> Node {
        match self.veil {
            Veil::Share(s) => header_backdrop(f32::from(s) / f32::from(BAR_STEPS)),
            Veil::Timed(on) => timed_veil(on, BACKDROP_HEIGHT, PAGE_VEIL_CUT),
        }
    }
}
/// Width reserved for the back/forward arrows in the bar (`NavArrows.width`).
pub(crate) const ARROWS_WIDTH: f32 = 62.0;

/// `HeaderBackdrop`: the soft edge veil under the toolbar. The Mac app's is `SwiftlyEdgeBlur(.top)` in the `bar-top` token, the
/// phone's dark veil (`EdgeBlur.swift:1176-1189`: the wide layouts no longer take the lighter `head-fade-large`): layers of
/// blur, the strongest at the screen edge, each under its own mask that runs out downwards, and over them a tone that runs
/// from 0.98 at the top to 0 at the foot, 210 pt long. Here the same: one `Paint::BlurFade` per layer under the token's
/// tone, at `min(1, strength * 3)` opacity and with the blur at `strength^2` (`strength` 0...1, as
/// `SwiftlyEdgeBlur(together: false)`). Design name: HeaderBackdrop
/// Height (pt) of the veil on the reference phone.
const BACKDROP_HEIGHT: f32 = 210.0;
/// The bar of the reference phone the token's height is drawn for (`SwiftlyEdgeBlur.referenceBar`).
const VEIL_BAR: f32 = 62.0;
/// What is cut off the top of the veil on a page whose way back stands right under the window's title bar
/// (`SwiftlyEdgeBlur.topCut`): the bar there ends 22 above the line of the top row.
const PAGE_VEIL_CUT: f32 = VEIL_BAR - (crate::desk::TOP_CENTER - 22.0);
/// How much longer the veil of a root page is (`topLength`): its bar is the search row and the 24 under it (`padTitleTop`).
const ROOT_VEIL_MORE: f32 =
    crate::desk::TOP_CENTER + crate::desk::TOP_FIELD_H / 2.0 + 24.0 - VEIL_BAR;
/// `bar-top`: radius (pt) of the strongest blur layer (`BlurToken.radius`).
pub(crate) const BACKDROP_BLUR: f32 = swiftly_design::look_generated::blur::BAR_TOP.sigma as f32;
/// `bar-top`: number of blur layers (`BlurToken.layers`); layer `k` blurs `radius / 2^(layers-1-k)`.
pub(crate) const BACKDROP_LAYERS: u32 = 8;
/// `bar-top`: how far a layer's mask is full before it runs out (`BlurToken.maskRamp`, in layers).
pub(crate) const BACKDROP_MASK_RAMP: f32 = 1.4;
/// Layers that blur less than this (pt) are not built (`SwiftlyEdgeFade.minVisibleBlur`).
const BACKDROP_MIN_BLUR: f32 = 2.0;
/// The token's nine sample points of the tone (position 0...1, alpha).
const BACKDROP_CURVE: [(f32, f32); 9] = [
    (0.0, 0.98),
    (0.26, 0.96),
    (0.38, 0.90),
    (0.49, 0.78),
    (0.60, 0.60),
    (0.70, 0.40),
    (0.80, 0.22),
    (0.90, 0.09),
    (1.0, 0.0),
];
/// Segments the glow is drawn in: with the corners of the token's curve the 8-bit ramp showed visible bands (slope jumps
/// at every corner); a monotone cubic through the same points in this many short linear pieces has no visible corner.
const BACKDROP_PIECES: usize = 96;

/// The glow's stops: [`BACKDROP_CURVE`] interpolated with a monotone cubic (Fritsch-Carlson, so it never overshoots) and
/// cut into [`BACKDROP_PIECES`] equal pieces.
pub(crate) fn backdrop_stops() -> Vec<(f32, f32)> {
    let p = &BACKDROP_CURVE;
    let n = p.len();
    let secant: Vec<f32> = (0..n - 1)
        .map(|i| (p[i + 1].1 - p[i].1) / (p[i + 1].0 - p[i].0))
        .collect();
    let mut m = vec![0.0_f32; n];
    m[0] = secant[0];
    m[n - 1] = secant[n - 2];
    for i in 1..n - 1 {
        m[i] = if secant[i - 1] * secant[i] <= 0.0 {
            0.0
        } else {
            (secant[i - 1] + secant[i]) / 2.0
        };
    }
    for i in 0..n - 1 {
        if secant[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[i] / secant[i], m[i + 1] / secant[i]);
        let r = a * a + b * b;
        if r > 9.0 {
            let t = 3.0 / r.sqrt();
            m[i] = t * a * secant[i];
            m[i + 1] = t * b * secant[i];
        }
    }
    (0..=BACKDROP_PIECES)
        .map(|k| {
            let x = k as f32 / BACKDROP_PIECES as f32;
            let i = (0..n - 1).rev().find(|&i| x >= p[i].0).unwrap_or(0);
            let h = p[i + 1].0 - p[i].0;
            let t = ((x - p[i].0) / h).clamp(0.0, 1.0);
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * p[i].1
                + (t3 - 2.0 * t2 + t) * h * m[i]
                + (-2.0 * t3 + 3.0 * t2) * p[i + 1].1
                + (t3 - t2) * h * m[i + 1];
            (x, y.clamp(0.0, 1.0))
        })
        .collect()
}

/// The veil's blur layers for a `strength` 0...1, weakest first (each blurs what the earlier ones left, the strongest ends up
/// at the edge): layer `k` of `n` blurs `radius / 2^(n-1-k)` under a mask that is full up to `(n-k-ramp)/n` of the veil's height
/// and gone at `(n-k)/n` (`SwiftlyEdgeFade.layerMask`), the blur grown with `strength^2`. A layer's box is only as tall as its
/// mask plus the blur's reach (`1.5 x radius`, three sigma): the software blur costs by area, and below the mask nothing
/// shows. Returns `(blur pt, box height pt, mask full, mask end)`, the masks as shares of the box.
#[cfg(test)]
fn veil_blur_layers(strength: f32) -> Vec<(f32, f32, f32, f32)> {
    veil_layers_at_height(strength, BACKDROP_HEIGHT, 0.0)
}

/// The blur layers of a veil `height` long whose uppermost `cut` points are not shown.
fn veil_layers_at_height(strength: f32, height: f32, cut: f32) -> Vec<(f32, f32, f32, f32)> {
    let n = BACKDROP_LAYERS as f32;
    (0..BACKDROP_LAYERS)
        .filter_map(|k| {
            let nominal = BACKDROP_BLUR / (1u32 << (BACKDROP_LAYERS - 1 - k)) as f32;
            if nominal < BACKDROP_MIN_BLUR {
                return None;
            }
            let blur = nominal * strength * strength;
            let kf = k as f32;
            let (full, end) = (
                ((n - kf - BACKDROP_MASK_RAMP) / n).max(0.0) * height - cut,
                (n - kf) / n * height - cut,
            );
            let boxh = (end + 1.5 * blur).min(height - cut).ceil();
            (blur >= 0.5 && end > 0.0).then_some((blur, boxh, full / boxh, end / boxh))
        })
        .collect()
}

pub(crate) fn header_backdrop(strength: f32) -> Node {
    backdrop_at_height(strength, BACKDROP_HEIGHT, PAGE_VEIL_CUT)
}

/// The room above a root page's first row (`PageFrames.TabPage.veilLead`): the wide bar's own 12 on titleless roots and the
/// row's 20. Library rows stay pinned, so their height extends the veil instead.
const VEIL_LEAD: f32 = 32.0;
const VEIL_LEAD_ROWS: f32 = 20.0;
/// How far the content is under the bar when the veil comes (`PageTopVeil.trigger`).
const VEIL_TRIGGER: f32 = 2.0;

/// Whether the veil of a root page is up at this scroll `offset`: it is there or it is not, never half (`PageTopVeil`).
pub(crate) fn root_veiled(offset: f32, has_rows: bool) -> bool {
    let lead = if has_rows { VEIL_LEAD_ROWS } else { VEIL_LEAD };
    offset - lead >= VEIL_TRIGGER
}

/// The veil above a root page.
pub(crate) fn root_veil(on: bool, rows: f32) -> Node {
    timed_veil(on, BACKDROP_HEIGHT + ROOT_VEIL_MORE + rows, 0.0)
}

/// A veil that fades in by time, shade and blur together, and out the same way (`TimedTopVeil`). The engine runs the fade,
/// so the page is built once per change and a change of mind turns it around where it is.
fn timed_veil(on: bool, height: f32, cut: f32) -> Node {
    backdrop_at_height(1.0, height, cut)
        .opacity(if on { 1.0 } else { 0.0 }, swiftly_ui::feel::veil())
        .key("top-veil")
}

/// The tone's stops as shares of what is left of a veil `height` long without its uppermost `cut` points.
fn cut_stops(height: f32, cut: f32) -> Vec<(f32, f32)> {
    let all = backdrop_stops();
    let from = cut / height;
    let first = all.iter().position(|s| s.0 > from).unwrap_or(0);
    if from <= 0.0 || first == 0 {
        return all;
    }
    let (a, b) = (all[first - 1], all[first]);
    let start = a.1 + (b.1 - a.1) * (from - a.0) / (b.0 - a.0);
    std::iter::once((0.0, start))
        .chain(
            all[first..]
                .iter()
                .map(|&(at, alpha)| ((at - from) / (1.0 - from), alpha)),
        )
        .collect()
}

/// The veil `height` long, its uppermost `cut` points left out.
fn backdrop_at_height(strength: f32, height: f32, cut: f32) -> Node {
    let op = (strength * 3.0).clamp(0.0, 1.0);
    if op <= 0.0 {
        return Node::fixed(0.0, 0.0);
    }
    // One node with the whole ramp: the renderer lays the seams between its pieces on whole device pixels. Ninety-six
    // separate rectangles in a stack had fractional heights (1.5625 pt), so at a scale of 1.5 most seams ran through a
    // device pixel, which two half-covering bands paint too dark: a dark line every second row.
    let stops: Vec<(f32, Color)> = cut_stops(height, cut)
        .into_iter()
        .map(|(at, a)| (at, rgba(color::SURFACE_BASE, a * op)))
        .collect();
    let wide_top = |n: Node| {
        n.flex_frame(FlexFrame {
            max_w: Some(f32::INFINITY),
            align: Some(Alignment::TOP),
            ..FlexFrame::default()
        })
        .frame(None, Some(height - cut), Alignment::TOP)
    };
    let tone = wide_top(
        Node::rect(rgba(color::SURFACE_BASE, 0.0), 0.0).paint(Paint::Stops {
            stops,
            vertical: true,
            radius: 0.0,
        }),
    );
    let mut layers: Vec<Node> = veil_layers_at_height(strength.clamp(0.0, 1.0), height, cut)
        .into_iter()
        .map(|(blur, boxh, full, end)| {
            Node::rect(Color::CLEAR, 0.0)
                .paint(Paint::BlurFade { blur, full, end })
                .flex_frame(FlexFrame {
                    max_w: Some(f32::INFINITY),
                    align: Some(Alignment::TOP),
                    ..FlexFrame::default()
                })
                .frame(None, Some(boxh), Alignment::TOP)
        })
        .collect();
    if layers.is_empty() {
        return tone;
    }
    layers.push(tone);
    Node::zstack(Alignment::TOP, layers)
}

/// `StateBar`: the toolbar zone of a scrolling Mac page: the backdrop glow plus the small page title (14 semibold, 94 pt
/// from the left: 20 + the arrows' 62 + 12), fading in as the large title scrolls out (`strength`: [`bar_strength`]).
/// Design name: StateBar
pub(crate) fn state_bar(cx: &Cx, title: &str, strength: u8) -> Node {
    let bar = HeadBar::subpage(strength);
    let name = Node::text(
        cx,
        title,
        // `labelActionSmall`: 15 semibold in Onest (`.font(.swiftly(...))`, `MacComponents.swift:922`); a `Font` carries no
        // tracking, so the token's 0.13 is not applied on the Mac.
        &TextStyle::from(swiftly_design::TextStyle {
            size: 15.0,
            weight: 600,
            tracking: 0.0,
            uppercase: false,
        })
        .onest(),
        rgba(color::TEXT_PRIMARY, bar.title_alpha()),
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(EdgeInsets {
        top: 0.0,
        leading: 20.0 + ARROWS_WIDTH + 12.0,
        bottom: 0.0,
        trailing: 16.0,
    })
    .frame(None, Some(dsk::SIZE_TOOLBAR_HEIGHT), Alignment::LEADING);
    let name = name.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(Alignment::LEADING),
        ..FlexFrame::default()
    });
    bar.backdrop().overlay(name, Alignment::TOP)
}

/// Blur radius (pt) of the system ultra-thin dark material under the touch headers (`Blur.style`). Estimated: UIKit
/// does not publish it; a blur of 20 pt with the 8 % white of `Theme.surfaceTranslucent` is what the Swift chips use.
pub(crate) const MATERIAL_BLUR: f32 = swiftly_design::look_generated::blur::GLASS.sigma as f32;

/// A vertical ramp of `colour` through `stops` (position 0...1, alpha), `opacity` multiplied in: one linear gradient per
/// pair of stops, since a gradient here has two colours.
pub(crate) fn ramp(
    colour: swiftly_design::Colour,
    stops: &[(f32, f32)],
    opacity: f32,
    w: f32,
    h: f32,
) -> Node {
    let mut bands = Vec::new();
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let band_h = (b.0 - a.0) * h;
        if band_h <= 0.0 {
            continue;
        }
        let (ca, cb) = (rgba(colour, a.1 * opacity), rgba(colour, b.1 * opacity));
        bands.push(
            Node::rect(ca, 0.0)
                .paint(Paint::Linear {
                    gradient: LinearGradient {
                        start: ca,
                        end: cb,
                        from: [0.5, 0.0],
                        to: [0.5, 1.0],
                    },
                    radius: 0.0,
                })
                .frame(Some(w), Some(band_h), Alignment::CENTER),
        );
    }
    Node::vstack(Align::Start, Some(0.0), bands)
}

/// The touch header under title bars (`BlurHeader` / `DetailHeader`): `HeaderBlur` (material blur that fades out toward
/// the foot, strength squared, plus a ground gradient 0.97 / 0.78 / 0 at three times the strength) and `HeaderHistory`
/// (nine-step ground fall-off), 17 pt longer than the bar (`gift`). `eighths` is the scroll strength 0...8.
/// Design name: BlurHeader
pub(crate) fn glass_ground(width: f32, height: f32, eighths: u8, history_floor: f32) -> Node {
    let s = f32::from(eighths) / 8.0;
    let gift = 17.0;
    let h = height + gift;
    let mut layers = Vec::new();
    let blur = MATERIAL_BLUR * s * s;
    if blur >= 1.0 {
        // The Swift mask (`Blur(fullUntil: 0.3)`): 1 to 30 %, 0.45 at 65 %, 0 at the foot, linear between. Seven bands sample
        // it at their centres (the mask scales the blend; here it scales the radius, which the glass paint cannot mix).
        let third = 0.35 / 3.0;
        for (span, k) in [
            (0.3, 1.0),
            (third, 0.908),
            (third, 0.725),
            (third, 0.542),
            (third, 0.375),
            (third, 0.225),
            (third, 0.075),
        ] {
            layers.push(
                Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0)
                    .paint(Paint::Blur {
                        blur: blur * k,
                        tint: Color::new(0.0, 0.0, 0.0, 0.0),
                        radius: 0.0,
                    })
                    .frame(Some(width), Some(span * h), Alignment::CENTER),
            );
        }
    }
    let blur_stack = Node::vstack(Align::Start, Some(0.0), layers);
    let ground = ramp(
        color::SURFACE_BASE,
        &[(0.0, 0.97), (0.45, 0.78), (1.0, 0.0)],
        (s * 3.0).min(1.0),
        width,
        h,
    );
    let history = ramp(
        color::SURFACE_BASE,
        &[
            (0.0, 1.0),
            (0.30, 0.96),
            (0.48, 0.86),
            (0.62, 0.70),
            (0.73, 0.52),
            (0.82, 0.34),
            (0.89, 0.19),
            (0.95, 0.09),
            (1.0, 0.0),
        ],
        history_floor + (1.0 - history_floor) * s,
        width,
        h,
    );
    let line = Node::rect(
        rgba(color::BORDER_HAIRLINE, color::BORDER_HAIRLINE.a * s),
        0.0,
    )
    .frame(Some(width), Some(1.0), Alignment::CENTER);
    // The hairline sits at the bar's foot, `gift` above the end of the gradient.
    let line = line.padding(ins(height - 1.0, 0.0, 0.0, 0.0));
    Node::fixed(width, h)
        .background(history, Alignment::TOP_LEADING)
        .background(ground, Alignment::TOP_LEADING)
        .background(blur_stack, Alignment::TOP_LEADING)
        .overlay(line, Alignment::TOP_LEADING)
}

pub(crate) fn header(cx: &Cx, env: &Env, p: &Bar, title: &str) -> Node {
    let height = env.safe.top + 44.0 + 12.0;
    let profile = Node::rect(color(color::SURFACE_CONTROL), 999.0)
        .frame(Some(32.0), Some(32.0), Alignment::CENTER)
        .key("profile")
        .on_tap(Action::from("profile"));
    let row = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![
            wordmark(cx, title, touch::text::TITLE_LARGE),
            Node::rest(),
            profile,
        ],
    )
    .padding(ins(
        env.safe.top,
        touch::EDGE_SPACING,
        12.0,
        touch::EDGE_SPACING,
    ))
    .frame(None, Some(height), Alignment::TOP_LEADING);
    row.background(
        glass_ground(env.size.w, height, p.header, 0.0),
        Alignment::TOP_LEADING,
    )
}

/// The icon of a tab and whether it is drawn with a stroke weight: tab icons A, outline
/// while idle and the filled variant while selected.
fn tab_icon(i: usize, selected: bool) -> (&'static str, bool) {
    let (outline, filled) = match i {
        0 => ("tab-home", "tab-home.fill"),
        1 => ("tab-movies", "tab-movies.fill"),
        2 => ("tab-series", "tab-series.fill"),
        _ => ("tab-search", "tab-search.fill"),
    };
    if selected {
        (filled, false)
    } else {
        (outline, true)
    }
}

pub(crate) fn tab_bar(cx: &Cx, env: &Env, p: &Bar, icons: &Icons) -> Node {
    let tabs = TABS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let name = &swiftly_l10n::tr(name);
            let c = if i == p.tab {
                crate::look_glow::accent()
            } else {
                color::TEXT_TERTIARY
            };
            let (asset, outlined) = tab_icon(i, i == p.tab);
            let column = Node::vstack(
                Align::Center,
                Some(3.0),
                vec![
                    icons.node(asset, 24.0, outlined, color(c)).frame(
                        None,
                        Some(touch::TAB_ICON_HEIGHT),
                        Alignment::CENTER,
                    ),
                    text(
                        cx,
                        name,
                        touch::text::BADGE,
                        c,
                        Some(1),
                        swiftly_text::Align::Center,
                    ),
                ],
            );
            fill_frame(column, Alignment::TOP)
                .a11y(
                    swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Tab, *name)
                        .with_selected(i == p.tab),
                )
                .key(format!("tab:{i}").as_str())
                .on_tap(Action::from(format!("tab:{i}").as_str()))
        })
        .collect();
    let row = Node::hstack(Align::Start, Some(0.0), tabs)
        .padding(ins(8.0, 0.0, 0.0, 0.0))
        .frame(
            None,
            Some(touch::STRIP_HEIGHT + env.safe.bottom),
            Alignment::TOP_LEADING,
        );
    let line =
        Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::TOP);
    fill_frame(row, Alignment::TOP_LEADING)
        .frame(
            None,
            Some(touch::STRIP_HEIGHT + env.safe.bottom),
            Alignment::TOP_LEADING,
        )
        .background(
            Node::rect(rgba(color::SURFACE_BASE, 0.94), 0.0),
            Alignment::CENTER,
        )
        .overlay(line, Alignment::TOP)
}

/// Turns the text and image paints of `n` into ones that follow hover and focus: quiet at rest, `hot` when hovered.
pub(crate) fn quiet_to_hot(
    mut n: Node,
    rest: swiftly_design::Colour,
    hot: swiftly_design::Colour,
) -> Node {
    n.paint = n
        .paint
        .into_iter()
        .map(|p| match p {
            Paint::Text {
                text,
                style,
                lines,
                align,
                ..
            } => Paint::FocusText {
                text,
                style,
                rest: color(rest),
                focused: color(hot),
                lines,
                align,
            },
            Paint::Image { image, radius, .. } => Paint::FocusImage {
                image,
                rest: color(rest),
                focused: color(hot),
                radius,
            },
            other => other,
        })
        .collect();
    n
}

/// The Mac sidebar's own numbers (`SwiftlyTabTheme` sidebar mode, `TabBar.swift:125-131`, `SwiftlyLibraryRow`): they come
/// from the iPad context of the design package, not from the desktop scale of `swiftly-design`, so they stand here once.
mod side {
    /// Row height, glyph, gap glyph to name, the row's own side padding and the column's side padding.
    pub const ROW: f32 = 44.0;
    pub const GLYPH: f32 = 22.0;
    pub const GAP: f32 = 12.0;
    pub const PAD: f32 = 12.0;
    /// Gap between rows (`listRowGap`).
    pub const ROW_GAP: f32 = 2.0;
    /// `sidebarName`: 16 medium, tracking 0, line 20.
    pub const NAME: swiftly_design::TextStyle = swiftly_design::TextStyle {
        size: 16.0,
        weight: 500,
        tracking: 0.0,
        uppercase: false,
    };
    /// `labelMeta`: the shortcut at the row's end.
    pub const HINT: swiftly_design::TextStyle = swiftly_design::TextStyle {
        size: 11.0,
        weight: 400,
        tracking: 0.09,
        uppercase: false,
    };
    /// `labelGroup`: the "Merkliste" heading.
    // Measured on Catalyst build 61 ("Merkliste" 49 pt wide; with the token's 0.12 it read 50.5): no tracking on the heading.
    pub const HEADING: swiftly_design::TextStyle = swiftly_design::TextStyle {
        size: 13.0,
        weight: 600,
        tracking: 0.0,
        uppercase: false,
    };
    /// `labelRowTitle` and `captionDefault`: a bookmark's title and its line.
    pub const BOOKMARK_TITLE: swiftly_design::TextStyle = swiftly_design::TextStyle {
        size: 15.0,
        weight: 600,
        tracking: 0.14,
        uppercase: false,
    };
    pub const BOOKMARK_LINE: swiftly_design::TextStyle = swiftly_design::TextStyle {
        size: 13.0,
        weight: 400,
        tracking: 0.1,
        uppercase: false,
    };
    /// A bookmark row is 64 high with a 36 x 54 cover.
    pub const BOOKMARK_ROW: f32 = 64.0;
    pub const COVER_W: f32 = 36.0;
    pub const COVER_H: f32 = 54.0;
    /// The heading's chevron (`Theme.chevronSize`).
    pub const CHEVRON: f32 = 17.0;
    /// The bookmarks' side padding (`Spacing.sm`) and the heading's top padding (`Spacing.md`).
    pub const BOOKMARK_SIDE: f32 = 8.0;
    pub const HEADING_TOP: f32 = 12.0;
}

/// The Mac `Sidebar` (`MainView.swift:1296-1345`, `SwiftlyTabBar(.sidebar)`): 220 wide on `surface.control`, no line on its
/// right, no wordmark (the rows start `SPACE_SIDEBAR_TOP` from the top). The rows are Start, Filme, Serien, Live TV (while
/// the server has it) and Anfragen (while Seerr is connected), 44 high with a 22 glyph, 16 medium name and the shortcut at
/// the end; the chosen row has `surface.selected`, a white name and an accent glyph. Under them the bookmarks
/// ([`bookmarks`]), at the bottom the offer row. Search and the profile picture stand in the page's top row, not here.
pub(crate) fn sidebar(
    cx: &Cx,
    p: &Bar,
    icons: &Icons,
    hub: &crate::hub::HubSlot,
    height: f32,
) -> Node {
    let hot = Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA);
    let row = |active: bool,
               name: &str,
               asset: &str,
               outlined: bool,
               hint: Option<String>,
               action: &str,
               tip: &str| {
        // The chosen row's name is white and only its glyph carries the accent (`SwiftlyTabRow.foreground`).
        let accent = crate::look_glow::accent();
        let (name_rest, name_hot) = if active {
            (color::TEXT_PRIMARY, color::TEXT_PRIMARY)
        } else {
            (color::TEXT_SECONDARY, color::TEXT_PRIMARY)
        };
        let (glyph_rest, glyph_hot) = if active {
            (accent, accent)
        } else {
            (color::TEXT_SECONDARY, color::TEXT_PRIMARY)
        };
        let mut cells = vec![
            quiet_to_hot(
                icons.node(asset, side::GLYPH, outlined, color(glyph_rest)),
                glyph_rest,
                glyph_hot,
            )
            .frame(Some(side::GLYPH), None, Alignment::CENTER),
            // Priority 1: the label is offered its room before the spacer shares it (else a 9-letter label was cut to
            // "Downlo..." although the row is 200 wide).
            quiet_to_hot(
                text(
                    cx,
                    name,
                    side::NAME,
                    name_rest,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                name_rest,
                name_hot,
            )
            .layout_priority(1.0),
            Node::spacer(),
        ];
        if let Some(h) = hint {
            // The tracking (0.09 per letter) is not in the measured width: without this room the last letter of a wide
            // hint ("Ctrl+3") was cut to an ellipsis.
            let room =
                cx.measure_text(
                    &h,
                    &TextStyle::from(side::HINT),
                    Some(1),
                    swiftly_layout::Proposal::NIL,
                )
                .w + side::HINT.tracking * h.chars().count() as f32
                    + 1.0;
            cells.push(
                text(
                    cx,
                    &h,
                    side::HINT,
                    color::TEXT_TERTIARY,
                    Some(1),
                    swiftly_text::Align::End,
                )
                .frame(Some(room.ceil()), None, Alignment::TRAILING),
            );
        }
        let content = Node::hstack(Align::Center, Some(side::GAP), cells)
            .padding(EdgeInsets::symmetric(side::PAD, 0.0))
            .frame(None, Some(side::ROW), Alignment::LEADING);
        let mut n = fill_frame(content, Alignment::LEADING).frame(
            None,
            Some(side::ROW),
            Alignment::LEADING,
        );
        if active {
            n = n.background(
                Node::rect(color(color::SURFACE_SELECTED), 8.0),
                Alignment::CENTER,
            );
        }
        n.hover_surface(hot, swiftly_ui::feel::SIDEBAR_HOVER_RADIUS)
            .press_style(swiftly_ui::PressStyle::Side)
            .focusable(focus_id(action), None)
            .focus_ring(color(crate::look_glow::accent()), 8.0)
            .a11y(
                swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Tab, name)
                    .with_selected(active),
            )
            .tooltip(tip)
            .key(action)
            .on_tap(Action::from(action))
    };
    // A bookmark's page is open: only that bookmark is marked, no tab row (`SidebarMark`, `away` in `Sidebar.padBar`).
    let marked = !p.downloads && p.side.mark.is_some();
    let front = !p.downloads && !p.settings && p.mine.2 != 2 && !p.side.requests_front && !marked;
    let tips = [
        swiftly_l10n::tr("Start"),
        swiftly_l10n::tr("Filme"),
        swiftly_l10n::tr("Serien"),
    ];
    // Start, Filme, Serien; the Search tab has no row (its field is in the top row) and no row is marked while it is open.
    let mut top: Vec<Node> = (0..3)
        .map(|i| {
            let (asset, outlined) = tab_icon(i, i == p.tab && front);
            row(
                i == p.tab && front,
                swiftly_l10n::tr(TABS[i]),
                asset,
                outlined,
                None,
                format!("tab:{i}").as_str(),
                tips[i],
            )
        })
        .collect();
    if p.mine.2 > 0 {
        // Live TV: a page of its own, only while the server offers it (Cmd-L on the Mac).
        let on = p.mine.2 == 2 && !marked;
        top.push(row(
            on,
            swiftly_l10n::tr("Live TV"),
            "tv-play",
            !on,
            None,
            "go:live",
            swiftly_l10n::tr("Live TV"),
        ));
    }
    if p.mine.1 {
        // Only while downloads are switched on. The list opens from the profile as well.
        let on = p.downloads;
        top.push(row(
            on,
            swiftly_l10n::tr("Downloads"),
            if on {
                "tab-downloads.fill"
            } else {
                "tab-downloads"
            },
            !on,
            None,
            "go:downloads",
            swiftly_l10n::tr("Downloads"),
        ));
    }
    if p.side.requests {
        let on = p.side.requests_front && !marked;
        top.push(row(
            on,
            swiftly_l10n::tr("Anfragen (Bereich)"),
            "magnifying-glass-sparkle",
            !on,
            None,
            "go:requests",
            swiftly_l10n::tr("Anfragen (Bereich)"),
        ));
    }
    let rows = top.len();
    let column = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            // No wordmark: the first row starts `SPACE_SIDEBAR_TOP` from the sidebar's top edge, right under the
            // window buttons area (the traffic lights on the Mac, the top edge on Windows and Linux).
            Node::vstack(Align::Start, Some(side::ROW_GAP), top).padding(ins(
                crate::desk::title_room(),
                side::PAD,
                0.0,
                side::PAD,
            )),
            if p.mine.0 {
                // The rows below the heading that fit in what the window leaves under the tab rows (the offer row at the
                // bottom keeps its room). No inner scroll: the page's scroll view must stay the first one of the tree.
                let used = crate::desk::title_room()
                    + rows as f32 * (side::ROW + side::ROW_GAP)
                    + side::HEADING_TOP
                    + 44.0;
                let reserve = if p.offer.is_some() { 56.0 } else { 12.0 };
                let room = ((height - used - reserve) / side::BOOKMARK_ROW).floor();
                bookmarks(cx, p, icons, hub, room.clamp(0.0, 12.0) as usize)
            } else {
                Node::fixed(0.0, 0.0)
            },
            Node::spacer(),
            offer_row(cx, p.offer.as_ref(), icons),
        ],
    );
    // The Mac's `sidebarGround` is `surface.control`; no line on its right (`MainView.swift:173-175`).
    let open = fill_frame(column, Alignment::TOP_LEADING)
        .frame(Some(dsk::SIZE_SIDEBAR_WIDTH), None, Alignment::TOP_LEADING)
        .flex_frame(FlexFrame {
            max_h: Some(f32::INFINITY),
            align: Some(Alignment::TOP_LEADING),
            ..FlexFrame::default()
        })
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 0.0),
            Alignment::CENTER,
        );
    // Folded away with Ctrl+Shift+S (the Mac's Ctrl-Cmd-S): the sidebar leaves to the left (`.transition(.move(edge:
    // .leading))`), the visible part is its right edge while the shared width (`sidebar_width`) shrinks to 0.
    let shown = (dsk::SIZE_SIDEBAR_WIDTH - p.side.fold).clamp(0.0, dsk::SIZE_SIDEBAR_WIDTH);
    if shown >= dsk::SIZE_SIDEBAR_WIDTH {
        open
    } else if shown <= 0.0 {
        Node::fixed(0.0, 0.0)
    } else {
        fill_frame(
            open.frame(Some(shown), None, Alignment::TOP_TRAILING)
                .clipped(),
            Alignment::TOP_LEADING,
        )
        .frame(Some(shown), None, Alignment::TOP_LEADING)
    }
}

/// The cover of a bookmark row. Without a picture it shows the symbol of its kind (`NetworkImage(symbolText:)`: 22 pt, white).
fn bookmark_cover(
    icons: &Icons,
    hub: Option<&crate::hub::ImageHub>,
    b: &crate::desk::Bookmark,
) -> Node {
    let ground = Node::rect(color(color::SURFACE_CONTROL), 8.0).frame(
        Some(side::COVER_W),
        Some(side::COVER_H),
        Alignment::CENTER,
    );
    let Some(h) = hub else {
        return ground;
    };
    let slot = h.slot(
        b.image.as_ref(),
        side::COVER_W,
        side::COVER_H,
        Priority::Visible,
    );
    ground.overlay(
        remote_node(slot, side::COVER_W, side::COVER_H, 8.0, || {
            // `Item.coverSymbol`.
            let symbol = match b.kind.as_deref() {
                Some("Series" | "Season" | "Episode") => "television",
                _ => "film-strip",
            };
            icons.node(symbol, 22.0, true, color(color::TEXT_PRIMARY))
        }),
        Alignment::CENTER,
    )
}

/// The bookmarks under the sidebar rows (`SidebarBookmarks`, `PadChrome.swift:136-190`): the heading "Merkliste" with a
/// chevron opens the whole list, then the newest titles (12 at most) as 64 pt rows with a 36 x 54 cover, the title and
/// "Film · 2015"; an empty list says "Noch nichts gemerkt".
fn bookmarks(cx: &Cx, p: &Bar, icons: &Icons, hub: &crate::hub::HubSlot, fit: usize) -> Node {
    let hot = Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA);
    let heading = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![
            text(
                cx,
                swiftly_l10n::tr("Merkliste"),
                side::HEADING,
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Node::rest(),
            icons.node(
                "caret-right",
                side::CHEVRON,
                true,
                color(color::TEXT_TERTIARY),
            ),
        ],
    )
    .padding(EdgeInsets::symmetric(side::BOOKMARK_SIDE, 0.0))
    .frame(None, Some(44.0), Alignment::LEADING);
    // The heading has no selected fill of its own: `SidebarBookmarks` gives it `SwiftlyTabRowStyle(hover: true)` and nothing else
    // (reference is now Catalyst build 61: the open Merkliste page shows 40 = the hover fill on 26, not the selected 44).
    let heading =
        fill_frame(heading, Alignment::LEADING).frame(None, Some(44.0), Alignment::LEADING);
    let heading = heading
        .hover_surface(hot, swiftly_ui::feel::SIDEBAR_HOVER_RADIUS)
        .press_style(swiftly_ui::PressStyle::Side)
        .focusable(focus_id("go:watchlist"), None)
        .focus_ring(color(crate::look_glow::accent()), 8.0)
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Button,
            swiftly_l10n::tr("Merkliste"),
        ))
        .key("go:watchlist")
        .on_tap(Action::from("go:watchlist"))
        .padding(ins(side::HEADING_TOP, 0.0, 0.0, 0.0));
    let mut kids = vec![heading];
    if p.side.bookmarks.is_empty() && p.side.loaded {
        kids.push(
            text(
                cx,
                swiftly_l10n::tr("Noch nichts gemerkt"),
                // `.font(.app(size: 13, weight: .regular))` without `.tracking`: the line is 110 pt wide on Catalyst build 61.
                swiftly_design::TextStyle {
                    weight: 400,
                    tracking: 0.0,
                    ..side::HEADING
                },
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            // The line keeps its own width (110 pt): a limited text has a tiny minimum and read "Noch nichts\u{2026}".
            .fixed_size(true, false)
            .padding(ins(4.0, side::BOOKMARK_SIDE, 0.0, side::BOOKMARK_SIDE)),
        );
    }
    let hub_ref = hub.borrow().clone();
    let rows: Vec<Node> = p
        .side
        .bookmarks
        .iter()
        .take(crate::desk::BOOKMARKS_SHOWN.min(fit))
        .enumerate()
        .map(|(i, b)| {
            let cover = bookmark_cover(icons, hub_ref.as_deref(), b);
            let lines = Node::vstack(
                Align::Start,
                Some(2.0),
                vec![
                    text(
                        cx,
                        &b.title,
                        side::BOOKMARK_TITLE,
                        color::TEXT_PRIMARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                    text(
                        cx,
                        &b.line,
                        side::BOOKMARK_LINE,
                        color::TEXT_TERTIARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                ],
            )
            .layout_priority(1.0);
            let content = Node::hstack(
                Align::Center,
                Some(side::GAP),
                vec![cover, lines, Node::spacer()],
            )
            .padding(EdgeInsets::symmetric(side::BOOKMARK_SIDE, 0.0))
            .frame(None, Some(side::BOOKMARK_ROW), Alignment::LEADING);
            let action = format!("go:bm:{i}");
            // `SwiftlyLibraryRow(marked:)`: the open bookmark's row carries the chosen tab row's fill.
            let is_marked = !p.downloads && p.side.mark.as_deref() == Some(b.id.as_str());
            let mut row = fill_frame(content, Alignment::LEADING).frame(
                None,
                Some(side::BOOKMARK_ROW),
                Alignment::LEADING,
            );
            if is_marked {
                row = row.background(
                    Node::rect(color(color::SURFACE_SELECTED), 8.0),
                    Alignment::CENTER,
                );
            }
            row.hover_surface(hot, swiftly_ui::feel::SIDEBAR_HOVER_RADIUS)
                .press_style(swiftly_ui::PressStyle::Side)
                .focusable(focus_id(action.as_str()), None)
                .focus_ring(color(crate::look_glow::accent()), 8.0)
                .a11y(
                    swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, &b.title)
                        .with_value(&b.line)
                        .with_selected(is_marked),
                )
                .tooltip(&b.title)
                .key(action.as_str())
                .on_tap(Action::from(action.as_str()))
        })
        .collect();
    kids.push(Node::vstack(Align::Start, Some(0.0), rows));
    fill_frame(
        Node::vstack(Align::Start, Some(0.0), kids),
        Alignment::TOP_LEADING,
    )
    .padding(EdgeInsets::symmetric(side::BOOKMARK_SIDE, 0.0))
}

/// The filled glyph of an offer (`OfferingBadge.headerSymbol`).
fn offer_glyph(symbol: &str) -> &'static str {
    match symbol {
        "laptop" => "monitor.fill",
        "device-mobile" => "device-mobile.fill",
        "device-tablet" => "device-tablet.fill",
        "television" | "monitor-play" => "television-simple.fill",
        _ => "users.fill",
    }
}

/// What plays elsewhere or a group offers, at the foot of the sidebar (`OfferingBadge(bottom: 12)`): the filled glyph, 22 in
/// the accent, in a slot of 44 at the sidebar's leading edge, from two entries with a counter at its top corner (2 in, 4
/// down). A click reports `go:offer`. Empty when nothing is on offer.
fn offer_row(cx: &Cx, offer: Option<&crate::desk::Offer>, icons: &Icons) -> Node {
    let Some(o) = offer else {
        return Node::fixed(0.0, 0.0);
    };
    let accent = color(crate::look_glow::accent());
    let mut slot = icons
        .node(offer_glyph(&o.symbol), 22.0, false, accent)
        .frame(Some(44.0), Some(44.0), Alignment::CENTER);
    if o.count > 1 {
        // `SwiftlyBadge(.counter)`: `labelIndex`, 4 and 2 inside, at least 16.
        let counter = tabular_text(
            cx,
            &o.count.to_string(),
            swiftly_design::TextStyle {
                size: 11.0,
                weight: 600,
                tracking: 0.1,
                uppercase: false,
            },
            color::TEXT_ON_ACCENT,
            Some(1),
            swiftly_text::Align::Center,
        )
        .padding(EdgeInsets::symmetric(4.0, 2.0))
        .flex_frame(FlexFrame {
            min_w: Some(16.0),
            min_h: Some(16.0),
            align: Some(Alignment::CENTER),
            ..FlexFrame::default()
        })
        .background(Node::rect(accent, 999.0), Alignment::CENTER)
        .key("offer-count")
        .offset(-2.0, 4.0, swiftly_ui::Motion::Instant);
        slot = slot.overlay(counter, Alignment::TOP_TRAILING);
    }
    slot.press_style(swiftly_ui::PressStyle::Button)
        .a11y(
            swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, &o.title)
                .with_value(&o.under),
        )
        .key("go:offer")
        .on_tap(Action::from("go:offer"))
        .padding(ins(0.0, 0.0, 12.0, 0.0))
}

/// One tab of the tv bar (`TabStyle`): 30 semibold, 28 side padding, 68 high; resting `fontQuiet`, open `font` with a 4 high
/// accent line (left/right 28, bottom 2), focused a white capsule with `reason` text.
fn tv_tab(cx: &Cx, i: usize, name: &str, selected: bool) -> Node {
    let rest = if selected {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_SECONDARY
    };
    let mut label = Node::text(
        cx,
        name,
        &TextStyle::from(tv::text::BUTTON),
        color(rest),
        Some(1),
        swiftly_text::Align::Center,
    );
    label.paint = label
        .paint
        .into_iter()
        .map(|p| match p {
            Paint::Text {
                text,
                style,
                lines,
                align,
                ..
            } => Paint::FocusText {
                text,
                style,
                rest: color(rest),
                focused: color(color::SURFACE_BASE),
                lines,
                align,
            },
            other => other,
        })
        .collect();
    let mut n = label
        .padding(EdgeInsets::symmetric(tv::TAB_PADDING, 0.0))
        .frame(None, Some(tv::TAB_HEIGHT), Alignment::CENTER)
        .background(
            Node::rect(Color::new(1.0, 1.0, 1.0, 0.0), 999.0).paint(Paint::FocusFill {
                color: Color::WHITE,
                radius: 999.0,
            }),
            Alignment::CENTER,
        );
    if selected {
        let line = Node::rect(color(crate::look_glow::accent()), 999.0)
            .frame(None, Some(4.0), Alignment::BOTTOM)
            .padding(ins(0.0, tv::TAB_PADDING, 2.0, tv::TAB_PADDING));
        n = n.overlay(fill_frame(line, Alignment::BOTTOM), Alignment::BOTTOM);
    }
    let key = format!("tab:{i}");
    let mut n = n
        .key(key.as_str())
        .on_tap(Action::from(key.as_str()))
        .focusable(focus_id(key.as_str()), Some(FocusLook::tile(999.0)));
    if selected {
        n = n.default_focus();
    }
    n
}

/// The tv `HeaderBar`: 80 side edge, 60 from the top, 68 high; the tabs 8 apart, the profile circle (60) on the right.
/// Not drawn: the wordmark, the supporter heart, the takeover badge.
pub(crate) fn header_bar(cx: &Cx, p: &Bar, initial: &str) -> Node {
    let mut tabs: Vec<Node> = TABS
        .iter()
        .enumerate()
        .map(|(i, name)| tv_tab(cx, i, swiftly_l10n::tr(name), i == p.tab))
        .collect();
    tabs.push(Node::rest());
    let face = text(
        cx,
        initial,
        tv::text::BUTTON,
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(Some(60.0), Some(60.0), Alignment::CENTER)
    .background(
        Node::rect(color(color::SURFACE_CONTROL), 30.0),
        Alignment::CENTER,
    )
    .key("profile")
    .on_tap(Action::from("profile"))
    .focusable(
        focus_id("profile"),
        Some(FocusLook::tile(30.0).scaled(tuning::FOCUS_SCALE_SMALL)),
    );
    tabs.push(face);
    Node::hstack(Align::Center, Some(8.0), tabs)
        .padding(ins(60.0, TV_EDGE, 0.0, TV_EDGE))
        .frame(None, Some(60.0 + tv::TAB_HEIGHT), Alignment::TOP_LEADING)
}

/// The activity spinner of a pull to refresh (`UIRefreshControl`): 12 spokes, `pulled` of them shown while the finger
/// pulls, all of them with a bright head that turns while a reload runs.
fn spinner(icons: &Icons, p: &Parts) -> Node {
    let size = 20.0;
    let mut spokes = Vec::new();
    for k in 0..SPOKES {
        let alpha = match p.spin {
            Some(head) => {
                let behind = (usize::from(head) + SPOKES - k) % SPOKES;
                1.0 - behind as f32 / SPOKES as f32 * 0.85
            }
            None if k < usize::from(p.pulled) => 0.85,
            None => continue,
        };
        spokes.push(icons.spoke(k, size, rgba(color::TEXT_SECONDARY, alpha)));
    }
    // Always a node of the same shape, so the tree (and the scroll state under it) does not change when it comes and goes.
    Node::zstack(Alignment::CENTER, spokes).frame(Some(size), Some(size), Alignment::CENTER)
}

// ---- tv hero -------------------------------------------------------------------------------------------------------

/// The tvOS `heroZone`: the focused title's backdrop on the trailing side fading into the ground, and its name,
/// second line and the time left at the leading edge (`HeaderInfo`). Not drawn: the description (not in `HomeVm`
/// tiles), the 250 ms image switch delay and the radial `HeaderShadow` spot.
fn hero(cx: &Cx, m: &Metrics, ctx: &Ctx, tile: Option<&Tile>) -> Node {
    let ground = color::SURFACE_BASE;
    let clear = rgba(ground, 0.0);
    let backdrop_w = 1280.0;
    let hub = ctx.hub.borrow().clone();
    let image = if let Some(hub) = hub {
        // Without a picture the backdrop is empty (the page ground), not demo art.
        let img = tile.and_then(|t| t.image.as_ref());
        remote_node(
            hub.slot(img, backdrop_w, tv::HERO_HEIGHT, Priority::Visible),
            backdrop_w,
            tv::HERO_HEIGHT,
            0.0,
            || Node::fixed(backdrop_w, tv::HERO_HEIGHT),
        )
    } else {
        match tile.and_then(|t| ctx.art.pick(true, &t.id)) {
            Some(id) => Node::image(id, backdrop_w, tv::HERO_HEIGHT, 0.0),
            None => Node::fixed(backdrop_w, tv::HERO_HEIGHT),
        }
    };
    let side = Node::rect(clear, 0.0)
        .paint(Paint::Linear {
            gradient: LinearGradient {
                start: color(ground),
                end: clear,
                from: [0.0, 0.5],
                to: [0.45, 0.5],
            },
            radius: 0.0,
        })
        .frame(Some(backdrop_w), Some(tv::HERO_HEIGHT), Alignment::CENTER);
    let foot = Node::rect(clear, 0.0)
        .paint(Paint::Linear {
            gradient: LinearGradient {
                start: clear,
                end: color(ground),
                from: [0.5, 0.55],
                to: [0.5, 1.0],
            },
            radius: 0.0,
        })
        .frame(Some(backdrop_w), Some(tv::HERO_HEIGHT), Alignment::CENTER);
    let backdrop = image
        .overlay(side, Alignment::TOP_LEADING)
        .overlay(foot, Alignment::TOP_LEADING);
    let mut info = Vec::new();
    if let Some(t) = tile {
        info.push(text(
            cx,
            &t.title,
            tv::text::PLAYER_TITLE,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ));
        if t.facts.kind.as_deref() == Some("Episode") {
            info.push(
                text(
                    cx,
                    &t.facts.name,
                    swiftly_design::TextStyle {
                        size: 30.0,
                        weight: 600,
                        ..tv::text::BODY
                    },
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .padding(ins(8.0, 0.0, 0.0, 0.0)),
            );
        }
        if let Some(line) = t.remaining.as_ref().or(t.subtitle.as_ref()) {
            info.push(
                text(
                    cx,
                    line,
                    tv::text::BODY,
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .padding(ins(tv::DETAILS_PADDING, 0.0, 0.0, 0.0)),
            );
        }
    }
    let info = Node::vstack(Align::Start, Some(0.0), info)
        .frame(Some(900.0), None, Alignment::TOP_LEADING)
        .padding(ins(tv::CONTENT_TOP, m.edge, 0.0, 0.0));
    let right = Node::hstack(Align::Start, Some(0.0), vec![Node::spacer(), backdrop]).frame(
        None,
        Some(tv::HERO_HEIGHT),
        Alignment::TOP_LEADING,
    );
    fill_frame(right, Alignment::TOP_LEADING)
        .frame(None, Some(tv::HERO_HEIGHT), Alignment::TOP_LEADING)
        .overlay(info, Alignment::TOP_LEADING)
}

// ---- the page ------------------------------------------------------------------------------------------------------

fn content(cx: &Cx, env: &Env, form: Form, pad: bool, p: &Parts, ctx: &Ctx) -> Node {
    let m = metrics(form, pad);
    let heading = |s: &str| {
        text(
            cx,
            s,
            dsk::TEXT_TITLE_LARGE,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(0.0, m.edge, 0.0, m.edge))
    };
    if p.tab != 0 {
        // The other places are not built in this screen: only their heading.
        let column = Node::vstack(
            Align::Start,
            Some(0.0),
            vec![heading(swiftly_l10n::tr(TABS[p.tab.min(TABS.len() - 1)]))],
        )
        .padding(ins(dsk::SPACE_CONTENT_TOP, 0.0, 0.0, 0.0));
        return fill_frame(column, Alignment::TOP_LEADING);
    }
    let has_rails = !p.rails.rails.is_empty();
    let top = match form {
        Form::Touch => env.safe.top + 58.0 + 8.0,
        // `Theme.rootContentTop` = `contentTop` + `Spacing.xl` (`Style.swift:198`): the first row starts at 80.
        Form::Desktop => crate::desk::ROOT_TOP,
        Form::Tv => 0.0,
    };
    let bottom = match form {
        Form::Touch if pad => 24.0,
        Form::Touch => touch::STRIP_HEIGHT + env.safe.bottom + 12.0,
        Form::Desktop => 40.0,
        Form::Tv => 48.0,
    };
    // The server notice over stored rows stands in its own slot above the rows (always the first child of the same
    // column, so the rows keep their identity when it comes and goes) and carries the gap the rows' spacing gave it.
    let notice = |flow: NoticeFlow| -> Node {
        let page_w = env.size.w
            - if form == Form::Desktop {
                dsk::SIZE_SIDEBAR_WIDTH - p.side.fold
            } else {
                0.0
            };
        notice_slot(
            cx,
            &ctx.icons,
            &p.card.server_name(),
            flow,
            page_w,
            m.rails_spacing,
            env.reduce_motion,
            form == Form::Desktop,
        )
    };
    // The Mac's order above the rows (`HomeView.swift:182-199`), no big heading ("No heading", the top row's search field
    // and picture stand above Start): the server notice, the genre chips, then the rows, each 40 apart
    // (the notice slot carries that gap itself).
    let with_heading = |rails: Vec<Node>, flow: NoticeFlow| -> Node {
        let mut kids = vec![notice(flow)];
        if form == Form::Desktop && !p.chips.is_empty() {
            // The chips on their 42 frame, then the 40 of the rail spacing.
            kids.push(
                chips_row(cx, &m, &ctx.icons, &p.chips, &p.rail_hover).padding(ins(
                    0.0,
                    0.0,
                    m.rails_spacing,
                    0.0,
                )),
            );
        }
        kids.push(Node::vstack(Align::Start, Some(m.rails_spacing), rails));
        Node::vstack(Align::Start, Some(0.0), kids)
    };
    // A page that has nothing to show but a state: the Mac's `SwiftlyStatusPage` stands between two spacers, in the middle
    // of the whole page (`HomeView.stageA`).
    let state_page =
        |asset: &str, title: &str, body: &str, button: &str, busy: bool, quiet: bool| {
            if form == Form::Desktop {
                fill_frame(
                    status_column(
                        cx, &ctx.icons, asset, title, body, button, busy, false, quiet,
                    ),
                    Alignment::CENTER,
                )
            } else {
                empty_state_with(cx, &ctx.icons, asset, title, body, button, busy)
            }
        };
    if !has_rails {
        return match p.status.status {
            Status::Loading if p.waiting.is_some() => {
                let server = p.card.server_name();
                let failure = p.waiting.unwrap_or(swiftly_vm::LoadFailure::Offline);
                let (title, body) = failure.copy_at(&server, p.card.server_address());
                state_page(
                    "hard-drive-x",
                    title,
                    &body,
                    // While it tries again the Mac's page offers no button; its mark breathes (`Trouble.buttons(loads:)`).
                    if form == Form::Desktop {
                        ""
                    } else {
                        swiftly_l10n::tr("Moment…")
                    },
                    true,
                    true,
                )
            }
            Status::Loading => {
                // Behind the launch picker the shapes wait and come in like the rows they stand for (`RailsPlaceholder`).
                let held = |row: Node, i: usize| {
                    if !p.launch {
                        return row;
                    }
                    let id = format!("placeholder.{i}");
                    stagger_row(row, i, &id, 0, p.rails_out, true)
                };
                let column = with_heading(
                    vec![
                        held(rails_placeholder(&m, form, true), 0),
                        held(rails_placeholder(&m, form, false), 1),
                    ],
                    NoticeFlow::Gone,
                )
                .padding(ins(
                    match form {
                        Form::Tv => tv::CONTENT_TOP + 40.0,
                        // The shapes stand where the rows will (`HomeView.content`: they lead the same stack).
                        Form::Desktop | Form::Touch => top,
                    },
                    0.0,
                    0.0,
                    0.0,
                ));
                fill_frame(column, Alignment::TOP_LEADING).reveal_as("home.loading")
            }
            Status::Offline => {
                // The words follow the failure and name the account's server (`Trouble.copy(server:)`).
                let server = p.card.server_name();
                let (title, body) = p.failure.copy_at(&server, p.card.server_address());
                if form == Form::Desktop {
                    state_page(
                        // `Trouble.symbol` ("wifi.exclamationmark") of `SwiftlyStatusPage.serverDived`, Catalyst `catalyst-filme-offline.png`.
                        "wifi-slash",
                        title,
                        &body,
                        swiftly_l10n::tr("Erneut versuchen"),
                        false,
                        true,
                    )
                } else {
                    empty_state(
                        cx,
                        &ctx.icons,
                        "hard-drive-x",
                        title,
                        &body,
                        swiftly_l10n::tr("Erneut versuchen"),
                    )
                }
            }
            Status::Ready | Status::SignedOut => {
                if form == Form::Desktop {
                    // The quiet way to ask again stands under the words (`HomeView.notPresent`).
                    fill_frame(
                        status_page_mac(
                            cx,
                            &ctx.icons,
                            "tray",
                            swiftly_l10n::tr("Hier ist noch nichts"),
                            swiftly_l10n::tr(
                                "Sobald auf deinem Server etwas liegt, taucht es hier auf.",
                            ),
                            swiftly_l10n::tr("Aktualisieren"),
                            true,
                            false,
                            RETRY,
                        ),
                        Alignment::CENTER,
                    )
                } else {
                    empty_state(
                        cx,
                        &ctx.icons,
                        "tray",
                        swiftly_l10n::tr("Hier ist noch nichts"),
                        swiftly_l10n::tr("Sobald der Server Titel hat, stehen sie hier."),
                        "",
                    )
                }
            }
        };
    }
    let mut rails: Vec<Node> = (0..p.rails.rails.len())
        .map(|i| {
            let id = &p.rails.rails[i].id;
            let row = stagger_row(
                rail_node(
                    cx,
                    &m,
                    form,
                    pad,
                    ctx,
                    &p.rails,
                    i,
                    &p.rail_hover,
                    p.rails_out && !p.launch,
                ),
                i,
                id,
                p.stagger,
                p.rails_out,
                p.launch,
            );
            start_row(row, id)
        })
        .collect();
    // The core's Seerr sections stand in the Home row order like any other row (Settings > Darstellung > Startseite):
    // "Anfrage ist da" (a stack when several arrivals) and "Meine Anfragen". Each is drawn at the index the core names
    // (`HomeVm::seerr_places`); one with nothing to say is not a node at all.
    let mut drawn_at: Vec<usize> = Vec::new();
    // Catalyst build 61 (`catalyst-start-offline.png`): with the server notice up there is no Seerr block (no "Wartet auf dich"
    // line over rows the server could not confirm); it comes back with the server.
    if let Some(info) = p
        .seerr
        .as_ref()
        .filter(|_| !matches!(p.notice, NoticeFlow::Open(_)))
    {
        let kit = crate::detail_screen::Kit {
            cx,
            env,
            lk: crate::detail_screen::look(env),
            art: &ctx.seerr_art,
            icons: &ctx.icons,
            hold_mood: false,
        };
        let page_w = env.size.w
            - if form == Form::Desktop {
                dsk::SIZE_SIDEBAR_WIDTH - p.side.fold
            } else {
                0.0
            };
        // On the iPad layout the arrival card ends with the second "Weiterschauen" tile (`SeerrHomeBlock.arrivalWidth`).
        let page_w = if form == Form::Desktop {
            page_w.min(2.0 * m.landscape.w + m.tile_spacing + 2.0 * m.edge)
        } else {
            page_w
        };
        let mut put = 0;
        for (section, at) in &p.seerr_places {
            let part = match section {
                swiftly_library::SeerrSection::Arrival => {
                    crate::pages_screen::seerr_views::HomePart::Arrival
                }
                swiftly_library::SeerrSection::Requests => {
                    crate::pages_screen::seerr_views::HomePart::Requests
                }
            };
            if let Some(block) = crate::pages_screen::seerr_views::home_block(
                &kit,
                info,
                page_w,
                part,
                form == Form::Tv,
                form == Form::Desktop,
            ) {
                let name = match section {
                    swiftly_library::SeerrSection::Arrival => "seerr.arrival",
                    swiftly_library::SeerrSection::Requests => "seerr.requests",
                };
                rails.insert((*at + put).min(rails.len()), start_row(block, name));
                put += 1;
                drawn_at.push(*at);
            }
        }
    }
    // "Läuft gerade" is a row of the combined order (`live:now`, Catalyst `HomeView.orderedRows`): the core puts it behind
    // "Weiterschauen" and "Nächste Folge" (`StartOrder::after_watching`) and behind a "Meine Anfragen" that stands there;
    // it is drawn whenever the core has channels on air or a last channel.
    if form == Form::Desktop && !p.live.is_empty() {
        let ids: Vec<String> = p.rails.rails.iter().map(|r| r.id.clone()).collect();
        let behind = swiftly_library::StartOrder::after_watching(&ids);
        let before = drawn_at.iter().filter(|at| **at <= behind).count();
        let at = (behind + before).min(rails.len());
        let row = live_rail(cx, &m, &ctx.icons, &ctx.hub, &p.live, &p.rail_hover);
        rails.insert(at, start_row(row, LIVE_RAIL));
    }
    // The rare support hint stands under "Weiterschauen"; without that row it is the first thing (`HomeView.hintRail`).
    #[cfg(feature = "share")]
    if let (Some(ask), true) = (p.ask, form == Form::Desktop) {
        let under = p
            .rails
            .rails
            .iter()
            .position(|r| r.kind == RailKind::ContinueWatching);
        let at = under.map_or(0, |i| {
            i + 1 + drawn_at.iter().filter(|at| **at <= i).count()
        });
        let page_w = env.size.w - (dsk::SIZE_SIDEBAR_WIDTH - p.side.fold) - 2.0 * m.edge;
        let card = crate::share_fan::hint(
            cx,
            &ctx.icons,
            page_w >= ASK_WIDE,
            ask.dealt || env.reduce_motion,
            ask.open && !env.reduce_motion,
        );
        rails.insert(
            at.min(rails.len()),
            start_row(card.padding(ins(0.0, m.edge, 0.0, m.edge)), "support"),
        );
    }
    let column = if form == Form::Tv {
        let focused = p.focus.and_then(|f| {
            p.rails.rails.iter().find_map(|r| {
                r.tiles
                    .iter()
                    .enumerate()
                    .find(|(i, _)| focus_id(tile_key(&r.id, *i).as_str()).0 == f)
                    .map(|(_, t)| t)
            })
        });
        let first = p.rails.rails.first().and_then(|r| r.tiles.first());
        let stack = Node::vstack(Align::Start, Some(m.rails_spacing), rails)
            .padding(ins(0.0, 0.0, bottom, 0.0));
        Node::vstack(
            Align::Start,
            Some(0.0),
            vec![hero(cx, &m, ctx, focused.or(first)), stack],
        )
    } else {
        with_heading(rails, p.notice).padding(ins(top, 0.0, bottom, 0.0))
    };
    fill_frame(
        Node::scroll(Axis::Vertical, None, column).key("home-scroll"),
        Alignment::TOP_LEADING,
    )
    .reveal_as("home.content")
}

/// A row of Start under its own name: a row that comes fades in, an emptied one fades out, and the rows below it glide to
/// their new places (`withAnimation(Theme.reveal)` around the rows, `HomeView.swift`).
fn start_row(row: Node, name: &str) -> Node {
    Node::vstack(Align::Start, Some(0.0), vec![row]).listed(format!("start.row:{name}").as_str())
}

/// Row `index` of the rails around an account switch (`RailsEntrance`, `AccountTransition.swift:311-315`). Every row
/// stays one node whatever the state, so its rails keep their scroll position. At rest it is the plain row. `out` (the
/// tap on an account): the row leaves at once and unstaggered, 14 pt low, at 0.96 about its top edge and transparent, on
/// the catalogue's `AccountRowsOut` (`motion.quick`). A new `epoch` (the account changed) gives the row a new identity: it
/// comes in 14 pt low and at 0.96, rising on the `AccountRows` spring and fading in with `AccountRailsFade` (linear
/// 0.22), each row 0.08 s after the one above (the curves are the catalogue's with the lag as their delay). Appear and
/// exit differ per direction of the declared state, so the engine's one motion per node is enough. Under Reduce Motion
/// the engine keeps only a short fade. `epoch` 0 and not `out`: the plain row. `launch`: the rows wait behind the launch
/// picker (`out`, 12 pt low at their full size) and come in on its times (`LaunchTiming.rowMove`, `rowFade`, `rowDelay`).
fn stagger_row(row: Node, index: usize, id: &str, epoch: u32, out: bool, launch: bool) -> Node {
    use swiftly_accounts::AccountSwitchCurve;
    use swiftly_motion::catalogue::Id;
    let lag = if launch {
        crate::who_cover::row_delay(index)
    } else {
        index as f64 * AccountSwitchCurve::RAILS_SEASON
    };
    let curve = |id: Id| swiftly_ui::feel::of_delayed(id, lag);
    let (rise, mass) = if launch {
        (crate::who_cover::ROW_RISE, 1.0)
    } else {
        (
            AccountSwitchCurve::RAILS_OFFSET as f32,
            AccountSwitchCurve::RAILS_MASS as f32,
        )
    };
    let leave = swiftly_ui::feel::of(Id::AccountRowsOut);
    let (dy, scale, alpha) = if out {
        (rise, mass, 0.0)
    } else {
        (0.0, 1.0, 1.0)
    };
    let (rise_motion, fade_motion) = if out {
        (leave, leave)
    } else if launch {
        (curve(Id::LaunchRow), curve(Id::LaunchFade))
    } else {
        (curve(Id::AccountRows), curve(Id::AccountRailsFade))
    };
    let mut moved = row
        .offset(0.0, dy, rise_motion)
        .scaled(scale, rise_motion)
        .scale_about(0.5, 0.0);
    if epoch > 0 {
        moved = moved.appear_offset(0.0, rise).appear_from(mass, 1.0);
    }
    let mut outer = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![moved.key(format!("rail.stagger.{epoch}.{id}.move").as_str())],
    )
    .opacity(alpha, fade_motion);
    if epoch > 0 {
        outer = outer.appear_from(1.0, 0.0);
    }
    outer.key(format!("rail.stagger.{epoch}.{id}").as_str())
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Node {
    ctx.hub.begin_build();
    let form = Form::of(env.idiom);
    let pad = env.idiom == Idiom::Pad;
    let body = content(cx, env, form, pad, p, ctx);
    let page = match form {
        Form::Touch => fill_frame(body, Alignment::TOP_LEADING)
            .overlay(header(cx, env, &p.bar(), "Swiftly"), Alignment::TOP)
            .overlay(
                spinner(&ctx.icons, p).padding(ins(env.safe.top + 44.0, 0.0, 0.0, 0.0)),
                Alignment::TOP,
            )
            .overlay(tab_bar(cx, env, &p.bar(), &ctx.icons), Alignment::BOTTOM),
        Form::Desktop => {
            let strip = root_veil(p.header > 0, 0.0);
            let content_side = crate::look_glow::behind(
                fill_frame(body, Alignment::TOP_LEADING).overlay(strip, Alignment::TOP),
                p.glow,
                env.size.w - (dsk::SIZE_SIDEBAR_WIDTH - p.side.fold),
            );
            Node::hstack(
                Align::Start,
                Some(0.0),
                vec![
                    sidebar(cx, &p.bar(), &ctx.icons, &ctx.hub, env.size.h),
                    content_side,
                ],
            )
        }
        Form::Tv => fill_frame(body, Alignment::TOP_LEADING)
            .overlay(header_bar(cx, &p.bar(), "P"), Alignment::TOP),
    };
    let m = crate::browse::metrics(env);
    let mcx = |id: &str| {
        let cw =
            p.rails.rails.iter().any(|r| {
                r.kind == RailKind::ContinueWatching && r.tiles.iter().any(|t| t.id == id)
            });
        crate::tile_menu::rail_cx(cw, false)
    };
    let overlay = match &p.sheet {
        Sheet::None => None,
        Sheet::Menu(menu) => Some(crate::browse::sheet(
            cx,
            &ctx.icons,
            &m,
            menu.tile.as_ref().map_or("", |t| t.title.as_str()),
            &crate::tile_menu::rows_of(&menu.entries, &menu.cx, menu.tile.as_ref()),
            "pick.m.",
            false,
        )),
        Sheet::Devices(id) => Some(crate::browse::sheet(
            cx,
            &ctx.icons,
            &m,
            swiftly_l10n::tr("Abspielen auf \u{2026}"),
            &crate::tile_menu::device_rows(&mcx(id)),
            "pick.d.",
            false,
        )),
        Sheet::Load(_) => Some(crate::load_panel::load_sheet(cx, &ctx.icons, env, &p.load)),
    };
    let page = fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    );
    let page = crate::desk::over(page, p.menu.overlay(cx, env), Alignment::TOP_LEADING);
    crate::desk::over(page, overlay, Alignment::BOTTOM)
}

/// The genre a `genre:<name>` tap names, if the name is one of the chips.
fn a_genre(a: &Action, chips: &[String]) -> Option<String> {
    chips
        .iter()
        .find(|g| *a == Action::from(format!("genre:{g}").as_str()))
        .cloned()
}

/// The longest frames keep coming for a removal's answer (ms): the transport gives up after 20 s for the whole call
/// (15 s without data), so the answer or its error lands before. Only a core that never answers runs into this.
const ANSWER_WAIT_MS: f64 = 30_000.0;

/// How long frames keep coming after the answer landed (ms): the page's refresh that follows a "yes" starts a moment
/// later and shows what the server now says.
const ANSWER_SETTLE_MS: f64 = 1_000.0;

/// The longest the launch picker holds the rows back (`LaunchEntrance.begin`: `.seconds(10)`), in ms.
const HELD_AT_MOST_MS: f64 = 10_000.0;

/// The Home screen: a UI over a `HomeVm`.
pub struct HomeScreen {
    ui: Ui<Parts>,
    hub: HubSlot,
    vm: HomeVm<AppTransport>,
    asked: HashSet<String>,
    opened: Vec<String>,
    resumed: Vec<String>,
    /// Tiles the pointer rested on for 150 ms (the Mac's `TileWrapper` prefetch hint), in order.
    rested: Vec<String>,
    refreshes: u32,
    /// "Erneut versuchen" was pressed and the answer is not in yet: the words of the failure it was pressed on.
    retrying: Option<swiftly_vm::LoadFailure>,
    /// The server is away: the words the page keeps while it asks again by itself (see [`home_notice::silence`]).
    silence: Option<swiftly_vm::LoadFailure>,
    recovery: crate::library_screen::Recovery,
    away: crate::library_screen::Silence,
    auto_retries: u32,
    /// Someone looks at the page: its window is in front and nothing lies over it.
    front: bool,
    /// Since when the page has been `Loading` with nothing to show.
    loading_from: Option<f64>,
    /// A frame was drawn: `now` is the app's clock (0 before).
    drawn: bool,
    /// The server notice over stored rows: when it comes and goes (only at the top of the page).
    notice: NoticeFlow,
    tab: usize,
    now: f64,
    pulling: bool,
    sheet: Sheet,
    load: crate::load_panel::LoadSpec,
    requests: Vec<String>,
    menu: crate::desk::TileMenu,
    /// Where the last right click was (the device list opens there).
    menu_at: swiftly_layout::Point,
    /// The rail the pointer is over (desktop paging arrows).
    hovered_rail: Option<String>,
    /// The genre chips shown above the rails.
    chips: Vec<String>,
    /// The "Läuft gerade" cards (set by the suite from the core's channels) and the channel ids tapped, oldest first.
    shelf: Arc<Vec<crate::live_tv::ShelfCard>>,
    tuned: Vec<String>,
    /// The support hint: since when it stands there, and whether the pointer is on it.
    ask: Option<(f64, bool)>,
    ask_pressed: bool,
    /// Account switches whose rails stagger in (see `Parts::stagger`).
    stagger: u32,
    /// The old account's rows are leaving (see `Parts::rails_out`).
    rails_out: bool,
    /// See `Parts::launch`.
    launch: bool,
    /// The first frame (ms) that held the rows (see [`Self::hold_rows`]).
    held_since: Option<f64>,
    /// Genres whose chip was tapped, oldest first.
    genres: Vec<String>,
    /// Library rows whose heading link was tapped (their ids), oldest first.
    libraries: Vec<String>,
    /// A New-movies (false) or New-series (true) heading link was tapped; the suite hands the order to that library.
    jumped: Option<bool>,
    /// The newest hint of the core that was shown (`NoticePart::seq`), so one hint shows once.
    notice_seen: u64,
    /// The core answers a removal off the UI thread and raises a hint when the server refuses it, which nothing else
    /// would draw, and the loop sleeps between inputs: frames keep coming from the first frame that saw a removal
    /// waiting for its answer (this time, ms) until the answer landed and a frame showed it.
    answer_since: Option<f64>,
    /// Frames keep coming until then (ms): a moment after the answer landed.
    answer_due: f64,
    /// The core's Seerr screens behind the block above the rails; none without a Seerr session.
    desk: Option<crate::seerr_desk::Desk>,
    /// The count of Seerr answers the last drawn parts held.
    seerr_seen: u64,
    /// When the page started to wait for the first Seerr answer of a profile that remembers nothing (ms, `self.now`).
    seerr_wait_from: Option<f64>,
    /// The Seerr title that was tapped on the "Angefragt" rail, once.
    seerr_tapped: Option<swiftly_seerr::models::SeerrHit>,
    /// "Wartet auf dich" was tapped, once (the suite opens the administrator page).
    admin_tapped: bool,
}

impl HomeScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// A home screen for `env` over a scripted server in `scenario`.
    pub fn new(env: Env, cx: Cx, scenario: Scenario) -> HomeScreen {
        Self::over(env, cx, home_data::home_vm(scenario))
    }

    /// A home screen for `env` over a view model that is already built (tests hand in one over a server of their own).
    pub fn over(env: Env, cx: Cx, vm: HomeVm<AppTransport>) -> HomeScreen {
        let art = Rc::new(Art {
            posters: art::posters(&cx),
            landscapes: art::heroes(&cx),
        });
        let hub: HubSlot = Rc::new(RefCell::new(None));
        let mut seerr_art = crate::detail_screen::Art::new(&cx);
        seerr_art.hub = Rc::clone(&hub);
        let ctx = Ctx {
            hub: Rc::clone(&hub),
            art,
            seerr_art,
            icons: Icons::new(&cx, env.scale),
            vm: vm.clone(),
        };
        let parts = Parts {
            downloads: false,
            settings: false,
            card: crate::desk::Card::Demo,
            offer: None,
            mine: (true, true, 0),
            side: crate::desk::Side::default(),
            glow: (crate::look_glow::Glow::default(), 0),
            status: vm.status(),
            waiting: None,
            failure: swiftly_vm::LoadFailure::Offline,
            notice: NoticeFlow::Gone,
            rails: vm.rails(),
            tab: 0,
            header: 0,
            pulled: 0,
            spin: None,
            focus: None,
            sheet: Sheet::None,
            load: crate::load_panel::LoadSpec::demo(""),
            pictures: 0,
            menu: crate::desk::TileMenu::default(),
            rail_hover: None,
            chips: Vec::new(),
            live: Arc::new(Vec::new()),
            stagger: 0,
            rails_out: false,
            launch: false,
            seerr: None,
            seerr_places: Vec::new(),
            ask: None,
        };
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            parts,
            env,
            cx,
        );
        let mut s = HomeScreen {
            ui,
            hub,
            vm,
            asked: HashSet::new(),
            opened: Vec::new(),
            resumed: Vec::new(),
            rested: Vec::new(),
            refreshes: 0,
            retrying: None,
            silence: None,
            recovery: crate::library_screen::Recovery::default(),
            away: crate::library_screen::Silence::default(),
            auto_retries: 0,
            front: true,
            loading_from: None,
            drawn: false,
            tab: 0,
            now: 0.0,
            pulling: false,
            sheet: Sheet::None,
            load: crate::load_panel::LoadSpec::demo(""),
            requests: Vec::new(),
            menu: crate::desk::TileMenu::default(),
            menu_at: swiftly_layout::Point::new(0.0, 0.0),
            hovered_rail: None,
            chips: Vec::new(),
            shelf: Arc::new(Vec::new()),
            tuned: Vec::new(),
            ask: None,
            ask_pressed: false,
            stagger: 0,
            rails_out: false,
            launch: false,
            held_since: None,
            genres: Vec::new(),
            libraries: Vec::new(),
            jumped: None,
            notice_seen: 0,
            notice: NoticeFlow::Gone,
            answer_since: None,
            answer_due: 0.0,
            desk: None,
            seerr_seen: 0,
            seerr_wait_from: None,
            seerr_tapped: None,
            admin_tapped: false,
        };
        s.sync();
        s
    }

    /// The view model (tests send intents through it).
    pub fn vm(&self) -> &HomeVm<AppTransport> {
        &self.vm
    }

    /// Titles tapped so far (server ids).
    pub fn opened(&self) -> &[String] {
        &self.opened
    }

    /// The Continue-rail tiles tapped since the last call: the app plays them at once.
    pub fn take_resumed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.resumed)
    }

    /// The tiles the pointer rested on since the last call: the title pages behind them are fetched ahead.
    pub fn take_rested(&mut self) -> Vec<String> {
        std::mem::take(&mut self.rested)
    }

    /// How many reloads the user started (pull to refresh, retry).
    pub fn refreshes(&self) -> u32 {
        self.refreshes
    }

    /// The tab in front (0 = Start).
    pub fn tab(&self) -> usize {
        self.tab
    }

    /// Puts the bar back on a tab (the app switched pages and this page stays behind).
    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab;
    }

    /// A hint the core raised by itself (a removal the server refused) shows once in the strip at the bottom of the
    /// content, like the other screens' hints, and is dismissed in the core.
    fn show_notice(&mut self) {
        let notice = self.vm.notice();
        if let Some(text) = &notice.message
            && notice.seq != self.notice_seen
        {
            self.notice_seen = notice.seq;
            crate::desk::post_hint(text.clone());
            self.vm.send(HomeIntent::DismissNotice);
        }
    }

    /// A hint of the core that no frame has shown yet.
    fn notice_waiting(&self) -> bool {
        let notice = self.vm.notice();
        notice.message.is_some() && notice.seq != self.notice_seen
    }

    /// The core still owes the answer of a removal (and has not owed it for longer than any transport waits).
    fn answer_awaited(&self) -> bool {
        self.vm.removal_pending()
            && self
                .answer_since
                .is_none_or(|since| self.now < since + ANSWER_WAIT_MS)
    }

    /// Called at the end of a frame: notes when the wait for a removal's answer began and when it ended.
    fn note_answer(&mut self) {
        let pending = self.vm.removal_pending();
        match (pending, self.answer_since) {
            (true, None) => self.answer_since = Some(self.now),
            (false, Some(_)) => {
                self.answer_since = None;
                self.answer_due = self.now + ANSWER_SETTLE_MS;
            }
            _ => {}
        }
    }

    /// Whether someone looks at the page (the app knows): only then it asks a silent server again, and coming back starts the
    /// pauses over.
    pub fn set_front(&mut self, front: bool) {
        self.front = front;
        if !front {
            self.recovery = crate::library_screen::Recovery::default();
        }
    }

    /// How often the page asked a silent server by itself.
    pub fn auto_retries(&self) -> u32 {
        self.auto_retries
    }

    /// Asks a silent server again on the shared schedule (F-341): the media server's rows alone, Seerr has its own state.
    fn ask_again(&mut self) {
        use crate::library_screen::Answer;
        let status = self.vm.status().status;
        self.silence = home_notice::silence(
            self.silence,
            status,
            self.vm.failure(),
            self.retrying.is_some(),
        );
        let answer = if self.silence.is_some() {
            Answer::Offline
        } else if status == Status::Loading {
            Answer::Pending
        } else {
            Answer::Settled
        };
        // The answer that ends the silence also brings back the pictures that failed meanwhile (F-355).
        if self.away.ended(answer) {
            self.hub.server_back();
        }
        if !self.front {
            return;
        }
        if self.recovery.retry_due(answer, self.now) {
            self.auto_retries += 1;
            self.vm.send(HomeIntent::Load);
        }
    }

    fn sync(&mut self) {
        self.hub.frame(self.now);
        self.show_notice();
        self.ask_again();
        let rails = self.vm.rails();
        // A rail that is on screen gets its tile data in full (the Swift `onAppear` of a row).
        for r in &rails.rails {
            if r.tiles.len() < r.count as usize && self.asked.insert(r.id.clone()) {
                self.vm.send(HomeIntent::Visible { rail: r.id.clone() });
            }
        }
        let mut status = self.vm.status();
        let failure = self.silence.unwrap_or_else(|| self.vm.failure());
        if self.silence.is_some() && status.status == Status::Loading {
            // A try of the page's own is on its way: what stands stays until its answer is there.
            status = Arc::new(StatusPart {
                status: Status::Offline,
                preview: status.preview,
                refreshing: false,
                version: status.version,
            });
        }
        let offset = self.page_offset() as f32;
        let header = if self.ui.env().idiom == Idiom::Desktop {
            u8::from(root_veiled(offset, false))
        } else {
            ((offset / 30.0).clamp(0.0, 1.0) * 8.0).round() as u8
        };
        let pulled = if self.pulling && offset < 0.0 {
            ((-offset / PULL_TO_REFRESH).clamp(0.0, 1.0) * SPOKES as f32).round() as u8
        } else {
            0
        };
        let spin = (status.refreshing
            || status.status == Status::Loading && !self.vm.rails().rails.is_empty())
        .then(|| ((self.now / (1000.0 / SPOKES as f64)) as u64 % SPOKES as u64) as u8);
        let rail_hover = self.rail_hover_state();
        if let Some(d) = &self.desk {
            d.follow_switches();
            self.seerr_seen = d.changed();
        }
        let mut seerr = self.desk.as_ref().map(|d| d.lists().home());
        // The page is complete when it shows (the core's gate): a profile that remembers nothing waits for the first
        // Seerr answer up to the core's budget, with the loading placeholders; after it the page shows with the
        // reserve of the first guess.
        let mut holding = false;
        if let (Some(info), Some(d)) = (&seerr, &self.desk)
            && info.holds_page
            && d.waits_for_move()
        {
            // Only Seerr waits for the move to https, never the rows of the page.
            seerr = Some(d.lists().home_budget_over());
        } else if let (Some(info), Some(d)) = (&seerr, &self.desk)
            && info.holds_page
        {
            let from = *self.seerr_wait_from.get_or_insert(self.now);
            if self.now - from >= swiftly_vm::HOME_BUDGET_SECONDS * 1000.0 {
                seerr = Some(d.lists().home_budget_over());
            } else {
                holding = true;
            }
        } else {
            self.seerr_wait_from = None;
        }
        let seerr = seerr.filter(|i| i.state != swiftly_vm::SeerrHomeState::Hidden);
        let rails_have_genre = rails.rails.iter().any(|r| r.is_genre());
        let (status, rails) = if holding {
            (
                Arc::new(StatusPart {
                    status: Status::Loading,
                    preview: false,
                    refreshing: false,
                    version: status.version,
                }),
                Arc::new(RailsPart {
                    version: rails.version,
                    rails: Vec::new(),
                }),
            )
        } else {
            (status, rails)
        };
        if status.status != Status::Loading {
            self.retrying = None;
        }
        // Over stored rows a retry in flight also counts (the server notice's button waits).
        let waiting = waiting_trouble(
            status.status,
            !rails.rails.is_empty(),
            holding,
            self.retrying,
            &mut self.loading_from,
            self.now,
        )
        .or_else(|| {
            (status.status == Status::Loading && !rails.rails.is_empty())
                .then_some(self.retrying)
                .flatten()
        });
        // The notice over stored rows opens and closes in one eased move, and only while the page is at the top.
        let reduce = self.ui.env().reduce_motion;
        self.notice = self.notice.step(
            home_notice::wanted(status.status, !rails.rails.is_empty(), waiting, failure),
            offset < home_notice::AT_TOP,
            self.now,
            if reduce { 0.0 } else { notice_settle_ms() },
        );
        // The glow of the original look is the first picture's colour (`HomeView.glowImage`: the first tile that has a picture).
        let glow_tones = rails
            .rails
            .iter()
            .filter(|r| !r.is_genre())
            .find_map(|r| r.tiles.iter().find_map(|t| t.image.as_ref()))
            .and_then(|img| self.hub.borrow().as_ref().and_then(|h| h.tones(img)));
        if let Some(t) = glow_tones.as_deref() {
            crate::look_glow::set_start_tones(t);
        }
        self.ui.set_parts(Parts {
            downloads: crate::desk::downloads_front(),
            settings: crate::desk::settings_front(),
            card: crate::desk::card(),
            offer: crate::desk::offer(),
            mine: crate::desk::mine(),
            side: crate::desk::side(),
            glow: crate::look_glow::bar_state_with(offset as f64, glow_tones.as_deref()),
            waiting,
            failure,
            notice: self.notice,
            status,
            rails,
            tab: self.tab,
            header,
            pulled,
            spin,
            focus: self.ui.focused().map(|f| f.0),
            sheet: self.sheet.clone(),
            load: self.load.clone(),
            pictures: self.hub.stamp(),
            menu: self.menu.clone(),
            rail_hover,
            chips: if rails_have_genre {
                Vec::new()
            } else {
                self.chips.clone()
            },
            live: Arc::clone(&self.shelf),
            stagger: self.stagger,
            rails_out: self.rails_out,
            launch: self.launch,
            seerr_places: if seerr.is_some() {
                self.vm.seerr_places(match Form::of(self.ui.env().idiom) {
                    Form::Tv => swiftly_library::HomeForm::Tv,
                    Form::Desktop => swiftly_library::HomeForm::Desktop,
                    Form::Touch => swiftly_library::HomeForm::Handheld,
                })
            } else {
                Vec::new()
            },
            seerr,
            ask: self.ask.map(|(from, open)| Ask {
                dealt: self.now >= from + swiftly_ui::support::DEAL_WAIT_MS,
                open,
            }),
        });
    }

    /// Shows the support hint, or puts it away.
    pub fn set_ask(&mut self, on: bool, now: f64) {
        self.ask = on.then_some((now, false));
        self.sync();
    }

    /// Whether the hint stands on the page.
    pub fn asks(&self) -> bool {
        self.ask.is_some()
    }

    /// The hint was pressed: the support page opens (once).
    pub fn take_ask(&mut self) -> bool {
        std::mem::take(&mut self.ask_pressed)
    }

    /// Connects the Seerr block (the iPhone's `SeerrHomeFlow`): it reads at once and again whenever Start comes back.
    pub fn set_seerr(&mut self, desk: crate::seerr_desk::Desk) {
        desk.load_home();
        self.desk = Some(desk);
        self.sync();
    }

    /// Whether the Seerr block is connected.
    pub fn has_seerr(&self) -> bool {
        self.desk.is_some()
    }

    /// The account the block speaks for (tests).
    pub(crate) fn seerr_account(&self) -> Option<String> {
        self.desk.as_ref()?.account_key()
    }

    /// Seerr was disconnected: the block goes.
    pub fn clear_seerr(&mut self) {
        if self.desk.take().is_some() {
            self.sync();
        }
    }

    /// Reads the Seerr block again (Start came to the front, pull to refresh, a list change).
    pub fn reload_seerr(&self) {
        if let Some(d) = &self.desk {
            d.load_home();
        }
    }

    /// The Seerr title that was tapped on the "Angefragt" rail, once (the suite opens its page).
    pub fn take_seerr(&mut self) -> Option<swiftly_seerr::models::SeerrHit> {
        self.seerr_tapped.take()
    }

    /// "Wartet auf dich" was tapped, once (the suite opens "Verwaltung").
    pub fn take_admin_open(&mut self) -> bool {
        std::mem::take(&mut self.admin_tapped)
    }

    /// A tap on the Seerr block; `true` when it was one of its controls.
    fn seerr_tap(&mut self, a: &Action) -> bool {
        let Some(d) = self.desk.clone() else {
            return false;
        };
        let Some(tap) = SeerrTap::of(&d.lists().home(), &|k| *a == Action::from(k)) else {
            return false;
        };
        match tap {
            SeerrTap::Dismiss(id) => {
                d.dismiss_arrival(id);
                self.sync();
            }
            SeerrTap::Expand => {
                d.set_arrivals_expanded(true);
                self.sync();
            }
            SeerrTap::Collapse => {
                d.set_arrivals_expanded(false);
                self.sync();
            }
            SeerrTap::Play(item) => self.resumed.push(item),
            SeerrTap::Open(item) => self.opened.push(item),
            SeerrTap::Attention => self.admin_tapped = true,
            SeerrTap::Title(hit) => self.seerr_tapped = Some(hit),
        }
        true
    }

    /// The window-point frame of the control `key` (tests).
    #[doc(hidden)]
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// How much of the hover or selected surface of the control `key` shows (tests).
    #[doc(hidden)]
    pub fn highlight_of(&self, key: &str) -> f32 {
        self.ui.node_values(key).map_or(0.0, |v| v.highlight)
    }

    /// The tooltip the pointer's rest has earned at `now` (tests).
    #[doc(hidden)]
    pub fn visible_tooltip(&self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        self.ui.visible_tooltip(now)
    }

    /// The text of the tooltip the last click hid.
    pub fn dismissed_tooltip(&self) -> Option<String> {
        self.ui.dismissed_tooltip()
    }

    /// Keeps a tooltip hidden that a click on the screen before hid.
    pub fn inherit_dismissed_tooltip(&mut self, text: Option<String>) {
        self.ui.inherit_dismissed_tooltip(text);
    }

    /// Whether Start has its rails (the page the "Was ist neu" sheet waits for).
    pub fn loaded(&self) -> bool {
        !self.vm.rails().rails.is_empty()
    }

    fn reload(&mut self) {
        self.refreshes += 1;
        // The user's own reload shows that it waits.
        self.silence = None;
        self.vm.send(HomeIntent::Load);
        self.reload_seerr();
    }

    /// The tile of a title in any row, also one beyond the row's prepared window (the row draws those from the view
    /// model, so a menu on them must find them there too).
    pub fn tile_of(&self, id: &str) -> Option<Tile> {
        let rails = self.vm.rails();
        rails
            .rails
            .iter()
            .flat_map(|r| r.tiles.iter())
            .find(|t| t.id == id)
            .cloned()
            .or_else(|| {
                rails.rails.iter().find_map(|r| {
                    let at = r.ids.iter().position(|x| x == id)?;
                    self.vm.tiles(&r.id, at, 1).into_iter().next()
                })
            })
    }

    /// The title at place `at` of a row, also beyond the row's prepared window.
    fn tile_at(&self, rail: &Rail, at: usize) -> Option<Tile> {
        (rail.tiles.get(at).cloned()).or_else(|| self.vm.tiles(&rail.id, at, 1).into_iter().next())
    }

    /// The tile a menu action names: `menu:<id>` on a tile of any row, `cmenu:<id>` on one of the Continue Watching
    /// row, and whether it sits in that row. Tiles beyond the row's prepared window count too.
    fn tile_of_action(&self, a: &Action) -> Option<(Tile, bool)> {
        let rails = self.vm.rails();
        for r in &rails.rails {
            let cw = r.kind == RailKind::ContinueWatching;
            let key = |id: &str| {
                Action::from(format!("{}:{id}", if cw { "cmenu" } else { "menu" }).as_str())
            };
            if let Some(t) = r.tiles.iter().find(|t| *a == key(&t.row_key)) {
                return Some((t.clone(), cw));
            }
            if let Some(at) = r.ids.iter().position(|id| *a == key(id))
                && let Some(t) = self.vm.tiles(&r.id, at, 1).into_iter().next()
            {
                return Some((t, cw));
            }
        }
        None
    }

    /// Opens the touch sheet of title `id`: its entries are computed here, once (see [`MenuSheet`]).
    fn open_sheet(&mut self, id: &str, cw: bool) {
        let tile = self.tile_of(id);
        let favourite = tile
            .as_ref()
            .is_some_and(|t| t.badges.contains(&swiftly_vm::Badge::Favorite));
        let cx = crate::tile_menu::rail_cx(cw, favourite);
        let form = Form::of(self.ui.env().idiom);
        let entries = crate::tile_menu::entries(form, &cx, tile.as_ref());
        // One menu at a time: an open list at the pointer (the devices) would take the taps meant for the sheet.
        self.menu.close();
        self.sheet = Sheet::Menu(Box::new(MenuSheet {
            id: id.to_owned(),
            tile,
            cx,
            entries,
        }));
    }

    /// Carries out one entry of a tile menu (the touch sheet or the right-click popover) for title `id`.
    fn run_entry(
        &mut self,
        e: crate::tile_menu::Entry,
        id: &str,
        tile: Option<&Tile>,
        favourite: bool,
    ) {
        use crate::tile_menu::Entry;
        match e {
            // It plays at once, in every row; a series starts at its next episode (`live_play::episode_of_series`).
            Entry::Play => self.resumed.push(id.to_owned()),
            Entry::FromStart => crate::desk::request_play_from_start(id),
            Entry::Overview => self.opened.push(id.to_owned()),
            // Signed in: the suite reads the live title and opens the add sheet; the demo shows its panel.
            Entry::Load if crate::live::current().is_some() => {
                crate::desk::request_download(id);
            }
            Entry::Load => {
                self.load =
                    crate::load_panel::LoadSpec::demo(tile.map_or("", |t| t.title.as_str()));
                self.sheet = Sheet::Load(id.to_owned());
            }
            Entry::PlayOn if Form::of(self.ui.env().idiom) == Form::Desktop => {
                let devices = crate::tile_menu::rail_cx(false, false).host.play_on;
                self.menu.open_devices(id, &devices, self.menu_at, false);
            }
            Entry::PlayOn => self.sheet = Sheet::Devices(id.to_owned()),
            // The host carries these out (`TileRequest`, played back in the app). "Remember" says which way it was
            // labelled, so the write is what the row promised.
            Entry::Remember => {
                let flag = if favourite { "off" } else { "on" };
                self.requests.push(format!("Remember:{id}:{flag}"));
            }
            Entry::Watched | Entry::Unwatched | Entry::Together => {
                self.requests.push(format!("{e:?}:{id}"));
            }
            // The core takes the title out of the row at once and tells the server in the background.
            Entry::Remove => {
                self.vm.send(HomeIntent::RemoveFromContinue {
                    item_id: id.to_owned(),
                });
            }
            // Only the series page offers it.
            Entry::Unload => {}
        }
    }

    /// The press on a row of the open tile menu, devices list or download sheet.
    fn sheet_tap(&mut self, is: &dyn Fn(&str) -> bool) {
        match self.sheet.clone() {
            Sheet::None => {}
            Sheet::Menu(menu) => {
                if is("sheet.close") {
                    self.sheet = Sheet::None;
                }
                for (i, e) in menu.entries.iter().enumerate() {
                    if !is(&format!("pick.m.{i}")) {
                        continue;
                    }
                    self.sheet = Sheet::None;
                    self.run_entry(e.clone(), &menu.id, menu.tile.as_ref(), menu.cx.favourite);
                }
            }
            Sheet::Devices(id) => {
                if is("sheet.close") {
                    self.sheet = Sheet::None;
                }
                let targets = crate::tile_menu::rail_cx(false, false).host.play_on;
                for (i, (device, _)) in targets.iter().enumerate() {
                    if is(&format!("pick.d.{i}")) {
                        self.requests.push(format!("PlayOn:{id}:{device}"));
                        self.sheet = Sheet::None;
                    }
                }
            }
            Sheet::Load(_) => {
                if [
                    "load.go",
                    "load.queue",
                    "load.cell",
                    "load.clean",
                    "load.close",
                    "sheet.close",
                ]
                .iter()
                .any(|k| is(k))
                {
                    self.sheet = Sheet::None;
                }
            }
        }
    }

    /// The paging state of the rail the pointer is over: what the arrows may do (left past 4 pt, right before the end
    /// less 4 pt; none when everything fits).
    fn rail_hover_state(&mut self) -> Option<(String, bool, bool)> {
        let id = self.hovered_rail.clone()?;
        let (offset, max, _) = self.ui.scroll_of(format!("rail-row:{id}").as_str())?;
        Some((id, offset > 4.0, offset < max - 4.0))
    }

    /// The pointer moved over the window (no button held): hover, cursor, tooltips, rail arrows.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
        self.drain();
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.ui.pointer_leave(now);
        self.drain();
    }

    /// A wheel notch of `(dx, dy)` points at `(x, y)`.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        self.ui.wheel_scroll(x, y, dx, dy, now)
    }

    /// Home, End, Page up and down.
    pub fn scroll_key(&mut self, key: swiftly_ui::shortcuts::ScrollKey, now: f64) -> bool {
        self.ui.scroll_key(key, now)
    }

    /// The cursor under the pointer.
    pub fn cursor(&self) -> swiftly_ui::Cursor {
        self.ui.cursor()
    }

    /// A right click: opens the menu of the tile under the pointer as a popover at the pointer.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        if self.menu.is_open() {
            self.menu.close();
        }
        let hit = self.ui.secondary_click(x, y, now);
        self.drain();
        hit
    }

    /// The menu key and Shift+F10: the menu of the tile that has the keyboard focus, its first row highlighted. False when
    /// nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.menu.is_open() || !self.ui.secondary_at_focus(now) {
            return false;
        }
        self.drain();
        if !self.menu.is_open() {
            return false;
        }
        let _ = self.menu.key(swiftly_ui::popover::MenuKey::Down, now);
        true
    }

    /// The account changed: the rows of this account's rails come in one after the other (14 pt rise, fade, 0.08 s per
    /// row; see `stagger_row`). Call it when the new account's Home is built.
    pub fn begin_rail_stagger(&mut self) {
        self.stagger += 1;
        self.rails_out = false;
        self.launch = false;
    }

    /// The launch picker stands over the page: its rows are built and wait unseen (`LaunchEntrance.hold`) until
    /// [`Self::release_rows`] lets them in one after the other, or [`HELD_AT_MOST_MS`] have passed.
    pub fn hold_rows(&mut self) {
        self.held_since = None;
        self.rails_out = true;
        self.launch = true;
    }

    /// The rows held by [`Self::hold_rows`] come in; nothing when none are held.
    pub fn release_rows(&mut self) {
        if self.launch {
            self.rails_out = false;
        }
    }

    /// Whatever happens to the picker, the rows are never held for good.
    fn free_forgotten_rows(&mut self, now: f64) {
        if self.launch && self.rails_out {
            let since = *self.held_since.get_or_insert(now);
            if now - since >= HELD_AT_MOST_MS {
                self.release_rows();
            }
        }
    }

    /// The tap on an account: the rows of the old account leave at once, unstaggered (`AccountRowsOut`, `motion.quick`;
    /// see `stagger_row`). `begin_rail_stagger` brings the new account's rows in; `end_rail_out` brings these back
    /// when the account does not change after all.
    pub fn begin_rail_out(&mut self) {
        self.rails_out = true;
        self.launch = false;
    }

    /// The switch did not happen: the rows of the account that stays come back.
    pub fn end_rail_out(&mut self) {
        self.rails_out = false;
    }

    /// Sets the genre chips (the "genre chips" setting of the Start page).
    pub fn set_chips(&mut self, chips: Vec<String>) {
        self.chips = chips;
    }

    /// Sets the "Läuft gerade" cards (`MacLiveNowShelf`); empty takes the shelf away.
    pub fn set_live_shelf(&mut self, cards: Vec<crate::live_tv::ShelfCard>) {
        if *self.shelf != cards {
            self.shelf = Arc::new(cards);
        }
    }

    /// The channels whose "Läuft gerade" card was tapped since the last call.
    pub fn take_tuned(&mut self) -> Vec<String> {
        std::mem::take(&mut self.tuned)
    }

    /// The library rows whose "Alle" link was tapped since the last call.
    /// The library the last "Alle \u{203a}" of a new-additions row opened: `Some(true)` series, `Some(false)` movies.
    pub fn take_jump(&mut self) -> Option<bool> {
        self.jumped.take()
    }

    /// What a tap on the heading of a new-additions row does; the demo server has no such row.
    #[cfg(test)]
    pub(crate) fn tap_heading(&mut self, series: bool) {
        self.jumped = Some(series);
        self.tab = if series { 2 } else { 1 };
    }

    /// The library rows whose "Alle" link was tapped since the last call.
    pub fn take_libraries(&mut self) -> Vec<String> {
        std::mem::take(&mut self.libraries)
    }

    /// The genres whose chip was tapped since the last call.
    pub fn take_genres(&mut self) -> Vec<String> {
        std::mem::take(&mut self.genres)
    }

    /// Whether the right-click menu is open.
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// A key for the open menu (arrows, Return, Esc). False when none is open.
    pub fn menu_key(&mut self, key: swiftly_ui::popover::MenuKey, now: f64) -> bool {
        if !self.menu.is_open() {
            return false;
        }
        if let Some(pick) = self.menu.key(key, now) {
            self.picked(pick);
        }
        true
    }

    /// The shortcut of `entry` (Ctrl+D, Ctrl+Shift+G) while the right-click menu is open. False when it did nothing.
    pub fn menu_shortcut(&mut self, entry: &crate::tile_menu::Entry) -> bool {
        match self.menu.pick_entry(entry) {
            Some(pick) => {
                self.picked(pick);
                true
            }
            None => false,
        }
    }

    fn picked(&mut self, pick: crate::desk::Pick) {
        if let crate::desk::Pick::Row(id, i) = pick {
            // The entry the popover showed on that row (its list was computed when it opened), not a new list.
            if let Some(e) = self.menu.entry(i).cloned() {
                let tile = self.tile_of(&id);
                self.run_entry(e, &id, tile.as_ref(), self.menu.favourite());
            }
        } else if let crate::desk::Pick::Device(id, device) = pick {
            self.requests.push(format!("PlayOn:{id}:{device}"));
        }
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            match &ev {
                UiEvent::Secondary { action, x, y } => {
                    if let Some((t, cw)) = self.tile_of_action(action)
                        && crate::tile_menu::carries(Some(&t))
                    {
                        self.menu_at = swiftly_layout::Point::new(*x, *y);
                        let favourite = t.badges.contains(&swiftly_vm::Badge::Favorite);
                        self.menu.open(
                            &t,
                            &crate::tile_menu::rail_cx(cw, favourite),
                            self.menu_at,
                            false,
                        );
                    }
                    continue;
                }
                UiEvent::HoverChanged { action, entered } => {
                    if let Some((_, open)) = &mut self.ask
                        && *action == Action::from("ask.hover")
                    {
                        *open = *entered;
                    }
                    if *action == Action::from(format!("rail:{CHIPS_RAIL}").as_str()) {
                        if *entered {
                            self.hovered_rail = Some(CHIPS_RAIL.to_owned());
                        } else if self.hovered_rail.as_deref() == Some(CHIPS_RAIL) {
                            self.hovered_rail = None;
                        }
                    }
                    if *action == Action::from(format!("rail:{LIVE_RAIL}").as_str()) {
                        if *entered {
                            self.hovered_rail = Some(LIVE_RAIL.to_owned());
                        } else if self.hovered_rail.as_deref() == Some(LIVE_RAIL) {
                            self.hovered_rail = None;
                        }
                    }
                    for r in &self.vm.rails().rails {
                        if *action == Action::from(format!("rail:{}", r.id).as_str()) {
                            if *entered {
                                self.hovered_rail = Some(r.id.clone());
                            } else if self.hovered_rail.as_deref() == Some(r.id.as_str()) {
                                self.hovered_rail = None;
                            }
                        }
                    }
                    continue;
                }
                UiEvent::Tap(a) if self.seerr_tap(a) => continue,
                UiEvent::Tap(a) if *a == Action::from("ask.open") => {
                    self.ask_pressed = true;
                    continue;
                }
                UiEvent::Tap(a) if *a == Action::from("ask.close") => {
                    self.ask = None;
                    continue;
                }
                UiEvent::Tap(a) if self.menu.is_open() => {
                    if let Some(pick) = self.menu.tap(a) {
                        self.picked(pick);
                    }
                    continue;
                }
                UiEvent::Tap(a) => {
                    let now = self.now;
                    let mut page = None;
                    if let Some(card) = self
                        .shelf
                        .iter()
                        .find(|c| *a == Action::from(format!("livetune:{}", c.id).as_str()))
                    {
                        self.tuned.push(card.id.clone());
                        continue;
                    }
                    for dir in [-1.0_f64, 1.0] {
                        let key = format!("page.{}:{LIVE_RAIL}", if dir < 0.0 { 'l' } else { 'r' });
                        if *a == Action::from(key.as_str()) {
                            let m = metrics(Form::of(self.ui.env().idiom), false);
                            let step = 3.0 * (m.landscape.w + m.tile_spacing);
                            self.ui.scroll_key_by(
                                format!("rail-row:{LIVE_RAIL}").as_str(),
                                dir * f64::from(step),
                                now,
                            );
                        }
                    }
                    for dir in [-1.0_f64, 1.0] {
                        let key =
                            format!("page.{}:{CHIPS_RAIL}", if dir < 0.0 { 'l' } else { 'r' });
                        if *a == Action::from(key.as_str()) {
                            self.ui.scroll_key_by(
                                format!("rail-row:{CHIPS_RAIL}").as_str(),
                                dir * f64::from(CHIPS_STEP),
                                now,
                            );
                        }
                    }
                    for r in &self.vm.rails().rails {
                        if *a == Action::from(format!("page.l:{}", r.id).as_str()) {
                            page = Some((r.id.clone(), -1.0));
                        } else if *a == Action::from(format!("page.r:{}", r.id).as_str()) {
                            page = Some((r.id.clone(), 1.0));
                        } else if *a == Action::from(format!("all:{}", r.id).as_str()) {
                            // The heading link: the library of that kind, sorted by "Zuletzt" (the Mac's library jump).
                            if r.is_library() {
                                self.libraries
                                    .push(r.id.trim_start_matches("library:").to_owned());
                            } else {
                                // `AppModel.openLibrary(jump)`: the suite hands the row's order to that library.
                                let series =
                                    matches!(r.kind, RailKind::NewSeries | RailKind::NewAnime);
                                self.jumped = Some(series);
                                self.tab = if series { 2 } else { 1 };
                            }
                        }
                    }
                    if let Some(g) = a_genre(a, &self.chips) {
                        self.genres.push(g);
                        continue;
                    }
                    if let Some((id, dir)) = page {
                        // Three tiles per click (3 x (tile + 16)), `reveal` 0.28 s.
                        let m = metrics(Form::of(self.ui.env().idiom), false);
                        let landscape = self
                            .vm
                            .rails()
                            .rails
                            .iter()
                            .find(|r| r.id == id)
                            .and_then(|r| r.tiles.first())
                            .and_then(|t| t.image.as_ref())
                            .is_some_and(|i| i.kind == ImageKind::Backdrop);
                        let w = if landscape { m.landscape.w } else { m.poster.w };
                        self.ui.scroll_key_by(
                            format!("rail-row:{id}").as_str(),
                            dir * 3.0 * f64::from(w + m.tile_spacing),
                            now,
                        );
                        continue;
                    }
                }
                _ => {}
            }
            if let UiEvent::HoverRest(a) = &ev
                && let Some(t) = self
                    .vm
                    .rails()
                    .rails
                    .iter()
                    .flat_map(|r| r.tiles.iter())
                    .find(|t| *a == Action::from(format!("rest:{}", t.row_key).as_str()))
            {
                // The Mac's `TileWrapper`: after 150 ms of rest the title behind the tile is fetched ahead.
                self.rested.push(t.id.clone());
            }
            if let UiEvent::LongPress(a) = &ev
                && let Some((t, cw)) = self.tile_of_action(a)
                && crate::tile_menu::carries(Some(&t))
            {
                self.open_sheet(&t.id, cw);
            }
            if let UiEvent::Tap(action) = ev {
                crate::forms::note_tap(&action);
                if self.sheet != Sheet::None {
                    self.sheet_tap(&|s| action == Action::from(s));
                    continue;
                }
                if action == Action::from(RETRY) {
                    self.retrying = Some(self.vm.failure());
                    self.reload();
                }
                if action == Action::from(SWITCH) {
                    crate::desk::request_switch_server();
                }
                for i in 0..=TABS.len() {
                    if action == Action::from(format!("tab:{i}").as_str()) {
                        self.tab = i.min(TABS.len() - 1);
                    }
                }
                for r in &self.vm.rails().rails {
                    // Every title of the row takes the tap, also one beyond the row's prepared window: it is drawn too.
                    let at = r.ids.iter().position(|id| {
                        action == Action::from(format!("tile:{id}").as_str())
                            || action == Action::from(format!("resume:{id}").as_str())
                    });
                    let Some(t) = at.and_then(|at| self.tile_at(r, at)) else {
                        continue;
                    };
                    // The Mac's Continue rail resumes at once and a downloaded title plays its file; the detail page
                    // is the info/menu path only. Every other row opens the page, whatever else its title is in.
                    if crate::title_target::tap_in(r, &t)
                        == swiftly_rules::tile_target::TileTarget::Play
                    {
                        if action == Action::from(format!("resume:{}", t.id).as_str()) {
                            self.resumed.push(t.id);
                        }
                    } else if action == Action::from(format!("tile:{}", t.id).as_str()) {
                        self.opened.push(t.id);
                    }
                }
            }
        }
    }

    /// Whether a tile menu or the download sheet is open.
    pub fn sheet_open(&self) -> bool {
        self.sheet != Sheet::None || self.menu.is_open()
    }

    /// Opens the menu of a tile (tests, long press on the host).
    pub fn show_menu(&mut self, id: &str) {
        let cw =
            self.vm.rails().rails.iter().any(|r| {
                r.kind == RailKind::ContinueWatching && r.tiles.iter().any(|t| t.id == id)
            });
        self.open_sheet(id, cw);
    }

    /// The menu entries the host has to carry out (`"Watched:<id>"` ...), oldest first.
    pub fn take_requests(&mut self) -> Vec<String> {
        std::mem::take(&mut self.requests)
    }

    /// Every scroll offset in tree order: the page first, then the rows (tests, measuring).
    pub fn scroll_offsets(&self) -> Vec<f64> {
        self.ui.scroll_offsets()
    }

    /// The page offset: negative while the finger pulls the page down past its top.
    pub fn page_offset(&self) -> f64 {
        self.ui.scroll_of("home-scroll").map_or(0.0, |s| s.0)
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Arrow, Tab, Enter or Esc on the focus engine.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.menu.is_open() {
            if down {
                use swiftly_ui::popover::MenuKey as K;
                let k = match key {
                    swiftly_ui::NavKey::Arrow(swiftly_ui::Dir::Up) => Some(K::Up),
                    swiftly_ui::NavKey::Arrow(swiftly_ui::Dir::Down) => Some(K::Down),
                    swiftly_ui::NavKey::Enter => Some(K::Enter),
                    swiftly_ui::NavKey::Escape => Some(K::Escape),
                    _ => None,
                };
                if let Some(k) = k {
                    self.menu_key(k, now);
                }
            }
            return swiftly_ui::Outcome::None;
        }
        let out = self.ui.nav_key(key, down, now);
        self.drain();
        out
    }

    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.pulling = true;
        self.ui.touch_down(x, y, now);
        self.drain();
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_move(x, y, now);
        self.drain();
    }

    /// The finger lifts. On touch, a page pulled past [`PULL_TO_REFRESH`] starts a reload.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        let pulled = -self.page_offset() as f32 >= PULL_TO_REFRESH;
        self.pulling = false;
        self.ui.touch_up(x, y, now);
        if pulled && Form::of(self.ui.env().idiom) == Form::Touch {
            self.reload();
        }
        self.drain();
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.pulling = false;
        self.ui.touch_cancel(now);
        self.drain();
    }

    /// One frame at `now` ms: the vm's newest parts, then the UI. Returns the quads and whether another is wanted.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        if !std::mem::replace(&mut self.drawn, true) {
            // What was read before the first frame (`set_seerr`) started the stopwatches at 0, not at the app's time.
            self.loading_from = None;
            self.seerr_wait_from = None;
            self.recovery = crate::library_screen::Recovery::default();
        }
        self.free_forgotten_rows(now);
        self.hub.open();
        self.sync();
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        self.drain();
        self.note_answer();
        let wants = self.wants_frame();
        (list, wants)
    }

    /// An animation, a glide, a held touch or the spinner needs another frame, and so does the answer of a removal
    /// that is still on its way (or has landed but no frame showed it yet).
    pub fn wants_frame(&self) -> bool {
        self.ui.needs_frame()
            || self.vm.status().refreshing
            || self.hub.busy()
            || self.answer_awaited()
            || self.notice_waiting()
            || self.notice.closing()
            || self.now < self.answer_due
            || self
                .ask
                .is_some_and(|(from, _)| self.now < from + swiftly_ui::support::DEAL_WAIT_MS + 50.0)
            || self
                .desk
                .as_ref()
                .is_some_and(|d| d.busy() || d.changed() != self.seerr_seen)
    }

    /// The owner the picture hub knows this screen by (see `ImageHub::set_hidden`).
    pub(crate) fn hub_owner(&self) -> crate::hub::HubOwner {
        Rc::downgrade(&self.hub)
    }

    /// The services (atlas pages) the renderers read.
    pub fn with_images(self, hub: Rc<ImageHub>) -> Self {
        self.hub.attach(hub);
        self
    }

    /// Waits for every picture of the tiles on screen and applies it (headless goldens).
    pub fn settle_images(&mut self, now: f64) {
        self.hub.settle(now);
    }

    /// The services (atlas pages) the renderers read.
    pub fn cx(&self) -> &Cx {
        self.ui.cx()
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.ui.render(list, Color::BLACK)
    }

    /// Focused key on tv.
    pub fn focused(&self) -> Option<swiftly_ui::FocusId> {
        self.ui.focused()
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    #[test]
    fn titleless_and_pinned_roots_follow_the_catalyst_scroll_distances() {
        for (rows, start) in [(true, 20.), (false, 32.)] {
            assert!(!root_veiled(start, rows));
            assert!(!root_veiled(start + 1.9, rows));
            assert!(root_veiled(start + 2., rows));
        }
    }

    #[test]
    fn the_small_title_waits_for_the_head_picture_and_a_subpage_for_its_large_title() {
        // `DetailHeader`: 350 - 150 to begin with, whole 40 further down.
        assert_eq!(HeadBar::detail(200.0).title, 0);
        assert_eq!(HeadBar::detail(220.0).title, BAR_STEPS / 2);
        assert_eq!(HeadBar::detail(240.0).title, BAR_STEPS);
        assert_eq!(HeadBar::detail(200.0).veil, Veil::Share(0));
        // `SubpageHeader`: the veil at 2 pt, the title from 32 over 24.
        let sub = |offset| HeadBar::subpage(bar_strength(offset, BAR_SINCE, BAR_SPAN));
        assert_eq!((sub(1.9).veil, sub(1.9).title), (Veil::Timed(false), 0));
        assert_eq!((sub(2.0).veil, sub(2.0).title), (Veil::Timed(true), 0));
        assert_eq!(sub(44.0).title, BAR_STEPS / 2);
        assert_eq!(sub(56.0).title, BAR_STEPS);
        // `BlurHeader`: the veil with the finger, whole after 30.
        assert_eq!(HeadBar::grid(15.0).veil, Veil::Share(BAR_STEPS / 2));
        assert_eq!(HeadBar::grid(30.0).veil, Veil::Share(BAR_STEPS));
    }

    /// The veil's blur layers are the token's (`blur.bar-top`, `Tokens.generated.swift:469`, taken by every top veil on the Mac:
    /// `EdgeBlur.swift:1176-1189`): radius 32 / 2^(7-k), masks `(n-k-1.4)/n ..(n-k)/n`, five of eight built (>= 2 pt).
    #[test]
    fn the_veil_blur_layers_follow_the_bar_top_token() {
        let l = veil_blur_layers(1.0);
        assert_eq!(l.len(), 5);
        assert!((l[0].0 - 2.0).abs() < 1e-4 && (l[4].0 - 32.0).abs() < 1e-4);
        // Layer 7 (32 pt): mask gone at 12.5 % of 210 pt = 26.25 pt; layer 3: gone at 62.5 %, full up to 3.6/8.
        let (_, boxh, full, end) = l[4];
        assert!(full == 0.0 && (end * boxh - 26.25).abs() < 0.01 && boxh <= BACKDROP_HEIGHT);
        let (_, boxh, full, end) = l[0];
        assert!(
            (full * boxh - 3.6 / 8.0 * 210.0).abs() < 0.01 && (end * boxh - 131.25).abs() < 0.01
        );
        // The blur grows with the square of the strength; a faint veil builds no layer.
        assert!((veil_blur_layers(0.5)[4].0 - 8.0).abs() < 1e-4);
        assert!(veil_blur_layers(0.05).is_empty());
    }

    /// `SwiftlyEdgeBlur.topCut`: a lower bar cuts the veil's top off; what is left is the same veil, moved up.
    #[test]
    fn a_cut_veil_is_the_lower_part_of_the_whole_one() {
        let at = |stops: &[(f32, f32)], x: f32| {
            let i = stops.iter().position(|s| s.0 >= x).unwrap_or(1).max(1);
            let (a, b) = (stops[i - 1], stops[i]);
            a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
        };
        let (whole, cut) = (cut_stops(210.0, 0.0), cut_stops(210.0, 30.0));
        assert_eq!(cut[0].0, 0.0);
        assert!((cut.last().unwrap().0 - 1.0).abs() < 1e-5);
        for y in [31.0_f32, 80.0, 120.0, 170.0, 200.0] {
            let (a, b) = (at(&whole, y / 210.0), at(&cut, (y - 30.0) / 180.0));
            assert!((a - b).abs() < 1e-3, "{y}: {a} against {b}");
        }
        // The blur's masks end at the same place of the page's veil.
        for (a, b) in veil_layers_at_height(1.0, 210.0, 0.0)
            .iter()
            .rev()
            .zip(veil_layers_at_height(1.0, 210.0, 20.0).iter().rev())
        {
            assert!((a.3 * a.1 - 20.0 - b.3 * b.1).abs() < 0.01);
        }
    }

    /// Cost of the veil's software blur at 1180 x 210 (printed; a frame with glass is drawn by the software renderer).
    #[test]
    #[ignore = "measurement"]
    fn veil_blur_cost() {
        use swiftly_layout::Size;
        let env = Env::new(Size::new(1180.0, BACKDROP_HEIGHT), 1.0, Idiom::Desktop);
        let mut ui = Ui::new(
            move |_: &(), _: &Env, _: &Cx| {
                backdrop_at_height(1.0, BACKDROP_HEIGHT, 0.0)
                    .background(Node::rect(Color::rgb(0.5, 0.3, 0.3), 0.0), Alignment::TOP)
            },
            (),
            env,
            Cx::deterministic(),
        );
        let list = ui.frame(0.0);
        let t = std::time::Instant::now();
        for _ in 0..5 {
            let _ = ui.render(&list, Color::BLACK);
        }
        println!("veil render: {:?} per frame", t.elapsed() / 5);
    }

    /// The glow over a mid-grey picture at the Linux 4K scale of 1.5: every row must be the ramp's value at that row
    /// (within the noise of the dither), with no dark seam line where two bands meet inside a device pixel.
    #[test]
    fn the_glow_has_no_seam_lines_at_a_fractional_scale() {
        use swiftly_layout::Size;
        let env = Env::new(Size::new(300.0, BACKDROP_HEIGHT), 1.5, Idiom::Desktop);
        let ground = Color::rgb(0.6, 0.6, 0.6);
        let mut ui = Ui::new(
            move |_: &(), _: &Env, _: &Cx| {
                backdrop_at_height(1.0, BACKDROP_HEIGHT, 0.0)
                    .background(Node::rect(ground, 0.0), Alignment::TOP)
            },
            (),
            env,
            Cx::deterministic(),
        );
        let list = ui.frame(0.0);
        let img = ui.render(&list, Color::BLACK);
        let rows = (BACKDROP_HEIGHT * 1.5) as usize;
        let stops = backdrop_stops();
        let alpha_at = |t: f32| {
            let i = stops
                .windows(2)
                .position(|w| t >= w[0].0 && t <= w[1].0)
                .unwrap_or(stops.len() - 2);
            let (a, b) = (stops[i], stops[i + 1]);
            a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
        };
        let reason = color::SURFACE_BASE.r;
        let mut worst = 0.0_f32;
        for y in 0..rows {
            let a = alpha_at((y as f32 + 0.5) / rows as f32);
            let expect = (0.6 * (1.0 - a) + reason * a) * 255.0;
            let got = f32::from(img.pixel(150, y)[0]);
            worst = worst.max((got - expect).abs());
        }
        assert!(
            worst <= 3.0,
            "a row is {worst} levels off the ramp (seam lines)"
        );
    }

    #[test]
    fn the_glow_ramp_is_smooth_and_keeps_the_token_end_points() {
        let s = backdrop_stops();
        assert_eq!(s.len(), BACKDROP_PIECES + 1);
        assert!((s[0].1 - 0.98).abs() < 1e-4 && s.last().unwrap().1 == 0.0);
        // Never rises, never leaves 0..1.
        assert!(s.windows(2).all(|w| w[1].1 <= w[0].1 + 1e-6));
        // It passes every Mac sample point closely (the curve is the Mac's, only smoother).
        for (x, y) in BACKDROP_CURVE {
            let k = (x * BACKDROP_PIECES as f32).round() as usize;
            let near = (s[k].0 - x).abs() < 0.02 && (s[k].1 - y).abs() < 0.03;
            assert!(near, "sample ({x}, {y}) vs ({}, {})", s[k].0, s[k].1);
        }
        // Between the sample points it stays close to the Mac's straight pieces (at most 0.04 alpha, 10 of 255 levels).
        let lin = |x: f32| {
            let i = (0..BACKDROP_CURVE.len() - 1)
                .rev()
                .find(|&i| x >= BACKDROP_CURVE[i].0)
                .unwrap_or(0);
            let (a, b) = (BACKDROP_CURVE[i], BACKDROP_CURVE[i + 1]);
            a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
        };
        let dev = s
            .iter()
            .map(|(x, y)| (y - lin(*x)).abs())
            .fold(0.0_f32, f32::max);
        assert!(dev < 0.04, "deviation {dev}");
        // No corner: the slope changes by little between neighbouring pieces (the old ten-piece ramp jumped by 0.5 per
        // 1.0 of height at its corners; here the worst jump is under a third of that).
        let slope: Vec<f32> = s
            .windows(2)
            .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0))
            .collect();
        let worst = slope
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst < 0.17, "slope jump {worst}");
        // The token's straight pieces have corners (about 0.6 apart): the smoothed ramp has less than half of them.
        let old: Vec<f32> = BACKDROP_CURVE
            .windows(2)
            .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0))
            .collect();
        let old_worst = old
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            old_worst > 0.15 && worst < old_worst / 2.0,
            "{old_worst} vs {worst}"
        );
    }
}

#[cfg(test)]
mod progress_bar_tests {
    use super::*;

    const RED: Color = Color::rgb(1.0, 0.0, 0.0);

    fn render(
        w: f32,
        h: f32,
        corner: f32,
        share: Option<f32>,
        scale: f32,
    ) -> swiftly_render::RgbaImage {
        let env = Env::new(Size::new(w, h), scale, Idiom::Desktop);
        let mut ui = Ui::new(
            move |_: &(), _: &Env, _: &Cx| {
                let tile = Node::rect(RED, corner).frame(Some(w), Some(h), Alignment::CENTER);
                let tile = match share {
                    Some(s) => tile.overlay(progress_bar(w, corner, s), Alignment::BOTTOM_LEADING),
                    None => tile,
                };
                fill_frame(tile, Alignment::TOP_LEADING)
            },
            (),
            env,
            Cx::deterministic(),
        );
        let list = ui.frame(0.0);
        ui.render(&list, Color::BLACK)
    }

    /// The bar is a strip of the rounded picture: wherever the picture alone is clear (outside its rounded corner), the picture
    /// with the bar must be clear too, and inside the bar must show.
    #[test]
    fn the_bar_never_pokes_past_the_rounded_corners_of_its_tile() {
        for scale in [1.0_f32, 1.5, 2.0] {
            for corner in [10.0_f32, 12.0, 14.0] {
                for share in [0.3_f32, 0.5, 1.0] {
                    let (w, h) = (160.0, 90.0);
                    let bare = render(w, h, corner, None, scale);
                    let with = render(w, h, corner, Some(share), scale);
                    let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
                    let mut bar_pixels = 0;
                    for y in (ph - (BAR_HEIGHT * scale) as usize - 1)..ph {
                        for x in 0..pw {
                            let (b, t) = (bare.pixel(x, y), with.pixel(x, y));
                            if b[0] < 8 && b[3] > 0 {
                                // Outside the tile (the clear colour): the bar must not draw here. A smoothed corner
                                // leaves pixels the tile covers by 1 to 3 %; the bar covers them by the same share (its
                                // colour is not the tile's), so a difference under 8 levels is the corner's own edge.
                                let leak = (0..4).map(|c| t[c].abs_diff(b[c])).max().unwrap();
                                assert!(
                                    leak < 8,
                                    "bar pixel outside the corner at ({x},{y}), scale {scale}, corner {corner}, share {share}: {t:?} vs {b:?}"
                                );
                            } else if t != b {
                                bar_pixels += 1;
                            }
                        }
                    }
                    assert!(bar_pixels > 0, "the bar draws inside the tile");
                }
            }
        }
        // A bar that is not clipped by the corners would colour the very corner pixel of the tile.
        let with = render(160.0, 90.0, 12.0, Some(1.0), 1.0);
        assert_eq!(
            with.pixel(0, 89),
            [0, 0, 0, 255],
            "the lower left corner stays clear"
        );
        assert_eq!(
            with.pixel(159, 89),
            [0, 0, 0, 255],
            "the lower right corner stays clear"
        );
        assert_ne!(
            with.pixel(80, 89),
            render(160.0, 90.0, 12.0, None, 1.0).pixel(80, 89)
        );
    }

    /// Every tile draws its bar through [`progress_bar`]: a hand-made rectangle (the track colour `1,1,1,0.30`) in a
    /// tile or episode builder has square corners and pokes out of the rounded picture (the cause of the repeated report).
    #[test]
    fn no_tile_builder_draws_its_own_square_bar() {
        let track = concat!("Color::new(1.0, 1.0, 1.0, ", "0.30)");
        for (name, src) in [
            ("browse.rs", include_str!("browse.rs")),
            ("series_screen.rs", include_str!("series_screen.rs")),
            ("detail_screen.rs", include_str!("detail_screen.rs")),
            ("player_screen.rs", include_str!("player_screen.rs")),
        ] {
            assert!(!src.contains(track), "{name} draws its own progress bar");
        }
        // The one strip of the track is drawn in `progress_bar` with the token's 0.28 (`progressTrack`); no other literal of
        // the track colour stands in home.rs.
        let own = include_str!("home.rs")
            .matches(concat!(
                "Color::new(1.0, 1.0, 1.0, ",
                "mac::PROGRESS_TRACK)"
            ))
            .count();
        assert_eq!(own, 1, "home.rs draws the track only inside progress_bar");
        assert_eq!(include_str!("home.rs").matches(track).count(), 0);
    }
}

#[cfg(test)]
mod downloads_row_tests {
    use super::*;
    use swiftly_layout::Size;

    fn names(on: bool) -> Vec<String> {
        crate::desk::set_mine(true, on);
        let env = Env::new(Size::new(1280.0, 800.0), 2.0, swiftly_ui::Idiom::Desktop);
        let mut s = HomeScreen::new(
            env,
            Cx::deterministic(),
            crate::home_data::Scenario::Loading,
        );
        let _ = s.frame(100.0);
        let names = s.a11y_nodes().into_iter().map(|n| n.label).collect();
        crate::desk::set_mine(true, true);
        names
    }

    /// The sidebar has a row "Downloads" once, while they are switched on.
    #[test]
    fn the_sidebar_has_a_downloads_row_only_when_enabled() {
        assert!(names(true).iter().any(|n| n == "Serien"));
        assert_eq!(names(true).iter().filter(|n| *n == "Downloads").count(), 1);
        assert!(!names(false).iter().any(|n| n == "Downloads"));
    }

    /// The order of the rows is the Mac's: Live TV, Downloads, Anfragen.
    #[test]
    fn downloads_stand_between_live_tv_and_the_requests() {
        crate::desk::set_live_row(1);
        crate::desk::set_requests_row(true);
        let names = names(true);
        crate::desk::set_live_row(0);
        crate::desk::set_requests_row(false);
        let at = |tab: &str| names.iter().position(|n| n == tab).expect(tab);
        assert!(at("Serien") < at("Live TV"));
        assert!(at("Live TV") < at("Downloads"));
        assert!(at("Downloads") < at(swiftly_l10n::tr("Anfragen (Bereich)")));
    }
}

#[cfg(test)]
mod no_demo_art_tests {
    use super::*;
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, ImageLoader};

    fn uvs(n: &Node, out: &mut Vec<[f32; 4]>) {
        for p in &n.paint {
            if let Paint::Image { image, .. } = p {
                out.push(image.uv);
            }
        }
        for c in &n.children {
            uvs(c, out);
        }
    }

    #[test]
    fn a_bookmark_without_a_picture_shows_the_symbol_of_its_kind() {
        let cx = Cx::deterministic();
        let icons = Icons::new(&cx, 2.0);
        let hub = ImageHub::new(
            Box::new(ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac)),
            &cx,
            2.0,
            Device::Mac,
        );
        fn painted(n: &Node, want: &str) -> bool {
            format!("{:?}", n.paint) == want || n.children.iter().any(|c| painted(c, want))
        }
        let holds = |n: &Node, symbol: &str| {
            let glyph = icons.node(symbol, 22.0, true, color(color::TEXT_PRIMARY));
            painted(n, &format!("{:?}", glyph.paint))
        };
        for (kind, series) in [
            (Some("Series"), true),
            (Some("Season"), true),
            (Some("Episode"), true),
            (Some("Movie"), false),
            (Some("BoxSet"), false),
            (None, false),
        ] {
            let b = crate::desk::Bookmark {
                id: "b1".into(),
                title: "Ohne Bild".into(),
                line: String::new(),
                kind: kind.map(str::to_owned),
                image: None,
            };
            let n = bookmark_cover(&icons, Some(&hub), &b);
            assert_eq!(holds(&n, "television"), series, "{kind:?}");
            assert_eq!(holds(&n, "film-strip"), !series, "{kind:?}");
        }
    }

    /// Over the real image hub a title without a picture is the tile ground with the symbol of its kind, not a generated
    /// demo poster; without a hub (the demo) the generated art stays.
    #[test]
    fn a_home_tile_without_a_picture_never_draws_demo_art() {
        let cx = Cx::deterministic();
        let art = Art {
            posters: art::posters(&cx),
            landscapes: art::heroes(&cx),
        };
        let demo: Vec<[f32; 4]> = art
            .posters
            .iter()
            .chain(&art.landscapes)
            .map(|i| i.uv)
            .collect();
        let icons = Icons::new(&cx, 2.0);
        let m = metrics(Form::Desktop, false);
        let tile = Tile {
            id: "t1".into(),
            row_key: "t1".into(),
            title: "Ohne Bild".into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: swiftly_vm::TileFacts::default(),
        };
        let slot: HubSlot = Rc::new(RefCell::new(None));
        let build = |landscape: bool| {
            let n = tile_node(
                &cx,
                &m,
                Form::Desktop,
                &art,
                &slot,
                &icons,
                &tile,
                landscape,
                false,
                false,
                false,
                "k",
            );
            let mut found = Vec::new();
            uvs(&n, &mut found);
            found
        };
        assert!(
            build(false).iter().any(|u| demo.contains(u)),
            "the demo keeps its art"
        );
        *slot.borrow_mut() = Some(ImageHub::new(
            Box::new(ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac)),
            &cx,
            2.0,
            Device::Mac,
        ));
        for landscape in [false, true] {
            assert!(
                build(landscape).iter().all(|u| !demo.contains(u)),
                "landscape {landscape}: a generated picture is drawn over the hub"
            );
        }
    }
}

#[cfg(test)]
mod sidebar_tooltip_tests {
    use super::*;
    use swiftly_layout::Size;

    /// A sidebar row says its name in the open: it never shows a help tag, neither at rest nor after a click.
    #[test]
    fn a_sidebar_row_with_its_name_in_view_has_no_tooltip() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = HomeScreen::new(env, Cx::deterministic(), crate::home_data::Scenario::Ready);
        let mut now = 0.0;
        for _ in 0..10 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let f = s.frame_of("tab:1").expect("a sidebar row");
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0);
        s.pointer_move(x, y, now);
        now += 900.0;
        let _ = s.frame(now);
        assert!(s.highlight_of("tab:1") > 0.9, "the pointer is on the row");
        assert!(s.visible_tooltip(now).is_none(), "its name is in view");
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 40.0);
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
            s.pointer_move(x, y, now);
        }
        assert!(
            s.visible_tooltip(now + 2000.0).is_none(),
            "nor after the click"
        );
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;
    use crate::net::HostHttp;
    use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

    /// A scripted server that holds the answer of the removal back until the test lets it go.
    struct Gate {
        server: swiftly_net::MockTransport,
        open: std::sync::Mutex<bool>,
        bell: std::sync::Condvar,
    }

    impl Gate {
        fn release(&self) {
            *self.open.lock().unwrap() = true;
            self.bell.notify_all();
        }
    }

    impl HostHttp for Gate {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            if request.url.path().ends_with("UserData") {
                let mut open = self.open.lock().unwrap();
                while !*open {
                    open = self.bell.wait(open).unwrap();
                }
            }
            futures_executor::block_on(self.server.send(request))
        }
    }

    fn tile_ids(s: &HomeScreen) -> Vec<String> {
        s.vm()
            .rails()
            .rails
            .iter()
            .filter(|r| r.kind == RailKind::ContinueWatching)
            .flat_map(|r| r.tiles.iter().map(|t| t.id.clone()))
            .collect()
    }

    #[test]
    fn a_refused_removal_shows_the_core_hint_once_and_dismisses_it() {
        // The server refuses the write that takes the title out of Continue Watching.
        let server = home_data::transport(Scenario::Ready)
            .route_error("UserData", ErrorKind::Network { code: -1009 });
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = HomeScreen::over(env, Cx::deterministic(), home_data::home_vm_over(server));
        let before = tile_ids(&s);
        let id = before.first().cloned().expect("a continue-watching row");
        let _ = crate::desk::take_hints();
        s.vm().send(HomeIntent::RemoveFromContinue {
            item_id: id.clone(),
        });
        let mut shown = Vec::new();
        let began = std::time::Instant::now();
        while shown.is_empty() && began.elapsed() < std::time::Duration::from_secs(10) {
            let _ = s.frame(0.0);
            shown.extend(crate::desk::take_hints());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(shown.len(), 1, "one hint: {shown:?}");
        assert!(shown[0].contains("Entfernen"), "{shown:?}");
        // Dismissed in the core, and not shown a second time by the frames that follow.
        for _ in 0..50 {
            let _ = s.frame(0.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(s.vm().notice().message.is_none(), "dismissed in the core");
        assert!(crate::desk::take_hints().is_empty(), "shown once");
        assert_eq!(tile_ids(&s), before, "the title is back in its row");
    }

    /// Lets the held answer go and stops the runtime when a test ends (also when it fails): a request that is still
    /// held would keep the runtime from shutting down.
    struct Held {
        gate: Arc<Gate>,
        runtime: Option<tokio::runtime::Runtime>,
    }

    impl Drop for Held {
        fn drop(&mut self) {
            self.gate.release();
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown_background();
            }
        }
    }

    /// A screen over a server whose answer to the removal waits for `Gate::release`.
    fn held_back(refuse: bool) -> (HomeScreen, Arc<Gate>, Held) {
        let mut server = home_data::transport(Scenario::Ready);
        if refuse {
            server = server.route_error("UserData", ErrorKind::Network { code: -1009 });
        }
        let gate = Arc::new(Gate {
            server,
            open: std::sync::Mutex::new(false),
            bell: std::sync::Condvar::new(),
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .expect("runtime");
        let transport = AppTransport::Host(
            Arc::clone(&gate) as Arc<dyn HostHttp>,
            runtime.handle().clone(),
        );
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let s = HomeScreen::over(
            env,
            Cx::deterministic(),
            home_data::home_vm_through(transport),
        );
        let held = Held {
            gate: Arc::clone(&gate),
            runtime: Some(runtime),
        };
        (s, gate, held)
    }

    /// The loop of the app: a frame whenever one is wanted, nothing while the window sleeps. Returns the time of the
    /// last frame drawn.
    fn run_while_wanted(s: &mut HomeScreen, mut now: f64) -> f64 {
        let mut frames = 0;
        while s.wants_frame() && frames < 5_000 {
            now += 16.0;
            let _ = s.frame(now);
            frames += 1;
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(frames < 5_000, "the screen never went back to sleep");
        now
    }

    #[test]
    fn frames_keep_coming_for_an_answer_that_arrives_after_the_old_fifteen_seconds() {
        let (mut s, gate, _held) = held_back(true);
        let before = tile_ids(&s);
        let id = before.first().cloned().expect("a continue-watching row");
        let _ = crate::desk::take_hints();
        let _ = s.frame(0.0);
        s.vm().send(HomeIntent::RemoveFromContinue { item_id: id });
        let _ = s.frame(16.0);
        assert!(s.wants_frame(), "the answer is on its way");
        // 25 s later (the transport allows 20) the answer is still outstanding: the loop must not have gone to sleep.
        let _ = s.frame(25_000.0);
        assert!(s.wants_frame(), "still waiting after 25 s");
        assert!(crate::desk::take_hints().is_empty());
        // The refusal lands: the frames that are still wanted show the hint, then the screen sleeps again.
        gate.release();
        let began = std::time::Instant::now();
        while s.wants_frame() && began.elapsed() < std::time::Duration::from_secs(10) {
            let _ = s.frame(25_016.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
            if s.vm().notice().message.is_none() && !s.vm().removal_pending() {
                break;
            }
        }
        let shown = crate::desk::take_hints();
        assert_eq!(shown.len(), 1, "one hint: {shown:?}");
        assert_eq!(tile_ids(&s), before, "the title is back in its row");
        let _ = run_while_wanted(&mut s, 25_016.0);
        assert!(!s.wants_frame(), "idle again");
    }

    #[test]
    fn a_refusal_that_lands_while_no_frame_runs_still_gets_its_frame() {
        let (mut s, gate, _held) = held_back(true);
        let id = tile_ids(&s).first().cloned().expect("a row");
        let _ = crate::desk::take_hints();
        let _ = s.frame(0.0);
        s.vm().send(HomeIntent::RemoveFromContinue { item_id: id });
        let _ = s.frame(16.0);
        gate.release();
        // The answer lands between two frames: the screen says so before the next input has to.
        let began = std::time::Instant::now();
        while s.vm().removal_pending() && began.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(s.wants_frame(), "a hint waits to be drawn");
        let _ = run_while_wanted(&mut s, 16.0);
        assert_eq!(crate::desk::take_hints().len(), 1);
    }

    #[test]
    fn an_accepted_removal_lets_the_screen_sleep_once_the_answer_is_in() {
        let (mut s, gate, _held) = held_back(false);
        let id = tile_ids(&s).first().cloned().expect("a row");
        let _ = crate::desk::take_hints();
        let _ = s.frame(0.0);
        s.vm().send(HomeIntent::RemoveFromContinue { item_id: id });
        let _ = s.frame(16.0);
        assert!(s.wants_frame());
        gate.release();
        let _ = run_while_wanted(&mut s, 16.0);
        assert!(!s.wants_frame());
        assert!(crate::desk::take_hints().is_empty());
    }

    #[test]
    fn a_removal_the_server_accepts_shows_no_hint() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = HomeScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let id = tile_ids(&s).first().cloned().expect("a row");
        let _ = crate::desk::take_hints();
        s.vm().send(HomeIntent::RemoveFromContinue { item_id: id });
        for _ in 0..100 {
            let _ = s.frame(0.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(crate::desk::take_hints().is_empty());
    }
}

#[cfg(test)]
mod server_return_tests {
    use super::*;
    use crate::hub::RemoteSlot;
    use crate::net::HostHttp;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, ImageLoader};
    use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

    /// One server for the rows and the pictures: away at first, then there.
    struct Server {
        away: AtomicBool,
        rows: swiftly_net::MockTransport,
        /// The pictures asked for, by path.
        pictures: Mutex<Vec<String>>,
    }

    impl HostHttp for Server {
        fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            if self.away.load(Ordering::SeqCst) {
                return Err(ErrorKind::Network { code: -1005 });
            }
            futures_executor::block_on(self.rows.send(request))
        }
    }

    struct Pictures(Arc<Server>);

    impl HttpTransport for Pictures {
        async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            let path = request.url.path().to_owned();
            self.0.pictures.lock().unwrap().push(path.clone());
            // A picture the server does not have answers 404 at any time.
            if self.0.away.load(Ordering::SeqCst) && !path.contains("missing") {
                return Err(ErrorKind::Network { code: -1005 });
            }
            FixtureImages.send(request).await
        }
    }

    /// F-355: the server was away and came back. Start filled again, the pictures that had failed meanwhile kept their symbol.
    #[test]
    fn the_answer_that_ends_the_silence_brings_the_missing_pictures() {
        let server = Arc::new(Server {
            away: AtomicBool::new(true),
            rows: home_data::transport(Scenario::Ready),
            pictures: Mutex::new(Vec::new()),
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .expect("runtime");
        let transport = AppTransport::Host(
            Arc::clone(&server) as Arc<dyn HostHttp>,
            runtime.handle().clone(),
        );
        let cx = Cx::deterministic().with_image_page(4096);
        let loader = ImageLoader::new(Arc::new(Pictures(Arc::clone(&server))), None, Device::Mac);
        let hub = ImageHub::new(Box::new(loader), &cx, 1.0, Device::Mac);
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = HomeScreen::over(env, cx, home_data::home_vm_through(transport))
            .with_images(Rc::clone(&hub));
        // Two pictures of another page, asked for while the server is away.
        let slot = |id: &str| {
            let image = swiftly_vm::ImageRef {
                address: format!(
                    "http://fixture.test/Items/{id}/Images/Primary?tag=t&maxHeight=360"
                ),
                kind: swiftly_vm::ImageKind::Poster,
                wanted_width: 240,
                wanted_height: 360,
            };
            hub.slot(Some(&image), 120.0, 180.0, Priority::Visible)
        };
        let asked = |id: &str| {
            let part = format!("/{id}/");
            let all = server.pictures.lock().unwrap();
            all.iter().filter(|p| p.contains(&part)).count()
        };
        let _ = s.frame(0.0);
        for id in ["cover", "missing1"] {
            assert!(matches!(slot(id), RemoteSlot::Loading));
        }
        hub.settle(0.0);
        let _ = s.frame(100.0);
        for id in ["cover", "missing1"] {
            assert!(matches!(slot(id), RemoteSlot::Failed), "{id}");
        }
        // The page asks again on its schedule and finds nobody: the pictures cause no traffic of their own.
        let mut now = 100.0;
        while s.auto_retries() < 2 {
            now += 100.0;
            let _ = s.frame(now);
            std::thread::sleep(std::time::Duration::from_millis(1));
            assert!(now < 60_000.0, "Start never asked");
        }
        let _ = slot("cover");
        assert_eq!((asked("cover"), asked("missing1")), (1, 1));

        server.away.store(false, Ordering::SeqCst);
        let began = std::time::Instant::now();
        while !s.loaded() && began.elapsed() < std::time::Duration::from_secs(10) {
            now += 100.0;
            let _ = s.frame(now);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(s.loaded(), "Start has its rows again");
        for _ in 0..20 {
            now += 100.0;
            let _ = s.frame(now);
            let _ = (slot("cover"), slot("missing1"));
            hub.settle(now);
        }
        assert!(matches!(slot("cover"), RemoteSlot::Ready { .. }), "it came");
        assert!(matches!(slot("missing1"), RemoteSlot::Failed));
        assert_eq!(
            (asked("cover"), asked("missing1")),
            (2, 1),
            "once more, no 404"
        );
        drop(s);
        runtime.shutdown_background();
    }
}

#[cfg(test)]
mod menu_sheet_tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_net::MockTransport;

    /// Thirty films in the new-additions rows (only the first twelve of a row are prepared); `m20` is begun and on the
    /// watchlist, `m5` is plain.
    fn server() -> MockTransport {
        let film = |i: usize| {
            let user = if i == 20 {
                r#""UserData":{"PlaybackPositionTicks":6000000000,"PlayedPercentage":40.0,"Played":false,"IsFavorite":true}"#
            } else {
                r#""UserData":{"Played":false}"#
            };
            format!(
                r#"{{"Id":"m{i}","Name":"Film {i}","Type":"Movie","ProductionYear":2020,"RunTimeTicks":54000000000,"ImageTags":{{"Primary":"p-m{i}"}},{user}}}"#
            )
        };
        let items: Vec<String> = (0..30).map(film).collect();
        let list = format!(r#"{{"Items":[{}],"TotalRecordCount":30}}"#, items.join(","));
        let empty = r#"{"Items":[],"TotalRecordCount":0}"#;
        let views = r#"{"Items":[{"Id":"lib-movies","Name":"Filme","Type":"CollectionFolder","CollectionType":"movies"}],"TotalRecordCount":1}"#;
        MockTransport::new()
            .route("UserViews", 200, views)
            .route("UserItems/Resume", 200, empty)
            .route("Shows/NextUp", 200, empty)
            .route("/Items", 200, &list)
    }

    fn screen() -> (HomeScreen, f64) {
        let env = Env::new(Size::new(1280.0, 1100.0), 1.0, Idiom::Desktop);
        let mut s = HomeScreen::over(env, Cx::deterministic(), home_data::home_vm_over(server()));
        // The rows go back to their first window of twelve tiles, as after an account switch (the core drops the
        // windows; the screen has asked for these rows before and does not ask again).
        s.vm().send(HomeIntent::AccountSwitched {
            account: Some(home_data::account()),
        });
        let began = std::time::Instant::now();
        while !s
            .vm()
            .rails()
            .rails
            .iter()
            .any(|r| r.tiles.len() < r.ids.len())
            && began.elapsed() < std::time::Duration::from_secs(10)
        {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        for r in s.vm().rails().rails.iter() {
            s.asked.insert(r.id.clone());
        }
        let mut now = 0.0;
        for _ in 0..40 {
            now += 16.0;
            let _ = s.frame(now);
        }
        (s, now)
    }

    /// The title and the labels of the rows on show, in order: the sheet is one node for the screen reader, its label
    /// the title followed by the rows ("Film 20, Fortsetzen, ...").
    fn shown(s: &HomeScreen) -> (String, Vec<String>) {
        let mut flat = Vec::new();
        let nodes = s.ui.a11y_nodes();
        for n in &nodes {
            flat.extend(n.walk());
        }
        let mut rows = 0;
        while s.frame_of(&format!("pick.m.{rows}")).is_some() {
            rows += 1;
        }
        let sheet = flat
            .iter()
            .filter(|n| n.label.split(", ").count() == rows + 1)
            .min_by_key(|n| n.label.len())
            .unwrap_or_else(|| {
                panic!(
                    "no sheet of {rows} rows: {:#?}",
                    flat.iter().map(|n| &n.label).collect::<Vec<_>>()
                )
            });
        let mut parts = sheet.label.split(", ").map(str::to_owned);
        let title = parts.next().unwrap_or_default();
        (title, parts.collect())
    }

    fn tap_row(s: &mut HomeScreen, now: &mut f64, i: usize) {
        let f = s.frame_of(&format!("pick.m.{i}")).expect("a row");
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0);
        s.touch_down(x, y, *now);
        s.touch_up(x, y, *now + 40.0);
        *now += 80.0;
        let _ = s.frame(*now);
    }

    /// Opens the sheet of `id`, taps every row in turn and checks that the action the row names is the one that ran.
    /// Returns the labels of the rows.
    fn every_row_does_what_it_says(s: &mut HomeScreen, now: &mut f64, id: &str) -> Vec<String> {
        s.show_menu(id);
        *now += 16.0;
        let _ = s.frame(*now);
        let (_, labels) = shown(s);
        assert!(!labels.is_empty(), "the sheet of {id} has rows");
        for (i, label) in labels.iter().enumerate() {
            s.show_menu(id);
            *now += 16.0;
            let _ = s.frame(*now);
            let opened = s.opened().len();
            let _ = s.take_requests();
            tap_row(s, now, i);
            let requests = s.take_requests();
            let want = match label.as_str() {
                "Merken" => Some(format!("Remember:{id}:on")),
                "Gemerkt" => Some(format!("Remember:{id}:off")),
                "Als gesehen markieren" => Some(format!("Watched:{id}")),
                "Als ungesehen markieren" => Some(format!("Unwatched:{id}")),
                "Gemeinsam schauen" => Some(format!("Together:{id}")),
                _ => None,
            };
            match want {
                Some(w) => assert_eq!(requests, [w], "the row {i} \"{label}\" of {labels:?}"),
                None => assert!(
                    requests.is_empty(),
                    "the row {i} \"{label}\" of {labels:?} asked for {requests:?}"
                ),
            }
            // "Abspielen" plays, it does not open the page first (`TileMenu.play`).
            let plays = matches!(label.as_str(), "Abspielen" | "Fortsetzen");
            assert_eq!(
                s.take_resumed(),
                if plays {
                    vec![id.to_owned()]
                } else {
                    Vec::new()
                },
                "the row {i} \"{label}\" of {labels:?} plays: {plays}"
            );
            let opens = label == "Zur Übersicht";
            assert_eq!(
                s.opened().len() > opened,
                opens,
                "the row {i} \"{label}\" of {labels:?} opens a page: {opens}"
            );
        }
        labels
    }

    #[test]
    fn a_tile_beyond_the_prepared_window_shows_and_runs_the_same_rows() {
        let (mut s, mut now) = screen();
        let rail = s
            .vm()
            .rails()
            .rails
            .iter()
            .find(|r| r.ids.iter().any(|x| x == "m20"))
            .cloned()
            .expect("a row with the film");
        assert!(
            rail.tiles.len() <= 20 && !rail.tiles.iter().any(|t| t.id == "m20"),
            "m20 is beyond the prepared window ({} tiles; rows {:?})",
            rail.tiles.len(),
            s.vm()
                .rails()
                .rails
                .iter()
                .map(|r| (r.id.clone(), r.count, r.ids.len(), r.tiles.len()))
                .collect::<Vec<_>>()
        );
        s.show_menu("m20");
        let _ = s.frame(now + 16.0);
        let (title, _) = shown(&s);
        assert_eq!(title, "Film 20", "the sheet is titled with the film");
        let labels = every_row_does_what_it_says(&mut s, &mut now, "m20");
        // A begun film on the watchlist: "Als ungesehen markieren" is on offer.
        assert!(
            labels.iter().any(|l| l == "Als ungesehen markieren"),
            "{labels:?}"
        );
    }

    /// A row that grew after the screen had asked for its tiles has titles beyond the prepared window: they are drawn,
    /// so they take the click too.
    #[test]
    fn a_click_on_a_tile_beyond_the_prepared_window_opens_it() {
        let (mut s, mut now) = screen();
        let rails = s.vm().rails();
        let rail = (rails.rails.iter())
            .find(|r| r.ids.iter().any(|x| x == "m20"))
            .expect("a row with the film");
        assert!(rail.tiles.len() <= 20, "m20 is beyond the prepared window");
        let row = format!("rail-row:{}", rail.id);
        let key = tile_key(&rail.id, 20);
        let mut settle = |s: &mut HomeScreen| {
            for _ in 0..60 {
                now += 16.0;
                let _ = s.frame(now);
            }
            now
        };
        let mut at = settle(&mut s);
        let seen = |s: &HomeScreen| {
            s.frame_of(&key).is_some_and(|f| {
                f[0] >= 260.0 && f[0] + f[2] <= 1280.0 && f[1] > 80.0 && f[1] + 60.0 < 1100.0
            })
        };
        for _ in 0..40 {
            if seen(&s) {
                break;
            }
            // Down to the row first, then along it.
            if s.frame_of(&row).is_none_or(|f| f[1] + 200.0 > 1100.0) {
                s.wheel_scroll(640.0, 600.0, 0.0, 200.0, at);
            } else {
                s.ui.scroll_key_by(row.as_str(), 400.0, at);
            }
            at = settle(&mut s);
        }
        assert!(seen(&s), "the tile is on screen: {:?}", s.frame_of(&key));
        let f = s.frame_of(&key).expect("the tile");
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + 40.0);
        s.touch_down(x, y, at);
        s.touch_up(x, y, at + 40.0);
        let _ = settle(&mut s);
        assert_eq!(s.opened(), ["m20"]);
    }

    #[test]
    fn the_remember_row_says_what_it_writes() {
        let (mut s, mut now) = screen();
        // On the watchlist: "Gemerkt" takes the title off (it must not say "Merken" and then remove it).
        let on_list = every_row_does_what_it_says(&mut s, &mut now, "m20");
        assert!(on_list.iter().any(|l| l == "Gemerkt"), "{on_list:?}");
        assert!(!on_list.iter().any(|l| l == "Merken"), "{on_list:?}");
        // Not on it: "Merken" puts it on.
        let off_list = every_row_does_what_it_says(&mut s, &mut now, "m5");
        assert!(off_list.iter().any(|l| l == "Merken"), "{off_list:?}");
    }
}

#[cfg(test)]
mod seerr_block_tests {
    use super::*;
    use swiftly_vm::{SeerrArrival, SeerrAttention, SeerrHomeInfo, SeerrTileCard};

    fn tile(tmdb: i64, art: &str) -> SeerrTileCard {
        SeerrTileCard {
            announcement: String::new(),
            art: art.into(),
            tmdb,
            title: format!("Titel {tmdb}"),
            year: Some(2024),
            poster: None,
            badge: None,
            media_id: None,
            on_server: false,
        }
    }

    fn info(art: &str) -> SeerrHomeInfo {
        let film = SeerrArrival {
            request_id: 18,
            art: art.into(),
            tmdb: 1001,
            title: "Film".into(),
            poster: None,
            library_id: "lib-1".into(),
            line: "Film ist da".into(),
        };
        SeerrHomeInfo {
            version: 1,
            state: swiftly_vm::SeerrHomeState::Shown,
            shape: swiftly_vm::SeerrHomeShape {
                arrival: true,
                stacked: false,
                deep: false,
                attention: true,
                rail: true,
            },
            memory: "alr".into(),
            holds_page: false,
            show: true,
            arrival: Some(film.clone()),
            arrivals: vec![film],
            arrivals_expanded: false,
            attention: Some(SeerrAttention {
                title: "Wartet auf dich".into(),
                detail: "3 Anfragen".into(),
                count: 3,
            }),
            rail_title: "Angefragt".into(),
            rail: vec![tile(7, "movie"), tile(8, "tv")],
        }
    }

    #[test]
    fn the_reserve_of_a_pending_block_takes_no_tap() {
        let reserve = SeerrHomeInfo::pending("alr");
        assert!(
            reserve.arrival.is_some(),
            "blank parts of the remembered shape"
        );
        assert_eq!(SeerrTap::of(&reserve, &|_| true), None);
    }

    #[test]
    fn the_banner_plays_a_film_and_opens_a_series_page() {
        assert_eq!(
            SeerrTap::of(&info("movie"), &|k| k == "arrival-play:18"),
            Some(SeerrTap::Play("lib-1".into()))
        );
        assert_eq!(
            SeerrTap::of(&info("tv"), &|k| k == "arrival-play:18"),
            Some(SeerrTap::Open("lib-1".into()))
        );
        assert_eq!(
            SeerrTap::of(&info("movie"), &|k| k == "arrival-dismiss:18"),
            Some(SeerrTap::Dismiss(18))
        );
        assert_eq!(
            SeerrTap::of(&info("movie"), &|k| k == "arrival-open:18"),
            Some(SeerrTap::Open("lib-1".into())),
            "a click on the card opens the title"
        );
    }

    /// Three arrivals: the stack opens and closes with the core's state, every card has its own controls.
    #[test]
    fn a_stack_opens_closes_and_every_card_has_its_own_x() {
        let mut i = info("movie");
        let more = |id: i64| SeerrArrival {
            request_id: id,
            library_id: format!("lib-{id}"),
            ..i.arrivals[0].clone()
        };
        i.arrivals = vec![more(18), more(17), more(16)];
        assert_eq!(
            SeerrTap::of(&i, &|k| k == "arrival-expand"),
            Some(SeerrTap::Expand)
        );
        assert_eq!(SeerrTap::of(&i, &|k| k == "arrival-collapse"), None);
        assert_eq!(
            SeerrTap::of(&i, &|k| k == "arrival-dismiss:16"),
            Some(SeerrTap::Dismiss(16))
        );
        i.arrivals_expanded = true;
        assert_eq!(SeerrTap::of(&i, &|k| k == "arrival-expand"), None);
        assert_eq!(
            SeerrTap::of(&i, &|k| k == "arrival-collapse"),
            Some(SeerrTap::Collapse)
        );
        assert_eq!(
            SeerrTap::of(&i, &|k| k == "arrival-open:17"),
            Some(SeerrTap::Open("lib-17".into()))
        );
    }

    #[test]
    fn a_rail_tile_opens_its_seerr_title_and_other_keys_are_not_ours() {
        let Some(SeerrTap::Title(hit)) = SeerrTap::of(&info("movie"), &|k| k == "home-seerr:1")
        else {
            panic!("tile 1 is a title tap");
        };
        assert_eq!((hit.id, hit.art.as_str()), (8, "tv"));
        assert_eq!(SeerrTap::of(&info("movie"), &|k| k == "home-seerr:2"), None);
        assert_eq!(SeerrTap::of(&info("movie"), &|k| k == "tile:abc"), None);
        assert_eq!(
            SeerrTap::of(&info("movie"), &|k| k == "attention"),
            Some(SeerrTap::Attention)
        );
    }

    #[test]
    fn without_a_banner_its_buttons_do_nothing() {
        let mut i = info("movie");
        i.arrival = None;
        i.arrivals.clear();
        assert_eq!(SeerrTap::of(&i, &|k| k == "arrival-play:18"), None);
        assert_eq!(SeerrTap::of(&i, &|k| k == "arrival-dismiss:18"), None);
    }
}

#[cfg(test)]
mod sidebar_icon_fill {
    use super::*;

    /// The app's own table of its places (`Region`).
    fn regions() -> String {
        let path = crate::manifest_dir().join("../../Sources/Shared/Style.swift");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// Start, Filme and Serien come first, in this order; Merkliste, Downloads, Live TV and Anfragen are added only where
    /// they exist (`Region.visibleOnes`, `Shared/Style.swift`).
    #[test]
    fn the_first_rows_are_the_apps_and_the_others_come_with_their_condition() {
        let app = regions();
        for line in [
            "var list: [Region] = [.start, .movies, .seriesList]",
            "if wide, watchlist { list.append(.watchlist) }",
            "if liveTv { list.append(.liveTv) }",
            "case start, movies, seriesList, search, downloads, watchlist, liveTv, requests",
        ] {
            assert!(app.contains(line), "changed, update `sidebar()`: {line}");
        }
        for name in ["Start", "Filme", "Serien"] {
            assert!(app.contains(&format!("\"{name}\"")) && TABS.contains(&name));
        }
    }

    /// The app's own names of the four glyphs (`Region.tabAsset`).
    #[test]
    fn the_four_glyphs_are_the_apps() {
        let app = regions();
        for i in 0..TABS.len() {
            let (idle, _) = tab_icon(i, false);
            assert!(app.contains(&format!("base = \"icon.{idle}\"")), "{idle}");
        }
        assert!(app.contains("return selected ? base + \".fill\" : base"));
    }

    /// `Region.tabAsset(selected:)`: `base` idle, `base.fill` selected, for Start, Filme, Serien and Suche.
    #[test]
    fn the_four_tabs_are_outline_idle_and_filled_selected() {
        for i in 0..TABS.len() {
            let (idle, idle_outlined) = tab_icon(i, false);
            let (on, on_outlined) = tab_icon(i, true);
            assert!(!idle.ends_with(".fill") && idle_outlined, "tab {i} idle");
            assert_eq!(on, format!("{idle}.fill"), "tab {i} selected");
            assert!(!on_outlined, "tab {i} selected");
        }
    }
}

#[cfg(test)]
mod waiting_tests {
    use super::*;
    use swiftly_vm::LoadFailure;

    /// A cold start that gets no answer says so after `SILENT_AFTER_MS`, not before; a page with data, or one that is
    /// not loading, never does, and its stopwatch starts over.
    #[test]
    fn a_silent_cold_start_says_so_after_the_patience() {
        let mut from = None;
        let ask = |status, rails, holding, retry, from: &mut Option<f64>, now| {
            waiting_trouble(status, rails, holding, retry, from, now)
        };
        assert_eq!(
            ask(Status::Loading, false, false, None, &mut from, 100.0),
            None
        );
        assert_eq!(
            ask(Status::Loading, false, false, None, &mut from, 5099.0),
            None
        );
        assert_eq!(
            ask(Status::Loading, false, false, None, &mut from, 5100.0),
            Some(LoadFailure::Offline)
        );
        // Data arrived: no trouble, and the stopwatch is gone.
        assert_eq!(
            ask(Status::Loading, true, false, None, &mut from, 5200.0),
            None
        );
        assert_eq!(from, None);
        // The Seerr rows are awaited on a healthy server: that is not silence.
        assert_eq!(
            ask(Status::Loading, false, true, None, &mut from, 9000.0),
            None
        );
        assert_eq!(
            ask(Status::Loading, false, true, None, &mut from, 20000.0),
            None
        );
    }

    /// F-401: right after a sign-out the next account's Start page said for one frame that the server is not answering.
    /// The page is built and connected to Seerr while the app's clock has long been running.
    #[test]
    fn a_start_page_built_later_waits_from_its_first_frame() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut s = HomeScreen::new(
            env,
            Cx::deterministic(),
            crate::home_data::Scenario::Loading,
        );
        // What `set_seerr` does before the page is drawn for the first time.
        s.sync();
        let first = 28_300.0;
        let mut says_so = |now: f64| {
            let _ = s.frame(now);
            waiting_trouble(
                s.vm.status().status,
                false,
                false,
                None,
                &mut s.loading_from,
                now,
            )
            .is_some()
        };
        assert!(!says_so(first), "the first frame");
        assert!(!says_so(first + SILENT_AFTER_MS - 1.0));
        assert!(says_so(first + SILENT_AFTER_MS), "a silent server");
    }

    /// "Erneut versuchen" shows the error page at once, with the words of the failure it was pressed on, until the page
    /// leaves `Loading`.
    #[test]
    fn a_retry_keeps_the_error_page_while_it_waits() {
        let mut from = None;
        let denied = LoadFailure::Failed(swiftly_vm::FailKind::Denied);
        assert_eq!(
            waiting_trouble(Status::Loading, false, false, Some(denied), &mut from, 0.0),
            Some(denied)
        );
        assert_eq!(
            waiting_trouble(Status::Offline, false, false, Some(denied), &mut from, 20.0),
            None
        );
    }
}

#[cfg(test)]
mod notice_slot_tests {
    use super::*;
    use crate::home_notice::Words;
    use swiftly_render::{Color, QuadKind};

    const WORDS: Words = Words {
        failure: swiftly_vm::LoadFailure::Offline,
        busy: false,
    };
    const GAP: f32 = 40.0;

    fn mark() -> Color {
        Color::new(0.0, 0.0, 1.0, 1.0)
    }

    /// Where the first row below the notice slot starts.
    fn row_y(list: &swiftly_render::DrawList) -> f32 {
        list.quads()
            .iter()
            .find(|q| q.kind == QuadKind::Shape && q.color == mark())
            .map(|q| q.rect.y)
            .expect("the row is drawn")
    }

    fn ui(reduce: bool) -> Ui<NoticeFlow> {
        let mut env = Env::new(
            swiftly_layout::Size::new(1200.0, 900.0),
            2.0,
            Idiom::Desktop,
        );
        env.reduce_motion = reduce;
        Ui::new(
            move |flow: &NoticeFlow, _: &Env, cx: &Cx| {
                let icons = Icons::new(cx, 2.0);
                Node::vstack(
                    Align::Start,
                    Some(0.0),
                    vec![
                        notice_slot(cx, &icons, "Server", *flow, 1200.0, GAP, reduce, true),
                        Node::rect(mark(), 0.0).frame(
                            Some(100.0),
                            Some(20.0),
                            Alignment::TOP_LEADING,
                        ),
                    ],
                )
            },
            NoticeFlow::Gone,
            env,
            Cx::deterministic(),
        )
    }

    /// The rows move down by the notice's height plus the gap in one eased move (never one frame), stay there, and move
    /// back up the same way when the notice goes; once it is dropped nothing moves.
    #[test]
    fn the_notice_makes_room_for_the_rows_in_one_eased_move_and_gives_it_back() {
        let mut u = ui(false);
        let _ = u.frame(0.0);
        assert_eq!(row_y(&u.frame(8.0)), 0.0, "no notice, no room");
        u.set_parts(NoticeFlow::Open(WORDS));
        let mut ys = vec![0.0_f32];
        let mut t = 8.0;
        for _ in 0..60 {
            t += 8.0;
            ys.push(row_y(&u.frame(t)));
        }
        let room = *ys.last().expect("frames");
        assert!(room > 150.0, "the block has its own height: {room}");
        let step = ys.windows(2).map(|w| w[1] - w[0]).fold(0.0_f32, f32::max);
        assert!(
            step < room * 0.3,
            "one frame moved the rows by {step} of {room}"
        );
        assert!(ys.windows(2).all(|w| w[1] >= w[0] - 0.01), "opens one way");
        assert!(ys[1] < room * 0.1, "starts from closed: {}", ys[1]);
        // Going: the same move back, the block still in the tree until it is dropped.
        u.set_parts(NoticeFlow::Closing {
            words: WORDS,
            since_ms: t,
        });
        let mut back = vec![room];
        for _ in 0..60 {
            t += 8.0;
            back.push(row_y(&u.frame(t)));
        }
        assert!(back.last().is_some_and(|y| y.abs() < 0.5), "closed again");
        let step = back.windows(2).map(|w| w[0] - w[1]).fold(0.0_f32, f32::max);
        assert!(
            step < room * 0.3,
            "one frame moved the rows by {step} of {room}"
        );
        assert!(
            back.windows(2).all(|w| w[1] <= w[0] + 0.01),
            "closes one way"
        );
        u.set_parts(NoticeFlow::Gone);
        t += 8.0;
        assert!(
            row_y(&u.frame(t)).abs() < 0.5,
            "dropping the closed block moves nothing"
        );
        assert!(
            (room - ys[ys.len() - 2]).abs() < 0.5,
            "it stood still when it had got there"
        );
    }

    /// Under Reduce Motion nothing moves: the rows are where they go at the next frame.
    #[test]
    fn under_reduce_motion_the_rows_do_not_travel() {
        let mut u = ui(true);
        let _ = u.frame(0.0);
        u.set_parts(NoticeFlow::Open(WORDS));
        let first = row_y(&u.frame(16.0));
        let last = row_y(&u.frame(600.0));
        assert!(
            first > 150.0 && (first - last).abs() < 0.5,
            "{first} then {last}"
        );
        u.set_parts(NoticeFlow::Closing {
            words: WORDS,
            since_ms: 600.0,
        });
        assert!(row_y(&u.frame(616.0)).abs() < 0.5);
    }
}

#[cfg(test)]
mod held_rows_tests {
    use super::*;
    use swiftly_layout::Size;

    #[test]
    fn rows_the_picker_forgot_come_in_after_ten_seconds() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let scenario = crate::home_data::Scenario::Ready;
        let mut s = HomeScreen::new(env, Cx::deterministic(), scenario);
        s.hold_rows();
        let _ = s.frame(5_000.0);
        let _ = s.frame(14_900.0);
        assert!(s.rails_out, "the picker still has its time");
        let _ = s.frame(15_000.0);
        assert!(!s.rails_out);
        // A new hold has its own ten seconds.
        s.hold_rows();
        let _ = s.frame(16_000.0);
        assert!(s.rails_out);
    }
}
