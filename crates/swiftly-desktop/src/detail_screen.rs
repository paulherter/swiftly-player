//! The Detail screen (movie, episode) of the shared Rust UI, drawn from `DetailVm` parts for `touch`, `desktop` and `tv`,
//! pushed from a poster tap with the navigation spring. Also the shared page kit (`Pushed`, hero, play button, action
//! row, rails, file excerpt) the Series screen builds on. Numbers come from `ItemDetailView` (iOS), the Mac `DetailHero`
//! and the tvOS `DetailHeader`; differences are noted in the code.

use crate::art;
use crate::home::{Form, glass_ground, ramp};
use crate::home_data::Scenario;
use crate::hub::{HubSlot, HubSlotExt};
use crate::net::AppTransport;
use crate::title_data;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::{desktop, touch, tv};
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets, FlexFrame, Size};
use swiftly_render::{Color, DrawList, LinearGradient, RgbaImage};
use swiftly_text::TextStyle;
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::Icons;
use swiftly_ui::interact::PressStyle;
use swiftly_ui::nav::{Layers, Nav, NavStyle};
use swiftly_ui::popover::{self, Anchor, MenuController, MenuEntry as PopEntry, MenuItem};
use swiftly_ui::{Action, Cx, Env, FocusLook, ImageId, Node, Paint, Ui, UiEvent};
use swiftly_vm::{
    ActionsPart, BottomPart, CastTile, DetailIntent, DetailVm, DownloadState, HeroPart, MenuEntry,
    PlayAction, Tile,
};

/// The tv page edge (`TVSpec.edgePage`).
pub(crate) const TV_EDGE: f32 = 80.0;
/// Height of the hero picture on touch (`Theme.heroHeightValue`).
const HERO_TOUCH: f32 = 350.0;
/// Height of the Mac backdrop (`DetailPageMetric.heroImage`).
pub(crate) const HERO_DESKTOP: f32 = 454.0;
/// Room above and below a tile row inside its scroll view for the hover growth: at least the Mac's
/// `.padding(.vertical, 4)` of `PagingRail`, more when the tile is taller than the Mac's 174 points (it grows by
/// `(scale - 1) / 2` of its height on each side).
pub(crate) fn hover_room(tile_height: f32) -> f32 {
    (tile_height * (swiftly_ui::feel::HOVER_TILE_SCALE - 1.0) / 2.0)
        .ceil()
        .max(4.0)
}

// ---- small helpers ---------------------------------------------------------------------------------------------------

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

pub(crate) fn wide(n: Node, align: Alignment) -> Node {
    n.flex_frame(FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(align),
        ..FlexFrame::default()
    })
}

pub(crate) fn txt(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle::from(st),
        color(c),
        lines,
        swiftly_text::Align::Start,
    )
}

pub(crate) fn txt_center(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: usize,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle::from(st),
        color(c),
        Some(lines),
        swiftly_text::Align::Center,
    )
}

pub(crate) fn rgba(c: swiftly_design::Colour, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

/// The 44 heavy hero title as SwiftUI sets it: `lineLimit(1)` + `minimumScaleFactor(0.5)` in a 700 x 44 frame. The
/// font's own line (44 x 1.21 = 53.2 pt) is taller than the frame, so SwiftUI scales the text (size and tracking)
/// down to fit the height, and further for a title wider than the frame, but never below half.
fn fitted_hero_title(cx: &Cx, title: &str, width: f32, height: f32) -> swiftly_design::TextStyle {
    let full = weight(dsk::TEXT_TITLE_DETAIL, 44.0, 800);
    let natural = cx.measure_text(
        title,
        &swiftly_text::TextStyle::from(full),
        Some(1),
        swiftly_layout::Proposal::NIL,
    );
    let k = (width / natural.w.max(1.0))
        .min(height / natural.h.max(1.0))
        .clamp(0.5, 1.0);
    swiftly_design::TextStyle {
        size: full.size * k,
        tracking: full.tracking * k,
        ..full
    }
}

pub(crate) fn weight(
    st: swiftly_design::TextStyle,
    size: f32,
    w: u16,
) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight: w,
        ..st
    }
}

/// The pictures the demo stands in for server images.
#[derive(Clone)]
pub(crate) struct Art {
    posters: Vec<ImageId>,
    landscapes: Vec<ImageId>,
    /// The hues of each landscape picture (`ImageTone.audioOut`), for the mood-colour backdrop.
    tones: Vec<Vec<f64>>,
    /// The image hub, attached by `with_images`; without one every picture is demo art.
    pub(crate) hub: HubSlot,
    /// Pictures draw nothing (the parity fixture of the SwiftUI side has none seeded for the title).
    pub(crate) blank: std::cell::Cell<bool>,
}

/// The hues of the demo landscape pictures, worked out once per process: the pictures are generated from their variant
/// number alone, so every page made the same 6 ms of gradient pixels and colour counting again (the click frame of a
/// title page, `page_transition_budget`).
fn demo_tones() -> &'static [Vec<f64>] {
    static TONES: std::sync::OnceLock<Vec<Vec<f64>>> = std::sync::OnceLock::new();
    TONES.get_or_init(|| {
        (0..art::HERO_VARIANTS)
            .map(|v| thumb_tones(&art::hero_pixels(v)))
            .collect()
    })
}

impl Art {
    pub(crate) fn new(cx: &Cx) -> Art {
        Art {
            posters: art::posters(cx),
            landscapes: art::heroes(cx),
            tones: demo_tones().to_vec(),
            hub: Rc::new(RefCell::new(None)),
            blank: std::cell::Cell::new(false),
        }
    }

    /// The hues of the landscape picture `id` shows (empty when none).
    pub(crate) fn tones(&self, id: &str) -> &[f64] {
        let h = id.bytes().fold(7_usize, |a, b| {
            a.wrapping_mul(31).wrapping_add(usize::from(b))
        });
        self.tones
            .get(h % self.landscapes.len().max(1))
            .map_or(&[], Vec::as_slice)
    }

    /// The picture of `image` through the hub when one is attached and the item has an address, else demo art.
    pub(crate) fn node_for(
        &self,
        image: Option<&swiftly_vm::ImageRef>,
        landscape: bool,
        id: &str,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Node {
        if self.blank.get() {
            return Node::rect(Color::CLEAR, radius).frame(Some(w), Some(h), Alignment::CENTER);
        }
        let hub = self.hub.borrow().clone();
        match (hub, image) {
            (Some(hub), Some(_)) => hub.node(image, w, h, radius),
            _ => self.node(landscape, id, w, h, radius),
        }
    }

    /// The head picture of a title page: with a hub the tile's picture (or the BlurHash) stands in until the sharp one is
    /// there; without one, demo art.
    pub(crate) fn hero_for(
        &self,
        image: Option<&swiftly_vm::ImageRef>,
        stand: &Stand,
        id: &str,
        w: f32,
        h: f32,
    ) -> Node {
        if self.blank.get() {
            return Node::rect(Color::CLEAR, 0.0).frame(Some(w), Some(h), Alignment::CENTER);
        }
        let hub = self.hub.borrow().clone();
        match hub {
            Some(hub) if image.is_some() || !stand.pictures.is_empty() || stand.blur.is_some() => {
                hub.hero_node(image, &stand.pictures, stand.blur.as_deref(), w, h)
            }
            _ => self.node(true, id, w, h, 0.0),
        }
    }

    /// [`Art::node_for`] with the BlurHash of the picture under it while it loads (a still of an episode row).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn node_blur(
        &self,
        image: Option<&swiftly_vm::ImageRef>,
        blur: Option<&str>,
        landscape: bool,
        id: &str,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Node {
        if self.blank.get() {
            return self.node_for(image, landscape, id, w, h, radius);
        }
        let hub = self.hub.borrow().clone();
        match (hub, image) {
            (Some(hub), Some(_)) => hub.node_blur(image, blur, w, h, radius),
            _ => self.node_for(image, landscape, id, w, h, radius),
        }
    }

    /// Mood-colour hues: of the real picture when a hub is attached (empty until it is loaded), else of the demo art.
    pub(crate) fn tones_for(&self, image: Option<&swiftly_vm::ImageRef>, id: &str) -> Vec<f64> {
        if self.blank.get() {
            return Vec::new();
        }
        let hub = self.hub.borrow().clone();
        match (hub, image) {
            (Some(hub), Some(i)) => hub.tones(i).unwrap_or_default(),
            _ => self.tones(id).to_vec(),
        }
    }

    /// The mood-colour hues of a title page's head, there at the FIRST frame: the BlurHash of the head picture gives them
    /// with no download (`swiftly_images::tone::tones_from_blurhash`, the core's own function), so the page colour never
    /// waits for the sharp picture and never changes when it lands (one source per page, no pop). Without a BlurHash
    /// (a server that sends none) the loaded sharp picture gives them, as before, and they fade in when they arrive.
    pub(crate) fn tones_for_head(&self, head: &Head) -> Vec<f64> {
        if !self.blank.get()
            && self.hub.borrow().is_some()
            && head.image.is_some()
            && let Some(hash) = head.stand.blur.as_deref()
        {
            let tones = self
                .hub
                .borrow()
                .as_ref()
                .map(|hub| hub.tones_of_blur(hash))
                .unwrap_or_default();
            if !tones.is_empty() {
                return tones;
            }
        }
        self.tones_for(head.image.as_ref(), &head.id)
    }

    pub(crate) fn pick(&self, landscape: bool, id: &str) -> Option<ImageId> {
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

    pub(crate) fn node(&self, landscape: bool, id: &str, w: f32, h: f32, radius: f32) -> Node {
        match self.pick(landscape, id) {
            Some(i) => Node::image(i, w, h, radius),
            None => Node::rect(color(color::SURFACE_CONTROL), radius).frame(
                Some(w),
                Some(h),
                Alignment::CENTER,
            ),
        }
    }
}

/// Hues of a hero picture downscaled to at most 48 pixels on a side, as `ImageTone` does before counting.
fn thumb_tones(rgba: &[u8]) -> Vec<f64> {
    let (w, h) = art::HERO_SIZE;
    let (tw, th) = (48.min(w), (48 * h / w).max(1));
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        for x in 0..tw {
            let i = ((y * h / th) * w + x * w / tw) * 4;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    swiftly_images::tone::tones_from_rgba(&out)
}

/// The mood-colour mesh of rows `y0..y1` (points from the top of the page), as stacked strips: a horizontal gradient per
/// column pair, rows blended linearly between the mesh rows (`MoodReason.network`; the Swift mesh interpolates smoother
/// in a perceptual space, and the 0.8 % noise against banding is not laid over it). `alpha(y)` multiplies the strip.
pub(crate) fn mood_strips(
    tones: &[f64],
    since: f32,
    (y0, y1): (f32, f32),
    origin: f32,
    w: f32,
    alpha: impl Fn(f32) -> f32,
) -> Node {
    let mesh = swiftly_images::mood::title_mesh(tones, f64::from(since));
    let total = since + swiftly_images::mood::RUN_OUT as f32;
    let at = |r: usize, c: usize| mesh.points[r * mesh.columns + c].color;
    let mut strips = Vec::new();
    for r in 0..mesh.rows - 1 {
        let (ya, yb) = (
            mesh.points[r * mesh.columns].y * total,
            mesh.points[(r + 1) * mesh.columns].y * total,
        );
        let (lo, hi) = (ya.max(y0), yb.min(y1));
        if hi <= lo || yb <= ya {
            continue;
        }
        let step = if y1 - y0 <= 300.0 { 5.0 } else { 14.0 };
        let n = ((hi - lo) / step).ceil().max(1.0) as usize;
        for i in 0..n {
            let (sa, sb) = (
                lo + (hi - lo) * i as f32 / n as f32,
                lo + (hi - lo) * (i + 1) as f32 / n as f32,
            );
            let t = ((sa + sb) * 0.5 - ya) / (yb - ya);
            let a = alpha((sa + sb) * 0.5);
            let mix = |c: usize| {
                let (p, q) = (at(r, c), at(r + 1, c));
                let f = f64::from(t);
                Color::new(
                    (p.r + (q.r - p.r) * f) as f32,
                    (p.g + (q.g - p.g) * f) as f32,
                    (p.b + (q.b - p.b) * f) as f32,
                    a,
                )
            };
            let cells: Vec<Node> = (0..mesh.columns - 1)
                .map(|c| {
                    let (l, rr) = (mix(c), mix(c + 1));
                    Node::rect(l, 0.0)
                        .paint(Paint::Linear {
                            gradient: LinearGradient {
                                start: l,
                                end: rr,
                                from: [0.0, 0.5],
                                to: [1.0, 0.5],
                            },
                            radius: 0.0,
                        })
                        .frame(
                            Some(w / (mesh.columns - 1) as f32),
                            Some(sb - sa),
                            Alignment::CENTER,
                        )
                })
                .collect();
            strips.push(Node::hstack(Align::Start, Some(0.0), cells));
        }
    }
    Node::vstack(Align::Start, Some(0.0), strips).padding(ins(y0 - origin, 0.0, 0.0, 0.0))
}

/// `ImageMood.reveal` for a screen's mood backdrop: a tone that is there at the first build stands at once; one that
/// arrives later (after the push has settled) only fades in place with `Mood` (smooth 0.55 s). The backdrop is laid
/// out at its final size from the first frame (`mood_strips` sizes by the page, never by the tone), so the fade is the
/// only thing that moves.
#[derive(Default)]
pub(crate) struct MoodFade {
    since: Option<f64>,
    busy: bool,
}

impl MoodFade {
    /// Whether the fade still needs frames.
    pub(crate) fn is_busy(&self) -> bool {
        self.busy
    }

    /// `(held, alpha)` for this frame: `held` while the push still slides and the tone was not there at the first
    /// build; `alpha` 1 when the tone was there, else the quantised `Mood` progress since it became visible.
    pub(crate) fn step(
        &mut self,
        tones: bool,
        first: bool,
        travelling: bool,
        now: f64,
        reduce_motion: bool,
    ) -> (bool, f32) {
        let hold = travelling && !first;
        self.busy = false;
        if !tones || hold || first {
            return (hold, 1.0);
        }
        let t0 = *self.since.get_or_insert(now);
        let p = swiftly_motion::catalogue::Id::Mood
            .curve()
            .progress((now - t0) / 1000.0) as f32;
        // Quantised: the page is rebuilt when the value changes, not every frame of the last decimals.
        let alpha = if reduce_motion {
            1.0
        } else {
            (p.clamp(0.0, 1.0) * 64.0).round() / 64.0
        };
        self.busy = alpha < 1.0;
        (hold, alpha)
    }
}

/// Sizes that differ by form factor.
pub(crate) struct Look {
    pub form: Form,
    pub pad: bool,
    pub edge: f32,
    pub sections: f32,
    pub tile_gap: f32,
    pub poster: Size,
    pub corner: f32,
    pub rail: swiftly_design::TextStyle,
    pub tile: swiftly_design::TextStyle,
    pub small: swiftly_design::TextStyle,
    pub body: swiftly_design::TextStyle,
    pub row_height: f32,
}

pub(crate) fn look(env: &Env) -> Look {
    let form = Form::of(env.idiom);
    let pad = env.idiom == swiftly_ui::Idiom::Pad;
    match form {
        Form::Touch => Look {
            form,
            pad,
            edge: if pad {
                touch::EDGE_PAGE_WIDE
            } else {
                touch::EDGE_SPACING
            },
            sections: touch::RAILS_SPACING,
            tile_gap: touch::TILE_SPACING,
            poster: Size::new(touch::TILE_WIDTH, touch::TILE_HEIGHT),
            corner: touch::CORNER_TILE,
            rail: touch::text::RAIL,
            tile: touch::text::TILE,
            small: touch::text::SMALL,
            body: touch::text::BODY,
            row_height: 36.0,
        },
        Form::Desktop => Look {
            form,
            pad,
            edge: desktop::DETAIL_LEFT,
            sections: 26.0,
            tile_gap: dsk::SPACE_TILE_GAP,
            poster: Size::new(dsk::SIZE_POSTER_WIDTH, dsk::SIZE_POSTER_HEIGHT),
            corner: dsk::RADIUS_TILE,
            rail: dsk::TEXT_HEADING_RAIL,
            tile: dsk::TEXT_LABEL_TILE,
            small: dsk::TEXT_CAPTION_SMALL,
            body: dsk::TEXT_BODY_DEFAULT,
            row_height: 36.0,
        },
        Form::Tv => Look {
            form,
            pad,
            edge: TV_EDGE,
            sections: tv::RAILS_SPACING,
            tile_gap: tv::TILE_SPACING,
            poster: Size::new(tv::POSTER_WIDTH, tv::POSTER_HEIGHT),
            corner: 18.0,
            rail: tv::text::RAIL,
            tile: tv::text::TILE,
            small: swiftly_design::TextStyle {
                uppercase: false,
                tracking: 0.0,
                ..tv::text::GROUP
            },
            body: tv::text::BODY,
            row_height: 64.0,
        },
    }
}

// ---- the pushed-page host --------------------------------------------------------------------------------------------

/// The two pages of the stack: a tiny poster row ("the list") and the title page pushed from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Root,
    Page,
}

/// Small UI values the view reads besides the parts.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct UiState {
    /// Header strength in eighths.
    pub header: u8,
    /// The look's glow and how far the page has scrolled (only the playlist page draws it, like the Mac).
    pub glow: (crate::look_glow::Glow, u16),
    /// The overview is expanded.
    pub overview_open: bool,
    /// The request sheet's season list goes on above / below (its edges fade only there).
    pub sheet_list: (bool, bool),
    /// A sheet (more menu, version picker, season list) is open: 0 none, 1 more, 2 versions, 3 seasons.
    pub sheet: u8,
    /// Tab in front on the series page.
    pub tab: u8,
    /// Focused key on tv.
    pub focus: Option<u64>,
    /// The anchored panel of the Mac (More, season list, tile and episode menus).
    pub menu: MenuController,
    /// The rail the pointer is over (its paging arrows show) and whether it can page left and right (`PagingRail`).
    pub rail_hover: Option<(String, bool, bool)>,
    /// The page tab under the pointer (the series page's `TabButton` turns bright on hover).
    pub hover_tab: Option<u8>,
}

thread_local! {
    /// What `segment` reads while the view is built: the rail with the pointer on it and its arrows (`UiState::rail_hover`).
    static RAIL_HOVER: std::cell::RefCell<Option<(String, bool, bool)>> = const { std::cell::RefCell::new(None) };
    /// The rails the last build drew (keys), so a hover event can be matched to one.
    static RAIL_KEYS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Pages a rail by three tiles (`PagingRail.stepRange`).
const RAIL_STEP_TILES: f64 = 3.0;

#[derive(Clone, PartialEq)]
pub(crate) struct PageParts<D: Clone + PartialEq> {
    /// Which pages are on screen (top and the one below while a slide runs). How far the slide has come is not an input
    /// of the view: the pages are placed at draw time by `Pushed::drive`.
    top: usize,
    below: Option<usize>,
    pages: Vec<(u64, Route)>,
    pub data: D,
    pub sx: UiState,
    pictures: u64,
}

type PageFn<D> = dyn Fn(&D, &UiState, &Env, &Cx) -> Node;

/// A `Ui` with a navigation stack (root list -> title page) around a data value `D`.
pub(crate) struct Pushed<D: Clone + PartialEq + 'static> {
    ui: Ui<PageParts<D>>,
    nav: Nav<Route>,
    /// Places the pages at draw time (the slide, the dim over the page below, the edge strip).
    drive: Rc<swiftly_ui::nav::NavDrive>,
    data: D,
    pub sx: UiState,
    pub now: f64,
    pub(crate) hub: HubSlot,
    /// Where the last right click happened (window points), for the menu it opens.
    pub(crate) pointer: (f32, f32),
    /// Actions chosen with the keyboard (a menu row), handled with the next taps.
    pub(crate) injected: Vec<Action>,
    /// Scroll views the root page owns before the title page's (1: the demo's poster row, 0: a bare root).
    root_scrolls: usize,
    /// The rail the pointer is over.
    hovered_rail: Option<String>,
}

fn root_page(cx: &Cx, env: &Env, art: &Art) -> Node {
    let lk = look(env);
    let posters: Vec<Node> = (0..6)
        .map(|i| {
            let id = format!("o{i}");
            let mut n = Node::vstack(
                Align::Start,
                Some(8.0),
                vec![
                    art.node(false, &id, lk.poster.w, lk.poster.h, lk.corner)
                        .paint(Paint::Stroke {
                            color: color(color::BORDER_TILE),
                            width: 1.0,
                            radius: lk.corner,
                        }),
                    txt(cx, "Nordlicht", lk.tile, color::TEXT_PRIMARY, Some(1)),
                ],
            )
            .key(format!("poster:{i}").as_str())
            .on_tap(Action::from("open"));
            if lk.form == Form::Tv {
                n = n.focusable(
                    focus_id(format!("poster:{i}").as_str()),
                    Some(FocusLook::tile(lk.corner)),
                );
            }
            n
        })
        .collect();
    let row = Node::hstack(Align::Start, Some(lk.tile_gap), posters)
        .padding(ins(0.0, lk.edge, 0.0, lk.edge));
    let top = if lk.form == Form::Touch {
        env.safe.top + 66.0
    } else {
        58.0
    };
    let col = Node::vstack(
        Align::Start,
        Some(12.0),
        vec![
            txt(
                cx,
                swiftly_l10n::tr("Zuletzt hinzugefügt"),
                lk.rail,
                color::TEXT_PRIMARY,
                Some(1),
            )
            .padding(ins(0.0, lk.edge, 0.0, 0.0)),
            Node::scroll(Axis::Horizontal, None, row).frame(
                None,
                Some(lk.poster.h + 40.0),
                Alignment::TOP_LEADING,
            ),
        ],
    )
    .padding(ins(top, 0.0, 0.0, 0.0));
    fill_frame(col, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

impl<D: Clone + PartialEq + 'static> Pushed<D> {
    pub(crate) fn new(
        env: Env,
        cx: Cx,
        data: D,
        art: Rc<Art>,
        bare: bool,
        page: impl Fn(&D, &UiState, &Env, &Cx) -> Node + 'static,
    ) -> Self {
        let hub = Rc::clone(&art.hub);
        let hub_view = Rc::clone(&hub);
        let page: Rc<PageFn<D>> = Rc::new(page);
        let nav = Nav::new(Route::Root, NavStyle::for_idiom(env.idiom));
        let drive = swiftly_ui::nav::NavDrive::new(NavStyle::for_idiom(env.idiom), nav.layers());
        let drive_view = Rc::clone(&drive);
        let view = move |p: &PageParts<D>, env: &Env, cx: &Cx| {
            hub_view.begin_build();
            let pages = p
                .pages
                .iter()
                .map(|&(serial, route)| {
                    let n = match route {
                        Route::Root if bare => Node::rect(Color::CLEAR, 0.0).key("bare-root"),
                        Route::Root => root_page(cx, env, &art),
                        Route::Page => page(&p.data, &p.sx, env, cx),
                    };
                    (serial, n)
                })
                .collect();
            swiftly_ui::nav::stack_view_driven(
                env,
                NavStyle::for_idiom(env.idiom),
                &drive_view,
                pages,
            )
        };
        let sx = UiState::default();
        let parts = PageParts {
            top: 0,
            below: None,
            pages: vec![(0, Route::Root)],
            data: data.clone(),
            sx: sx.clone(),
            pictures: 0,
        };
        let ui = Ui::new(view, parts, env, cx);
        let mut s = Pushed {
            ui,
            nav,
            drive,
            data,
            sx,
            now: 0.0,
            hub,
            pointer: (0.0, 0.0),
            injected: Vec::new(),
            root_scrolls: usize::from(!bare),
            hovered_rail: None,
        };
        s.sync();
        s
    }

    pub(crate) fn set_data(&mut self, d: D) {
        self.data = d;
    }

    pub(crate) fn sync(&mut self) {
        self.hub.frame(self.now);
        self.sx.focus = self.ui.focused().map(|f| f.0);
        // The paging arrows of the rail under the pointer: left past 4 pt, right before the end less 4 pt (`PagingRail`).
        self.sx.rail_hover = self.hovered_rail.clone().and_then(|key| {
            let (offset, max, _) = self.ui.scroll_of(format!("rail-row:{key}").as_str())?;
            Some((key, offset > 4.0, offset < max - 4.0))
        });
        RAIL_HOVER.with(|h| *h.borrow_mut() = self.sx.rail_hover.clone());
        self.sx.sheet_list = self
            .ui
            .scroll_of("sheet-list")
            .map_or((false, false), |(offset, max, _)| {
                (offset > 1.0, offset < max - 1.0)
            });
        let off = self.page_offset() as f32;
        // Touch: 30 pt to full strength; Mac `DetailHeader`: opacity = clamp((offset - 74) / 42).
        let t = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            (off - 74.0) / 42.0
        } else {
            off / 30.0
        };
        self.sx.header = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            (t.clamp(0.0, 1.0) * f32::from(crate::home::BAR_STEPS)).round() as u8
        } else {
            (t.clamp(0.0, 1.0) * 8.0).round() as u8
        };
        self.sx.glow = crate::look_glow::bar_state(off as f64);
        // Place the pages first (the build below reads where they are), then tell the view only what changes its tree.
        let layers = self.nav.layers();
        self.drive.set(layers);
        self.ui.set_parts(PageParts {
            top: layers.top,
            below: layers.below,
            pages: self.nav.pages().map(|(s, r)| (s, *r)).collect(),
            data: self.data.clone(),
            sx: self.sx.clone(),
            pictures: self.hub.stamp(),
        });
    }

    /// The page offset of the title page (the scroll after the root list's; the demo root is a poster row with its own).
    pub(crate) fn page_offset(&self) -> f64 {
        if self.nav.depth() > 1 {
            self.ui
                .scroll_offsets()
                .get(self.root_scrolls)
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        }
    }

    pub(crate) fn push(&mut self, now: f64) {
        if self.nav.depth() == 1 {
            self.nav.push(Route::Page, now);
        }
        self.sync();
    }

    pub(crate) fn pop(&mut self, now: f64) -> bool {
        let r = self.nav.pop(now);
        self.sync();
        r
    }

    /// The title page is fully in and nothing moves: the page below is hidden.
    pub(crate) fn covers(&self) -> bool {
        self.nav.depth() > 1 && !self.nav.is_animating()
    }

    /// While a title page slides in or out: how far the page below has moved back (points, negative) and its dim.
    pub(crate) fn below(&self) -> Option<(f32, f32)> {
        // Not `depth()`: that is already 1 while the page leaves, and the page behind must travel back into place then.
        if self.nav.pages().count() < 2 {
            return None;
        }
        let w = self.ui.env().size.w;
        let layers = Layers::at(self.nav.position(), self.nav.pages().count());
        (layers.below == Some(0)).then(|| {
            let at =
                swiftly_ui::nav::place(NavStyle::for_idiom(self.ui.env().idiom), &layers, 0, w);
            (at.x, at.dim)
        })
    }

    pub(crate) fn depth(&self) -> usize {
        self.nav.depth()
    }

    /// Takes the UI's events; the back swipe is handled here, taps are returned.
    pub(crate) fn drain(&mut self, now: f64) -> Vec<Action> {
        let width = self.ui.env().size.w;
        let mut taps = std::mem::take(&mut self.injected);
        for ev in self.ui.take_events() {
            if self.nav.handle(&ev, width, now) {
                continue;
            }
            if let UiEvent::Secondary { action, x, y } = &ev {
                self.pointer = (*x, *y);
                taps.push(*action);
            } else if let UiEvent::LongPress(a) = &ev {
                taps.push(*a);
            } else if let UiEvent::HoverChanged { action, entered } = &ev {
                for i in 0..4_u8 {
                    if *action == Action::from(format!("tab-hover:{i}").as_str()) {
                        if *entered {
                            self.sx.hover_tab = Some(i);
                        } else if self.sx.hover_tab == Some(i) {
                            self.sx.hover_tab = None;
                        }
                    }
                }
                let keys = RAIL_KEYS.with(|k| k.borrow().clone());
                for key in keys {
                    if *action == Action::from(format!("rail:{key}").as_str()) {
                        if *entered {
                            self.hovered_rail = Some(key);
                        } else if self.hovered_rail.as_deref() == Some(key.as_str()) {
                            self.hovered_rail = None;
                        }
                        break;
                    }
                }
            } else if let UiEvent::Tap(a) = ev {
                let keys = RAIL_KEYS.with(|k| k.borrow().clone());
                let paged = keys.iter().find_map(|key| {
                    if a == Action::from(format!("page.l:{key}").as_str()) {
                        Some((key.clone(), -1.0))
                    } else if a == Action::from(format!("page.r:{key}").as_str()) {
                        Some((key.clone(), 1.0))
                    } else {
                        None
                    }
                });
                if let Some((key, dir)) = paged {
                    let step = f64::from(look(self.ui.env()).poster.w + 16.0);
                    self.ui.scroll_key_by(
                        format!("rail-row:{key}").as_str(),
                        dir * RAIL_STEP_TILES * step,
                        now,
                    );
                } else if a == Action::from("open") {
                    self.push(now);
                } else if a == Action::from("back") {
                    self.pop(now);
                } else {
                    taps.push(a);
                }
            }
        }
        taps
    }

    pub(crate) fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    pub(crate) fn ui(&mut self) -> &mut Ui<PageParts<D>> {
        &mut self.ui
    }

    pub(crate) fn frame_list(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        self.nav.update(now);
        self.sync();
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        let wants = self.ui.needs_frame() || self.nav.is_animating() || self.hub.busy();
        (list, wants)
    }

    pub(crate) fn wants_frame(&self) -> bool {
        self.ui.needs_frame() || self.nav.is_animating() || self.hub.busy()
    }

    pub(crate) fn cx(&self) -> &Cx {
        self.ui.cx()
    }

    pub(crate) fn render(&self, list: &DrawList) -> RgbaImage {
        self.ui.render(list, Color::BLACK)
    }

    pub(crate) fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }
}

// ---- shared parts of a title page ------------------------------------------------------------------------------------

/// Direct Play flag, hint, rating text, age rating.
pub(crate) type Proof = (bool, Option<String>, Option<String>, Option<String>);

/// What stands for the head picture until the sharp one is there: the pictures the page's tiles showed (landscape
/// first) and the BlurHash of the head picture, as the core's seed gives them.
#[derive(Clone, PartialEq, Default)]
pub(crate) struct Stand {
    pub pictures: Vec<swiftly_vm::ImageRef>,
    pub blur: Option<String>,
}

/// What the head of a title page shows; filled from `DetailVm` or `SeriesVm` parts.
#[derive(Clone, PartialEq, Default)]
pub(crate) struct Head {
    pub id: String,
    pub image: Option<swiftly_vm::ImageRef>,
    pub stand: Stand,
    pub title: String,
    pub secondary: String,
    pub overview: Option<String>,
    /// The title has not answered yet and no description is known: three quiet lines hold the description's place, so
    /// the text arriving later moves nothing under it.
    pub overview_wait: bool,
    pub directors: Vec<String>,
    pub label: String,
    pub enabled: bool,
    pub remaining: Option<String>,
    pub progress: Option<f32>,
    pub watched: bool,
    pub favorite: bool,
    pub fav_caption: String,
    pub download: Option<DownloadState>,
    pub proof: Option<Proof>,
    /// The chips of the seed (stars, age rating) stand, the playback chip is still to come: a skeleton holds its place.
    pub proof_pending: bool,
    pub message: Option<String>,
    pub trailer: bool,
    /// The core lists two or more versions to play: only then Play takes the long press (the version menu). With one
    /// version (or none known yet) a press of any length is a tap.
    pub versions: bool,
}

pub(crate) struct Kit<'a> {
    pub cx: &'a Cx,
    pub env: &'a Env,
    pub lk: Look,
    pub art: &'a Art,
    pub icons: &'a Icons,
    /// `(held, fade)` of the page's mood colour (`MoodFade::step`): the cover of the desktop backdrop is drawn in the very
    /// colour the page has behind it, so a held or fading tone never shows the picture's edge. The fade is set while the
    /// tone fades in; its value moves at draw time and is never an input of the view.
    pub mood: (bool, Option<swiftly_ui::Fade>),
}

/// The width of a fixed-width column on a page `available` points wide with `edge` points of margin on both sides: the
/// column's own `max` where the page has room for it, what is left between the margins where it has not, never below 0.
/// A frame of a fixed 640, 700 or 820 pt (the Mac's `maxWidth`) otherwise runs past the page edge in a narrow window.
pub(crate) fn capped(max: f32, available: f32, edge: f32) -> f32 {
    max.min(available - 2.0 * edge).max(0.0)
}

/// A picture or text whose colour changes with the focus of the nearest focusable (tv buttons: white on the white pill).
pub(crate) fn focus_tint(mut n: Node, rest: Color, focused: Color) -> Node {
    n.paint = n
        .paint
        .into_iter()
        .map(|p| match p {
            Paint::Image { image, radius, .. } => Paint::FocusImage {
                image,
                rest,
                focused,
                radius,
            },
            Paint::Text {
                text,
                style,
                lines,
                align,
                ..
            } => Paint::FocusText {
                text,
                style,
                rest,
                focused,
                lines,
                align,
            },
            other => other,
        })
        .collect();
    n
}

/// A chip of the proof row. Mac `chip`: 26 high, 9 side, symbol 12 and text 12 semibold 5 apart, corner 8.
pub(crate) fn mark(
    k: &Kit,
    icon: Option<(&str, Color)>,
    s: &str,
    c: swiftly_design::Colour,
    w: u16,
    fill: Color,
) -> Node {
    let mac = k.lk.form == Form::Desktop;
    let mut kids = Vec::new();
    if let Some((i, tint)) = icon {
        kids.push(k.icons.node(i, if mac { 12.0 } else { 11.0 }, false, tint));
    }
    let w = if mac { 600 } else { w };
    kids.push(txt(
        k.cx,
        s,
        weight(k.lk.small, if mac { 12.0 } else { k.lk.small.size }, w),
        c,
        Some(1),
    ));
    let side = if mac { 9.0 } else { 8.0 };
    Node::hstack(Align::Center, Some(if mac { 5.0 } else { 4.0 }), kids)
        .padding(ins(0.0, side, 0.0, side))
        .frame(None, Some(26.0), Alignment::CENTER)
        .background(Node::rect(fill, 8.0), Alignment::CENTER)
}

/// The proof row (`ProofRow`): Direct Play mark or hint, rating, age rating; keeps its 26 pt even when empty.
pub(crate) fn proof_row(k: &Kit, h: &Head) -> Node {
    let mut kids = Vec::new();
    if let Some((direct, hint, rating, age)) = &h.proof {
        let mac = k.lk.form == Form::Desktop;
        let area = color(color::SURFACE_CONTROL);
        // Mac: accent chip on a quiet accent surface, warning on 15 % warning, rating and age white on 8 % white.
        let quiet = |c: swiftly_design::Colour| if mac { rgba(c, 0.15) } else { area };
        let plain = if mac {
            Color::new(1.0, 1.0, 1.0, 0.08)
        } else {
            area
        };
        let (rate_c, rate_w) = if mac {
            (color::TEXT_PRIMARY, 600)
        } else {
            (color::TEXT_SECONDARY, 600)
        };
        // Mac `ProofRow`: stars, age rating, then the playback mark last (its width is the only unknown).
        if let Some(r) = rating {
            kids.push(mark(
                k,
                Some(("star.fill", color(rate_c))),
                r,
                rate_c,
                rate_w,
                plain,
            ));
        }
        if let Some(a) = age {
            kids.push(mark(k, None, a, rate_c, rate_w, plain));
        }
        if h.proof_pending {
            // The playback chip of the plan is not there yet: a skeleton of its size, replaced in place.
            kids.push(Node::rect(plain, 13.0).frame(Some(97.3), Some(26.0), Alignment::CENTER));
        } else if *direct {
            kids.push(mark(
                k,
                Some(("check", color(crate::look_glow::accent()))),
                swiftly_l10n::tr("Direct Play"),
                crate::look_glow::accent(),
                600,
                quiet(crate::look_glow::accent()),
            ));
        } else if let Some(hint) = hint {
            let hc = if mac {
                color::STATE_WARNING
            } else {
                color::TEXT_PRIMARY
            };
            kids.push(mark(
                k,
                Some(("warning.fill", color(color::STATE_WARNING))),
                hint,
                hc,
                if mac { 600 } else { 400 },
                quiet(color::STATE_WARNING),
            ));
        }
    }
    Node::hstack(Align::Center, Some(8.0), kids).frame(None, Some(26.0), Alignment::LEADING)
}

/// The action of a right click on Play: the version menu at the pointer.
pub(crate) const PLAY_MENU: &str = "play-menu";
/// The action of a long press on Play: the version menu under the button (the finger covers the pointer spot).
pub(crate) const PLAY_HOLD: &str = "play-hold";
/// The least width of the version menu (the rows grow with their label).
pub(crate) const VERSION_MENU_WIDTH: f32 = 280.0;

/// The action of one row of the version menu.
pub(crate) fn version_action(id: &str) -> Action {
    Action::from(format!("ver:{id}").as_str())
}

/// The rows of the Play button's version menu: only the versions in the core's order, the default one checked. No cover,
/// no watched state, no play row (design rule 13). The caller opens nothing for fewer than two versions.
pub(crate) fn version_entries(versions: &[swiftly_vm::VersionOption]) -> Vec<PopEntry> {
    versions
        .iter()
        .map(|v| {
            PopEntry::Item(
                MenuItem::new(version_action(&v.id), v.label.clone()).checked(v.is_default),
            )
        })
        .collect()
}

/// The primary button: white surface, label left, play triangle right (`PrimaryButtonStyle`); tv uses the focus pill.
pub(crate) fn play_button(k: &Kit, h: &Head, action: &str) -> Node {
    let lk = &k.lk;
    let on = h.enabled;
    // The Mac's `DetailPlayButton` has no disabled look: it stays white (a press without an episode does nothing).
    let (fg, bg) = if on || lk.form == Form::Desktop {
        (color::SURFACE_BASE, color::TEXT_PRIMARY)
    } else {
        (color::TEXT_TERTIARY, color::SURFACE_CONTROL)
    };
    if lk.form == Form::Tv {
        // `ThemedButtonStyle`: 76 high, 40 side, corner 16, white 10 % at rest, white and `reason` text when focused.
        let rest = if on {
            color::TEXT_PRIMARY
        } else {
            color::TEXT_TERTIARY
        };
        let label = focus_tint(
            txt(k.cx, &h.label, tv::text::BUTTON, rest, Some(1)),
            color(rest),
            color(color::SURFACE_BASE),
        );
        let tri = focus_tint(
            k.icons.node("play.fill", 30.0, false, color(rest)),
            color(rest),
            color(color::SURFACE_BASE),
        );
        let row = Node::hstack(Align::Center, Some(10.0), vec![tri, label])
            .padding(ins(0.0, 40.0, 0.0, 40.0))
            .frame(None, Some(tv::BUTTON_HEIGHT), Alignment::CENTER);
        let surface = Node::rect(
            if on {
                Color::new(1.0, 1.0, 1.0, swiftly_ui::tuning::FOCUS_BUTTON_REST_ALPHA)
            } else {
                color(color::SURFACE_CONTROL)
            },
            16.0,
        )
        .paint(Paint::FocusFill {
            color: Color::WHITE,
            radius: 16.0,
        });
        let n = row
            .background(surface, Alignment::CENTER)
            .key("play")
            .on_tap(Action::from(action));
        // Long-press select: the versions (design rule 13), on every form, only when there is a choice.
        let n = with_versions_hold(n, h);
        return n.focusable(focus_id("play"), Some(FocusLook::tile(16.0)));
    }
    if lk.form == Form::Desktop {
        // `DetailPlayButton`: 280 x 56, white, corner 10, play 18 then the label 17 semibold, 10 apart, centred.
        let tri = k.icons.node("play.fill", 18.0, false, color(fg));
        let label = txt(k.cx, &h.label, weight(lk.body, 17.0, 600), fg, Some(1));
        let row = Node::hstack(Align::Center, Some(10.0), vec![tri, label]).frame(
            Some(desktop::DETAIL_PRIMARY_WIDTH),
            Some(desktop::DETAIL_BUTTON_HEIGHT),
            Alignment::CENTER,
        );
        // Hover: white 88 % (a 12 % ground surface over the white); press 0.97 / 0.85; right click = the tile menu.
        let n = row
            .background(Node::rect(color(bg), 10.0), Alignment::CENTER)
            .key("play")
            .on_tap(Action::from(action))
            // Right click lists only the versions; with one version nothing opens.
            .on_secondary(Action::from(PLAY_MENU));
        // A long press (touch) lists them too, but only when there is a choice: else a slow click must still play.
        let n = with_versions_hold(n, h);
        return if on {
            n.hover_surface(rgba(color::SURFACE_BASE, 0.12), 10.0)
                .press_style(PressStyle::Button)
        } else {
            n.disabled(false).press_style(PressStyle::None)
        };
    }
    let (w, height, label_st): (Option<f32>, f32, _) =
        (None, touch::CONTROL_HEIGHT, weight(lk.body, 17.0, 600));
    let label = txt(k.cx, &h.label, label_st, fg, Some(1)).layout_priority(1.0);
    let tri = k.icons.node("play.fill", 12.0, false, color(fg));
    let row = Node::hstack(Align::Center, Some(12.0), vec![label, Node::spacer(), tri])
        .padding(ins(0.0, 20.0, 0.0, 18.0));
    let row = match w {
        Some(w) => row.frame(Some(w), Some(height), Alignment::CENTER),
        None => wide(
            row.frame(None, Some(height), Alignment::CENTER),
            Alignment::CENTER,
        ),
    };
    let n = row
        .background(Node::rect(color(bg), 10.0), Alignment::CENTER)
        .key("play")
        .on_tap(Action::from(action));
    with_versions_hold(n, h)
}

/// The Play button takes the long press (the version menu) only when the core lists two or more versions. A long
/// press fires on hold and suppresses the tap, so with one version it would swallow a slow click.
pub(crate) fn with_versions_hold(n: Node, h: &Head) -> Node {
    if h.versions {
        n.on_long_press(Action::from(PLAY_HOLD))
    } else {
        n
    }
}

/// Height of the remaining-time line's slot (12 pt text).
const RESUME_TEXT_SLOT: f32 = 16.0;

/// Remaining time (or the runtime) and the 4 pt progress bar under the button. Both slots are always there, empty or
/// filled, so a title's first answer (runtime, resume point) moves nothing under them.
pub(crate) fn resume_info(k: &Kit, h: &Head, width: Option<f32>) -> Vec<Node> {
    let mut v = Vec::new();
    v.push(match &h.remaining {
        Some(rest) => {
            let c = if k.lk.form == Form::Desktop {
                color::TEXT_TERTIARY
            } else {
                color::TEXT_SECONDARY
            };
            txt(k.cx, rest, weight(k.lk.small, 12.0, 400), c, Some(1)).frame(
                None,
                Some(RESUME_TEXT_SLOT),
                Alignment::LEADING,
            )
        }
        None => Node::fixed(1.0, RESUME_TEXT_SLOT),
    });
    let w = width.unwrap_or(k.env.size.w - 2.0 * k.lk.edge);
    v.push(match h.progress.filter(|p| *p > 0.0) {
        Some(p) => {
            let p = p.clamp(0.0, 1.0);
            Node::zstack(
                Alignment::LEADING,
                vec![
                    Node::rect(Color::new(1.0, 1.0, 1.0, 0.18), 2.0).frame(
                        Some(w),
                        Some(4.0),
                        Alignment::CENTER,
                    ),
                    Node::rect(color(crate::look_glow::accent()), 2.0).frame(
                        Some(w * p),
                        Some(4.0),
                        Alignment::CENTER,
                    ),
                ],
            )
        }
        None => Node::fixed(w, 4.0),
    });
    v
}

fn action_button(k: &Kit, key: &str, icon: &str, caption: &str, active: bool) -> Node {
    let lk = &k.lk;
    let tint = if active {
        crate::look_glow::accent()
    } else {
        color::TEXT_PRIMARY
    };
    match lk.form {
        Form::Touch => {
            // Icon 22 over the caption, no surface; the row distributes the fields (`ActionButton`, stretches).
            let ic = k
                .icons
                .node(icon, 22.0, !icon.ends_with(".fill"), color(tint))
                .frame(None, Some(36.0), Alignment::CENTER);
            let cap = txt_center(
                k.cx,
                caption,
                weight(lk.small, 12.0, 400),
                if active {
                    crate::look_glow::accent()
                } else {
                    color::TEXT_SECONDARY
                },
                1,
            );
            wide(
                Node::vstack(Align::Center, Some(2.0), vec![ic, cap]),
                Alignment::CENTER,
            )
            .key(key)
            .on_tap(Action::from(key))
        }
        Form::Desktop => {
            // `DetailIconButton`: 48 x 56, glyph only (no field), 85 % white at rest, accent when on.
            let c = if active {
                color(crate::look_glow::accent())
            } else {
                rgba(color::TEXT_PRIMARY, 0.85)
            };
            k.icons
                .node(icon, 22.0, !icon.ends_with(".fill"), c)
                .frame(Some(48.0), Some(56.0), Alignment::CENTER)
                .a11y_label(swiftly_ui::a11y::Role::Button, caption)
                .key(key)
                .on_tap(Action::from(key))
                .tooltip(caption)
                .press_style(PressStyle::Button)
        }
        Form::Tv => {
            // `ThemedButtonStyle(onlySymbol)`: 76 square, corner 16, white 10 % at rest, `reason` glyph when focused.
            let ic = focus_tint(
                k.icons
                    .node(icon, 30.0, !icon.ends_with(".fill"), color(tint)),
                color(tint),
                color(color::SURFACE_BASE),
            )
            .frame(Some(76.0), Some(76.0), Alignment::CENTER);
            let surface = Node::rect(
                Color::new(1.0, 1.0, 1.0, swiftly_ui::tuning::FOCUS_BUTTON_REST_ALPHA),
                16.0,
            )
            .paint(Paint::FocusFill {
                color: Color::WHITE,
                radius: 16.0,
            });
            ic.background(surface, Alignment::CENTER)
                .a11y_label(swiftly_ui::a11y::Role::Button, caption)
                .key(key)
                .on_tap(Action::from(key))
                .focusable(focus_id(key), Some(FocusLook::tile(16.0)))
        }
    }
}

/// The row of small actions: watchlist, download, trailer, watched, more.
pub(crate) fn action_rail(k: &Kit, h: &Head) -> Node {
    let mut kids = Vec::new();
    // The Mac shows the watchlist button only while the watchlist is switched on (`DetailView.swift:644`).
    let watchlist =
        k.lk.form != Form::Desktop || crate::live::current().is_none_or(|w| w.watchlist_shown());
    if watchlist {
        kids.push(action_button(
            k,
            "favorite",
            if h.favorite {
                "bookmark-simple.fill"
            } else {
                "bookmark-simple"
            },
            &h.fav_caption,
            h.favorite,
        ));
    }
    // Touch and desktop have the "Laden" field next to Merkliste (desktop: the More list has it as well, but nobody looks
    // there for it); tv keeps it in the More list only.
    let state = h
        .download
        .filter(|_| matches!(k.lk.form, Form::Touch | Form::Desktop));
    if let Some(state) = state {
        let (icon, active) = match state {
            DownloadState::Ready => ("arrow-circle-down.fill", true),
            _ => ("arrow-circle-down", false),
        };
        kids.push(action_button(
            k,
            "download",
            icon,
            swiftly_l10n::tr("Laden"),
            active,
        ));
    }
    if h.trailer && k.lk.form != Form::Tv {
        kids.push(action_button(
            k,
            "trailer",
            "monitor-play",
            swiftly_l10n::tr("Trailer"),
            false,
        ));
    }
    // tvOS: "Gesehen" sits in the action panel, not in the row.
    if k.lk.form != Form::Tv {
        kids.push(action_button(
            k,
            "watched",
            if h.watched {
                "check-circle.fill"
            } else {
                "check-circle"
            },
            // The Mac's tooltip names what the click does (`DetailView.swift:659`).
            if k.lk.form == Form::Desktop {
                if h.watched {
                    swiftly_l10n::tr("Als ungesehen markieren")
                } else {
                    swiftly_l10n::tr("Als gesehen markieren")
                }
            } else {
                swiftly_l10n::tr("Gesehen")
            },
            h.watched,
        ));
    }
    kids.push(action_button(
        k,
        "more",
        "dots-three",
        swiftly_l10n::tr("Mehr"),
        false,
    ));
    let gap = match k.lk.form {
        Form::Touch => 8.0,
        Form::Desktop => 4.0,
        Form::Tv => 24.0,
    };
    let row = Node::hstack(Align::Start, Some(gap), kids);
    if k.lk.form == Form::Touch {
        wide(row, Alignment::LEADING)
    } else {
        row
    }
}

/// The overview, collapsed to three lines until tapped, and the "Regie" line.
/// Three quiet lines of the final size while the title has not answered (`DescriptionSlot`): the description arrives in
/// place, nothing under it moves.
fn description_slot(k: &Kit, mac: bool) -> Node {
    let (pitch, bar) = if mac {
        (14.0 * 1.21 + 4.5, 11.0)
    } else {
        let h = k.cx.text.borrow_mut().layout(
            "Ag",
            &TextStyle::from(k.lk.body),
            None,
            None,
            swiftly_text::Align::Start,
        );
        (h.height(), 11.0)
    };
    let width = match k.lk.form {
        Form::Touch => k.env.size.w - 2.0 * k.lk.edge,
        Form::Desktop => 620.0,
        Form::Tv => 900.0,
    };
    let line = |w: f32| {
        Node::rect(Color::new(1.0, 1.0, 1.0, 0.07), 4.0)
            .frame(Some(w), Some(bar), Alignment::CENTER)
            .frame(Some(w), Some(pitch), Alignment::LEADING)
    };
    Node::vstack(
        Align::Start,
        Some(0.0),
        vec![line(width), line(width), line(width * 0.6)],
    )
    .frame(Some(width), Some(pitch * 3.0), Alignment::TOP_LEADING)
}

pub(crate) fn description(k: &Kit, h: &Head, open: bool) -> Option<Node> {
    let mac = k.lk.form == Form::Desktop;
    let Some(text) = h.overview.as_ref() else {
        return h.overview_wait.then(|| description_slot(k, mac));
    };
    let lines = if open || mac { None } else { Some(3) };
    let width = match k.lk.form {
        Form::Touch => k.env.size.w - 2.0 * k.lk.edge,
        Form::Desktop => 620.0,
        Form::Tv => 900.0,
    };
    // Mac `overview`: 14, line spacing 4.5 (pitch about 1.55 of the size), cut by characters at 150 with an accent "Mehr"
    // right behind the last word; one tap opens the whole text.
    let style = if mac {
        TextStyle {
            line_height: swiftly_text::LineHeight::Points(14.0 * 1.21 + 4.5),
            ..TextStyle::from(weight(k.lk.body, 14.0, 400))
        }
    } else {
        TextStyle::from(k.lk.body)
    };
    let long = mac && text.chars().count() > 170;
    let shown: String = if long && !open {
        let head: String = text.chars().take(150).collect();
        let clean = head.rfind(' ').map_or(head.as_str(), |i| &head[..i]);
        format!("{clean}\u{2026} ")
    } else {
        text.clone()
    };
    let mut body = Node::text(
        k.cx,
        &shown,
        &style,
        color(color::TEXT_SECONDARY),
        lines,
        swiftly_text::Align::Start,
    )
    .frame(Some(width), None, Alignment::LEADING);
    // `withAnimation(Theme.leap)` around the toggle: the frame follows the text's height, the rest is clipped away.
    let mut target_h = None;
    if long && open {
        target_h = Some(
            k.cx.text
                .borrow_mut()
                .layout(
                    &shown,
                    &style,
                    Some(width),
                    None,
                    swiftly_text::Align::Start,
                )
                .height(),
        );
    }
    if long && !open {
        let l = k.cx.text.borrow_mut().layout(
            &shown,
            &style,
            Some(width),
            None,
            swiftly_text::Align::Start,
        );
        target_h = Some(l.height());
        if let Some(last) = l.lines().last() {
            let more_style = TextStyle::from(weight(k.lk.body, 14.0, 600));
            let more = Node::text(
                k.cx,
                swiftly_l10n::tr("Mehr"),
                &more_style,
                color(crate::look_glow::accent()),
                Some(1),
                swiftly_text::Align::Start,
            );
            // Swift sets "Mehr" as running text, so a word that does not fit on the last line wraps to a new one.
            let word =
                k.cx.text
                    .borrow_mut()
                    .layout(
                        swiftly_l10n::tr("Mehr"),
                        &more_style,
                        None,
                        None,
                        swiftly_text::Align::Start,
                    )
                    .lines()
                    .last()
                    .map_or(0.0, |w| w.width);
            if last.width + 4.0 + word > width {
                let pitch = 14.0 * 1.21 + 4.5;
                let rows = l.lines().len() as f32 + 1.0;
                target_h = Some(rows * pitch);
                body = body
                    .frame(Some(width), Some(rows * pitch), Alignment::TOP_LEADING)
                    .overlay(
                        more.padding(ins(last.top + pitch + 2.0, 0.0, 0.0, 0.0)),
                        Alignment::TOP_LEADING,
                    );
            } else {
                body = body.overlay(
                    more.padding(ins(last.top + 2.0, last.width + 4.0, 0.0, 0.0)),
                    Alignment::TOP_LEADING,
                );
            }
        }
    }
    if let Some(h) = target_h {
        body = body
            .animated_frame(
                Some(width),
                Some(h),
                Alignment::TOP_LEADING,
                swiftly_ui::feel::leap(),
            )
            .clipped();
    }
    let mut kids = vec![body.key("overview").on_tap(Action::from("overview"))];
    if !h.directors.is_empty() {
        let s = weight(k.lk.small, if mac { 13.0 } else { 12.0 }, 400);
        kids.push(Node::hstack(
            Align::Start,
            Some(if mac { 8.0 } else { 5.0 }),
            vec![
                txt(
                    k.cx,
                    swiftly_l10n::tr("Regie"),
                    s,
                    if mac {
                        color::TEXT_TERTIARY
                    } else {
                        color::TEXT_SECONDARY
                    },
                    Some(1),
                ),
                txt(
                    k.cx,
                    &h.directors.join(", "),
                    s,
                    color::TEXT_PRIMARY,
                    Some(1),
                ),
            ],
        ));
    }
    Some(Node::vstack(Align::Start, Some(8.0), kids))
}

pub(crate) fn gradient(from: [f32; 2], to: [f32; 2], a: Color, b: Color, w: f32, h: f32) -> Node {
    Node::rect(a, 0.0)
        .paint(Paint::Linear {
            gradient: LinearGradient {
                start: a,
                end: b,
                from,
                to,
            },
            radius: 0.0,
        })
        .frame(Some(w), Some(h), Alignment::CENTER)
}

/// The horizontal backdrop mask of the Mac: alpha at x (fraction of the width), `Backdrop.swift:59-85`.
pub(crate) const BACKDROP_H: [(f32, f32); 8] = [
    (0.0, 0.0),
    (0.15, 0.05),
    (0.29, 0.22),
    (0.45, 0.50),
    (0.57, 0.75),
    (0.70, 0.90),
    (0.85, 0.98),
    (1.0, 1.0),
];
/// The vertical mask: opaque to half the height, then running out.
pub(crate) const BACKDROP_V: [(f32, f32); 8] = [
    (0.0, 1.0),
    (0.50, 1.0),
    (0.60, 0.88),
    (0.70, 0.62),
    (0.80, 0.34),
    (0.89, 0.14),
    (0.95, 0.04),
    (1.0, 0.0),
];

pub(crate) fn curve_at(c: &[(f32, f32)], t: f32) -> f32 {
    c.windows(2)
        .find(|p| t <= p[1].0)
        .map_or(c[c.len() - 1].1, |p| {
            p[0].1 + (p[1].1 - p[0].1) * ((t - p[0].0) / (p[1].0 - p[0].0)).clamp(0.0, 1.0)
        })
}

/// The page ground (mood colour) at `(x fraction of the page, y points)`; the plain ground without hues.
pub(crate) fn mood_sampler(tones: &[f64], since: f32) -> impl Fn(f32, f32) -> Color {
    let ground = color(color::SURFACE_BASE);
    let mesh =
        (!tones.is_empty()).then(|| swiftly_images::mood::title_mesh(tones, f64::from(since)));
    let total = since + swiftly_images::mood::RUN_OUT as f32;
    move |xf: f32, y: f32| {
        let Some(mesh) = &mesh else { return ground };
        let (rows, cols) = (mesh.rows, mesh.columns);
        let at = |r: usize, c: usize| mesh.points[r * cols + c].color;
        let r = (0..rows - 1)
            .find(|&r| y <= mesh.points[(r + 1) * cols].y * total)
            .unwrap_or(rows - 2);
        let (ya, yb) = (
            mesh.points[r * cols].y * total,
            mesh.points[(r + 1) * cols].y * total,
        );
        let t = if yb > ya {
            f64::from(((y - ya) / (yb - ya)).clamp(0.0, 1.0))
        } else {
            0.0
        };
        let cf = (xf.clamp(0.0, 1.0) * (cols - 1) as f32).min((cols - 1) as f32 - 0.001);
        let (c, u) = (cf.floor() as usize, f64::from(cf.fract()));
        let mix = |a: f64, b: f64, f: f64| a + (b - a) * f;
        let pick = |c: usize| {
            let (p, q) = (at(r, c), at(r + 1, c));
            (mix(p.r, q.r, t), mix(p.g, q.g, t), mix(p.b, q.b, t))
        };
        let (l, rr) = (pick(c), pick(c + 1));
        Color::new(
            mix(l.0, rr.0, u) as f32,
            mix(l.1, rr.1, u) as f32,
            mix(l.2, rr.2, u) as f32,
            1.0,
        )
    }
}

/// The cover of the Mac backdrop as one small picture: per texel the page colour (`sample`) with alpha `1 - h(x) * v(y)`
/// (the two multiplied masks, `Backdrop.swift:59-85`). The Mac lays a mask over the picture; here the GPU stretches this
/// picture with bilinear filtering over the whole backdrop, so the fade is smooth in both directions: no seams where
/// pieces meet, no steps where a strip ends, and the renderer adds the noise that keeps the 8-bit ramp from banding.
/// The ends of both axes are sampled exactly on the edge, so the foot is fully opaque and the left edge fully covered.
/// `None` when the image page is full.
fn backdrop_cover(
    cx: &Cx,
    key: String,
    sample: &dyn Fn(f32, f32) -> Color,
    page_w: f32,
    bw: f32,
    height: f32,
) -> Option<ImageId> {
    const COLUMNS: usize = 96;
    let cache_key = (key, 0);
    if let Some(hit) = cx.icon_cache.borrow().get(&cache_key) {
        return *hit;
    }
    let rows = (height / 4.0).ceil() as usize;
    let mut px = Vec::with_capacity(COLUMNS * rows * 4);
    for j in 0..rows {
        let t = j as f32 / (rows - 1) as f32;
        let (y, v) = (t * height, curve_at(&BACKDROP_V, t));
        for i in 0..COLUMNS {
            let x = i as f32 / (COLUMNS - 1) as f32;
            let c = sample((page_w - bw + x * bw) / page_w, y);
            let a = 1.0 - curve_at(&BACKDROP_H, x) * v;
            px.extend([c.r, c.g, c.b, a].map(|f| (f.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        }
    }
    let id = cx.add_image(COLUMNS as u32, rows as u32, &px);
    cx.icon_cache.borrow_mut().insert(cache_key, id);
    id
}

/// The Mac backdrop: the picture right aligned and 454 high, covered by the page colour with alpha `1 - h(x) * v(y)`.
/// The cover takes the page's colour as the page draws it this frame (held while the push slides in, faded in with
/// `mood.1`), never the final tone ahead of it: before, the cover was in the new tone while the page behind was still
/// black, so the picture showed as a hard-edged block (ledger row d-page1).
fn desktop_backdrop(k: &Kit, h: &Head, w: f32) -> Node {
    let bw = (w * 0.62).max(520.0).min(w);
    let (held, fade) = k.mood.clone();
    let tones = if held {
        Vec::new()
    } else {
        k.art.tones_for_head(h)
    };
    let mood = mood_sampler(&tones, HERO_DESKTOP);
    let ground = color(color::SURFACE_BASE);
    let hues = tones
        .iter()
        .fold(0u64, |a, t| a.rotate_left(7) ^ t.to_bits());
    // The cover in the colour `ground + (mood - ground) * a`.
    let layer = |a: f32| {
        let mood = &mood;
        let sample = move |xf: f32, y: f32| {
            let m = mood(xf, y);
            Color::new(
                ground.r + (m.r - ground.r) * a,
                ground.g + (m.g - ground.g) * a,
                ground.b + (m.b - ground.b) * a,
                1.0,
            )
        };
        let key = format!(
            "backdrop:{}:{}:{hues:x}:{}",
            h.id,
            (bw / w * 1000.0).round(),
            (a * 64.0).round()
        );
        faded_backdrop(
            k,
            h.image.as_ref(),
            &h.stand,
            &h.id,
            w,
            bw,
            HERO_DESKTOP,
            &sample,
            key,
        )
    };
    match fade {
        // While the tone fades in: the picture under the ground's cover, and the picture under the tone's cover on top of
        // it at the fade's opacity. The picture is opaque, so this is the same pixel as one cover of the mixed colour; the
        // fade moves at draw time and the page is not built again for it.
        Some(f) if !tones.is_empty() => Node::zstack(
            Alignment::TOP_LEADING,
            vec![layer(0.0), layer(1.0).driven_by(std::rc::Rc::new(f))],
        )
        .frame(Some(w), Some(HERO_DESKTOP), Alignment::TOP_LEADING),
        _ => layer(1.0),
    }
}

/// A page backdrop like `Backdrop` + `BackdropsFade` on the Mac: the picture `bw` wide and `height` high, right aligned
/// in a page `w` wide, covered by the colour the page has behind it (`sample`, at x as a fraction of the page and y in
/// points) with alpha `1 - h(x) * v(y)`. The cover ends in the page's own colour on the left and at the foot, so no edge
/// of the picture shows on a page that has a tint of its own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn faded_backdrop(
    k: &Kit,
    image: Option<&swiftly_vm::ImageRef>,
    stand: &Stand,
    id: &str,
    w: f32,
    bw: f32,
    height: f32,
    sample: &dyn Fn(f32, f32) -> Color,
    key: String,
) -> Node {
    let img = k.art.hero_for(image, stand, id, bw, height);
    let cover = match backdrop_cover(k.cx, key, sample, w, bw, height) {
        Some(id) => Node::ramp_image(id, bw, height),
        None => strip_cover(sample, w, bw, height),
    };
    let covered = img.overlay(cover, Alignment::TOP_LEADING);
    Node::hstack(Align::Start, Some(0.0), vec![Node::spacer(), covered]).frame(
        Some(w),
        Some(height),
        Alignment::TOP_LEADING,
    )
}

/// The same cover as 6 point strips of horizontal gradients, for a full image page.
fn strip_cover(sample: &dyn Fn(f32, f32) -> Color, w: f32, bw: f32, height: f32) -> Node {
    let band = 6.0_f32;
    let n = (height / band).ceil() as usize;
    let bands: Vec<Node> = (0..n)
        .map(|i| {
            let (y0, y1) = (i as f32 * band, ((i + 1) as f32 * band).min(height));
            let ym = (y0 + y1) * 0.5;
            let v = curve_at(&BACKDROP_V, ym / height);
            let stops: Vec<(f32, Color)> = BACKDROP_H
                .iter()
                .map(|&(x, a)| {
                    let c = sample((w - bw + x * bw) / w, ym);
                    (x, Color::new(c.r, c.g, c.b, 1.0 - a * v))
                })
                .collect();
            Node::rect(Color::CLEAR, 0.0)
                .paint(Paint::Stops {
                    stops,
                    vertical: false,
                    radius: 0.0,
                })
                .frame(Some(bw), Some(y1 - y0), Alignment::CENTER)
        })
        .collect();
    Node::vstack(Align::Start, Some(0.0), bands)
}

/// The hero: picture with the page's ground running out at the foot, title and the quiet line on it (touch, desktop);
/// the tv hero is the backdrop on the trailing side with the text block on the left.
/// Design name: DetailHero
pub(crate) fn hero(k: &Kit, h: &Head, buttons: Vec<Node>) -> Node {
    let lk = &k.lk;
    let ground = color::SURFACE_BASE;
    let clear = rgba(ground, 0.0);
    let w = k.env.size.w;
    match lk.form {
        Form::Touch => {
            let height = if lk.pad { 420.0 } else { HERO_TOUCH };
            // `HeroRunOut`: the ground with the coverage steps, and the mood mesh of the rows above the foot laid over it
            // with the same coverage.
            let cover = [
                (0.0_f32, 0.0_f32),
                (0.32, 0.28),
                (0.56, 0.58),
                (0.78, 0.85),
                (1.0, 1.0),
            ];
            let coverage = move |f: f32| -> f32 {
                cover.windows(2).find(|p| f <= p[1].0).map_or(1.0, |p| {
                    p[0].1 + (p[1].1 - p[0].1) * (f - p[0].0) / (p[1].0 - p[0].0)
                })
            };
            let stops: Vec<(f32, f32)> = cover.iter().map(|&(loc, op)| (loc, op)).collect();
            let mut run = ramp(ground, &stops, 1.0, w, 240.0);
            let tones = k.art.tones_for_head(h);
            if !tones.is_empty() {
                let since = height;
                let mood = mood_strips(
                    &tones,
                    since,
                    (since - 240.0, since),
                    since - 240.0,
                    w,
                    move |y| coverage((y - (since - 240.0)) / 240.0),
                );
                run = run.overlay(mood, Alignment::TOP_LEADING);
            }
            let info = Node::vstack(
                Align::Start,
                Some(4.0),
                vec![
                    txt(
                        k.cx,
                        &h.title,
                        weight(touch::text::TITLE_LARGE, 30.0, 700),
                        color::TEXT_PRIMARY,
                        Some(2),
                    ),
                    txt(
                        k.cx,
                        &h.secondary,
                        weight(lk.small, 12.0, 400),
                        color::TEXT_SECONDARY,
                        Some(1),
                    ),
                ],
            )
            .padding(ins(0.0, lk.edge, 16.0, lk.edge));
            let img = k
                .art
                .node_for(h.image.as_ref(), true, &h.id, w, height, 0.0);
            img.overlay(run, Alignment::BOTTOM)
                .overlay(info, Alignment::BOTTOM_LEADING)
        }
        Form::Desktop => {
            // `DetailHero`: the block sits at 36 / 172; the backdrop is right aligned, `max(62 % page, 520)` wide and 454 high,
            // faded by two multiplied masks (`Backdrop.swift:59-85`), over the mood colour of the page.
            let backdrop = desktop_backdrop(k, h, w);
            // The 700 pt column never outgrows the page: a narrow window (the minimum is 900 pt with the sidebar) shrinks it, so
            // a long title scales and then ends in an ellipsis inside the window instead of running out of it.
            let col_w = 700.0_f32.min((w - 2.0 * lk.edge).max(240.0));
            let mut col = vec![
                txt(
                    k.cx,
                    &h.title,
                    fitted_hero_title(k.cx, &h.title, col_w, 44.0),
                    color::TEXT_PRIMARY,
                    Some(1),
                )
                .frame(Some(col_w), Some(44.0), Alignment::LEADING),
                txt(
                    k.cx,
                    &h.secondary,
                    weight(lk.small, 14.0, 400),
                    color::TEXT_SECONDARY,
                    Some(1),
                )
                .padding(ins(12.0, 0.0, 0.0, 0.0)),
            ];
            col.extend(buttons);
            let block = Node::vstack(Align::Start, Some(0.0), col)
                .frame(Some(col_w), None, Alignment::TOP_LEADING)
                .padding(ins(desktop::DETAIL_TOP, lk.edge, 0.0, 0.0));
            block
                .frame(Some(w), None, Alignment::TOP_LEADING)
                .background(backdrop, Alignment::TOP_LEADING)
        }
        Form::Tv => {
            let bw = 1280.0;
            let img = k
                .art
                .node_for(h.image.as_ref(), true, &h.id, bw, tv::HERO_HEIGHT, 0.0);
            let side = gradient(
                [0.0, 0.5],
                [0.45, 0.5],
                color(ground),
                clear,
                bw,
                tv::HERO_HEIGHT,
            );
            let foot = gradient(
                [0.5, 0.55],
                [0.5, 1.0],
                clear,
                color(ground),
                bw,
                tv::HERO_HEIGHT,
            );
            let back = img
                .overlay(side, Alignment::TOP_LEADING)
                .overlay(foot, Alignment::TOP_LEADING);
            let right = Node::hstack(Align::Start, Some(0.0), vec![Node::spacer(), back]).frame(
                None,
                Some(tv::HERO_HEIGHT),
                Alignment::TOP_LEADING,
            );
            let mut col = vec![
                txt(
                    k.cx,
                    &h.title,
                    tv::text::PLAYER_TITLE,
                    color::TEXT_PRIMARY,
                    Some(1),
                ),
                txt(
                    k.cx,
                    &h.secondary,
                    tv::text::BODY,
                    color::TEXT_SECONDARY,
                    Some(1),
                )
                .padding(ins(8.0, 0.0, 0.0, 0.0)),
            ];
            col.extend(buttons);
            let info = Node::vstack(Align::Start, Some(0.0), col)
                .frame(Some(1000.0), None, Alignment::TOP_LEADING)
                .padding(ins(tv::CONTENT_TOP, lk.edge, 0.0, 0.0));
            fill_frame(right, Alignment::TOP_LEADING)
                .frame(None, Some(tv::HERO_HEIGHT + 120.0), Alignment::TOP_LEADING)
                .overlay(info, Alignment::TOP_LEADING)
        }
    }
}

/// The body under the hero on touch: proof row, button + action row, description (`ItemDetailView.body`).
pub(crate) fn body_touch(k: &Kit, h: &Head, open: bool) -> Node {
    let mut btn = vec![wide(play_button(k, h, "play"), Alignment::CENTER)];
    btn.extend(resume_info(k, h, None));
    let mut block = vec![
        proof_row(k, h),
        Node::vstack(
            Align::Start,
            Some(touch::ACTION_GAP),
            vec![
                Node::vstack(Align::Start, Some(8.0), btn),
                action_rail(k, h),
            ],
        )
        .padding(ins(0.0, 0.0, 8.0, 0.0)),
    ];
    if let Some(d) = description(k, h, open) {
        block.push(d);
    }
    Node::vstack(Align::Start, Some(touch::BLOCK_GAP), block)
        .padding(ins(4.0, k.lk.edge, 0.0, k.lk.edge))
}

/// The button blocks inside the Mac / tv hero (chips, button row, progress, overview).
pub(crate) fn hero_buttons(k: &Kit, h: &Head, open: bool) -> Vec<Node> {
    let lk = &k.lk;
    let tvf = lk.form == Form::Tv;
    let primary_w = if tvf {
        None
    } else {
        Some(desktop::DETAIL_PRIMARY_WIDTH)
    };
    let mut v = vec![
        proof_row(k, h).padding(ins(if tvf { 24.0 } else { 14.0 }, 0.0, 0.0, 0.0)),
        // Mac: play, an 8 pt spacer, then the icons, 4 apart (`DetailPageMetric` button rail).
        Node::hstack(
            Align::Center,
            Some(if tvf { 24.0 } else { 4.0 }),
            if tvf {
                vec![play_button(k, h, "play"), action_rail(k, h)]
            } else {
                vec![
                    play_button(k, h, "play"),
                    Node::fixed(8.0, 1.0),
                    action_rail(k, h),
                ]
            },
        )
        .padding(ins(if tvf { 32.0 } else { 20.0 }, 0.0, 0.0, 0.0)),
    ];
    // Mac `DetailView.block`: the progress bar and the remaining time stand only when the title has been started
    // (progress and a remaining text); a fresh film or a series without a resume point has no such block at all, and
    // the description follows the buttons directly.
    if tvf || (h.progress.is_some_and(|p| p > 0.0) && h.remaining.is_some()) {
        let info = resume_info(k, h, primary_w.or(Some(420.0)));
        v.push(
            Node::vstack(Align::Start, Some(6.0), info.into_iter().rev().collect())
                .padding(ins(16.0, 0.0, 0.0, 0.0)),
        );
    }
    if !tvf && let Some(m) = &h.message {
        // `HintStrip`: a capsule 34 high on `raised` with a 1 px `margin` border; the screen withdraws it after 3 s.
        let strip = txt(
            k.cx,
            m,
            weight(k.lk.body, 15.0, 400),
            color::TEXT_PRIMARY,
            Some(1),
        )
        .padding(ins(0.0, 14.0, 0.0, 14.0))
        .frame(None, Some(34.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_RAISED), 17.0).paint(Paint::Stroke {
                color: color(color::SURFACE_FOCUS),
                width: 1.0,
                radius: 17.0,
            }),
            Alignment::CENTER,
        )
        .a11y_label(swiftly_ui::a11y::Role::Status, m.as_str())
        .key("message")
        .on_tap(Action::from("dismiss"))
        .appear_from(0.97, 0.0)
        .exit_to(0.97, 0.0);
        v.push(strip.padding(ins(12.0, 0.0, 0.0, 0.0)));
    }
    if !tvf && let Some(d) = description(k, h, open) {
        v.push(d.padding(ins(36.0, 0.0, 0.0, 0.0)));
    }
    v
}

// ---- rails -----------------------------------------------------------------------------------------------------------

pub(crate) fn rail_title(k: &Kit, s: &str) -> Node {
    txt(k.cx, s, k.lk.rail, color::TEXT_PRIMARY, Some(1))
        .a11y(swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Heading, s).with_level(2))
}

fn h_scroll(k: &Kit, kids: Vec<Node>, spacing: f32, height: f32) -> Node {
    let headroom = if k.lk.form == Form::Tv {
        swiftly_ui::tuning::FOCUS_HEADROOM_PT
    } else {
        0.0
    };
    let strip =
        Node::hstack(Align::Start, Some(spacing), kids).padding(ins(headroom, 0.0, headroom, 0.0));
    Node::scroll(
        Axis::Horizontal,
        None,
        strip.padding(ins(0.0, 0.0, 0.0, 0.0)),
    )
    .frame(None, Some(height + 2.0 * headroom), Alignment::TOP_LEADING)
}

fn focus_section(n: Node, k: &Kit, key: &str) -> Node {
    if k.lk.form == Form::Tv {
        n.focus_scope(swiftly_ui::ScopeSpec::section(focus_id(key)))
    } else {
        n
    }
}

/// A section: heading over a horizontal row, both inset by the page edge.
pub(crate) fn segment(
    k: &Kit,
    key: &str,
    title: &str,
    kids: Vec<Node>,
    spacing: f32,
    height: f32,
) -> Node {
    let edge = k.lk.edge;
    let row = Node::hstack(Align::Start, Some(spacing), kids).padding(ins(0.0, edge, 0.0, edge));
    segment_row(k, key, title, row, height)
}

/// [`segment`] whose `count` tiles of one `item` size are built only when they near the window (`build(i)` makes tile
/// `i`), like the home rails: a tile asks for its picture when it is built, so an eager row asks for every picture at
/// once and each arrival rebuilds the whole page while it scrolls. The tv keeps every tile (focus moves by the tree).
#[allow(clippy::too_many_arguments)]
pub(crate) fn segment_lazy(
    k: &Kit,
    key: &str,
    title: &str,
    count: usize,
    item: Size,
    spacing: f32,
    height: f32,
    build: impl Fn(usize) -> Node + 'static,
) -> Node {
    let edge = k.lk.edge;
    let row = if k.lk.form == Form::Tv {
        Node::hstack(Align::Start, Some(spacing), (0..count).map(build).collect())
            .padding(ins(0.0, edge, 0.0, edge))
    } else {
        Node::lazy_stack(Axis::Horizontal, spacing, count, item, edge, edge, build)
    };
    segment_row(k, key, title, row, height)
}

fn segment_row(k: &Kit, key: &str, title: &str, row: Node, height: f32) -> Node {
    let edge = k.lk.edge;
    let headroom = if k.lk.form == Form::Tv {
        swiftly_ui::tuning::FOCUS_HEADROOM_PT
    } else {
        0.0
    };
    // The row scrolls sideways and clips what leaves it, so a tile that grows on hover needs room above and below it:
    // the Mac row pads its content by 4 points vertically ("so the tiles are not clipped at the top when they grow on
    // hover", `PagingRail` in `MacComponents.swift`).
    let grow = if k.lk.form == Form::Desktop {
        hover_room(k.lk.poster.h)
    } else {
        0.0
    };
    let mut scroll = Node::scroll(
        Axis::Horizontal,
        None,
        row.padding(ins(headroom + grow, 0.0, headroom + grow, 0.0)),
    )
    .key(format!("rail-row:{key}").as_str())
    .frame(
        None,
        Some(height + 2.0 * (headroom + grow)),
        Alignment::TOP_LEADING,
    );
    let _ = h_scroll;
    if k.lk.form == Form::Desktop {
        RAIL_KEYS.with(|keys| {
            let mut keys = keys.borrow_mut();
            if !keys.iter().any(|x| x == key) {
                keys.push(key.to_owned());
            }
        });
        // Mac `PagingRail`: arrows of 34 x 34 over the middle of the images while the pointer is on the rail, none
        // where there is nothing to fetch. Both overlay slots stay so the scroll view keeps its identity and offset.
        let (show, left, right) = RAIL_HOVER.with(|h| match &*h.borrow() {
            Some((hovered, l, r)) if hovered == key => (true, *l, *r),
            _ => (false, false, false),
        });
        let arrow = |asset: &str, label: &str, action: String, trailing: bool| {
            let at = grow + k.lk.poster.h / 2.0 - 17.0;
            let b = k
                .icons
                .node(asset, 15.0, false, color(color::TEXT_PRIMARY))
                .frame(Some(34.0), Some(34.0), Alignment::CENTER)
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
                .key(action.as_str())
                .on_tap(Action::from(action.as_str()))
                .appear_from(1.0, 0.0)
                .exit_to(1.0, 0.0)
                .opacity(1.0, swiftly_ui::feel::arrow());
            fill_frame(
                b.padding(if trailing {
                    ins(at, 0.0, 0.0, 6.0)
                } else {
                    ins(at, 6.0, 0.0, 0.0)
                }),
                if trailing {
                    Alignment::TOP_TRAILING
                } else {
                    Alignment::TOP_LEADING
                },
            )
        };
        let none = || Node::fixed(0.0, 0.0);
        scroll = scroll.overlay(
            if show && left {
                arrow(
                    "caret-left",
                    swiftly_l10n::tr("Zur\u{fc}ckbl\u{e4}ttern"),
                    format!("page.l:{key}"),
                    false,
                )
            } else {
                none()
            },
            Alignment::TOP_LEADING,
        );
        scroll = scroll.overlay(
            if show && right {
                arrow(
                    "caret-right",
                    swiftly_l10n::tr("Weiterbl\u{e4}ttern"),
                    format!("page.r:{key}"),
                    true,
                )
            } else {
                none()
            },
            Alignment::TOP_TRAILING,
        );
    }
    let n = Node::vstack(
        Align::Start,
        Some(if k.lk.form == Form::Tv { 20.0 } else { 12.0 }),
        vec![
            rail_title(k, title)
                .frame(
                    Some((k.env.size.w - 2.0 * edge).max(40.0)),
                    None,
                    Alignment::LEADING,
                )
                .padding(ins(0.0, edge, 0.0, edge)),
            scroll,
        ],
    )
    .frame(Some(k.env.size.w), None, Alignment::TOP_LEADING)
    .key(key);
    let n = if k.lk.form == Form::Desktop {
        n.on_hover(Action::from(format!("rail:{key}").as_str()))
    } else {
        n
    };
    focus_section(n, k, key)
}

/// `NetworkImage(symbolText:)`: a title the server has no picture for (a live page, so a hub is attached) shows its
/// character, a TV for series and episodes and a film strip for the rest (`Item.tileCharacter`), 22 pt in the font
/// colour on the area ground, instead of a borrowed demo poster.
pub(crate) fn placeholder_symbol(k: &Kit, t: &Tile, size: Size) -> Option<Node> {
    if k.lk.form != Form::Desktop || t.image.is_some() || k.art.hub.borrow().is_none() {
        return None;
    }
    let glyph = tile_character_icon(t.facts.kind.as_deref(), t.facts.series_id.as_deref());
    Some(
        Node::rect(color(color::SURFACE_CONTROL), k.lk.corner)
            .frame(Some(size.w), Some(size.h), Alignment::CENTER)
            .overlay(
                k.icons.node(glyph, 22.0, true, color(color::TEXT_PRIMARY)),
                Alignment::CENTER,
            ),
    )
}

/// The drawn symbol for `swiftly_rules::display_rules::tile_character` ("tv" / "film").
pub(crate) fn tile_character_icon(kind: Option<&str>, series_id: Option<&str>) -> &'static str {
    match swiftly_rules::display_rules::tile_character(kind, series_id) {
        "tv" => "television",
        _ => "film-strip",
    }
}

pub(crate) fn poster_tile(k: &Kit, t: &Tile, key: &str, landscape: bool) -> Node {
    let lk = &k.lk;
    let size = if landscape {
        Size::new(lk.poster.h * 16.0 / 9.0, lk.poster.h * 0.72)
    } else {
        lk.poster
    };
    let mut img = placeholder_symbol(k, t, size)
        .unwrap_or_else(|| {
            k.art.node_for(
                t.image.as_ref(),
                landscape,
                &t.id,
                size.w,
                size.h,
                lk.corner,
            )
        })
        .paint(Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: lk.corner,
        });
    if lk.form == Form::Desktop {
        // Mac `PosterCell(progress:, mark:)`: the corner mark (watched, open episodes, seasons) and the progress bar.
        if let Some(mark) = crate::browse::tile_mark(k.cx, k.icons, t) {
            img = img.overlay(mark, Alignment::TOP_TRAILING);
        }
        if let Some(share) = t.progress.filter(|p| *p > 0.0) {
            img = img.overlay(
                crate::home::progress_bar(size.w, lk.corner, share),
                Alignment::BOTTOM_LEADING,
            );
        }
        // Mac `PosterCell`: the picture alone grows 1.04 on hover (`.scaleEffect(hovers ? 1.04 : 1)` on the image area);
        // the title and the line under it stay where they are.
        img = img.hover_scale(swiftly_ui::feel::HOVER_TILE_SCALE);
    }
    let mut lines = vec![
        txt(k.cx, &t.title, lk.tile, color::TEXT_PRIMARY, Some(1)).frame(
            Some(size.w),
            None,
            Alignment::LEADING,
        ),
    ];
    if let Some(s) = &t.subtitle {
        lines.push(txt(k.cx, s, lk.small, color::TEXT_TERTIARY, Some(1)).frame(
            Some(size.w),
            None,
            Alignment::LEADING,
        ));
    }
    let mut n = Node::vstack(
        Align::Start,
        Some(8.0),
        vec![img, Node::vstack(Align::Start, Some(2.0), lines)],
    )
    .key(key)
    .on_tap(Action::from(format!("tile:{}", t.row_key).as_str()))
    .on_long_press(Action::from(format!("tilemenu:{}", t.row_key).as_str()));
    if lk.form == Form::Desktop {
        // A right click opens the tile menu.
        n = n.on_secondary(Action::from(format!("tilemenu:{}", t.row_key).as_str()));
    }
    if lk.form == Form::Tv {
        n = n.focusable(focus_id(key), Some(FocusLook::tile(lk.corner)));
    }
    n
}

fn tile_row_height(k: &Kit, landscape: bool) -> f32 {
    let h = if landscape {
        k.lk.poster.h * 0.72
    } else {
        k.lk.poster.h
    };
    h + 8.0 + 36.0
}

pub(crate) fn tile_rail(k: &Kit, key: &str, title: &str, tiles: &[Tile], landscape: bool) -> Node {
    let kids = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| poster_tile(k, t, &format!("{key}:{i}"), landscape))
        .collect();
    segment(
        k,
        key,
        title,
        kids,
        k.lk.tile_gap,
        tile_row_height(k, landscape),
    )
}

pub(crate) fn cast_rail(k: &Kit, cast: &[CastTile]) -> Node {
    if k.lk.form == Form::Desktop {
        // Mac `HeaderImage`: 84 circle, name 13 semibold (2 lines) and role 12 very quiet under it, left aligned, 22 apart.
        let kids = cast
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let key = format!("cast:{i}");
                let mut lines = vec![txt(
                    k.cx,
                    &c.name,
                    weight(k.lk.small, 13.0, 600),
                    color::TEXT_PRIMARY,
                    Some(2),
                )];
                if let Some(r) = c.role.as_ref().filter(|r| !r.is_empty()) {
                    lines.push(txt(
                        k.cx,
                        r,
                        weight(k.lk.small, 12.0, 400),
                        color::TEXT_TERTIARY,
                        Some(1),
                    ));
                }
                Node::vstack(
                    Align::Start,
                    Some(7.0),
                    vec![
                        k.art
                            .node_for(c.image.as_ref(), false, &c.id, 84.0, 84.0, 42.0),
                        Node::vstack(Align::Start, Some(1.0), lines),
                    ],
                )
                .frame(Some(84.0), None, Alignment::TOP_LEADING)
                .key(key.as_str())
                .on_tap(Action::from(format!("person:{}", c.row_key).as_str()))
                .hover_scale(swiftly_ui::feel::HOVER_TILE_SCALE)
            })
            .collect();
        return segment(
            k,
            "cast",
            swiftly_l10n::tr("Besetzung"),
            kids,
            22.0,
            84.0 + 7.0 + 15.0 * 2.0 + 14.0,
        );
    }
    let size = if k.lk.form == Form::Tv {
        150.0
    } else {
        touch::CAST_SIZE
    };
    let kids = cast
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let key = format!("cast:{i}");
            let mut lines = vec![txt_center(k.cx, &c.name, k.lk.tile, color::TEXT_PRIMARY, 2)];
            if let Some(r) = c.role.as_ref().filter(|r| !r.is_empty()) {
                lines.push(txt_center(k.cx, r, k.lk.small, color::TEXT_SECONDARY, 1));
            }
            let mut n = Node::vstack(
                Align::Center,
                Some(8.0),
                vec![
                    k.art
                        .node_for(c.image.as_ref(), false, &c.id, size, size, size / 2.0),
                    Node::vstack(Align::Center, Some(2.0), lines),
                ],
            )
            .frame(
                Some(size + if k.lk.form == Form::Tv { 30.0 } else { 0.0 }),
                None,
                Alignment::TOP,
            )
            .key(key.as_str())
            .on_tap(Action::from(format!("person:{}", c.id).as_str()));
            if k.lk.form == Form::Tv {
                n = n.focusable(focus_id(key.as_str()), Some(FocusLook::tile(size / 2.0)));
            }
            n
        })
        .collect();
    segment(
        k,
        "cast",
        swiftly_l10n::tr("Besetzung"),
        kids,
        if k.lk.form == Form::Tv { 30.0 } else { 14.0 },
        size + 8.0 + 70.0,
    )
}

/// "Datei": hairline-separated rows, label left, value right (`FileRow`, min height 36).
/// Design name: FileRow
pub(crate) fn file_excerpt(k: &Kit, b: &BottomPart) -> Option<Node> {
    let f = b.file.as_ref()?;
    if k.lk.form == Form::Desktop {
        // Mac `FileRow`: the values in one line, 22 apart, small very quiet under a hairline, 14 below it.
        let vals: Vec<Node> = f
            .rows
            .iter()
            .map(|r| txt(k.cx, &r.value, k.lk.small, color::TEXT_TERTIARY, Some(1)))
            .collect();
        let row = Node::hstack(Align::Start, Some(22.0), vals).padding(ins(14.0, 0.0, 0.0, 0.0));
        let line = Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(
            None,
            Some(1.0),
            Alignment::CENTER,
        );
        return Some(
            wide(row, Alignment::LEADING)
                .overlay(wide(line, Alignment::CENTER), Alignment::TOP)
                .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge)),
        );
    }
    let line =
        || Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::CENTER);
    let st = weight(
        k.lk.small,
        if k.lk.form == Form::Tv { 26.0 } else { 13.0 },
        400,
    );
    let mut kids = vec![
        rail_title(k, &f.title).padding(ins(0.0, 0.0, 8.0, 0.0)),
        wide(line(), Alignment::CENTER),
    ];
    for r in &f.rows {
        let row = Node::hstack(
            Align::Center,
            Some(14.0),
            vec![
                txt(k.cx, &r.label, st, color::TEXT_SECONDARY, Some(1)),
                Node::spacer(),
                txt(k.cx, &r.value, st, color::TEXT_PRIMARY, Some(1)),
            ],
        )
        .frame(None, Some(k.lk.row_height), Alignment::CENTER);
        kids.push(wide(row, Alignment::CENTER));
        kids.push(wide(line(), Alignment::CENTER));
    }
    Some(Node::vstack(Align::Start, Some(0.0), kids).padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge)))
}

/// "Ähnliche Titel" failed: heading and the retry hint (`DisturbHint`).
/// Design name: DisturbHint
fn disturbed(k: &Kit, title: &str, retry: &str) -> Node {
    let edge = k.lk.edge;
    let hint = Node::vstack(
        Align::Start,
        Some(8.0),
        vec![
            txt(
                k.cx,
                swiftly_l10n::tr("Das ging schief. Der Server antwortet nicht."),
                k.lk.body,
                color::TEXT_SECONDARY,
                Some(2),
            ),
            txt(
                k.cx,
                swiftly_l10n::tr("Erneut versuchen"),
                weight(k.lk.body, k.lk.body.size, 600),
                crate::look_glow::accent(),
                Some(1),
            )
            .key("retry")
            .on_tap(Action::from(retry)),
        ],
    );
    Node::vstack(Align::Start, Some(12.0), vec![rail_title(k, title), hint])
        .padding(ins(0.0, edge, 0.0, edge))
}

/// "Gesehen von" on Mac and tv (`WatcherAvatar`, `WatcherTile`): avatar with a ring track (white 18 %), initial 0.42 of the
/// inner disc semibold; Mac 60 with a 3 pt ring, 22 apart, tv 150 with a 5 pt ring and the name under it.
/// The accent arc runs from 12 o'clock clockwise (`Paint::Arc`, round caps). On tv name and caption fade in with the focus
/// (`opacity(focus ? 1 : 0)`, the 70 pt is reserved) and the tile grows with it.
/// Design name: WatcherAvatar
pub(crate) fn watchers_rail(k: &Kit, ws: &[swiftly_vm::WatcherTile]) -> Node {
    let tvf = k.lk.form == Form::Tv;
    let (size, line) = if tvf { (150.0, 5.0) } else { (60.0, 3.0) };
    let inner = if tvf {
        size - 2.0 * (line + 4.0)
    } else {
        size - 10.0
    };
    let items = ws
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let arc = w.ring.clamp(0.0, 1.0) as f32;
            let disc = txt_center(
                k.cx,
                &w.initial,
                weight(k.lk.rail, inner * 0.42, 600),
                color::TEXT_PRIMARY,
                1,
            )
            .frame(Some(inner), Some(inner), Alignment::CENTER)
            .background(
                Node::rect(color(color::SURFACE_RAISED), inner / 2.0),
                Alignment::CENTER,
            );
            let av = disc
                .frame(Some(size), Some(size), Alignment::CENTER)
                .paint(Paint::Stroke {
                    color: Color::new(1.0, 1.0, 1.0, 0.18),
                    width: line,
                    radius: size / 2.0,
                })
                .paint(Paint::Arc {
                    color: color(crate::look_glow::accent()),
                    width: line,
                    from: 0.0,
                    to: arc,
                });
            if tvf {
                let key = format!("watcher:{i}");
                let mut parts = Vec::new();
                if w.play_count > 1 {
                    parts.push(format!("{} ×", w.play_count));
                }
                if let (Some(done), Some(all)) = (w.watched_count, w.total_count)
                    && all > 0
                    && done < all
                {
                    parts.push(swiftly_l10n::t_args(
                        "%lld von %lld Folgen",
                        &[done.into(), all.into()],
                    ));
                } else if w.ring > 0.0 && w.ring < 1.0 {
                    parts.push(format!("{} %", (w.ring * 100.0).round() as i64));
                }
                if let Some(t) = &w.last_watched {
                    parts.push(t.clone());
                }
                let hidden = |c: swiftly_design::Colour| rgba(c, 0.0);
                let name = focus_tint(
                    txt_center(k.cx, &w.name, k.lk.tile, color::TEXT_PRIMARY, 1),
                    hidden(color::TEXT_PRIMARY),
                    color(color::TEXT_PRIMARY),
                );
                let cap = focus_tint(
                    txt_center(
                        k.cx,
                        &parts.join(" · "),
                        k.lk.small,
                        color::TEXT_SECONDARY,
                        1,
                    ),
                    hidden(color::TEXT_SECONDARY),
                    color(color::TEXT_SECONDARY),
                );
                let label = Node::vstack(Align::Center, Some(2.0), vec![name, cap])
                    .padding(ins(14.0, 0.0, 0.0, 0.0))
                    .frame(Some(260.0), Some(70.0), Alignment::TOP);
                let mut look = FocusLook::tile(size / 2.0);
                look.shadow = None;
                return Node::vstack(Align::Center, Some(0.0), vec![av, label])
                    .frame(Some(260.0), None, Alignment::TOP)
                    .key(key.as_str())
                    .focusable(focus_id(key.as_str()), Some(look));
            }
            av
        })
        .collect();
    segment(
        k,
        "watchers",
        swiftly_l10n::tr("Gesehen von"),
        items,
        if tvf { 0.0 } else { 22.0 },
        if tvf { size + 70.0 } else { size },
    )
}

/// Everything below the head of a movie page, in the Swift order: watchers, cast, extras, collections, similar, file.
pub(crate) fn bottom(k: &Kit, b: &BottomPart, pad_top: f32) -> Node {
    let mut kids = bottom_head(k, b);
    kids.extend(bottom_rest(k, b));
    bottom_stack(k, kids, pad_top)
}

/// The rows under the head, stacked as the page spaces its sections.
pub(crate) fn bottom_stack(k: &Kit, kids: Vec<Node>, pad_top: f32) -> Node {
    Node::vstack(Align::Start, Some(k.lk.sections), kids).padding(ins(pad_top, 0.0, 0.0, 0.0))
}

/// The rows the page can show before the fresh title has answered: who watched it and the cast. What the seed knows
/// stands in; a row that is still to come keeps its final height as a placeholder, so the real row replaces it in place.
pub(crate) fn bottom_head(k: &Kit, b: &BottomPart) -> Vec<Node> {
    let mut kids = Vec::new();
    if !b.watchers.is_empty() && k.lk.form != Form::Touch {
        kids.push(watchers_rail(k, &b.watchers));
    } else if !b.watchers.is_empty() {
        let av = 44.0;
        let items = b
            .watchers
            .iter()
            .map(|w| {
                let disc = txt_center(
                    k.cx,
                    &w.initial,
                    weight(k.lk.rail, 18.0, 600),
                    color::TEXT_PRIMARY,
                    1,
                )
                .frame(Some(av), Some(av), Alignment::CENTER)
                .background(
                    Node::rect(color(color::SURFACE_RAISED), av / 2.0),
                    Alignment::CENTER,
                );
                Node::vstack(
                    Align::Center,
                    Some(4.0),
                    vec![
                        disc,
                        txt_center(k.cx, &w.name, k.lk.small, color::TEXT_SECONDARY, 1),
                    ],
                )
                .frame(Some(64.0), None, Alignment::TOP)
            })
            .collect();
        kids.push(segment(
            k,
            "watchers",
            swiftly_l10n::tr("Gesehen von"),
            items,
            12.0,
            80.0,
        ));
    }
    if b.watchers.is_empty() && b.watchers_pending && k.lk.form == Form::Desktop {
        kids.push(watchers_slot(k));
    }
    if !b.cast.is_empty() {
        kids.push(cast_rail(k, &b.cast));
    } else if b.cast_pending && k.lk.form == Form::Desktop {
        kids.push(cast_slot(k));
    }
    kids
}

/// The rails that need the fresh answers (extras, collections, similar titles, the file): they arrive after the page.
pub(crate) fn bottom_rest(k: &Kit, b: &BottomPart) -> Vec<Node> {
    let mut kids = Vec::new();
    if !b.extras.is_empty() {
        // `TitleRail(play: true)` shows the extras as posters like the other rails (`DetailView.swift:169`).
        kids.push(tile_rail(
            k,
            "extras",
            swiftly_l10n::tr("Extras"),
            &b.extras,
            k.lk.form != Form::Desktop,
        ));
    }
    for c in &b.collections {
        kids.push(tile_rail(
            k,
            &format!("collection:{}", c.id),
            &c.title,
            &c.tiles,
            false,
        ));
    }
    if !b.similar.is_empty() {
        let title = if k.lk.form == Form::Desktop {
            swiftly_l10n::tr("Ähnliches")
        } else {
            swiftly_l10n::tr("Ähnliche Titel")
        };
        kids.push(tile_rail(k, "similar", title, &b.similar, false));
    } else if b.similar_failed && k.lk.form != Form::Desktop {
        // The Mac's film page shows nothing for a failed list of similar titles (`TitleRail` of an empty list).
        kids.push(disturbed(
            k,
            swiftly_l10n::tr("Ähnliche Titel"),
            "retry-similar",
        ));
    }
    if let Some(f) = file_excerpt(k, b) {
        kids.push(f);
    }
    kids
}

/// The cast row before the title has answered: the heading and circles of the final size (the row is 135 high).
fn cast_slot(k: &Kit) -> Node {
    let kids = (0..8)
        .map(|_| {
            Node::rect(color(color::SURFACE_CONTROL), 42.0)
                .frame(Some(84.0), Some(84.0), Alignment::CENTER)
                .frame(Some(84.0), None, Alignment::TOP_LEADING)
        })
        .collect();
    segment(
        k,
        "cast",
        swiftly_l10n::tr("Besetzung"),
        kids,
        22.0,
        84.0 + 7.0 + 15.0 * 2.0 + 14.0,
    )
}

/// The "Gesehen von" row before the viewers have answered: the heading and discs of the final size.
fn watchers_slot(k: &Kit) -> Node {
    let kids = (0..3)
        .map(|_| {
            Node::rect(color(color::SURFACE_CONTROL), 30.0).frame(
                Some(60.0),
                Some(60.0),
                Alignment::CENTER,
            )
        })
        .collect();
    segment(
        k,
        "watchers",
        swiftly_l10n::tr("Gesehen von"),
        kids,
        22.0,
        60.0,
    )
}

/// A sheet over the page: scrim and a list of rows (the More panel, the season list).
pub(crate) fn sheet(k: &Kit, title: &str, rows: &[(String, bool)], prefix: &str) -> Node {
    sheet_with(k, title, rows, prefix)
}

fn sheet_with(k: &Kit, title: &str, rows: &[(String, bool)], prefix: &str) -> Node {
    let lk = &k.lk;
    let w = if lk.form == Form::Touch {
        k.env.size.w
    } else if lk.form == Form::Tv {
        760.0
    } else {
        360.0
    };
    let mut kids = vec![
        txt(
            k.cx,
            title,
            weight(lk.body, lk.body.size + 2.0, 600),
            color::TEXT_PRIMARY,
            Some(1),
        )
        .padding(ins(0.0, 4.0, 8.0, 4.0)),
    ];
    // A row grows with its text (a long label wraps instead of ending in "..."), never below the row height.
    let row_node = |text: &str, key: &str, c: swiftly_design::Colour| {
        let mut r = wide(
            txt(k.cx, text, weight(lk.body, lk.body.size, 600), c, None)
                .padding(ins(8.0, 16.0, 8.0, 16.0))
                .flex_frame(FlexFrame {
                    min_h: Some(lk.row_height + 8.0),
                    align: Some(Alignment::LEADING),
                    ..FlexFrame::default()
                }),
            Alignment::LEADING,
        )
        .key(key)
        .on_tap(Action::from(key));
        if lk.form == Form::Desktop {
            r = r.hover_surface(
                Color::new(1.0, 1.0, 1.0, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                10.0,
            );
        }
        if lk.form == Form::Tv {
            r = r.focusable(focus_id(key), Some(FocusLook::tile(16.0)));
        }
        r
    };
    for (i, (s, on)) in rows.iter().enumerate() {
        let c = if *on {
            crate::look_glow::accent()
        } else {
            color::TEXT_PRIMARY
        };
        kids.push(row_node(s, &format!("{prefix}:{i}"), c));
    }
    if lk.form == Form::Touch {
        // `SheetModifier`: the grab handle, 36 x 5, white 18 %.
        kids.insert(
            0,
            wide(
                Node::rect(Color::new(1.0, 1.0, 1.0, 0.18), 2.5)
                    .frame(Some(36.0), Some(5.0), Alignment::CENTER)
                    .padding(ins(0.0, 0.0, 6.0, 0.0)),
                Alignment::TOP,
            ),
        );
    }
    // `SheetModifier`: an opaque `Theme.area` card with a hairline (not a material) under a black 55 % dimmer; measured in
    // `Style.swift`, so the shared blur is not used here.
    let panel = Node::vstack(Align::Start, Some(0.0), kids)
        .padding(ins(
            8.0,
            12.0,
            16.0 + if lk.form == Form::Touch {
                k.env.safe.bottom
            } else {
                0.0
            },
            12.0,
        ))
        .frame(Some(w), None, Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 28.0).paint(Paint::Stroke {
                color: color(color::BORDER_HAIRLINE),
                width: 1.0,
                radius: 28.0,
            }),
            Alignment::CENTER,
        )
        .on_tap_silent(Action::from("sheet-inside"));
    let scrim = fill_frame(
        Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 0.0),
        Alignment::CENTER,
    )
    .key("scrim")
    .on_tap(Action::from("close-sheet"));
    let place = if lk.form == Form::Touch {
        Alignment::BOTTOM
    } else {
        Alignment::CENTER
    };
    fill_frame(panel, place).background(scrim, Alignment::CENTER)
}

/// The back button and the title that fades in with the scroll (`DetailHeaderReader`); on tv there is none (Menu goes back).
/// Design name: DetailHeader
pub(crate) fn top_bar(k: &Kit, title: &str, strength: u8) -> Node {
    let lk = &k.lk;
    if lk.form == Form::Tv {
        return Node::fixed(0.0, 0.0);
    }
    let s = f32::from(strength) / 8.0;
    let top = if lk.form == Form::Touch {
        k.env.safe.top
    } else {
        0.0
    };
    let h = top + 44.0;
    if lk.form == Form::Touch {
        // `DetailHeader`: blur + ground; the bar rests at 70 % of the history and fills up with the scroll.
        let back = k
            .icons
            .node("caret-left", 18.0, true, color(color::TEXT_PRIMARY))
            .frame(Some(36.0), Some(36.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::SCRIM_BUTTON), 18.0),
                Alignment::CENTER,
            )
            .a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Zurück"))
            .key("back-button")
            .on_tap(Action::from("back"))
            .padding(ins(top + 4.0, lk.edge.min(16.0), 0.0, 0.0));
        let name = Node::text(
            k.cx,
            title,
            &TextStyle::from(weight(lk.body, 17.0, 600)),
            rgba(color::TEXT_PRIMARY, s),
            Some(1),
            swiftly_text::Align::Center,
        )
        .frame(Some(k.env.size.w - 120.0), Some(36.0), Alignment::CENTER)
        .padding(ins(top + 4.0, 0.0, 0.0, 0.0));
        let glass = glass_ground(k.env.size.w, h, strength, 0.7);
        return glass
            .overlay(wide(name, Alignment::TOP), Alignment::TOP)
            .overlay(back, Alignment::TOP_LEADING);
    }
    if lk.form == Form::Desktop {
        // `DetailHeader`: 52 high; the arrows' 62 pt column is a clear spacer, the real ‹ › belong to the window bar
        // (`desk.rs`), so this bar has no back button of its own (it would be a second, misplaced "Zurück").
        // The title is 14 semibold after that column and fades in with the scroll; the bar's ground is the page ground.
        let s = f32::from(strength) / f32::from(crate::home::BAR_STEPS);
        // The title is only read once it is visible: before, the large title of the page says the same.
        let name = Node::text(
            k.cx,
            title,
            &TextStyle::from(weight(lk.body, 14.0, 600)),
            rgba(color::TEXT_PRIMARY, s),
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(0.0, 94.0, 0.0, 16.0))
        .frame(None, Some(52.0), Alignment::LEADING);
        let name = if strength == 0 {
            name.a11y_hidden()
        } else {
            name
        };
        let name = wide(name, Alignment::LEADING);
        return crate::home::header_backdrop(s).overlay(name, Alignment::TOP);
    }
    let ground =
        Node::rect(rgba(color::SURFACE_BASE, s), 0.0).frame(None, Some(h), Alignment::CENTER);
    let ground = wide(ground, Alignment::CENTER).overlay(
        Node::rect(rgba(color::BORDER_HAIRLINE, 0.0), 0.0).frame(
            None,
            Some(1.0),
            Alignment::CENTER,
        ),
        Alignment::BOTTOM,
    );
    let back = k
        .icons
        .node("caret-left", 18.0, true, color(color::TEXT_PRIMARY))
        .frame(Some(36.0), Some(36.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SCRIM_BUTTON), 18.0),
            Alignment::CENTER,
        )
        .a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Zurück"))
        .key("back-button")
        .on_tap(Action::from("back"))
        .padding(ins(top + 4.0, lk.edge.min(16.0), 0.0, 0.0));
    let name = Node::text(
        k.cx,
        title,
        &TextStyle::from(weight(lk.body, 17.0, 600)),
        rgba(color::TEXT_PRIMARY, s),
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(Some(k.env.size.w - 120.0), Some(36.0), Alignment::CENTER)
    .padding(ins(top + 4.0, 0.0, 0.0, 0.0));
    wide(ground, Alignment::TOP)
        .overlay(wide(name, Alignment::TOP), Alignment::TOP)
        .overlay(back, Alignment::TOP_LEADING)
}

/// The page ground colour.
pub(crate) fn ground(n: Node) -> Node {
    fill_frame(n, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

pub(crate) fn status_card(
    k: &Kit,
    icon: &str,
    title: &str,
    text: &str,
    button: &str,
    action: &str,
) -> Node {
    let col = Node::vstack(
        Align::Center,
        Some(12.0),
        vec![
            k.icons.node(icon, 44.0, true, color(color::TEXT_SECONDARY)),
            txt_center(
                k.cx,
                title,
                weight(k.lk.rail, k.lk.rail.size, 600),
                color::TEXT_PRIMARY,
                2,
            ),
            txt_center(k.cx, text, k.lk.body, color::TEXT_SECONDARY, 3).frame(
                Some(300.0),
                None,
                Alignment::CENTER,
            ),
            txt_center(
                k.cx,
                button,
                weight(k.lk.body, k.lk.body.size, 600),
                color::SURFACE_BASE,
                1,
            )
            .padding(ins(0.0, 24.0, 0.0, 24.0))
            .frame(None, Some(44.0), Alignment::CENTER)
            .background(
                Node::rect(color(color::TEXT_PRIMARY), 22.0),
                Alignment::CENTER,
            )
            .key("retry")
            .on_tap(Action::from(action)),
        ],
    );
    fill_frame(col, Alignment::CENTER)
}

// ---- the Detail screen -----------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
struct Data {
    hero: Arc<HeroPart>,
    actions: Arc<ActionsPart>,
    bottom: Arc<BottomPart>,
    menu: Vec<String>,
    /// Title and rows of the tile menu on a rail, the device names and the download sheet (sheets 3, 4 and 5).
    tile_title: String,
    tile_rows: Vec<String>,
    devices: Vec<String>,
    load: crate::load_panel::LoadSpec,
    head: Head,
    loading: bool,
    failed: bool,
    /// Late data waits for the push to settle (`InTravel.waitFor()`): what was not there at the first build.
    hold_bottom: bool,
    hold_mood: bool,
    /// `ImageMood.reveal`: the tone arriving after the first build fades in with `Mood` (smooth 0.55 s). Whether it is
    /// fading is part of the view; how far it has come is `mood_fade`, read at draw time.
    mood_fading: bool,
    mood_fade: swiftly_ui::Fade,
    /// `Theme.reveal` on the rails arriving after the first build (`withAnimation(Theme.reveal) { bottomPresent = true }`),
    /// read at draw time.
    bottom_fade: swiftly_ui::Fade,
}

fn head_of(h: &HeroPart, a: &ActionsPart, trailer: bool) -> Head {
    Head {
        id: h.id.clone(),
        image: h.image.clone(),
        stand: Stand {
            pictures: h.tile_images.clone(),
            blur: h.image_blur_hash.clone(),
        },
        title: h.title.clone(),
        secondary: h.secondary_line.clone(),
        overview: h.overview.clone(),
        overview_wait: false,
        directors: h.directors.clone(),
        label: a.play.label.clone(),
        enabled: a.play.ready.is_ready(),
        remaining: a.play.remaining.clone(),
        progress: a.play.progress,
        watched: a.watched,
        favorite: a.favorite,
        fav_caption: a.favorite_caption.clone(),
        download: a.download.as_ref().map(|d| d.state),
        proof: if a.proof.visible
            || matches!(a.proof.phase, swiftly_vm::ProofPhase::Waiting)
            || a.proof.rating.is_some()
            || a.proof.age_rating.is_some()
        {
            Some((
                a.proof.direct_play,
                a.proof.hint.clone(),
                a.proof.rating.clone(),
                a.proof.age_rating.clone(),
            ))
        } else {
            None
        },
        // Like the Mac (`proof.phase != .settled`): the playback chip's slot is held from frame 1, whatever else is known.
        proof_pending: !a.proof.visible && matches!(a.proof.phase, swiftly_vm::ProofPhase::Waiting),
        message: a.message.clone(),
        trailer,
        versions: false,
    }
}

fn page(d: &Data, sx: &UiState, env: &Env, cx: &Cx, art: &Art, icons: &Icons) -> Node {
    let k = Kit {
        cx,
        env,
        lk: look(env),
        art,
        icons,
        mood: (d.hold_mood, d.mood_fading.then(|| d.mood_fade.clone())),
    };
    let h = &d.head;
    let lk = &k.lk;
    let bottom_pad = match lk.form {
        Form::Touch => 32.0 + env.safe.bottom,
        Form::Desktop => 40.0,
        Form::Tv => 48.0,
    };
    let content = match lk.form {
        Form::Touch => {
            let mut kids = vec![hero(&k, h, vec![]), body_touch(&k, h, sx.overview_open)];
            if d.bottom.ready && !d.hold_bottom {
                kids.push(
                    bottom(&k, &d.bottom, 0.0)
                        .padding(ins(touch::RAILS_SPACING - touch::BLOCK_GAP, 0.0, 0.0, 0.0))
                        .driven_by(std::rc::Rc::new(d.bottom_fade.clone())),
                );
            }
            let since = if lk.pad { 420.0 } else { HERO_TOUCH };
            let tones = if d.hold_mood {
                Vec::new()
            } else {
                art.tones_for_head(h)
            };
            let stack = wide(
                Node::vstack(Align::Start, Some(0.0), kids),
                Alignment::TOP_LEADING,
            );
            if tones.is_empty() {
                stack
            } else {
                let total = since + swiftly_images::mood::RUN_OUT as f32;
                stack.background(
                    mood_strips(&tones, since, (0.0, total), 0.0, env.size.w, |_| 1.0)
                        .driven_by(std::rc::Rc::new(d.mood_fade.clone())),
                    Alignment::TOP_LEADING,
                )
            }
        }
        Form::Desktop => {
            let top = hero(&k, h, hero_buttons(&k, h, sx.overview_open));
            let mut kids = vec![top];
            // The cast and viewers rows stand in frame 1 (the seed's rows, or placeholders of their final height) and the
            // real rows replace them in place; only the rails that arrive after the page fade in.
            let mut rows = bottom_head(&k, &d.bottom);
            if d.bottom.ready && !d.hold_bottom {
                rows.extend(
                    bottom_rest(&k, &d.bottom)
                        .into_iter()
                        .map(|n| n.driven_by(std::rc::Rc::new(d.bottom_fade.clone()))),
                );
            }
            if !rows.is_empty() {
                kids.push(bottom_stack(&k, rows, 36.0));
            }
            let stack = wide(
                Node::vstack(Align::Start, Some(0.0), kids),
                Alignment::TOP_LEADING,
            );
            // The mood colour scrolls with the page (`DetailView.swift:182`): the mesh under hero and rails.
            let tones = if d.hold_mood {
                Vec::new()
            } else {
                art.tones_for_head(h)
            };
            if tones.is_empty() {
                stack
            } else {
                let total = HERO_DESKTOP + swiftly_images::mood::RUN_OUT as f32;
                stack.background(
                    mood_strips(&tones, HERO_DESKTOP, (0.0, total), 0.0, env.size.w, |_| 1.0)
                        .driven_by(std::rc::Rc::new(d.mood_fade.clone())),
                    Alignment::TOP_LEADING,
                )
            }
        }
        Form::Tv => {
            let mut kids = vec![hero(&k, h, hero_buttons(&k, h, false))];
            if d.bottom.ready {
                kids.push(bottom(&k, &d.bottom, 0.0));
            }
            wide(
                Node::vstack(Align::Start, Some(0.0), kids),
                Alignment::TOP_LEADING,
            )
        }
    };
    let content = content.padding(ins(0.0, 0.0, bottom_pad, 0.0));
    let scroll = Node::scroll(Axis::Vertical, None, content).key("detail-scroll");
    let mut page = fill_frame(scroll, Alignment::TOP_LEADING);
    page = page.overlay(top_bar(&k, &h.title, sx.header), Alignment::TOP);
    if let (Some(failure), Form::Desktop) = (d.hero.failure, lk.form) {
        // The fresh title never came (`page.trouble`): the whole page says so, with a way to ask again.
        let (title, text) = failure.copy(&crate::desk::card().server_name());
        page = page.overlay(
            fill_frame(
                crate::pages_screen::empty_state(
                    &k,
                    "wifi-x",
                    title,
                    &text,
                    Some((swiftly_l10n::tr("Erneut versuchen"), "retry")),
                ),
                Alignment::CENTER,
            )
            .background(
                Node::rect(color(color::SURFACE_BASE), 0.0),
                Alignment::CENTER,
            )
            .reveal_as("detail.trouble"),
            Alignment::TOP_LEADING,
        );
    }
    if let Some(m) = h.message.as_ref().filter(|_| lk.form != Form::Desktop) {
        let strip = txt(cx, m, lk.small, color::TEXT_PRIMARY, Some(2))
            .padding(ins(12.0, 16.0, 12.0, 16.0))
            .background(
                Node::rect(color(color::SURFACE_RAISED), 12.0),
                Alignment::CENTER,
            )
            .key("message")
            .on_tap(Action::from("dismiss"));
        page = page.overlay(
            strip.padding(ins(env.safe.top + 56.0, 16.0, 0.0, 16.0)),
            Alignment::TOP,
        );
    }
    if let Some(menu) = sx.menu.overlay(cx, env) {
        page = page.overlay(menu, Alignment::TOP_LEADING);
    }
    match sx.sheet {
        1 => {
            let rows: Vec<(String, bool)> = d.menu.iter().map(|s| (s.clone(), false)).collect();
            page = page.overlay(sheet(&k, &h.title, &rows, "menu"), Alignment::CENTER);
        }
        3 => {
            let rows: Vec<(String, bool)> =
                d.tile_rows.iter().map(|s| (s.clone(), false)).collect();
            page = page.overlay(sheet(&k, &d.tile_title, &rows, "tmenu"), Alignment::CENTER);
        }
        4 => {
            let rows: Vec<(String, bool)> = d.devices.iter().map(|s| (s.clone(), false)).collect();
            page = page.overlay(
                sheet(
                    &k,
                    swiftly_l10n::tr("Abspielen auf \u{2026}"),
                    &rows,
                    "tdev",
                ),
                Alignment::CENTER,
            );
        }
        5 => {
            page = page.overlay(
                crate::load_panel::load_sheet(cx, icons, env, &d.load),
                Alignment::CENTER,
            )
        }
        _ => {}
    }
    ground(page)
}

/// The popover key of a focus-engine key.
pub(crate) fn menu_key(key: swiftly_ui::NavKey) -> Option<popover::MenuKey> {
    use swiftly_ui::{Dir, NavKey};
    Some(match key {
        NavKey::Arrow(Dir::Up) => popover::MenuKey::Up,
        NavKey::Arrow(Dir::Down) => popover::MenuKey::Down,
        NavKey::Enter => popover::MenuKey::Enter,
        NavKey::Escape => popover::MenuKey::Escape,
        _ => return None,
    })
}

/// How long a Play that needs the title fetched again waits for the answer (ms).
const RESOLVE_WAIT_MS: f64 = 8000.0;

/// The hint when the second fetch did not bring the versions either (the Mac's wording).
const FAILED_VERSIONS: &str =
    "Die Fassungen konnten nicht geladen werden. Probier es gleich nochmal.";

/// The Detail screen: a UI over a `DetailVm`, pushed from a poster of a list.
pub struct DetailScreen {
    host: Pushed<Data>,
    /// What was there at the first refresh: (rails, tone).
    first_ready: Option<(bool, bool)>,
    /// The push has settled once: later data is never held again (the pop must not pull rails out).
    settled_once: bool,
    /// When the tone became visible after the first build, and whether it still fades.
    mood: MoodFade,
    mood_busy: bool,
    bottom_since: Option<f64>,
    alphas: (f32, f32),
    /// The tone's and the rails' fade, read at draw time (`Data::mood_fade`, `Data::bottom_fade`).
    fades: (swiftly_ui::Fade, swiftly_ui::Fade),
    art: Rc<Art>,
    vm: DetailVm<AppTransport>,
    menu: Vec<MenuEntry>,
    /// The versions the open version menu lists (a pick is looked up here).
    versions: Vec<swiftly_vm::VersionOption>,
    log: Vec<String>,
    tile_id: Option<String>,
    load: crate::load_panel::LoadSpec,
    requests: Vec<swiftly_vm::TileRequest>,
    /// Play asked for by the last press (the real app starts the player from it).
    play_req: Option<crate::live_play::PlayRequest>,
    /// "Laden" asked for in the live app (once): the button the add sheet grows out of.
    download_req: Option<Option<swiftly_layout::Rect>>,
    person_req: Option<crate::pages_screen::PersonTap>,
    /// The similar or collection tile that was tapped (the Mac's `navigator.openIt(.title)`), once.
    tile_req: Option<Tile>,
    /// When the message strip appeared (ms); it withdraws itself after 3 s (`HintStrip`).
    message_since: Option<f64>,
    /// Trailer links the core wants opened in the browser (`DetailEffect::OpenWeb`), taken by the app.
    web_req: Vec<String>,
    /// A press on Play found a title without its versions: the fresh title is fetched again (the Mac's
    /// `film.resolve`). Second to start at and when it began.
    resolving: Option<(f64, f64)>,
    /// A line of the host itself in the hint strip (the Mac's `notify`) and when it appeared.
    notice: Option<(String, f64)>,
    /// The options last sent to the core, to send them again when a setting or the account's right changes.
    sent_options: Option<swiftly_vm::DetailOptions>,
    /// View models of tile-menu writes (watched, watchlist) kept until the request has gone out.
    writers: Vec<DetailVm<AppTransport>>,
    /// The list changes already reloaded for (`desk::list_changes`, the Mac's `pagesRefresh`).
    seen_changes: u64,
}

impl DetailScreen {
    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.host.ui.a11y_nodes()
    }

    /// A detail screen for `env` over a scripted server in `scenario`; the list is in front until [`Self::open`].
    pub fn new(env: Env, cx: Cx, scenario: Scenario) -> DetailScreen {
        Self::with_root(env, cx, scenario, false, None)
    }

    /// A detail screen for the app: the root page is transparent, so the page below shows through while the title page
    /// slides in over it.
    pub fn overlay(env: Env, cx: Cx, scenario: Scenario) -> DetailScreen {
        Self::with_root(env, cx, scenario, true, None)
    }

    /// As `overlay`, for the tapped tile `(id, title)`.
    pub fn overlay_for(env: Env, cx: Cx, scenario: Scenario, tile: (&str, &str)) -> DetailScreen {
        Self::with_root(env, cx, scenario, true, Some(tile))
    }

    fn with_root(
        env: Env,
        cx: Cx,
        scenario: Scenario,
        bare: bool,
        tile: Option<(&str, &str)>,
    ) -> DetailScreen {
        let vm = match tile {
            Some((id, name)) => title_data::detail_vm_for(scenario, id, name),
            None => title_data::detail_vm(scenario),
        };
        Self::from_vm(env, cx, vm, bare)
    }

    fn from_vm(env: Env, cx: Cx, vm: DetailVm<AppTransport>, bare: bool) -> DetailScreen {
        let art = Rc::new(Art::new(&cx));
        let icons = Icons::new(&cx, env.scale);
        let art2 = Rc::clone(&art);
        let data = Self::data(&vm);
        let art3 = Rc::clone(&art);
        let host = Pushed::new(env, cx, data, art, bare, move |d, sx, env, cx| {
            page(d, sx, env, cx, &art2, &icons)
        });
        let mut s = DetailScreen {
            host,
            first_ready: None,
            settled_once: false,
            mood: MoodFade::default(),
            mood_busy: false,
            bottom_since: None,
            alphas: (1.0, 1.0),
            fades: (swiftly_ui::Fade::default(), swiftly_ui::Fade::default()),
            art: art3,
            menu: vm.more_menu(),
            vm,
            versions: Vec::new(),
            log: Vec::new(),
            tile_id: None,
            load: crate::load_panel::LoadSpec::demo(""),
            requests: Vec::new(),
            play_req: None,
            download_req: None,
            person_req: None,
            tile_req: None,
            message_since: None,
            web_req: Vec::new(),
            resolving: None,
            notice: None,
            sent_options: crate::live::current().map(|w| title_data::live_detail_options(&w)),
            writers: Vec::new(),
            seen_changes: crate::desk::list_changes(),
        };
        s.refresh();
        s
    }

    fn data(vm: &DetailVm<AppTransport>) -> Data {
        let (hero, actions, bottom) = (vm.hero(), vm.actions(), vm.bottom());
        let mut head = head_of(&hero, &actions, true);
        head.versions = vm.versions().len() >= 2;
        head.overview_wait = hero.overview.is_none() && hero.failure.is_none() && !bottom.ready;
        let loading = !bottom.ready && !actions.play.ready.is_ready();
        Data {
            menu: vm.more_menu().into_iter().map(|e| e.text).collect(),
            tile_title: String::new(),
            tile_rows: Vec::new(),
            devices: Vec::new(),
            load: crate::load_panel::LoadSpec::demo(""),
            failed: bottom.ready && !actions.proof.visible,
            hero,
            actions,
            bottom,
            head,
            loading,
            hold_bottom: false,
            hold_mood: false,
            mood_fading: false,
            mood_fade: swiftly_ui::Fade::default(),
            bottom_fade: swiftly_ui::Fade::default(),
        }
    }

    fn refresh(&mut self) {
        self.menu = self.vm.more_menu();
        let mut d = Self::data(&self.vm);
        let tile = self.tile_id.as_ref().and_then(|id| self.rail_tile(id));
        let mcx = crate::tile_menu::context_for(tile.as_ref());
        let form = Form::of(self.host.ui().env().idiom);
        d.tile_title = tile.as_ref().map(|t| t.title.clone()).unwrap_or_default();
        d.tile_rows = crate::tile_menu::rows(form, &mcx, tile.as_ref())
            .into_iter()
            .map(|r| r.label)
            .collect();
        d.devices = crate::tile_menu::device_rows(&mcx)
            .into_iter()
            .map(|r| r.label)
            .collect();
        d.load = self.load.clone();
        if let Some((m, _)) = &self.notice {
            d.head.message = Some(m.clone());
        }
        // `InTravel`: the Mac sets late data (the fetched title, the rails, the tone) only when the push has settled.
        if self.host.depth() > 1 && self.host.covers() {
            self.settled_once = true;
        }
        let travelling = self.host.depth() > 1 && !self.host.covers() && !self.settled_once;
        let tones = !self.art.tones_for_head(&d.head).is_empty();
        let first = *self.first_ready.get_or_insert((d.bottom.ready, tones));
        d.hold_bottom = travelling && !first.0;
        let reduce = self.host.ui().env().reduce_motion;
        let (hold, alpha) = self
            .mood
            .step(tones, first.1, travelling, self.host.now, reduce);
        d.hold_mood = hold;
        d.mood_fading = alpha < 1.0;
        // The fades move at draw time: the screen sets their values, the page is not built again for a step of them.
        d.mood_fade = self.fades.0.clone();
        d.bottom_fade = self.fades.1.clone();
        self.fades.0.set(alpha);
        self.mood_busy = self.mood.is_busy();
        let mut bottom_alpha = 1.0;
        if d.bottom.ready && !d.hold_bottom && !first.0 {
            let now = self.host.now;
            let t0 = *self.bottom_since.get_or_insert(now);
            let p = swiftly_motion::catalogue::Id::Reveal
                .curve()
                .progress((now - t0) / 1000.0) as f32;
            bottom_alpha = if self.host.ui().env().reduce_motion {
                1.0
            } else {
                (p.clamp(0.0, 1.0) * 64.0).round() / 64.0
            };
            self.mood_busy |= bottom_alpha < 1.0;
        }
        self.fades.1.set(bottom_alpha);
        self.alphas = (alpha, bottom_alpha);
        self.host.set_data(d);
        self.host.sync();
    }

    /// Opacity of the tone behind the page and of the rails in the last frame (tests; 1 at rest).
    pub fn arrival_alphas(&self) -> (f32, f32) {
        self.alphas
    }

    /// The view model (tests send intents through it).
    pub fn vm(&self) -> &DetailVm<AppTransport> {
        &self.vm
    }

    /// What the UI did that the screen cannot do itself (player start, person, tile): readable lines for tests.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// Whether the title page is pushed (or being pushed).
    pub fn is_open(&self) -> bool {
        self.host.depth() > 1
    }

    /// The title page is fully in and nothing moves (the app then skips drawing the page below).
    pub fn below(&self) -> Option<(f32, f32)> {
        self.host.below()
    }

    /// Whether the page is fully in.
    pub fn covers(&self) -> bool {
        self.host.covers()
    }

    /// Pushes the title page as a tap on a poster does.
    pub fn open(&mut self, now: f64) {
        self.host.push(now);
    }

    /// Back (Esc): closes the open panel or sheet first (the Mac closes only the popover), then pops the page.
    pub fn back(&mut self, now: f64) -> bool {
        if self.host.sx.menu.is_open() || self.host.sx.sheet != 0 {
            let _ = self.nav_key(swiftly_ui::NavKey::Escape, true, now);
            return true;
        }
        self.host.pop(now)
    }

    /// Opens the version menu of the Play button: only the versions the core lists, the default one checked. Nothing
    /// opens for a title with one version, a copy on the device or versions not known yet (the core's list is empty).
    /// `keyboard` highlights the first row at once. True when a menu opened.
    pub fn open_versions(&mut self, anchor: Anchor, keyboard: bool) -> bool {
        let versions = self.vm.versions();
        self.show_versions(versions, anchor, keyboard)
    }

    /// The version menu from the Play button's own rect: a long press, the Menu key, Shift+F10 and Ctrl+Enter.
    pub fn open_versions_at_play(&mut self, keyboard: bool) -> bool {
        let rect = self
            .host
            .ui()
            .frame_of("play")
            .map_or(swiftly_layout::Rect::new(0.0, 0.0, 280.0, 56.0), |f| {
                swiftly_layout::Rect::new(f[0], f[1], f[2], f[3])
            });
        self.open_versions(Anchor::Button(rect), keyboard)
    }

    /// Whether Play has a version choice to offer now (the keyboard command is enabled by it).
    pub fn versions_offered(&self) -> bool {
        !self.vm.versions().is_empty()
    }

    fn show_versions(
        &mut self,
        versions: Vec<swiftly_vm::VersionOption>,
        anchor: Anchor,
        keyboard: bool,
    ) -> bool {
        if versions.len() < 2 || self.host.sx.menu.is_open() || self.host.sx.sheet != 0 {
            return false;
        }
        self.host.sx.menu.open(
            version_entries(&versions),
            anchor,
            VERSION_MENU_WIDTH,
            keyboard,
        );
        if keyboard {
            // Opened by the keyboard, Enter starts the default version: the highlight starts on the checked row.
            self.host.sx.menu.highlight_checked();
        }
        self.versions = versions;
        self.log.push("versions open".into());
        true
    }

    /// What the core tells the host to do (the Mac's `DetailView.drain`): play, open a trailer page, open the add
    /// sheet, hand the title to another device, and the two "something changed on the server" notes.
    fn pump_effects(&mut self, now: f64) {
        use swiftly_vm::{DetailEffect as E, MenuKind};
        self.pump_resolve(now);
        if let Some(w) = crate::live::current() {
            let options = title_data::live_detail_options(&w);
            if self.sent_options.as_ref() != Some(&options) {
                self.sent_options = Some(options.clone());
                self.vm.send(DetailIntent::Options(Box::new(options)));
            }
            // After the player, a state change or a watchlist change the page loads the title again, so the resume
            // point, the watched mark and "Weiter mit ..." are current (`model.pagesRefresh` -> `refresh()`).
            let n = crate::desk::list_changes();
            if n != self.seen_changes {
                self.seen_changes = n;
                self.vm.send(DetailIntent::Refresh);
            }
        }
        for effect in self.vm.take_effects() {
            match effect {
                E::Play(action) => self.launch(action, None, now),
                E::PlayTrailer { item, .. } => {
                    self.play_req = Some(crate::live_play::PlayRequest {
                        item_id: item.id.clone(),
                        since: 0.0,
                        source_id: None,
                    });
                    self.log.push(format!("play trailer {}", item.id));
                }
                E::OpenWeb(url) => self.web_req.push(url.to_string()),
                E::OpenDownload | E::Menu(MenuKind::Download) => {
                    let at = self
                        .host
                        .ui()
                        .frame_of("more")
                        .map(|f| swiftly_layout::Rect::new(f[0], f[1], f[2], f[3]));
                    self.download_req = Some(at);
                }
                E::Menu(MenuKind::PlayOn { id, .. }) => {
                    let title = self.vm.hero().id.clone();
                    self.requests.push(swiftly_vm::TileRequest::PlayOn {
                        id: title,
                        device: id,
                    });
                }
                E::Menu(MenuKind::Together) => {
                    let id = self.vm.hero().id.clone();
                    self.requests.push(swiftly_vm::TileRequest::Together { id });
                }
                E::Menu(_) => {}
                E::StateChanged | E::WatchlistChanged => crate::desk::note_list_change(),
            }
        }
        if let Some((_, since)) = &self.notice
            && now - since >= 3000.0
        {
            self.notice = None;
        }
    }

    /// What a press on Play (or a menu entry that plays) does, as the core decides it (the Mac's `launch`).
    fn launch(&mut self, action: PlayAction, since: Option<f64>, now: f64) {
        // A placeholder the server lists without a file: say so at once (the Mac's "no data to play" strip at the bottom
        // of the content, `TileMessage`) instead of a button that waits for versions that never come.
        if self.vm.is_placeholder() {
            crate::desk::post_hint(crate::suite::plan_refused_text(None));
            return;
        }
        match action {
            // The versions are not known yet: the core holds the press and sends it back as an effect (a `Play` action)
            // when they are there, so the page keeps nothing of its own.
            PlayAction::Wait => {}
            PlayAction::Resolve { since: at, .. } => {
                // The fresh title never came: fetch it once more and decide again.
                if self.resolving.is_none() {
                    self.resolving = Some((since.unwrap_or(at), now));
                    self.vm.send(DetailIntent::Refresh);
                }
            }
            PlayAction::Start {
                item_id,
                since: at,
                source_id,
            } => {
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id,
                    since: since.unwrap_or(at),
                    source_id,
                });
                self.log.push("play start".into());
            }
        }
    }

    /// Waits for the second fetch of a title that came without versions: decides again, or says it failed.
    fn pump_resolve(&mut self, now: f64) {
        let Some((since, began)) = self.resolving else {
            return;
        };
        match self.vm.play(None) {
            PlayAction::Resolve { .. } | PlayAction::Wait if now - began < RESOLVE_WAIT_MS => {}
            PlayAction::Resolve { .. } | PlayAction::Wait => {
                self.resolving = None;
                self.notice = Some((swiftly_l10n::tr(FAILED_VERSIONS).into(), now));
            }
            again => {
                self.resolving = None;
                self.launch(again, (!since.is_nan()).then_some(since), now);
            }
        }
    }

    /// Trailer links of the core for the browser, once.
    pub fn take_web(&mut self) -> Vec<String> {
        std::mem::take(&mut self.web_req)
    }

    /// The play request of the last press, once.
    pub fn take_play(&mut self) -> Option<crate::live_play::PlayRequest> {
        self.play_req.take()
    }

    /// The cast tile that was tapped, once.
    pub fn take_person(&mut self) -> Option<crate::pages_screen::PersonTap> {
        self.person_req.take()
    }

    /// The similar or collection tile that was tapped, once: the title page of that tile opens next.
    pub fn take_tile(&mut self) -> Option<Tile> {
        self.tile_req.take()
    }

    /// The "Laden" request of the last press, once: the rect of the More button the add sheet grows out of (`None`
    /// when the page has not been laid out). The host builds a `LoadRequest::Add` from the live title.
    pub fn take_download(&mut self) -> Option<Option<swiftly_layout::Rect>> {
        self.download_req.take()
    }

    fn drain(&mut self, now: f64) {
        for a in self.host.drain(now) {
            let is = |s: &str| a == Action::from(s);
            let pressed = self
                .rail_ids()
                .into_iter()
                .find(|id| is(&format!("tilemenu:{id}")));
            let desktop = self.host.ui().env().idiom == swiftly_ui::Idiom::Desktop;
            if a == popover::DISMISS {
                self.host.sx.menu.close();
            } else if desktop && is("more") {
                self.open_more_menu();
            } else if is(PLAY_MENU) {
                // Right click on Play: the versions at the pointer (nothing with one version).
                let p = self.host.pointer;
                self.open_versions(Anchor::Pointer(swiftly_layout::Point::new(p.0, p.1)), false);
            } else if is(PLAY_HOLD) {
                self.open_versions_at_play(false);
            } else if let Some(id) = self
                .versions
                .iter()
                .find(|v| is(&format!("ver:{}", v.id)))
                .map(|v| v.id.clone())
            {
                // A row of the version menu: the Mac's `pickVersion`, the core's `play(pick)`.
                self.host.sx.menu.close();
                let action = self.vm.play(Some(&id));
                self.log.push(format!("start version {id}"));
                self.launch(action, None, now);
            } else if desktop && let Some(id) = pressed.clone() {
                // Right click on a rail tile: the menu at the pointer, same entries as the sheet.
                self.tile_id = Some(id);
                let tile = self.tile_id.as_ref().and_then(|id| self.rail_tile(id));
                let mcx = crate::tile_menu::context_for(tile.as_ref());
                let form = Form::of(self.host.ui().env().idiom);
                let items = crate::tile_menu::pop_items(form, &mcx, tile.as_ref());
                if !items.is_empty() {
                    let p = self.host.pointer;
                    self.host.sx.menu.open(
                        items,
                        Anchor::Pointer(swiftly_layout::Point::new(p.0, p.1)),
                        swiftly_ui::feel::DROPDOWN_WIDTH,
                        false,
                    );
                }
            } else if let Some(id) = self
                .vm
                .bottom()
                .extras
                .iter()
                .map(|t| t.id.clone())
                .find(|id| is(&format!("tile:{id}")))
            {
                // Mac: an extra plays from the start instead of opening a page (`DV:157,282`).
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id: id.clone(),
                    since: 0.0,
                    source_id: None,
                });
                self.log.push(format!("play extra {id}"));
            } else if let Some(tile) = self
                .rail_ids()
                .into_iter()
                .find(|id| is(&format!("tile:{id}")))
                .and_then(|id| self.rail_tile(&id))
            {
                // Mac `TitleRail` / `CollectionRail`: a tile opens that title's page (`navigator.openIt(.title)`).
                self.log.push(format!("open {}", tile.id));
                self.tile_req = Some(tile);
            } else if is("play") {
                let action = self.vm.play(None);
                self.launch(action, None, now);
            } else if let Some(c) = self
                .vm
                .bottom()
                .cast
                .iter()
                .find(|c| is(&format!("person:{}", c.id)))
                .cloned()
            {
                // Mac `navigator.openIt(.person(person, origin:))`: the page of the person opens over this one.
                self.person_req = Some(crate::pages_screen::PersonTap {
                    id: c.id,
                    name: c.name,
                    role: c.role,
                    image: c.image,
                    origin: Some(self.vm.hero().title.clone()),
                    tmdb: None,
                });
            } else if is("favorite") {
                self.vm.send(DetailIntent::SetWatchlist {
                    on: !self.vm.actions().favorite,
                });
                crate::desk::note_list_change();
            } else if is("watched") {
                self.vm.send(DetailIntent::SetWatched {
                    on: !self.vm.actions().watched,
                });
                crate::desk::note_list_change();
            } else if is("download") && crate::live::current().is_some() {
                // The live app: the view model answers with `OpenDownload`, the host opens the add sheet (as on the Mac).
                self.vm.send(DetailIntent::DownloadPressed);
            } else if is("download") {
                // Touch: the "Laden" field opens the download sheet (`LoadSheet`) before anything is fetched.
                self.load = crate::load_panel::LoadSpec::demo(&self.vm.hero().title);
                self.host.sx.sheet = 5;
            } else if is("report") {
                self.host.sx.menu.close();
                crate::desk::request_report(&self.vm.hero().id, None);
            } else if is("delete") {
                self.host.sx.menu.close();
                // The page goes back once the title is gone (the Mac's `finished`).
                crate::desk::request_delete(&self.vm.hero().id, true);
            } else if is("load.go") || is("load.queue") || is("load.cell") || is("load.clean") {
                self.host.sx.sheet = 0;
                self.vm.send(DetailIntent::DownloadPressed);
            } else if is("load.close") {
                self.host.sx.sheet = 0;
            } else if let Some(id) = pressed {
                self.tile_id = Some(id);
                self.host.sx.sheet = 3;
            } else if is("trailer") {
                self.vm.send(DetailIntent::Trailer);
            } else if is("more") {
                self.host.sx.sheet = 1;
            } else if is("overview") {
                self.host.sx.overview_open = !self.host.sx.overview_open;
            } else if is("close-sheet") {
                self.host.sx.sheet = 0;
            } else if is("dismiss") {
                self.message_since = None;
                self.vm.send(DetailIntent::DismissMessage);
            } else if is("retry-similar") || is("retry") {
                self.vm.send(DetailIntent::RetrySimilar);
                self.vm.send(DetailIntent::Load);
            } else {
                self.tile_menu_taps(&a);
                if desktop {
                    self.host.sx.menu.close();
                }
                for i in 0..self.menu.len() {
                    if is(&format!("menu:{i}")) {
                        self.host.sx.sheet = 0;
                        self.vm.send(DetailIntent::Menu(self.menu[i].kind.clone()));
                    }
                }
                self.log.push(format!("tap {}", a.0));
            }
        }
        self.refresh();
    }

    fn rail_ids(&self) -> Vec<String> {
        let b = self.vm.bottom();
        b.similar
            .iter()
            .chain(b.extras.iter())
            .chain(b.collections.iter().flat_map(|c| c.tiles.iter()))
            .map(|t| t.id.clone())
            .collect()
    }

    /// The tile of a rail by id.
    fn rail_tile(&self, id: &str) -> Option<Tile> {
        let b = self.vm.bottom();
        b.similar
            .iter()
            .chain(b.extras.iter())
            .chain(b.collections.iter().flat_map(|c| c.tiles.iter()))
            .find(|t| t.id == id)
            .cloned()
    }

    /// What the create panel says the group will watch when `id` (the page's title or a tile on it) is chosen.
    pub fn together_line(&self, id: &str) -> Option<String> {
        let hero = self.vm.hero();
        if hero.id == id {
            return Some(hero.title.clone());
        }
        self.rail_tile(id)
            .map(|t| crate::together_ui::tile_line(&t))
    }

    /// Host requests of the tile menu ("Laden", "Abspielen auf ...", "Gemeinsam schauen") since the last call.
    pub fn take_requests(&mut self) -> Vec<swiftly_vm::TileRequest> {
        std::mem::take(&mut self.requests)
    }

    /// Picks of the tile menu on a rail (sheet 3) and of its device list (sheet 4); same entries as Library and Home.
    fn tile_menu_taps(&mut self, a: &Action) {
        use crate::tile_menu::Entry;
        let Some(id) = self.tile_id.clone() else {
            return;
        };
        let tile = self.rail_tile(&id);
        let mcx = crate::tile_menu::context_for(tile.as_ref());
        let form = Form::of(self.host.ui().env().idiom);
        for (i, e) in crate::tile_menu::entries(form, &mcx, tile.as_ref())
            .into_iter()
            .enumerate()
        {
            if *a != Action::from(format!("tmenu:{i}").as_str()) {
                continue;
            }
            self.host.sx.sheet = 0;
            match e {
                Entry::Load if crate::live::current().is_some() => {
                    crate::desk::request_download(&id);
                }
                Entry::Load => {
                    self.load = crate::load_panel::LoadSpec::demo(
                        tile.as_ref().map_or("", |t| t.title.as_str()),
                    );
                    self.host.sx.sheet = 5;
                }
                Entry::PlayOn => self.host.sx.sheet = 4,
                Entry::Together => self
                    .requests
                    .push(swiftly_vm::TileRequest::Together { id: id.clone() }),
                other => {
                    let Some(t) = tile.clone() else { continue };
                    match crate::tile_menu::run(&other, &t, &mcx, &mut self.writers) {
                        crate::tile_menu::Outcome::Play(req) => {
                            self.log.push(format!("play {}", t.id));
                            self.play_req = Some(req);
                        }
                        crate::tile_menu::Outcome::Open => {
                            self.log.push(format!("open {}", t.id));
                            self.tile_req = Some(t);
                        }
                        crate::tile_menu::Outcome::Wrote => {
                            self.log.push(format!("menu {other:?} {id}"));
                        }
                        crate::tile_menu::Outcome::Nothing => {}
                    }
                }
            }
        }
        for (i, (device, _)) in mcx.host.play_on.iter().enumerate() {
            if *a == Action::from(format!("tdev:{i}").as_str()) {
                self.host.sx.sheet = 0;
                self.requests.push(swiftly_vm::TileRequest::PlayOn {
                    id: id.clone(),
                    device: device.clone(),
                });
            }
        }
    }

    /// Arrow, Tab, Enter or Esc on the focus engine; Esc goes back.
    pub fn nav_key(
        &mut self,
        key: swiftly_ui::NavKey,
        down: bool,
        now: f64,
    ) -> swiftly_ui::Outcome {
        if self.host.sx.menu.is_open() {
            if down && let Some(k) = menu_key(key) {
                if let popover::MenuOutcome::Activate(a) = self.host.sx.menu.key(k, now) {
                    self.host.injected.push(a);
                }
                self.drain(now);
            }
            return swiftly_ui::Outcome::None;
        }
        if self.host.sx.sheet != 0 && key == swiftly_ui::NavKey::Escape && down {
            self.host.sx.sheet = 0;
            self.refresh();
            return swiftly_ui::Outcome::None;
        }
        let out = self.host.ui().nav_key(key, down, now);
        if out == swiftly_ui::Outcome::Back(swiftly_ui::BackOutcome::Pop) {
            self.host.pop(now);
        }
        self.drain(now);
        out
    }

    /// A finger goes down.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().touch_down(x, y, now);
        self.drain(now);
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().touch_move(x, y, now);
        self.drain(now);
    }

    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().touch_up(x, y, now);
        self.drain(now);
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.host.ui().touch_cancel(now);
        self.drain(now);
    }

    /// Shows the real pictures of the server through `hub` (without it the demo art stays).
    #[must_use]
    pub fn with_images(mut self, hub: Rc<crate::hub::ImageHub>) -> Self {
        self.host.hub.attach(hub);
        // What was "there at the first build" is what the real pictures say, not the demo art the constructor saw
        // (its tone would stand at once and the live tone would pop in instead of fading).
        self.first_ready = None;
        self.mood = MoodFade::default();
        self
    }

    /// Waits for every picture and applies it (headless goldens).
    pub fn settle_images(&mut self, now: f64) {
        self.host.hub.settle(now);
    }

    /// One frame at `now` ms: the vm's newest parts, then the UI and the push animation.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.host.now = now;
        self.refresh();
        if self.vm.actions().message.is_some() {
            let since = *self.message_since.get_or_insert(now);
            if now - since >= 3000.0 {
                self.message_since = None;
                self.vm.send(DetailIntent::DismissMessage);
            }
        } else {
            self.message_since = None;
        }
        let mut r = self.host.frame_list(now);
        r.1 |= self.mood_busy;
        self.drain(now);
        self.pump_effects(now);
        r
    }

    /// The frame `(x, y, w, h)` of a keyed node in window points (tests click and hover by it).
    pub fn frame_of(&mut self, key: &str) -> Option<[f32; 4]> {
        self.host.ui().frame_of(key)
    }

    /// Pictures draw nothing: the layout-only render the SwiftUI parity check compares (its fixture has no picture).
    pub fn blank_pictures(&mut self) {
        self.art.blank.set(true);
        self.refresh();
    }

    /// The pointer moved to `(x, y)` (hover, tooltips, cursor).
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.host.ui().pointer_move(x, y, now);
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.host.ui().pointer_leave(now);
    }

    /// A right click at `(x, y)`: opens the menu of the node under it. True when a node took it.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let took = self.host.ui().secondary_click(x, y, now);
        self.drain(now);
        took
    }

    /// A mouse wheel step scrolls the page under the pointer.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        self.host.ui().wheel_scroll(x, y, dx, dy, now)
    }

    /// The cursor the node under the pointer asks for.
    pub fn cursor(&mut self) -> swiftly_ui::Cursor {
        self.host.ui().cursor()
    }

    /// The tooltip to draw at `now`.
    pub fn visible_tooltip(&mut self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        self.host.ui().visible_tooltip(now)
    }

    /// Closes the anchored panel: the sheet that came from it is up (or gone), and the Mac shows no menu there.
    pub fn close_menu(&mut self) {
        self.host.sx.menu.close();
    }

    /// The anchored panel (More, tile menu) is open.
    pub fn menu_open(&mut self) -> bool {
        self.host.sx.menu.is_open()
    }

    /// Opens the More panel under its button (Mac): entries of the view model plus "Laden".
    fn open_more_menu(&mut self) {
        let rect = self
            .host
            .ui()
            .frame_of("more")
            .map_or(swiftly_layout::Rect::new(0.0, 0.0, 48.0, 56.0), |f| {
                swiftly_layout::Rect::new(f[0], f[1], f[2], f[3])
            });
        self.open_more_menu_at(Anchor::Button(rect));
    }

    fn open_more_menu_at(&mut self, anchor: Anchor) {
        let mut items: Vec<PopEntry> = self
            .menu
            .iter()
            .enumerate()
            .map(|(i, e)| {
                PopEntry::Item(
                    MenuItem::new(Action::from(format!("menu:{i}").as_str()), e.text.clone())
                        .icon(crate::tile_menu::more_icon(&e.kind)),
                )
            })
            .collect();
        if self.vm.actions().download.is_some() {
            items.push(PopEntry::Item(
                MenuItem::new(Action::from("download"), swiftly_l10n::tr("Laden"))
                    .icon("arrow-circle-down"),
            ));
        }
        // Seerr's entry (the core's title menu rule, told to the suite as `desk::report_offered`).
        if crate::desk::report_offered() {
            items.push(PopEntry::Item(
                MenuItem::new(Action::from("report"), swiftly_l10n::t("Problem melden"))
                    .icon("warning"),
            ));
        }
        if crate::desk::delete_offered() {
            items.push(PopEntry::Item(
                MenuItem::new(
                    Action::from("delete"),
                    swiftly_l10n::t("Vom Server löschen"),
                )
                .icon("trash")
                .destructive(),
            ));
        }
        // The Mac panel is 260 wide, right aligned under the button.
        self.host.sx.menu.open(items, anchor, 260.0, false);
    }

    /// An animation or a glide needs another frame.
    pub fn wants_frame(&self) -> bool {
        self.host.wants_frame() || self.mood_busy
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, env: Env) {
        self.host.set_env(env);
    }

    /// The services (atlas pages) the renderers read.
    pub fn cx(&self) -> &Cx {
        self.host.cx()
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.host.render(list)
    }

    /// Scroll offsets of all scroll views in tree order.
    pub fn scroll_offsets(&mut self) -> Vec<f64> {
        self.host.ui().scroll_offsets()
    }

    /// The focused key on tv.
    pub fn focused(&mut self) -> Option<swiftly_ui::FocusId> {
        self.host.ui().focused()
    }

    /// Opens the More panel (tests).
    /// Opens the tile menu of the first tile on the rails (tests); false when no rail has a tile.
    pub fn open_tile_menu(&mut self) -> bool {
        let Some(id) = self.rail_ids().into_iter().next() else {
            return false;
        };
        self.tile_id = Some(id);
        self.open_sheet(3);
        true
    }

    /// Opens the download sheet (tests): the "Laden" field of the touch Detail page.
    pub fn open_load(&mut self) {
        self.load = crate::load_panel::LoadSpec::demo(&self.vm.hero().title);
        self.open_sheet(5);
    }

    /// The sheet in front: 0 none, 1 More, 3 tile menu, 4 devices, 5 download (2 was the version sheet, now the menu).
    pub fn sheet_kind(&self) -> u8 {
        self.host.sx.sheet
    }

    /// Opens a sheet by number (tests).
    pub fn open_sheet(&mut self, which: u8) {
        self.host.sx.sheet = which;
        self.refresh();
    }
}

#[cfg(test)]
mod backdrop_edge_tests {
    use super::*;
    use swiftly_render::Atlas;

    /// The cover of a page backdrop is the page's own colour, fully opaque, on the left edge and on the foot, and clear
    /// where the picture shows: with a tinted page ground a cover in the wrong colour left a box with hard edges.
    #[test]
    fn the_cover_ends_in_the_page_colour_on_the_left_and_at_the_foot() {
        let cx = Cx::deterministic().with_image_page(512);
        let ground = Color::new(0.40, 0.10, 0.20, 1.0);
        let id = backdrop_cover(&cx, "edge".into(), &|_, _| ground, 1000.0, 620.0, 421.0)
            .expect("room on the page");
        let images = cx.images.borrow();
        let (pw, ph) = images.page.size();
        let (x0, y0) = (
            (id.uv[0] * pw as f32).round() as usize,
            (id.uv[1] * ph as f32).round() as usize,
        );
        let at = |col: usize, row: usize| {
            let i = ((y0 + row) * pw as usize + x0 + col) * 4;
            let p = &images.page.pixels()[i..i + 4];
            (p[0], p[1], p[2], p[3])
        };
        let rows = (421.0_f32 / 4.0).ceil() as usize;
        let want = (102, 26, 51);
        for row in [0, rows / 2, rows - 1] {
            let (r, g, b, a) = at(0, row);
            assert_eq!((r, g, b), want, "left edge, row {row}");
            assert_eq!(a, 255, "the left edge at row {row} is not fully covered");
        }
        for col in [0, 48, 95] {
            let (r, g, b, a) = at(col, rows - 1);
            assert_eq!((r, g, b), want, "foot, column {col}");
            assert_eq!(a, 255, "the foot at column {col} is not fully covered");
        }
        // The picture shows at the right and in the upper half.
        assert!(at(95, 0).3 < 5, "the top right is covered: {:?}", at(95, 0));
    }
}

#[cfg(test)]
mod round2_tests {
    use super::*;

    fn demo() -> DetailScreen {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        s
    }

    /// Esc with the "Mehr" panel open closes only the panel; the next Esc leaves the page (`DetailView`'s catcher layer).
    #[test]
    fn escape_with_the_more_panel_open_closes_only_the_panel() {
        let mut s = demo();
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..60 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let at = s.frame_of("more").expect("the More button");
        let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 30.0);
        now += 60.0;
        for _ in 0..20 {
            now += 16.0;
            let _ = s.frame(now);
        }
        assert!(s.menu_open(), "the More panel is open");
        assert!(s.back(now));
        assert!(!s.menu_open(), "the panel is closed");
        assert!(s.is_open(), "the film page stays");
        assert!(s.back(now + 16.0));
        assert!(!s.is_open(), "the second Esc leaves the page");
    }

    fn three_versions() -> Vec<swiftly_vm::VersionOption> {
        let v = |id: &str, label: &str, is_default: bool| swiftly_vm::VersionOption {
            id: id.into(),
            name: label.into(),
            label: label.into(),
            is_default,
        };
        vec![
            v(
                "a",
                "Kinofassung \u{b7} 2160p \u{b7} HEVC \u{b7} 18,6 GB",
                false,
            ),
            v(
                "b",
                "Extended \u{b7} 1080p \u{b7} H.264 \u{b7} 9,2 GB",
                true,
            ),
            v(
                "c",
                "Director's Cut \u{b7} 720p \u{b7} H.264 \u{b7} 4,1 GB",
                false,
            ),
        ]
    }

    fn settle(s: &mut DetailScreen, mut now: f64) -> f64 {
        for _ in 0..30 {
            now += 16.0;
            let _ = s.frame(now);
        }
        now
    }

    /// The version menu lists only the versions (no play row, no cover, no cancel row), the default one checked, and
    /// a row starts that version through the core's `play(pick)`.
    #[test]
    fn the_version_menu_lists_only_the_versions_and_a_pick_starts_that_one() {
        let entries = version_entries(&three_versions());
        assert_eq!(entries.len(), 3, "one row per version, nothing else");
        let checked: Vec<bool> = entries
            .iter()
            .map(|e| match e {
                PopEntry::Item(i) => i.checked,
                PopEntry::Separator => false,
            })
            .collect();
        assert_eq!(checked, [false, true, false], "only the default is marked");
        let mut s = demo();
        s.open(0.0);
        let now = settle(&mut s, 0.0);
        let play = s.frame_of("play").expect("the Play button");
        assert!(s.show_versions(
            three_versions(),
            Anchor::Button(swiftly_layout::Rect::new(
                play[0], play[1], play[2], play[3]
            )),
            false
        ));
        assert!(s.menu_open());
        let now = settle(&mut s, now);
        // Choosing the third row (the action of its row) starts that version of the title.
        s.host.injected.push(version_action("c"));
        s.drain(now);
        assert!(!s.menu_open(), "a pick closes the menu");
        let req = s.play_req.take().expect("the pick starts the title");
        assert_eq!(req.source_id.as_deref(), Some("c"));
    }

    /// Proof picture: the open version menu (three versions, the middle one the default) under the Play button, drawn
    /// headless by the software renderer from the same draw list the window presents. Written only when
    /// `SWIFTLY_PROOF_DIR` names a folder.
    #[test]
    fn proof_picture_of_the_open_version_menu() {
        // With no folder named the picture goes to a temporary one: the test always draws and checks the file.
        let dir = std::env::var_os("SWIFTLY_PROOF_DIR")
            .unwrap_or_else(|| std::env::temp_dir().join("swiftly-proof").into_os_string());
        let _ = std::fs::create_dir_all(&dir);
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Ready);
        s.open(0.0);
        let mut now = settle(&mut s, 0.0);
        assert!(s.open_versions_at_play(false));
        now = settle(&mut s, now);
        let list = s.frame(now).0;
        let img = s.render_software(&list);
        let file = std::path::Path::new(&dir).join("desktop-versions-menu.png");
        img.write_png(&file).expect("png");
        assert!(
            std::fs::metadata(&file).is_ok_and(|m| m.len() > 1000),
            "the proof picture was not written"
        );
    }

    /// A title with one version has no choice to offer: a press held for 700 ms is still a tap and plays (a long press
    /// on Play would swallow it and open nothing).
    #[test]
    fn a_press_held_on_play_still_plays_a_title_with_one_version() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let vm = title_data::detail_vm_one_version(Scenario::Ready);
        let mut s = DetailScreen::from_vm(env, Cx::deterministic(), vm, false);
        let _ = s.frame(0.0);
        s.open(0.0);
        let mut now = settle(&mut s, 0.0);
        assert!(!s.versions_offered(), "one version: nothing to choose");
        let play = s.frame_of("play").expect("the Play button");
        let (x, y) = (play[0] + play[2] / 2.0, play[1] + play[3] / 2.0);
        s.touch_down(x, y, now);
        now += 700.0;
        let _ = s.frame(now);
        s.touch_up(x, y, now + 16.0);
        assert!(!s.menu_open(), "there is no version menu to open");
        assert!(
            s.play_req.is_some(),
            "the held press played the title: {:?}",
            s.log()
        );
    }

    /// Opened by the keyboard (Ctrl+Enter, the Menu key, Shift+F10), the highlight starts on the checked default
    /// version, so Enter starts the default and the arrows move from there.
    #[test]
    fn a_keyboard_opened_version_menu_starts_on_the_default_and_enter_starts_it() {
        let mut s = demo();
        s.open(0.0);
        let now = settle(&mut s, 0.0);
        let play = s.frame_of("play").expect("the Play button");
        let at = Anchor::Button(swiftly_layout::Rect::new(
            play[0], play[1], play[2], play[3],
        ));
        assert!(s.show_versions(three_versions(), at, true));
        assert_eq!(
            s.host.sx.menu.highlighted(),
            Some(1),
            "the checked row, not the first"
        );
        let now = settle(&mut s, now);
        let _ = s.nav_key(swiftly_ui::NavKey::Enter, true, now);
        assert!(!s.menu_open(), "Enter closes the menu");
        let req = s.play_req.take().expect("Enter starts the default version");
        assert_eq!(req.source_id.as_deref(), Some("b"));
    }

    /// One version, or none known: nothing opens.
    #[test]
    fn with_fewer_than_two_versions_nothing_opens() {
        let mut s = demo();
        s.open(0.0);
        let _ = settle(&mut s, 0.0);
        let at = Anchor::Pointer(swiftly_layout::Point::new(10.0, 10.0));
        let one = vec![three_versions().remove(0)];
        assert!(!s.show_versions(one, at, false));
        assert!(!s.show_versions(Vec::new(), at, true));
        assert!(!s.menu_open());
    }

    /// Right click, a long press and the keyboard path on the real Play button open the core's versions (the demo title
    /// lists several); a long press is no tap, so Play does not start.
    #[test]
    fn right_click_long_press_and_the_keyboard_open_the_versions_of_the_core() {
        let mut s = demo();
        s.open(0.0);
        let mut now = settle(&mut s, 0.0);
        assert!(
            s.versions_offered(),
            "the demo title lists several versions"
        );
        let play = s.frame_of("play").expect("the Play button");
        let (x, y) = (play[0] + play[2] / 2.0, play[1] + play[3] / 2.0);
        assert!(
            s.secondary_click(x, y, now),
            "the button takes a right click"
        );
        assert!(s.menu_open(), "right click opens the versions");
        s.close_menu();
        now = settle(&mut s, now);
        s.touch_down(x, y, now);
        now += 700.0;
        let _ = s.frame(now);
        assert!(s.menu_open(), "a long press opens the versions");
        s.touch_up(x, y, now + 16.0);
        assert!(
            s.play_req.is_none(),
            "a long press is not a tap: Play did not start"
        );
        s.close_menu();
        assert!(
            s.open_versions_at_play(true),
            "the keyboard path opens them too"
        );
    }

    #[test]
    fn a_title_that_came_without_versions_is_fetched_again_and_then_decided() {
        let mut s = demo();
        s.launch(
            PlayAction::Resolve {
                item_id: "m0".into(),
                since: 0.0,
            },
            None,
            0.0,
        );
        assert!(s.resolving.is_some(), "the second fetch is out");
        // The demo title is complete: the core now says what to do and the page starts it.
        s.pump_resolve(100.0);
        assert!(s.resolving.is_none(), "decided");
        assert!(s.notice.is_none(), "nothing failed");
    }

    #[test]
    fn a_press_while_the_versions_are_unknown_is_held_by_the_core_not_by_the_page() {
        let mut s = demo();
        s.launch(PlayAction::Wait, None, 0.0);
        assert!(
            s.resolving.is_none() && s.play_req.is_none(),
            "the core holds the press; a second hold here would start the title twice"
        );
    }

    #[test]
    fn age_ratings_come_worded_from_the_core_and_stay_as_they_are() {
        // The proof row shows what `swiftly_vm` words ("ab 12" for a bare number, "FSK 16" as it is); the screen adds nothing.
        use swiftly_rules::info_line::{AgeBadge, age_badge};
        assert_eq!(age_badge(Some("12")), Some(AgeBadge::FromAge("12".into())));
        assert_eq!(
            age_badge(Some("FSK 16")),
            Some(AgeBadge::Text("FSK 16".into()))
        );
        assert_eq!(
            age_badge(Some("PG-13")),
            Some(AgeBadge::Text("PG-13".into()))
        );
        assert_eq!(age_badge(Some("")), None);
    }
}

#[cfg(test)]
mod round3_tests {
    use super::*;
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, ImageLoader};
    use swiftly_vm::{Badge, TileFacts};

    fn tile(kind: &str, series: Option<&str>, badges: Vec<Badge>, progress: Option<f32>) -> Tile {
        Tile {
            id: "t1".into(),
            row_key: "t1".into(),
            title: "Nordlicht".into(),
            subtitle: None,
            progress,
            image: None,
            badges,
            remaining: None,
            facts: TileFacts {
                kind: Some(kind.into()),
                series_id: series.map(str::to_owned),
                ..TileFacts::default()
            },
        }
    }

    fn nodes(n: &Node) -> usize {
        1 + n.children.iter().map(nodes).sum::<usize>()
    }

    struct World {
        cx: Cx,
        env: Env,
        art: Art,
        icons: Icons,
    }

    fn world(live: bool) -> World {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let cx = Cx::deterministic();
        let art = Art::new(&cx);
        if live {
            let loader = ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac);
            art.hub.attach(crate::hub::ImageHub::new(
                Box::new(loader),
                &cx,
                1.0,
                Device::Mac,
            ));
        }
        let icons = Icons::new(&cx, 1.0);
        World {
            cx,
            env,
            art,
            icons,
        }
    }

    fn kit(w: &World) -> Kit<'_> {
        Kit {
            cx: &w.cx,
            env: &w.env,
            lk: look(&w.env),
            art: &w.art,
            icons: &w.icons,
            mood: (false, None),
        }
    }

    #[test]
    fn a_live_tile_without_a_picture_shows_the_character_of_its_kind() {
        let w = world(true);
        let k = kit(&w);
        let size = Size::new(150.0, 225.0);
        assert!(placeholder_symbol(&k, &tile("Movie", None, vec![], None), size).is_some());
        let demo = world(false);
        assert!(
            placeholder_symbol(&kit(&demo), &tile("Movie", None, vec![], None), size).is_none(),
            "the demo keeps its art"
        );
        assert_eq!(tile_character_icon(Some("Series"), None), "television");
        assert_eq!(
            tile_character_icon(Some("Episode"), Some("s1")),
            "television"
        );
        assert_eq!(tile_character_icon(Some("Movie"), None), "film-strip");
        assert_eq!(tile_character_icon(None, None), "film-strip");
    }

    #[test]
    fn a_rail_tile_grows_a_mark_and_a_progress_bar_only_when_the_title_has_them() {
        let w = world(false);
        let k = kit(&w);
        let plain = nodes(&poster_tile(
            &k,
            &tile("Movie", None, vec![], None),
            "r:0",
            false,
        ));
        let seen = nodes(&poster_tile(
            &k,
            &tile("Movie", None, vec![Badge::Watched], None),
            "r:0",
            false,
        ));
        let open = nodes(&poster_tile(
            &k,
            &tile(
                "Series",
                None,
                vec![Badge::Unplayed { count: 3 }],
                Some(0.4),
            ),
            "r:0",
            false,
        ));
        let zero = nodes(&poster_tile(
            &k,
            &tile("Movie", None, vec![], Some(0.0)),
            "r:0",
            false,
        ));
        assert!(seen > plain, "the watched check is a corner mark");
        assert!(
            open > seen,
            "the open-episodes label and the bar come on top"
        );
        assert_eq!(zero, plain, "no bar at zero progress");
        for badges in [
            vec![Badge::Watched],
            vec![Badge::Unplayed { count: 2 }],
            vec![Badge::Seasons { count: 1 }],
            vec![Badge::Seasons { count: 4 }],
        ] {
            assert!(
                crate::browse::tile_mark(&w.cx, &w.icons, &tile("Series", None, badges, None))
                    .is_some()
            );
        }
        assert!(
            crate::browse::tile_mark(&w.cx, &w.icons, &tile("Movie", None, vec![], None)).is_none()
        );
    }

    #[test]
    fn the_whole_page_error_names_the_accounts_server() {
        crate::desk::set_card(crate::desk::Card::account(
            "paul",
            "https://nas.example.org/",
        ));
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Offline);
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..90 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let said: Vec<String> = s
            .a11y_nodes()
            .into_iter()
            .map(|n| format!("{n:?}"))
            .collect();
        assert!(
            said.iter().any(|t| t.contains("nas.example.org")),
            "the error text names the account's server: {said:?}"
        );
    }

    #[test]
    fn the_description_grows_to_its_full_height_with_the_leap_instead_of_jumping() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Ready);
        s.open(0.0);
        let mut now = 0.0;
        for _ in 0..120 {
            now += 16.0;
            let _ = s.frame(now);
        }
        let before = s.frame_of("overview").expect("the description")[3];
        let at = s.frame_of("overview").unwrap();
        s.touch_down(at[0] + 40.0, at[1] + 10.0, now);
        s.touch_up(at[0] + 40.0, at[1] + 10.0, now + 30.0);
        now += 30.0;
        let mut seen = Vec::new();
        for _ in 0..90 {
            now += 16.0;
            let _ = s.frame(now);
            seen.push(s.frame_of("overview").unwrap()[3]);
        }
        let end = *seen.last().unwrap();
        assert!(
            end > before + 20.0,
            "the whole text is taller: {before} -> {end}"
        );
        assert!(
            seen.iter().any(|h| *h > before + 2.0 && *h < end - 2.0),
            "in between it is mid-way, not a jump: {seen:?}"
        );
    }
}

#[cfg(test)]
mod refused_flag_tests {
    use super::*;

    /// A refused Merken / Gesehen: the page's message strip shows the core's reason and the button state rolls back.
    #[test]
    fn a_refused_flag_shows_the_cores_reason_on_the_page_and_rolls_back() {
        for (status, watchlist) in [(500, true), (401, false)] {
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
            let vm =
                title_data::detail_vm_refusing_flags(Scenario::Ready, "m1", "Nordlicht", status);
            let mut s = DetailScreen::from_vm(env, Cx::deterministic(), vm, false);
            let _ = s.frame(0.0);
            let before = (s.vm.actions().favorite, s.vm.actions().watched);
            let intent = if watchlist {
                DetailIntent::SetWatchlist { on: !before.0 }
            } else {
                DetailIntent::SetWatched { on: !before.1 }
            };
            s.vm.send(intent);
            let t = std::time::Instant::now();
            while s.vm.actions().toggle_error.is_none() {
                assert!(
                    t.elapsed() < std::time::Duration::from_secs(10),
                    "no reason after a refused flag ({status})"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let a = s.vm.actions();
            let reason = a.toggle_error.clone().expect("the reason");
            assert!(
                !reason.trim().is_empty(),
                "the reason is not empty ({status})"
            );
            assert_eq!(
                a.message.as_deref(),
                Some(reason.as_str()),
                "the strip carries the core's reason ({status})"
            );
            assert_eq!(
                (a.favorite, a.watched),
                before,
                "the button state rolled back ({status})"
            );
            let data = DetailScreen::data(&s.vm);
            assert_eq!(
                data.head.message.as_deref(),
                Some(reason.as_str()),
                "the page's head draws it ({status})"
            );
            let _ = s.frame(16.0);
        }
    }
}

#[cfg(test)]
mod mood_fade_tests {
    use super::MoodFade;

    #[test]
    fn a_tone_there_at_the_first_build_stands_at_once() {
        let mut m = MoodFade::default();
        assert_eq!(m.step(true, true, false, 0.0, false), (false, 1.0));
        assert!(!m.is_busy());
    }

    #[test]
    fn a_late_tone_only_fades_and_is_held_while_the_page_slides() {
        let mut m = MoodFade::default();
        // No tone yet: nothing drawn, nothing animating.
        assert_eq!(m.step(false, false, false, 0.0, false), (false, 1.0));
        // It lands during the push: held.
        assert_eq!(m.step(true, false, true, 100.0, false), (true, 1.0));
        assert!(!m.is_busy());
        // Settled: the fade starts at 0 and rises monotonically to 1 over Mood (0.55 s).
        let mut last = -1.0_f32;
        for i in 0..=14 {
            let (hold, a) = m.step(true, false, false, 200.0 + f64::from(i) * 50.0, false);
            assert!(!hold);
            assert!(a >= last, "monotonic: {a} after {last}");
            last = a;
        }
        assert_eq!(last, 1.0);
        assert!(!m.is_busy());
        let mut f = MoodFade::default();
        assert!(f.step(true, false, false, 0.0, false).1 < 0.2);
        assert!(f.is_busy());
        assert_eq!(
            f.step(true, false, false, 0.0, true).1,
            1.0,
            "reduce motion"
        );
    }
}

#[cfg(test)]
mod capped_tests {
    use super::capped;

    /// A column keeps its own width while the page has room and shrinks with the page (margins on both sides) once it has
    /// not; it never goes below 0, however small the page.
    #[test]
    fn a_fixed_column_never_outgrows_the_page_between_its_margins() {
        assert_eq!(capped(700.0, 1400.0, 36.0), 700.0);
        assert_eq!(capped(700.0, 772.0, 36.0), 700.0);
        assert_eq!(capped(700.0, 680.0, 36.0), 608.0);
        assert_eq!(capped(820.0, 680.0, 36.0), 608.0);
        assert_eq!(capped(640.0, 900.0, 36.0), 640.0);
        assert_eq!(capped(640.0, 60.0, 36.0), 0.0);
        assert_eq!(capped(640.0, 0.0, 36.0), 0.0);
        assert_eq!(capped(640.0, -10.0, 0.0), 0.0);
    }
}
